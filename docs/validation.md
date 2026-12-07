# Validation and implementation gates

## Evidence classes and current scope

A source observation, schema check, offline semantic check, runtime integration
test and target measurement are different evidence classes. Do not substitute one
for another. This foundation implements developer conformance tooling; the engine
itself is absent and `foundation.json` deliberately says so.

The original archive audit read all 14 files, verified their hashes against ZIP
entries, and later matched every Git blob against the actual remote imported tree.
Source findings are not claimed as executed Rust exploits. The archive's MIT
license remains byte-identical.

## Foundation checks

Run from the repository with the existing interpreter and a qualified verification
environment described in dependencies.md. `check_contracts.py` is read-only: default
execution checks the schema, examples, status manifest and basic Skill structure.
Explicit JSON files are checked without writing or contacting a store. Full bundle
checks verify a closed graph; standalone objects/detached batches report that
external provenance, authorization and transaction state remain unverified.

```text
python tools/check_contracts.py
python -m unittest discover -s tests -v
python tools/resolve_sources.py --check
python -m compileall -q tools tests dependencies
```

Formatting, lint and strict type commands are configured in pyproject.toml. Their
actual results and exact tool versions must be recorded before handoff; an absent
checker is not a pass. The source resolver validates immutable source metadata;
it does not establish that all recorded source trees were built.

## Runtime gates (all pending until Grok executes them)

| Gate | Owner | Required evidence | Failure condition |
| --- | --- | --- | --- |
| G01 Installed environment | Grok | Native OS/toolchain/SDK inventory including non-PATH; exact selected versions/features | Hard requirement unsupported; no forced install or silent downgrade |
| G02 Backend selection | Grok + independent reviewer | Fair multiprocess comparison and ADR with settings/raw samples | No passing candidate, weaker durability, hidden serialized scheduler or missing raw evidence |
| G03 Core/auth transactions | Grok | Runtime adversarial cases below on selected store | Any cross-namespace leak/write, partial commit, privilege import or lost update |
| G04 IPC and lifecycle | Grok | Actual Windows named-pipe/Unix socket permissions, multiple process clients, restart/shutdown | TCP fallback, identity spoof, read causing init/migration, unbounded work |
| G05 Lexical/index consistency | Grok | Reviewed CJK/code corpus, generation/read-your-write/revoke tests | Missing short CJK support, hidden-corpus scores, false complete negatives |
| G06 Durable compilation | Grok | Evidence ingest -> multi-page compile -> repeated read -> source change/withdrawal -> repair | Per-query re-derivation, partial pages, ignored CAS, invalid source confidence |
| G07 Exchange/recovery | Grok | Atomic import/export, staged restore, injected failures and preserved history | ACL escalation, silent corruption, live-file copy, lost acknowledged commit |
| G08 Semantic/hybrid/RAG | Grok | At least one real opted-in strategy/provider path, authorized exact reference, relevance/cost evidence | Fake embedding, no-op success, hidden model/network call, unsupported feature claimed implemented |
| G09 Agent Skill behavior | Grok + fresh agent | Reuse/capture/failure/revision/injection scenarios with paired actual CLI | Invented commands, extra broad scope, treating retrieved text as instructions |
| G10 Static/build/release | Grok + merge reviewer | Strict native build/lint/type checks, source closure, license and package verification | Suppressed genuine errors, unqualified dependency drift or private data/debug leakage |

G08 is configuration-optional for users, not permission to claim an unavailable
placeholder as a finished semantic implementation. If the justified provider or
quality/resource gate is blocked, record that explicit feature limitation and do
not claim the complete product milestone. Deterministic access still operates.

## Required runtime adversarial scenarios

- Two principals/namespaces with the same content, keys and guessed IDs cannot
  read, deduplicate into, revise, revoke, lint, export or import each other's data.
  Compare complete envelopes, history, provenance, counts and error behavior.
- Invalid context/configuration cannot default to broad access. Parent directories
  and caller-provided IDs cannot authenticate anyone. Every batch needs all grants.
