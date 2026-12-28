"""Check that a new build reads a store an earlier build wrote.

The earlier build creates a throwaway store and writes pages with a kind,
aliases, links and a source. The new build then opens that store, reads
every page back and recalls them. Both must give the same answers. The new
build then revises a page, empties the aliases and links of another, backs
the store up and restores it as a second store; the earlier build reads
both stores again. Nothing is written outside a temporary directory.

    python tools/check_store_compatibility.py --old <earlier ake> --new <new ake>

Exit status 0 when everything matches; otherwise the differences are
printed and the status is 1.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
import tempfile
import uuid
from pathlib import Path
from typing import cast

PAGES: list[list[str]] = [
    [
        "host.io.fsync",
        "--title",
        "Cost of a durable write on this host",
        "--kind",
        "fact",
        "--alias",
        "flush cost",
        "--body",
        "A 4 KiB append plus flush takes about 2.6 ms on the NVMe drive.",
    ],
    [
        "engine.group-commit",
        "--title",
        "Group commit takes one flush per batch",
        "--kind",
        "decision",
        "--alias",
        "one fsync per batch",
        "--link",
        "depends_on:host.io.fsync",
        "--source",
        "https://example.invalid/group-commit",
        "--body",
        "Writes are queued and committed together so a batch pays one flush.",
    ],
    [
        "engine.queue-pitfall",
        "--title",
        "An unbounded write queue hides a stalled disk",
        "--kind",
        "failed_approach",
        "--link",
        "related_to:engine.group-commit",
        "--body",
        "Bound the queue; a full queue answers busy instead of waiting.",
    ],
]
KEYS = [page[0] for page in PAGES]
QUESTION = "how long does a flush take and why are writes batched"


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


def must(binary: str, config: Path, arguments: list[str], stdin: str = "") -> str:
    code, text = run(binary, config, arguments, stdin)
    if code != 0:
        raise SystemExit(f"{Path(binary).name} {' '.join(arguments[:2])} failed: {text}")
    return text


def configure(root: Path, data: str) -> Path:
    """A configuration for a store under `root`; stores of one root share
    the owner credential."""
    config = root / f"{data}.json"
    document = {
        "schema_version": 1,
        "data_root": str(root / data),
        "endpoint": (
            r"\\.\pipe\ake-upgrade-" + uuid.uuid4().hex
            if sys.platform == "win32"
            else str(root / f"{data}.sock")
        ),
        "credential_file": str(root / "owner.token"),
        "semantic_enabled": False,
        "max_results": 20,
        "max_output_bytes": 32768,
        "deadline_ms": 15000,
    }
    config.write_text(json.dumps(document), encoding="utf-8")
    return config


def document(text: str) -> dict[str, object]:
    """The page document. A current executable wraps it in a success envelope."""
    value = json.loads(text)
    if isinstance(value, dict) and value.get("ok") is True and isinstance(value.get("data"), dict):
        return cast("dict[str, object]", value["data"])
    if isinstance(value, dict):
        return cast("dict[str, object]", value)
    raise SystemExit("page JSON was not an object")


def pages(binary: str, config: Path) -> object:
    return document(must(binary, config, ["get", "--json", *KEYS]))


def recalled(binary: str, config: Path) -> list[str]:
    found = document(must(binary, config, ["recall", "--json", QUESTION]))
    hits = found["hits"]
    if not isinstance(hits, list):
        raise SystemExit("recall hits were not a list")
    return sorted(str(hit["key"]) for hit in hits if isinstance(hit, dict))


def check(old: str, new: str, root: Path) -> tuple[list[str], list[str]]:
    differences: list[str] = []
    config = configure(root, "data")
    must(old, config, ["store", "init"])
    for page in PAGES:
        must(old, config, ["remember", *page])
    written = pages(old, config)
    found = recalled(old, config)
    must(old, config, ["serve", "stop"])

    # The new build reads what the earlier one wrote.
    if pages(new, config) != written:
        differences.append("the new build reads the pages differently")
    if recalled(new, config) != found:
        differences.append("the new build recalls other pages")
    # It revises a page, and empties the aliases and links of another.
    revision = ["remember", KEYS[0], "--title", PAGES[0][2], "--body", "About 2.4 ms now."]
    if not must(new, config, revision).strip().endswith(f"{KEYS[0]} r2"):
        differences.append("the new build's revision is not r2")
    emptied = ["remember", KEYS[1], "--title", PAGES[1][2], "--no-aliases", "--no-links"]
    must(new, config, [*emptied, "--body", PAGES[1][-1]])
    after = pages(new, config)
    shown = must(new, config, ["get", KEYS[1]])
    if "aliases:" in shown or "depends_on" in shown:
        differences.append("aliases or links were not emptied")
    # It backs the store up and restores it as a store of its own.
    backup = root / "backup.json"
    request = json.dumps({"destination": str(backup)})
    must(new, config, ["backup", "create", "--input", "-"], request)
    must(new, config, ["serve", "stop"])
    restored = configure(root, "restored")
    request = json.dumps({"backup_path": str(backup)})
    must(new, restored, ["backup", "restore", "--input", "-"], request)
    if pages(new, restored) != after:
        differences.append("the restored store reads differently")
    must(new, restored, ["serve", "stop"])

    # The earlier build still reads both stores.
    if pages(old, config) != after:
        differences.append("the earlier build reads the revised store differently")
    if pages(old, restored) != after:
        differences.append("the earlier build reads the restored store differently")
    for each in (config, restored):
        run(old, each, ["serve", "stop"])
    return differences, found


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--old", required=True, help="the earlier ake executable")
    parser.add_argument("--new", required=True, help="the new ake executable")
    arguments = parser.parse_args()
    old, new = str(arguments.old), str(arguments.new)
    with tempfile.TemporaryDirectory(prefix="ake-upgrade-") as directory:
        root = Path(directory)
        try:
            differences, found = check(old, new, root)
        finally:
            for data in ("data", "restored"):
                config = root / f"{data}.json"
                if config.exists():
                    run(old, config, ["serve", "stop"])
                    run(new, config, ["serve", "stop"])
    for line in differences:
        print(line, file=sys.stderr)
    print(json.dumps({"pages": len(KEYS), "recalled": found, "matches": not differences}))
    return 1 if differences else 0


if __name__ == "__main__":
    raise SystemExit(main())
