"""Measure whether one recall returns every page a task needs.

Loads a corpus into a throwaway store, runs each task through `ake recall`
and prints, per strategy: the share of tasks whose needed pages all came
back, the mean share of needed pages returned, the tokens returned and the
latency. Nothing is written outside a temporary directory.

Corpus: JSON Lines, one page per line:
    {"key": "...", "title": "...", "body": "...", "kind": "fact",
     "aliases": ["..."], "links": ["depends_on:other.key"]}
Tasks: a JSON array:
    [{"task": "what the agent is about to do", "needs": ["key", "key"]}]
`task` may be a list of strings, sent as separate queries.
"""

from __future__ import annotations

import argparse
import json
import statistics
import subprocess
import sys
import tempfile
import time
import uuid
from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True, slots=True)
class outcome:
    needed: int
    found: int
    returned: int
    tokens: int
    seconds: float


def run(binary: str, config: Path, arguments: list[str], stdin: str = "") -> tuple[int, str]:
    done = subprocess.run(
        [binary, "--config", str(config), *arguments],
        input=stdin,
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=False,
    )
    return done.returncode, done.stdout + done.stderr


def make_store(binary: str, root: Path, model: Path | None = None) -> Path:
    config = root / "config.json"
    document: dict[str, object] = {
        "schema_version": 1,
        "data_root": str(root / "data"),
        "endpoint": (
            "\\\\.\\pipe\\ake-eval-" + uuid.uuid4().hex
            if sys.platform == "win32"
            else str(root / "broker.sock")
        ),
        "credential_file": str(root / "owner.token"),
        "semantic_enabled": model is not None,
        "max_results": 20,
        "max_output_bytes": 32768,
        "deadline_ms": 15000,
    }
    if model is not None:
        document["embedding_model"] = str(model.resolve())
    config.write_text(json.dumps(document), encoding="utf-8")
    code, text = run(binary, config, ["store", "init"])
    if code != 0:
        raise SystemExit(f"store init failed: {text}")
    return config


def load_corpus(binary: str, config: Path, corpus: Path) -> tuple[int, int]:
    pages = [json.loads(line) for line in corpus.read_text(encoding="utf-8").splitlines() if line]
    loaded = 0
    skipped: list[str] = []
    for page in sorted(pages, key=lambda item: bool(item.get("links"))):
        arguments = ["remember", page["key"], "--title", page["title"]]
        if "kind" in page:
            arguments += ["--kind", page["kind"]]
        for alias in page.get("aliases", []):
            arguments += ["--alias", alias]
        for link in page.get("links", []):
            arguments += ["--link", link]
        code, text = run(binary, config, arguments, stdin=page["body"])
        if code == 0:
            loaded += 1
        else:
            skipped.append(f"{page['key']}: {text.strip()}")
    for line in skipped[:5]:
        print(f"skipped {line}", file=sys.stderr)
    if len(skipped) > 5:
        print(f"skipped {len(skipped) - 5} more", file=sys.stderr)
    return loaded, len(pages)


def ask(
    binary: str, config: Path, task: str | list[str], needs: list[str], options: list[str]
) -> outcome:
    queries = [task] if isinstance(task, str) else task
    started = time.perf_counter()
    code, text = run(binary, config, ["recall", "--json", *options, "--", *queries])
    seconds = time.perf_counter() - started
    if code != 0:
        raise SystemExit(f"recall failed: {text}")
    body = json.loads(text)
    data = body.get("data") if isinstance(body, dict) else None
    if not isinstance(body, dict) or body.get("ok") is not True or not isinstance(data, dict):
        raise SystemExit("recall did not return a success envelope")
    hits = data.get("hits")
    tokens = data.get("used_tokens")
    if not isinstance(hits, list) or not isinstance(tokens, int):
        raise SystemExit("recall did not return hits and used_tokens")
    keys = [hit["key"] for hit in hits]
    return outcome(
        needed=len(needs),
        found=sum(1 for key in needs if key in keys),
        returned=len(keys),
        tokens=tokens,
        seconds=seconds,
    )


def report(name: str, outcomes: list[outcome]) -> None:
    complete = sum(1 for item in outcomes if item.found == item.needed) / len(outcomes)
    share = statistics.fmean(item.found / item.needed if item.needed else 1.0 for item in outcomes)
    wanted = sum(item.found for item in outcomes) / max(1, sum(item.returned for item in outcomes))
    latency = sorted(item.seconds for item in outcomes)
    print(
        f"{name:<10} all-needed {complete:6.1%}  needed-found {share:6.1%}  "
        f"returned-needed {wanted:6.1%}  "
        f"pages {statistics.fmean(i.returned for i in outcomes):4.1f}  "
        f"tokens {statistics.fmean(i.tokens for i in outcomes):6.0f}  "
        f"p50 {latency[len(latency) // 2] * 1000:5.0f} ms  max {latency[-1] * 1000:5.0f} ms"
    )


def main() -> int:
    parser = argparse.ArgumentParser(allow_abbrev=False, description=__doc__.splitlines()[0])
    parser.add_argument("--binary", required=True)
    parser.add_argument("--corpus", required=True, type=Path)
    parser.add_argument("--tasks", required=True, type=Path)
    parser.add_argument("--token-budget", default="1500")
    parser.add_argument("--max-pages", default="8")
    parser.add_argument("--strategies", default="auto,topk")
    parser.add_argument(
        "--list-misses", action="store_true", help="list the tasks that missed a page"
    )
    parser.add_argument(
        "--model-table", type=Path, help="embedding table; tokenizer.json beside it"
    )
    arguments = parser.parse_args()
    binary = str(Path(arguments.binary).resolve())
    tasks = json.loads(arguments.tasks.read_text(encoding="utf-8"))
    with tempfile.TemporaryDirectory(prefix="ake-eval-", ignore_cleanup_errors=True) as scratch:
        config = make_store(binary, Path(scratch), arguments.model_table)
        try:
            loaded, total = load_corpus(binary, config, arguments.corpus)
            print(
                f"{loaded}/{total} pages, {len(tasks)} tasks, "
                f"budget {arguments.token_budget} tokens"
            )
            for strategy in arguments.strategies.split(","):
                options = [
                    "--ranking",
                    strategy,
                    "--token-budget",
                    arguments.token_budget,
                    "--max-pages",
                    arguments.max_pages,
                ]
                outcomes = [
                    ask(binary, config, item["task"], item["needs"], options) for item in tasks
                ]
                report(strategy, outcomes)
                if arguments.list_misses:
                    for item, result in zip(tasks, outcomes, strict=True):
                        if result.found < result.needed:
                            print(f"  missed {result.needed - result.found}: {item['task']}")
        finally:
            run(binary, config, ["broker", "stop"])
            time.sleep(0.5)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