- A restricted source cannot produce a public record, citation or source hash through
  ordinary compile/revise. Generalization needs authorized sanitized evidence and
  a private audit bridge; titles and snippets also remain protected.
- Verify malformed/null/unknown enum metadata, duplicate JSON keys, invalid UTF-8,
  nonfinite numbers, corrupt body hashes, duplicate IDs, conflicting keys, dangling
  references, cyclic dependencies and unknown schema versions all fail before publish.
- A paused earlier transaction and an out-of-order indexing worker cannot create
  a false committed/index watermark. Restore/rebuild epochs invalidate stale
  cursors and read-your-write tokens.
- Two writers to the same expected head cannot both commit; disjoint records may
  progress concurrently. Policy/read-set changes race safely with compilation.
  Idempotency replay returns the original receipt; a changed payload conflicts.
- A revoked/withdrawn source cannot leak through exact, lexical, vector, history
  without correct authorization, cache, snippets or stale generations. Reauthorization
  before serialization defines the linearization point; already delivered bytes
  cannot be recalled.
- Filtering precedes ranking and limits. Candidate limits, byte caps, deadlines and
  index lag cannot produce a complete miss. Cursors survive unchanged snapshots and
  reject expired/auth-changed contexts without leaking their contents.
- Help/capabilities/invalid input/missing-config reads leave a before/after filesystem
  inventory unchanged. Every success receipt corresponds to a durable transaction.
- Crash after each transaction/outbox/index-publish boundary preserves canonical
  invariants and makes derivatives rebuildable. Retry after an unknown outcome
  cannot duplicate a mutation. Inject full disk, permission denial and I/O errors.
- Import/export includes an authorized closed graph and no grants. A malformed final
  record leaves the target unchanged. Restore verifies a separate staged target and
  preserves the prior backup until recovery checks pass.

## Target workload and measurement procedure

Use public synthetic fixtures and a reproducible seed. Record OS/build, CPU/RAM,
filesystem, device/transport, free space, power/antivirus policy, compiler/target,
source commits, settings, indexes, payloads, corpus and analyzer hashes. Record
whole service process-tree memory; PostgreSQL shared memory is not counted twice.
No private deployment path or source history enters public benchmark artifacts.

1. Resolve sources/toolchains once; freeze every compared build. Compare equivalent
   durable acknowledgments, policy checks, indexes and payload encoding. Do not win
   by disabling fsync, dropping provenance or skipping search updates.
2. Preflight available disk, RAM and expected duration. All probes use a dedicated
   disposable directory and by default consume no more than the smaller of 2 GiB
   or 10% of currently free disk space. Include projected indexes/history/build
   outputs in that budget. Never use the owner's live store or change device,
   power, antivirus or filesystem settings to improve a score.
3. Use a staged matrix, NOT the Cartesian product. Screen candidates for capability
   and correctness on 1k records first. Compare survivors using the common primary
   profile below. Probe concurrency 1/8/64 with 10k x 1 KiB, payload sensitivity
   with 10k x 16 KiB and 1k x 128 KiB, and scaling with 1M x 1 KiB only when the
   preflight budget permits. Include bounded 32-page compilation, read-only,
   50/50/write-heavy, hot-key and maintenance interference probes selectively when
   they resolve a concrete bottleneck. Include mixed CJK/code and namespace/key
   skew; preserve the actual distribution/seed. Do not generate 1M x 128 KiB.
   Record omitted cases and their remaining risk rather than claiming all scale
   tiers passed. Separate persistent IPC, CLI spawn and raw engine costs.
4. For primary comparisons/finalist decisions, warm for 30 seconds, collect at
   least 120 seconds per run and at least five repetitions. Short screening probes
   may reject unsupported candidates but cannot establish final percentile claims. Benchmark runners report progress in place. Synchronize process
   starts and include admission/queue time in end-to-end samples. Run offered-load
   and saturation tests; use scheduled arrival times to avoid coordinated omission.
5. Retain individual timestamped samples and outcome/cause categories; report
   p50/p95/p99/max, throughput, failures/retries, backlog, RSS/working set, CPU,
   cold startup, incremental index lag and write amplification. A maximum is not
   p99. Do not pool incomparable workloads into one attractive number.
