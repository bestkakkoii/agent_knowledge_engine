"""Resolve official development heads; offline checks never refresh dependencies."""

from __future__ import annotations

import argparse
import concurrent.futures
import datetime
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

source_registry = {
    "ast_serialize": "https://github.com/mypyc/ast_serialize.git",
    "attrs": "https://github.com/python-attrs/attrs.git",
    "checkout": "https://github.com/actions/checkout.git",
    "jsonschema": "https://github.com/python-jsonschema/jsonschema.git",
    "jsonschema_specifications": (
        "https://github.com/python-jsonschema/jsonschema-specifications.git"
    ),
    "jsonschema_types": "https://github.com/python/typeshed.git",
    "librt": "https://github.com/mypyc/librt.git",
    "mypy": "https://github.com/python/mypy.git",
    "mypy_extensions": "https://github.com/python/mypy_extensions.git",
    "pathspec": "https://github.com/cpburnz/python-pathspec.git",
    "referencing": "https://github.com/python-jsonschema/referencing.git",
    "rpds_py": "https://github.com/crate-py/rpds.git",
    "ruff": "https://github.com/astral-sh/ruff.git",
    "setup_python": "https://github.com/actions/setup-python.git",
    "typing_extensions": "https://github.com/python/typing_extensions.git",
}
lock_path = (
    Path(__file__).resolve().parents[1] / "verification_tools" / "verification_source_lock.json"
)
commit_pattern = re.compile(r"[0-9a-f]{40}\Z")
ref_pattern = re.compile(r"refs/heads/[A-Za-z0-9_./-]+\Z")


def git_remote(source: str, ref: str, *, symbolic: bool = False) -> str:
    """Preserve failed command diagnostics without interpreting shell input."""
    option = "--symref" if symbolic else "--exit-code"
    command = ["git", "ls-remote", option, source, ref]
    result = subprocess.run(
        command,
        capture_output=True,
        check=False,
        encoding="utf-8",
        errors="strict",
        timeout=45,
    )
    if result.returncode != 0:
        raise RuntimeError(
            f"source resolution failed for {source}: exit={result.returncode}; "
            f"stderr={result.stderr.strip()}; stdout={result.stdout.strip()}"
        )
    return result.stdout


def resolve_source(item: tuple[str, str]) -> dict[str, str]:
    """Observe HEAD and verify its exact branch did not move during resolution."""
    name, source = item
    head_lines = git_remote(source, "HEAD", symbolic=True).splitlines()
    head_refs = [line[5:].split("\t")[0] for line in head_lines if line.startswith("ref: ")]
    head_commits = [
        line.split("\t")[0]
        for line in head_lines
        if not line.startswith("ref: ") and line.endswith("\tHEAD")
    ]
    if len(head_refs) != 1 or len(head_commits) != 1:
        raise ValueError(f"{name}: expected one symbolic HEAD and one full commit")
    ref, commit = head_refs[0], head_commits[0]
    if not ref_pattern.fullmatch(ref) or not commit_pattern.fullmatch(commit):
        raise ValueError(f"{name}: invalid development ref or commit")
    verified = git_remote(source, ref).strip().split("\t")
    if verified != [commit, ref]:
        raise ValueError(f"{name}: development head moved; resolve again explicitly")
    return {
        "name": name,
        "source": source,
        "ref": ref,
        "commit": commit,
        "version": f"git:{commit}",
        "role": "ci_action" if name in {"checkout", "setup_python"} else "verification_tool",
        "qualification": "source_resolved_not_built",
    }


