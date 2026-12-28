"""Prepare pinned main validator sources and hash-locked verification tools."""

from __future__ import annotations

import argparse
import concurrent.futures
import json
import os
import shutil
import subprocess
import sys
import venv
from pathlib import Path
from typing import cast

from tools.lock_verification_sources import lock_path, validate_lock

import_roots = {
    "attrs": "src",
    "jsonschema": ".",
    "jsonschema_specifications": ".",
    "referencing": ".",
    "typing_extensions": "src",
}
minimum_python = (3, 13)


def run(command: list[str]) -> str:
    """Keep routine output short and retain the full failure diagnostics."""
    result = subprocess.run(
        command, check=False, capture_output=True, encoding="utf-8", errors="strict", timeout=60
    )
    if result.returncode != 0:
        raise RuntimeError(
            f"command failed: {command!r}; exit={result.returncode}; "
            f"stdout={result.stdout}; stderr={result.stderr}"
        )
    return result.stdout


def fetch_source(item: tuple[dict[str, str], Path]) -> tuple[str, Path]:
    """Check out exactly the locked commit, without resolving a moving branch."""
    entry, root = item
    destination = root / entry["name"]
    run(["git", "init", "--quiet", str(destination)])
    run(
        [
            "git",
            "-C",
            str(destination),
            "fetch",
            "--quiet",
            "--depth=1",
            entry["source"],
            entry["commit"],
        ]
    )
    run(["git", "-C", str(destination), "checkout", "--quiet", "--detach", "FETCH_HEAD"])
    actual = run(["git", "-C", str(destination), "rev-parse", "HEAD"]).strip()
    if actual != entry["commit"]:
        raise ValueError(f"{entry['name']}: checkout identity differs from the locked commit")
    return entry["name"], destination


def main() -> int:
    """Create an isolated verifier with an existing interpreter; install no toolchain."""
    parser = argparse.ArgumentParser(allow_abbrev=False, description=__doc__)
    parser.add_argument("--destination", type=Path, required=True)
    parser.add_argument("--export-to-github-env", action="store_true")
    arguments = parser.parse_args()
    try:
        if sys.version_info < minimum_python:
            raise ValueError(
                "Pinned referencing main requires Python >=3.13; select an installed interpreter"
            )
        lock: dict[str, object] = json.loads(lock_path.read_text(encoding="utf-8"))
        validate_lock(lock)
        entries = cast("list[dict[str, str]]", lock["sources"])
        destination = Path(arguments.destination).resolve()
        destination.mkdir(parents=True, exist_ok=False)
        with concurrent.futures.ThreadPoolExecutor(max_workers=4) as executor:
            sources = dict(
                executor.map(
                    fetch_source,
                    [
                        (entry, destination / "sources")
                        for entry in entries
                        if entry["name"] in import_roots
                    ],
                )
            )
        environment_path = destination / "environment"
        venv.EnvBuilder(with_pip=False).create(environment_path)
        executable_directory = environment_path / ("Scripts" if os.name == "nt" else "bin")
        executable = executable_directory / ("python.exe" if os.name == "nt" else "python")
        requirements = Path(__file__).with_name("verification_requirements.txt")
        uv = shutil.which("uv")
        installer = (
            [
                uv,
                "pip",
                "install",
                "--python",
                str(executable),
                "--no-python-downloads",
                "--link-mode",
                "copy",
            ]
            if uv is not None
            else [
                sys.executable,
                "-m",
                "pip",
                "--python",
                str(executable),
                "install",
                "--disable-pip-version-check",
            ]
        )
        run(
            [
                *installer,
                "--only-binary=:all:",
                "--no-deps",
                "--require-hashes",
                "-r",
                str(requirements),
            ]
        )
        site_directory = Path(
            run(
                [str(executable), "-c", "import sysconfig; print(sysconfig.get_path('purelib'))"]
            ).strip()
        )
        paths = [str(sources[name] / suffix) for name, suffix in import_roots.items()]
        (site_directory / "ake_source_overlay.pth").write_text(
            "import sys; sys.path[:0] = " + repr(paths) + "\n", encoding="utf-8"
        )
        receipt = run(
            [
                str(executable),
                "-c",
                "import json,sys,importlib.metadata as m; "
                "import jsonschema,referencing,attrs,rpds; "
                "print(json.dumps({'python':sys.version,'executable':sys.executable,"
                "'source_imports':{x.__name__:x.__file__ for x in (jsonschema,referencing,attrs)},"
                "'wheels':{p:m.version(p) for p in "
                "('ruff','mypy','types-jsonschema','rpds-py','librt','ast-serialize')}}))",
            ]
        )
        (destination / "verification_receipt.json").write_text(receipt, encoding="utf-8")
        if arguments.export_to_github_env:
            github_env = os.environ.get("GITHUB_ENV")
            github_path = os.environ.get("GITHUB_PATH")
            if github_env is None or github_path is None:
                raise ValueError("--export-to-github-env requires GITHUB_ENV and GITHUB_PATH")
            for value in (str(executable), str(executable_directory)):
                if "\n" in value or "\r" in value:
                    raise ValueError("multiline executable paths are unsupported")
            with Path(github_env).open("a", encoding="utf-8", newline="\n") as output:
                output.write(f"AKE_VERIFIER_PYTHON={executable}\n")
            with Path(github_path).open("a", encoding="utf-8", newline="\n") as output:
                output.write(f"{executable_directory}\n")
        print(f"Prepared verifier: {executable}")
        print(
            "Validator sources are pinned main; native tooling uses the recorded wheel exception."
        )
        return 0
    except (OSError, ValueError, RuntimeError, subprocess.TimeoutExpired) as error:
        print(f"prepare_tools: {type(error).__name__}: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