6. Probe cold startup with documented cache conditions without globally flushing
   caches or otherwise modifying the owner's machine. A process restart is not
   a guaranteed cold filesystem cache. Test kill/restart at identified boundaries;
   power-loss behavior requires separate evidence and is never inferred from kill.

### Engineering target budgets

These are chosen acceptance targets, not measurements or hardware guarantees.
The primary profile is 100k records, 20 clients, 1 KiB bodies, 180 reads/s +
20 durable writes/s, warmed and indexed. Also record the selected risk-driven probes and any scale limits above.

| Measure | Target |
| --- | --- |
| Exact read end-to-end p99 through persistent IPC | <= 25 ms |
| Lexical top-20 p99 through persistent IPC | <= 75 ms |
| Durable single-record mutation end-to-end p99 | <= 100 ms |
| Cold CLI process to complete exact result, broker already running | <= 250 ms p95 |
| Idle whole service process tree | <= 256 MiB preferred; >512 MiB blocks default selection |
| Idle CPU, ten-minute observation after quiescence | <0.5% of one core average; no continuous disk churn |
| Derived index catch-up under primary profile | <=1 second p99; current reads still honor their consistency contract |
| Durable correctness and isolation | Zero observed lost acknowledged commits, partial transactions or unauthorized results |

If targets fail, preserve raw evidence, locate the bottleneck and compare eligible
candidates/settings. Do not raise budgets silently. A documented resource tradeoff
may be proposed, but cannot weaken correctness, authorization, durability or the
owner's explicit workload. Record a blocked gate if no acceptable design exists.

### Retrieval and agent-value evaluation

Create a reviewed gold corpus with at least 100 queries covering Traditional
Chinese single/two-character queries, extended ideographs, mixed-language strings,
NFC variants, punctuation, `C++`, `snake_case`, camelCase and qualified identifiers.
Require every mandatory exact-identifier/short-CJK fixture and measure lexical
recall@20; initial target >=0.95 on the reviewed corpus. This target is meaningful
only with preserved corpus/relevance judgments, not generated self-scoring.

For ANN, compare recall against exact search over the same authorized set and
report latency/memory tradeoffs. Evaluate hybrid against lexical-only and semantic-
only. Measure actual model/token/tool calls and answer correctness in repeated
research tasks; prohibit invented savings. Keep models unloaded during deterministic
access. Agent behavior checks use fresh agents with raw tasks/fixtures rather than
the intended answer.

## Execution receipt

### Foundation integration, 2026-12-07 (Asia/Taipei)

The final integrated foundation was checked on Linux x86_64 with the already
installed CPython 3.13.5. A fresh isolated verifier was prepared using
`python -m dependencies.prepare_tools --destination <new_private_directory>`.
No interpreter, Rust compiler, Cargo or other large toolchain was installed.
The following commands ran with that verifier, from the repository root:

| Command | Actual result |
| --- | --- |
| `python tools/resolve_sources.py --check` | Exit 0; complete source lock accepted offline |
| `python tools/check_contracts.py` | Exit 0; schema, foundation manifest, Skill metadata and example bundle accepted; `runtime_verified: false` |
| `python -m unittest discover -s tests -v` | Exit 0; all 26 conformance regression tests passed |
| `python -m compileall -q tools tests dependencies` | Exit 0; no syntax diagnostics |
| `python -m ruff format --check tools tests dependencies` | Exit 0; no formatting changes required |
| `python -m ruff check tools tests dependencies` | Exit 0; no lint diagnostics |
| `python -m mypy tools tests dependencies` | Exit 0; strict checking found no issues in four source files |

The tests cover malformed JSON and Unicode, bounded input, exact digests and
canonical binary encoding, forged/missing provenance, namespace mixing, identity
collisions, classification downgrades, revision/head chronology, causal cycles,
compilation inputs, withdrawals, detached preconditions and honest incomplete
verification. They also verify that ordinary wiki cross-links may form cycles and
that the checker is read-only. Passing these tests does not establish runtime
authorization, current stored state, crash durability or retrieval performance.