def validate_lock(value: object) -> None:
    """Check the complete allowlisted lock shape without network or filesystem writes."""
    if not isinstance(value, dict) or set(value) != {
        "format_version",
        "captured_date",
        "purpose",
        "sources",
    }:
        raise ValueError("source lock has missing or unknown top-level fields")
    if type(value["format_version"]) is not int or value["format_version"] != 1:
        raise ValueError("unsupported source lock format_version")
    if value["purpose"] != "foundation_verification_only":
        raise ValueError("source lock must not claim to select product dependencies")
    captured_date = value["captured_date"]
    if not isinstance(captured_date, str):
        raise ValueError("captured_date must be an ISO 8601 timestamp")
    captured = datetime.datetime.fromisoformat(captured_date)
    if captured.utcoffset() is None:
        raise ValueError("captured_date must include its timezone")
    entries = value["sources"]
    if not isinstance(entries, list):
        raise ValueError("sources must be an array")
    names: set[str] = set()
    fields = {"name", "source", "ref", "commit", "version", "role", "qualification"}
    for entry in entries:
        if not isinstance(entry, dict) or set(entry) != fields:
            raise ValueError("source entry has missing or unknown fields")
        if not all(isinstance(field, str) for field in entry.values()):
            raise ValueError("every source entry field must be a string")
        name = entry["name"]
        if not isinstance(name, str) or name not in source_registry or name in names:
            raise ValueError(f"unknown or duplicate source: {name!r}")
        names.add(name)
        if entry["source"] != source_registry[name]:
            raise ValueError(f"{name}: source differs from the official allowlist")
        if not ref_pattern.fullmatch(entry["ref"]):
            raise ValueError(f"{name}: invalid development branch ref")
        if not commit_pattern.fullmatch(entry["commit"]):
            raise ValueError(f"{name}: expected a full lowercase Git commit SHA")
        if entry["version"] != f"git:{entry['commit']}":
            raise ValueError(f"{name}: source version differs from its commit")
        role = "ci_action" if name in {"checkout", "setup_python"} else "verification_tool"
        if entry["role"] != role or entry["qualification"] != "source_resolved_not_built":
            raise ValueError(f"{name}: invalid role or unsupported qualification claim")
    if names != set(source_registry):
        raise ValueError(f"missing source entries: {sorted(set(source_registry) - names)}")


def write_lock(payload: str) -> None:
    """Replace only this lock after a full successful resolution; leave failures visible."""
    lock_path.parent.mkdir(parents=True, exist_ok=True)
    temporary_path: Path | None = None
    try:
        with tempfile.NamedTemporaryFile(
            mode="w",
            encoding="utf-8",
            newline="\n",
            dir=lock_path.parent,
            prefix=".sources_lock_",
            suffix=".tmp",
            delete=False,
        ) as temporary:
            temporary_path = Path(temporary.name)
            temporary.write(payload)
            temporary.flush()
            os.fsync(temporary.fileno())
        temporary_path.replace(lock_path)
        temporary_path = None
    finally:
        if temporary_path is not None:
            temporary_path.unlink(missing_ok=True)


def main() -> int:
    """Print a proposed resolution by default; writes require --replace-lock explicitly."""
    parser = argparse.ArgumentParser(allow_abbrev=False, description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--check-lock", action="store_true", help="validate the existing lock offline"
    )
    mode.add_argument(
        "--replace-lock", action="store_true", help="resolve and atomically replace the lock"
    )
    arguments = parser.parse_args()
    try:
        if arguments.check_lock:
            value: object = json.loads(lock_path.read_text(encoding="utf-8"))
            validate_lock(value)
            print("Source lock structure verified offline; builds and freshness are not verified.")
            return 0
        with concurrent.futures.ThreadPoolExecutor(max_workers=4) as executor:
            entries = list(executor.map(resolve_source, sorted(source_registry.items())))
        now = datetime.datetime.now(datetime.UTC)
        lock = {
            "format_version": 1,
            "captured_date": now.isoformat(timespec="seconds"),
            "purpose": "foundation_verification_only",
            "sources": entries,
        }
        validate_lock(lock)
        payload = json.dumps(lock, indent=2, ensure_ascii=False) + "\n"
        if arguments.replace_lock:
            write_lock(payload)
            print(f"Resolved {len(entries)} official source heads to {lock_path.name}.")
        else:
            print(payload, end="")
        return 0
    except (OSError, ValueError, RuntimeError, subprocess.TimeoutExpired) as error:
        print(f"resolve_sources: {type(error).__name__}: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
