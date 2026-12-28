# Dependency and reproducibility policy

This document owns product/toolchain policy. The concrete verifier bootstrap,
source-lock format, exact versions/hashes and command instructions are owned by
[verification_tools/README.md](../verification_tools/README.md).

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

The native package is `Cargo.toml` with its `Cargo.lock`. Crates are pinned
to an exact version or a full commit, and a change of either is a deliberate
re-resolution, never a side effect of a build.

## Embedding model

Ranking by meaning reads one data file that is not in the repository and is
never modified or trained:

| Field | Value |
| --- | --- |
| Model | `hotchpotch/bekko-static-embedding-v1`, MIT |
| Source | `https://huggingface.co/hotchpotch/bekko-static-embedding-v1`, revision `c18167b8f244c1bc6de21ce9b710bac8a29c4615` |
| Table, 512 dimensions | `openvino/model_int8_dim512.bin`, 103,200,028 bytes, SHA-256 `5a524f8d2f1a157cc81c07b6ef26be55077f72f3a764dbe550bfaa6f3f76be48` |
| Table, 256 dimensions | `openvino/model_int8_dim256.bin`, 52,000,028 bytes, SHA-256 `b35dd420028216304b4415439df20813f894e822f359302fbffd950e6324be7e` |
| Vocabulary | `tokenizer.json`, 5,104,874 bytes, SHA-256 `308823060352e35bf9fff6b42ef343f31cc68fa800e284568cc44e9cc0f70a73` |

The table hashes are the ones in the publisher's `backend_manifest.json`.
Place one table and `tokenizer.json` in the same directory outside the
repository and name the table in `embedding_model`. The engine reads the
table's layout directly (one int8 row per token, then one scale per row) and
refuses a file that does not fit the vocabulary.

## Foundation verifier and bounded exceptions

The foundation tools are offline Python development utilities. They use the
existing interpreter and a real JSON Schema implementation; they are not an
alternative Python knowledge engine.

Main-source qualification exposed actual constraints: the resolved referencing
main requires Python 3.13 or newer and fails under the initially selected Python
3.12; the existing system 3.13 interpreter removes that interpreter blocker.
The pinned verifier uses hash-locked wheels for native rpds, Ruff and mypy's
native dependencies. Building those tools from their pinned source heads
remains unqualified. Exact scope and artifact hashes are in verification_tools/README.md
and its lock files. This exception is not permission to use registry releases as
production dependencies or to claim those verifier binaries were built from main.

`rust-toolchain.toml` pins the engine's toolchain. Windows broker startup uses
`CommandExt::inherit_handles`, which requires the pinned nightly until a stable
toolchain supports it.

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