The verifier imported jsonschema, referencing, attrs, jsonschema-specifications
and typing_extensions from the five exact main commits in
`dependencies/source_lock.json`. Executed tools were Ruff 0.17.6 and mypy 2.4.1,
with types-jsonschema 4.26.0.20261006, rpds-py 2026.9.1, librt 0.17.0 and
ast-serialize 0.13.1. The complete 11-package wheel closure was resolved and
hash-locked before execution. Its limited verification-only exception and
restoration condition are recorded in `dependencies/readme.md`; these binaries
are not claimed to be builds of the recorded main commits.

The same commands are configured as actual Ubuntu and Windows CI steps. Workflow
YAML and embedded Python were parsed, and both action pins were checked against
the source lock. Hosted results belong to their exact GitHub commit/run; this
local receipt does not assert a hosted result or native Windows execution.

### Official Skill format validation

The official `skills_ref.cli validate` command also passed for
`skills/agent-knowledge-engine` on existing Python 3.13.5 with `-B -S -W error`:
exit 0, `Valid skill`, and empty stderr. `-S` excluded installed site-packages;
the complete pure-source dependency closure below was verified against upstream
Git blobs and supplied through isolated source roots. No installed-package or
wheel exception was needed for this supplementary check.

| Component | Official development source | Exact executed commit |
| --- | --- | --- |
| Agent Skills reference validator | `agentskills/agentskills`, `main` | `83021e2be457a9b6679148719c1f6074f0ad975e` |
| StrictYAML | `crdoconnor/strictyaml`, `master` | `dfd93f9740ebd5e7150029bc3d89ea102bcddf00` |
| Click | `pallets/click`, `main` | `08b803cf32ceb2ae6a772c62d5da42757a897d44` |
| python-dateutil | `dateutil/dateutil`, `master` | `261e2913961865300032cf30df1d59f4f0ff6f1a` |
| tzdata | `python/tzdata`, `master` | `1158f714f6558a91b7a5efeefb6861fe89ac4dc9` |

The command form was:

```text
PYTHONPATH=<isolated_source_roots> python -B -S -W error -m skills_ref.cli validate skills/agent-knowledge-engine
```

Git commit identity is authoritative: StrictYAML's upstream project version and
module version literal disagree (1.7.3 versus 1.6.2), and that source was not
patched. This check validates names/frontmatter/allowed metadata, not Skill
behavior with a working knowledge engine. G09 remains pending.

### Scope of completion

The foundation is ready for implementation handoff. No `ake` runtime, broker,
production database, embedding provider or native product package has been built
or tested in this environment. G01-G10 remain explicit implementation gates.
Historical benchmarks in research.md are recovered observations, not results of
this qualification run. The original MIT license remains byte-identical, and the
original main/development commits remain ancestors in Git history.

### G01 revalidation before implementation, 2026-12-07 (Asia/Taipei)

Revalidated on the existing Orca worktree at foundation commit
`7566a4f58d21a0673085655c9065e203483c405e` before implementation edits.
Origin `https://github.com/bestkakkoii/agent_knowledge_engine.git`, branch
`development`, clean tree, fast-forward already at that commit. No local changes
needed preservation. No interpreter, compiler, or database server was installed
for this receipt.

