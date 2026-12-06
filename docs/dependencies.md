# Dependency and reproducibility policy

This document owns product/toolchain policy. The concrete verifier bootstrap,
source-lock format, exact versions/hashes and command instructions are owned by
[dependencies/readme.md](../dependencies/readme.md). Research observations in
research.md are not production build resolutions.

## Product resolution contract

1. Inventory actual installed large toolchains, SDKs and runtimes, including
   non-PATH installations. Choose the newest suitable supported installation and
   record exact identity/features once. Do not install/upgrade a large toolchain
   or substitute an older standard when a hard requirement cannot be met.
2. Identify each ordinary OSS dependency's official repository and actual main
   development branch (main/master/trunk or verified equivalent). Resolve its
   exact current commit at the explicit resolution stage. Do not assume repository
   default and actual development branch coincide without checking upstream docs.
3. Capture URL, branch/ref, full commit, observation date, source version, license,
   build features and required compiler/runtime. Resolve direct AND transitive
   sources, including native libraries bundled by bindings. A wrapper's main
   branch does not imply its bundled engine is current.
4. Build the selected source closure with the chosen installed toolchain, record
   generated lockfiles/artifact hashes, then perform all build/validation commands
   against that frozen closure. No floating branches, network updates or toolchain
   auto-download during a single qualification run.
5. If a main revision has a verified incompatibility, defect, security issue or
   measured negative effect, record the minimum exception: evidence, exact scope,
   replacement source/artifact, impact, owner and restoration condition. An
   exception for one component does not justify downgrading the project.
6. Inspect dependency license/security data and release artifacts. No package
   registry/version string alone proves latest-source policy, licensing completeness
   or security. Generated lockfiles do not substitute for source provenance.

No production backend/dependency closure exists in this foundation. The old Cargo
manifest/lock was removed because it pinned an unsafe obsolete implementation.
Do not fabricate a new Cargo.lock without the actual resolver. Grok creates the
native package only after the environment/backend gate and retains one production
implementation. Existing source observations can seed that work, but must be
re-resolved at the new explicit resolution stage, then frozen.

## Foundation verifier and bounded exceptions

The foundation tools are offline Python development utilities. They use the
existing interpreter and a real JSON Schema implementation; they are not an
alternative Python knowledge engine. The primary runtime initially resolved Python
3.12.16; a subsequent non-PATH-aware interpreter inventory found installed system
Python 3.13.5, which is preferred
for compatible main-source checks. No Rust compiler/Cargo was found. These are
actual environment observations, not assumptions from an old inventory.

Main-source qualification exposed actual constraints: the resolved referencing
main requires Python 3.13 or newer and fails under the initially selected Python
3.12; the existing system 3.13 interpreter removes that interpreter blocker.
Current native rpds/Ruff and mypy's native closure cannot be built here without
a Rust toolchain. The owner's policy forbids forcing that large installation.
Therefore the verifier records a narrow, reproducible exception for compatible
verification binaries/installed packages, while retaining separately observed
main source pins. Exact scope and artifact hashes are in dependencies/readme.md
and its lock files. This exception is not permission to use registry releases as
production dependencies or to claim those verifier binaries were built from main.

Where executable verification can use pinned source directly, do so. Where the
verified runtime/toolchain constraint prevents it, use only the recorded compatible
verifier artifacts and disclose which checks ran on them. Remove the corresponding
exception when an existing compatible interpreter/native toolchain can build/test
the locked main source. Never install a new interpreter/Rust toolchain implicitly.

Interpreter, Git, pip and hosted runner are execution infrastructure. Record their
actual versions and pin CI action source SHAs; do not pretend the source lock
builds the host OS. CI chooses the newest compatible already installed interpreter
available under the documented bootstrap. The verification requirements lock
prevents dependency drift after setup; a failed setup is a failed job, not a
skipped green check.

## Packaging

The final distribution contains one matching CLI, Skill, contracts and build/source
manifest, with integrity hashes. Shared vendor-managed large runtimes may be
referenced by exact dependency identity and reproducible setup rather than copied
into every backup. No per-agent duplicate authoritative store or private data is
bundled. Verify effective command resolution/PATH on installation, including
scope, precedence, duplicates, stale entries and actual version; use official
runtime initialization for version-specific SDK paths instead of hardcoding them.
