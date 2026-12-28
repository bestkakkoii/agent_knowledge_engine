import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PYTHON_SOURCES = ("tools", "tests", "verification_tools")
CHECKS = (
    (sys.executable, "tools/check_source.py"),
    (sys.executable, "tools/lock_verification_sources.py", "--check-lock"),
    (sys.executable, "tools/check_contracts.py"),
    (sys.executable, "-m", "unittest", "discover", "-s", "tests", "-v"),
    (sys.executable, "-m", "compileall", "-q", *PYTHON_SOURCES),
    (sys.executable, "-m", "ruff", "format", "--check", *PYTHON_SOURCES),
    (sys.executable, "-m", "ruff", "check", *PYTHON_SOURCES),
    (sys.executable, "-m", "mypy", *PYTHON_SOURCES),
    ("cargo", "fmt", "--check"),
    ("cargo", "clippy", "--all-targets", "--locked", "--", "-D", "warnings"),
    ("cargo", "test", "--locked"),
)


def main() -> int:
    env = {**os.environ, "PYTHONWARNINGS": "error", "PYTHONDONTWRITEBYTECODE": "1"}
    failed = False
    for command in CHECKS:
        print(f"+ {subprocess.list2cmdline(command)}", flush=True)
        try:
            failed |= subprocess.run(command, cwd=ROOT, env=env, check=False).returncode != 0
        except FileNotFoundError as error:
            print(error, file=sys.stderr)
            failed = True
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())
