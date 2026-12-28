# Foundation verification dependencies

`verification_source_lock.json` records official development branches and immutable Git commits.
Its `version` is `git:<full_sha>`, not a package release number. These are source
provenance records for verification tools and CI actions, not production dependency
choices or claims that every recorded source was built.

## Resolve before a verification run

`python tools/lock_verification_sources.py` prints a proposed network resolution without
changing files. `--write` explicitly replaces the complete lock after each symbolic
HEAD and its branch agree. `--check` validates the checked-in lock offline without
refreshing anything. Update CI action SHAs together with the lock. A verification
run never resolves newer commits or floating package versions.

The published-wheel exception is separately locked in
`verification_requirements.txt`, generated from `verification_requirements.in`
before execution. All 11 packages have exact versions and distribution hashes.
The recorded resolution used existing uv, `--no-python-downloads`,
`--only-binary :all:`, `--prerelease allow`, `--generate-hashes`, and `--universal`
with the installed Python 3.13 interpreter on 2026-12-07 (Asia/Taipei). Packages
were selected from https://pypi.org/simple. Installation uses the frozen lock and
forbids dependency resolution or source-build fallbacks.

## Prepare an isolated verifier

Select the newest compatible existing interpreter, then run from the repository:

```text
python -m verification_tools.create_verification_environment --destination <new_private_directory>
```

The installed interpreter must be Python 3.13 or newer: the pinned referencing main
explicitly declares that floor. The setup creates a venv without downloading Python,
clones the five exact validator-source commits, and installs the hash-locked tool
wheels using existing uv or pip. It then prepends those source roots inside that
venv only. Global Python installations and application environments are unchanged.
The destination must be new; a failed preparation preserves its diagnostic state.

The validator runs jsonschema, referencing, attrs, jsonschema-specifications and
typing_extensions from their pinned main sources. Ruff/mypy and the required native
components use the documented exception below. `verification_receipt.json` records
actual interpreter, import origins and tool versions. Do not publish the receipt's
machine paths without sanitizing it.

Use the reported verifier Python executable for:

```text
python tools/lock_verification_sources.py --check
python tools/check_contracts.py
python -m unittest discover -s tests -v
python -m compileall -q tools tests verification_tools
python -m ruff format --check tools tests verification_tools
python -m ruff check tools tests verification_tools
python -m mypy tools tests verification_tools
```

The CI workflow executes every command above on Linux and Windows. It selects the
newest complete CPython already in the runner's official tool cache and pins that
choice for the run. Its setup action does not request an arbitrary older runtime.
Missing compatible runtimes or wheels fail explicitly. `--github-env` activates the
isolated verifier for later CI steps; no check is replaced by a passing placeholder.

## Narrow verification-only wheel exception

| Field | Decision and evidence |
|---|---|
| Scope | Disposable foundation schema/static verification only; never product runtime dependencies. |
| Why needed | No Rust compiler or Cargo is installed in the execution environment; the owner disallows forcing a large toolchain installation. Current mypy source imports `librt.internal` and requires Rust `ast-serialize`; it is not a pure-Python bootstrap. Ruff and rpds likewise require native builds for main-source qualification. |
| Executed tools | Ruff 0.17.6; mypy 2.4.1; types-jsonschema 4.26.0.20261006; rpds-py 2026.9.1; librt 0.17.0; ast-serialize 0.13.1. The full helper closure is pinned in the wheel lock. |
| Source qualification | Validator Python code runs from the five pinned main checkouts. Wheel artifacts are **not** claimed to have been built from the recorded upstream heads. Main-built native qualification remains pending. |
| Restore condition | Build/test the pinned native tools with compatible already-installed toolchains, record resulting artifacts, then remove the wheel exception. Do not downgrade product source policy. |
| CI applicability | The same hash-locked verifier closure is allowed to run real foundation checks without adding a toolchain bootstrap. |

An initial attempt under the default Python 3.12.16 failed because referencing main
uses `TypeVar(default=...)`. Inventory subsequently found existing system Python
3.13.5, which successfully runs the pinned main validator closure. There is **no**
remaining Python-source fallback or justification for installing a new interpreter.

Source/build evidence is recorded in `verification_source_lock.json`; mypy's pinned
`pyproject.toml` and imports establish its native prerequisites. The environment
check found no `rustc` or `cargo`. Existing Git, Python, uv/pip and CI runner images
are execution infrastructure, not components claimed to be built by this project.

Official CI references:

- https://github.com/actions/setup-python/blob/main/docs/advanced-usage.md
- https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax

Storage research candidates remain architecture evidence. Production dependencies
require separate source/transitive resolution, native builds, license/security
review, and target-machine qualification after the backend selection gate.