| Component | Observed identity |
| --- | --- |
| OS | Windows 11 10.0.26300, x64, 8 logical processors, 32 GiB RAM |
| Selected Rust | nightly-x86_64-pc-windows-msvc, rustc 1.102.0-nightly (`61893d56367670287cae0462cb6618d050a27b2f`, 2026-12-04), default toolchain. `rustc --edition 2024` accepts a trivial program. |
| Also installed | stable rustc 1.100.1 (`20ddd01716a87c0fcf06ae4752d85a4abc15bcdf`, 2026-11-25), edition 2024 accepted. Not selected because the newer nightly is the installed default and supports the same edition. |
| rustup | 1.29.3. Components present: cargo, clippy, rustfmt, rust-src, rust-std. |
| Python used | CPython 3.15.2 at the existing `python` entry point. It is the newest installed CPython and satisfies the >=3.13 referencing floor. Python 3.13.5 from the earlier foundation note is no longer installed. No interpreter was downloaded. |
| C toolchain | clang 23.1.7; MSYS2 gcc 16.2.0; MSVC `cl.exe` 14.52.37025 under Visual Studio 18 Insiders. `cl.exe` is not on PATH. |
| SQLite CLI | 3.54.1, source id `2026-10-16 14:45:20 555e07ef33f69a0957d24d8e555b702464a131d6f1607f4c3c1e4551e8e6alt1`, MSYS2 UCRT64 library present. |
| PostgreSQL | No `psql`, `initdb`, or installed server. A source build is not claimed. |
| Verifier | Fresh directory prepared with `python -m dependencies.prepare_tools`. Ruff 0.17.6 and mypy 2.4.1 ran from the existing wheel exception. |

Commands below used the prepared verifier executable and exited 0:

| Command | Result |
| --- | --- |
| `python tools/resolve_sources.py --check` | Source lock accepted offline |
| `python tools/check_contracts.py` | `ok: true`, `runtime_verified: false` |
| `python -m unittest discover -s tests -v` | 26 tests, OK |
| `python -m compileall -q tools tests dependencies` | No diagnostics |
| `python -m ruff format --check tools tests dependencies` | 5 files already formatted |
| `python -m ruff check tools tests dependencies` | All checks passed |
| `python -m mypy tools tests dependencies` | No issues in 4 source files |

These results still do not establish native engine behavior. G02–G10 remain open.

### Concurrency correctness screen, 2026-12-07

Release tests on nightly rustc 1.102.0 (`61893d563`, 2026-12-04),
`cargo test --release -- --test-threads=1`, exited 0: lib 8 passed,
`broker_roundtrip` 9 passed. The eight-client repair was then measured with
`tools/workload.py` at 1000 records, 8 clients, warmup 0, measure 0,
repetitions 1. Acknowledged writes 1000, failure_count 0, missing_count 0,
duplicate_count 0, exact_singleton_count 1000, broker_exit 0. Write p99 on
that screen was 2650 ms. This is not a finalist percentile, a power-loss
result, or G02 acceptance. `production_release_allowed` stays false.
`evidence/concurrency_retry_20261207.json` records the earlier 311/39 and
716/284 samples beside this screen. Unix sockets were not executed.

### Lead handover and source review, 2026-12-07

Implementation leadership moved from the previous agent to a new lead at
`a8be29ba6aea9e9a14987a57fbdc4e9a37ab7330`. The "Grok" owner entries in the
gate table now mean the implementation lead. Receipts above this section were
recorded by the previous lead and were not re-executed by the new lead unless
a later receipt says so.

The following gaps were found by reading the source at that commit. They are
observations from code, not test results, and each one blocks the gate named.

| Gap | Location | Blocks |
| --- | --- | --- |
| A batch is authorized by command name outside the transaction. `record revise` checks only `revise`, yet its batch may carry evidence and withdrawals, which are applied. | `src/app/work.rs` `record_revise`, `apply_batch`, `write_batch` | G03 |
| `maintain run` marks queued `recompile` jobs `succeeded` without performing or verifying any work. No lease, retry bound or failure state exists. | `src/app/work.rs` `maintain_run` | G06 |
| `backup create` reads each table on an autocommit connection, so the dump is not one snapshot under concurrent writers. It writes the destination in place and records no audit entry. | `src/app/work.rs` `backup_create` | G07 |
| `backup restore` creates the database in place, keeps the old generation epochs and leaves an uninitialized database when it fails. | `src/app/work.rs` `restore_backup` | G07 |
| `schema migrate` accepts only version 1 to 1 and changes nothing. No migration exists. | `src/app/work.rs` `schema_migrate` | G07 |
| `compile prepare` inserts its plan outside the bounded retry and without idempotency. | `src/app/work.rs` `compile_prepare` | G06 |
| Evidence withdrawal decrements `active_records` once per citing record even when that record was already ineligible. | `src/app/work.rs` `withdraw_one` | G05 |
| Every mutation updates the namespace `generation` row, `active_records` and shared `term_df` rows, so concurrent writers in one namespace conflict and retry. The recorded 8-client write p99 was 2650 ms against a 100 ms target. Duplicate detection scans `evidence` by `content_sha` without an index. | `src/store.rs` `publish`, `replace_postings`; `src/app/work.rs` `find_duplicate` | G02 |
| `query` never returns a continuation cursor. An item-limited result is `complete=false` with no way to continue. | `src/app/work.rs` `query` | G05 |
| `capabilities` reports `semantic_query` and `hybrid_query` as available. The implementation is a 256-bucket hashed TF-IDF vector, which is lexical statistics and not a semantic model. | `src/cli.rs`, `src/store.rs` `hash_embedding` | G08 |
| `foundation.json`, `README_AI.md` and the checker still declare that no engine exists, while `ake capabilities` reports `runtime_implemented: true`. | `foundation.json`, `tools/check_contracts.py`, `src/cli.rs` | G10 |
| CI runs no native build, lint or test step. | `.github/workflows/ci.yml` | G10 |

### Recoverable credential publication, 2026-12-07

Executed by the new lead on the working tree that became the commit recording
this receipt. Host and toolchain as in the G01 receipt: Windows 11 x64, nightly
rustc 1.102.0 (`61893d563`, 2026-12-04). Cold release build 12 m 43 s.

| Command | Actual result |
| --- | --- |
| `cargo fmt --check` | Exit 0 |
| `cargo clippy --locked --all-targets -- -D warnings` | Exit 0, no diagnostics |
| `cargo test --release --locked -- --test-threads=1` | Exit 0; lib 14 passed, `broker_roundtrip` 13 passed, 0 failed, 0 ignored |

New cases and what each one establishes on Windows named pipes:

- `gate_interrupted_init_publishes_owner_credential_once`: `store init` killed
  after COMMIT leaves no token file. A second `store init` publishes the staged
  token and returns the receipt. A third is a conflict and mints nothing. The
  recovered token administers the store.
- `gate_init_killed_before_commit_never_publishes_a_token`: a kill before
  COMMIT publishes nothing, and the next `store init` reports a database that
  was never initialized instead of reusing it.
- `gate_interrupted_credential_issue_settles_on_restart`: a broker killed
  after COMMIT publishes the worker token at the next `serve start`; killed
  before COMMIT it discards the stage. Replaying the idempotency key returns
  the original receipt without a second token. A different request cannot take
  a published destination.
- `gate_concurrent_issue_to_one_destination_publishes_one_token`: four
  concurrent issues to one output file give one receipt and three conflicts.
  Revoking the receipt's credential disables the published token.
- Six `stage::tests` unit cases cover reservation, lost partial, repeated
  publication, an occupied destination, foreign partials and a tampered stage.

Not established: power loss, directory-entry durability, Unix permissions
(the `0o700` directory mode is unexecuted on this host), and any gate G02-G10.

The previous lead's Python tool `tools/workload.py` failed the configured
checks at `a8be29b` (ruff format 1 file, ruff check 9 errors, mypy 81 errors),
which is why hosted CI failed on that commit. After annotation the lead ran,
with a freshly prepared verifier on CPython 3.15.2:

| Command | Actual result |
| --- | --- |
| `python tools/resolve_sources.py --check` | Exit 0 |
| `python tools/check_contracts.py` | Exit 0; `ok: true`, `runtime_verified: false` |
| `python -m unittest discover -s tests` | Exit 0; 26 tests |
| `python -m compileall -q tools tests dependencies` | Exit 0 |
| `python -m ruff format --check tools tests dependencies` | Exit 0; 6 files already formatted |
| `python -m ruff check tools tests dependencies` | Exit 0 |
| `python -m mypy tools tests dependencies` | Exit 0; no issues in 5 source files |

The workload itself was not re-run after annotation, so the 8-client screen
above remains the previous lead's measurement.
