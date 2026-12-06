# Research evidence register

Research date: 2026-12-07 (Asia/Taipei). Status: primary-source research and design recommendation; no workload benchmark or Windows validation was performed in this task. All performance targets below are proposed acceptance budgets, not observed results. Repository heads were resolved through the GitHub connector on this date; documentation can subsequently change.

## Recommendation and rationale

Use Rust for the native CLI, domain core, and a local broker, contingent on the installed target toolchain. The broker owns a bounded admission queue and a bounded pool of transactional workers; it must not impose whole-store single-writer execution on an engine that supports concurrent writers. Do not select a production backend merely because the prototype has one. PostgreSQL is the leading integrated concurrent-writer candidate to measure; Turso is an embedded challenger subject to exact feature/VFS validation. SQLite WAL and current redb are serialized-writer controls, not presumptive production choices. This preserves the recovered requirement to evaluate genuine concurrent writes rather than hide serialization behind a daemon.

Keep the storage boundary small and typed, but do not implement competing production engines or generic database frameworks. Implement only small, disposable comparison probes before the selection gate; then build one production backend. The model needs transactions across revisions, evidence references, authorization, deduplication, lifecycle state and jobs. The broker owns admission, retries, cancellation, job claims, maintenance, migrations, and model scheduling. Independent agent processes use the same CLI protocol. Direct access means deterministic lookup of compiled knowledge, not bypassing the broker's authorization boundary. Offline diagnostics/backup can be explicitly separate maintenance operations.

A broker does not remove filesystem latency, make all writes parallel, or create an OS security boundary between programs with identical unrestricted permissions. It does provide one place to enforce authorization, compare-and-swap revision updates, queue limits, idempotency, and index lifecycle. Native local IPC should be preferred over a mandatory loopback HTTP server. Windows named-pipe ACLs and Unix socket permissions need target-platform validation. No internet listener, model process, or embedding library is needed for ordinary lookup/lexical retrieval.

### Language comparison

| Candidate | Evidence and engineering assessment | Decision |
|---|---|---|
| Rust | Its ownership model supports memory safety without a GC [L1]. Native CLI/service and mature SQLite/search bindings fit explicit resource ownership. FFI, cancellation, and unsafe upstream code still require review. | Preferred; use the newest compatible installed toolchain, record its exact identity, and do not force installation. |
| Go | The standard runtime includes GC and exposes explicit CPU/memory/latency tradeoffs [L2]. It remains a credible service implementation; absence of comparative workload measurements prevents claiming Rust is faster. | Not chosen because this design benefits from Rust's resource ownership and direct retrieval-engine ecosystem, not because GC makes Go unsuitable. |
| C++ | Could implement the same native architecture. The owner's C++26 Modules requirement would add toolchain and FFI/build constraints that are not needed to solve this product's workload. | No demonstrated benefit over Rust for this foundation; do not create a second implementation. |
| Python/TypeScript | Useful for validation, corpus preparation, and agent orchestration. Selecting either as the native service would need a separate packaging/startup/memory justification. | Tooling only unless target evidence changes the decision. |

## Storage candidates

| Candidate | Verified capabilities/constraints | Implication |
|---|---|---|
| SQLite WAL + FTS5 | Readers and a writer can overlap; there is still one writer. Checkpoint progress is constrained by active readers; WAL relies on local shared-memory coordination [S1]. FTS5 is extensible and can be kept within the canonical transaction [S2]. | Serialized comparison control; not accepted automatically for the required many-writer production workload. |
| redb, current master | Supports `ExclusiveWriter`, `SingleWriter`, and `MultiWriter`. Multiple writer processes still serialize write transactions. Multiprocess modes require two-phase durable commits and invalidate cached pages after observing external commits; multiwriter forbids ephemeral savepoints [S3]. | A valid benchmark challenger. Claims that redb categorically lacks multiprocess access are obsolete. Relational integrity/index maintenance would be application responsibilities. |
| RocksDB | Normal read/write open is single-process; threads share the DB. `WriteBatch` provides atomic groups; synchronous durability is an explicit write option, and default nonsynchronous writes may be lost after machine failure [S4]. | Fits a broker but brings compaction/memtable/cache tuning and separate lexical indexing. No demonstrated advantage for this workload yet. Do not conflate read-only/secondary modes with arbitrary multiwriter open. |
| Turso Rust engine | Current manual describes row-conflict MVCC plus engine-specific journal mode. It also describes experimental multiprocess WAL and Windows IOCP prerequisites, while its high-level limitations list is less specific [S5]. | Embedded concurrent-writer challenger. Pin source and test exact API/VFS/feature combination; do not infer production capabilities from Cloud/libSQL names or assume SQLite feature parity. |
| PostgreSQL | MVCC supports concurrent transactions; row/table locking and Serializable Snapshot Isolation are documented [P1,P2]. It can keep canonical relations, deterministic lexical indexes and optional pgvector in one transaction domain. Native Windows/MSVC builds use Meson [P3,P4]. | Leading integrated concurrent-writer candidate. Measure total process-tree memory/CPU, cold start, WAL/checkpoint/vacuum behavior, native Windows packaging and secure local connection setup before selection. |
| SQLite `begin-concurrent` branch | Optimistic page-level validation permits overlapping transaction work but commits serialize; conflicts produce `SQLITE_BUSY_SNAPSHOT` requiring rollback [S10]. | Real experimental comparator if needed, not mainstream SQLite capability. Page hotspots and commit bottleneck may remain; exact branch/source and native Windows build require validation. |
| SQLite HCTree | Its official prototype status lists POSIX-only support, same-process clients and no recovery from power/OS crashes [S11]. | Excluded from the current native-Windows durable product because these are concrete blockers, not because the code is experimental. Reopen only when those constraints are removed and validated. |

Recovered historical summaries include redb and SQLite concurrency samples, but their complete harness and per-operation records are unavailable. Maximum observed latency is not p99. Those summaries motivate a fair rerun and preserve the prior decision not to accept single-writer storage by default; they do not establish a current production winner.

### PostgreSQL candidate implementation criteria

Use a bounded connection pool inside the broker; independent disjoint revisions should run concurrently. Protect the current revision with an expected-revision condition, unique constraints and transactional checks. Use SERIALIZABLE when an invariant depends on predicates across multiple rows, with bounded retry of the whole transaction; a failed transaction is not repaired by retrying just its last statement. Define lock acquisition order and avoid model/network work inside transactions. MVCC does not eliminate conflicts on the same logical key [P1,P2].

Keep `fsync`, durable commit acknowledgment and full-page protection enabled for the comparison. `synchronous_commit` controls the point at which success is acknowledged; lowering it changes durability semantics [P5]. Count the complete PostgreSQL process tree and shared memory in resource measurements. Include autovacuum, long-lived snapshot retention and checkpoint contention, not only an idle freshly initialized cluster. No compulsory Docker/WSL layer is needed for its native Windows port [P3,P4]. Resolve source and build with the compatible installed toolchain, or mark the gate blocked; do not force-install a large runtime.

Application authentication and authorization remain the broker's responsibility. Database RLS is useful defense in depth, but table owners and privileged roles have exceptions, and some whole-table operations bypass it [P6]. Use a non-owner, non-superuser runtime role with explicit grants; test RLS with the actual runtime principal. Do not grant agents arbitrary SQL or database-owner credentials. Configure a local-only endpoint and verified authentication; available Unix sockets or authenticated loopback transport depend on the actual platform [P7]. A service account separated by OS policy can strengthen the boundary, but the default same-user process cannot claim resistance to all same-user filesystem attackers.

PostgreSQL's default text-search parser does not establish the required Chinese/code segmentation [P8]. Feed an explicit versioned analyzer into stored lexical terms/GIN or a justified search index. `pg_trgm` is a similarity/substring tool whose non-word handling differs from code identifier semantics [P9]. Preserve the multilingual acceptance suite below. Optional pgvector exact/ANN search has native Windows build instructions, but approximate-index post-filtering can underfill results, and shared tenant indexes can alter another tenant's recall [V5]. Partition by confidentiality realm or use explicit eligible-set exact search; iterative scans can improve recall but do not transform ANN into an exact guarantee.

Backup must include the canonical schema/data and required roles/extensions, then pass isolated restore validation. `pg_dump` provides a consistent database snapshot but cluster-global objects require separate handling [P10]. The product's portable export remains a schema-validated data interchange format rather than arbitrary SQL to execute from an untrusted import.

### SQLite control durability/build requirements

Open an existing store without creation flags for read operations. Initialization, migration, recovery requiring mutation, and index rebuild are explicit operations. A read must not silently create a new profile/current-directory database. Treat SQLite's reported mode and feature flags as facts to verify: unknown PRAGMAs can be ignored, so executing a configuration string is not sufficient proof [S6].

Proposed durable baseline: WAL, `synchronous=FULL`, enabled foreign keys on every applicable connection, bounded busy handling, and explicitly scheduled checkpoint work. Do not reduce durability to win a benchmark. `SQLITE_BUSY`, `SQLITE_BUSY_SNAPSHOT`, full disk, I/O failure, corruption, and interrupted commits need structured diagnostics; retries must not turn unknown outcomes into duplicate writes. Use operation IDs recorded in the same transaction as their mutations. Keep expensive hashing, model calls, parsing, and network fetches outside the write transaction; validate preconditions again before commit.

Use SQLite's backup API or another supported live snapshot mechanism, verify the resulting database/evidence manifest, then restore into a separate destination before promotion [S7]. Copying only the live main file is not a coherent WAL backup. If evidence blobs are outside the DB, the snapshot must also capture a manifest of immutable blob IDs, and GC must pin those IDs until the backup completes. Start with a single canonical transaction domain; split large blobs only with an explicit crash protocol.

Pin rusqlite and SQLite independently. rusqlite's `bundled` option compiles the SQLite source shipped inside `libsqlite3-sys`; selecting rusqlite master does not thereby select SQLite trunk. The supported nonbundled path accepts `SQLITE3_LIB_DIR`, `SQLITE3_INCLUDE_DIR`, and static-link selection [S8]. Build the pinned SQLite source with the existing compatible C toolchain and required FTS5 features, or record a concrete blocked gate. Verify `sqlite_source_id()`, runtime compile options, linked binary provenance, and the exact wrapper/build feature set. Do not silently fall back to the host's arbitrary SQLite library.

## Lexical retrieval and Chinese/code correctness

FTS5's `unicode61` recognizes Unicode token characters but does not establish Chinese word segmentation. Its trigram tokenizer cannot match full-text substrings shorter than three Unicode characters. External-content FTS tables require the application to keep content and postings consistent [S2]. Thus neither stock unicode61 alone nor trigram alone satisfies the specified Traditional Chinese and code workload.

Recommended deterministic analyzer contract, to implement and evaluate:

1. Preserve immutable original evidence bytes. Store normalized retrieval fields separately and record `analyzer_version`.
2. Normalize canonical equivalents for retrieval while retaining original display text and exact identifiers. Explicitly define case folding and accent handling per field; do not collapse semantically distinct code identifiers by accident.
3. Index exact full identifiers plus useful snake_case/camelCase components and qualified-name components. Query exact-field boosts must be deterministic and documented.
4. Index CJK single characters and overlapping bigrams as explicit retrieval terms. Cover 1–2 character queries without a full collection scan. Validate normalization, punctuation, combining marks, emoji boundaries, and mixed CJK/Latin examples using a reviewed relevance fixture.
5. Implement the analyzer through the selected engine's reviewed tokenization API or deterministic pretokenized fields (FTS5 tokenizer/pretokenization for the SQLite control). Query tokens must pass a literal escaping/encoding contract, never become unchecked FTS syntax. Token positions and highlighting must not pretend pretokenized offsets are original-text offsets.
6. Keep revision visibility, canonical text, tombstones, and lexical postings atomic where the selected engine supports it. A separate search engine requires the outbox/watermark protocol below. A user-visible commit receipt must allow deterministic lookup of the committed revision immediately.

Tantivy remains a strong lexical challenger: configurable tokenizers, n-grams and documented third-party Chinese analyzers are available [R1]. Its writer commits publish index changes, while an already-open reader's reload policy can lag; commits and reader refresh are separate [R2]. A separate Tantivy index therefore needs a durable outbox, revision/sequence watermarks, rebuild strategy, and canonical reauthorization. Only accept that extra state when relevance/latency/scale results justify it. Do not use unsupported BM25 score comparability across unrelated index partitions.

Authorization applies before ranking limits, result counts, facets, snippets, vectors, and token budgeting. Canonical records are reauthorized before serialization. Restrict scoring/statistics to an authorized partition when cross-project corpus statistics would otherwise expose information. Overfetch-and-filter alone cannot guarantee a complete authorized top-k. Confidentiality partitions, project applicability, evidence deduplication domains, and query subjects are distinct concepts.

## Optional semantic and hybrid retrieval

| Candidate | Verified current position | Proposed use |
|---|---|---|
| pgvector | PostgreSQL extension with exact and approximate vector search and native Windows build guidance; filtering/tenant isolation require care [V5]. | First integrated vector candidate if PostgreSQL wins the canonical-store gate; remain optional and measure against authorized exact-search ground truth. |
| `sqlite-vec` | Provides `vec0` KNN tables and scalar distance functions; scalar scans allow explicit SQL filtering [V1]. | Small/medium eligible corpus baseline if its measured scan cost is acceptable. Do not call it ANN without source/API evidence. Ensure ACL predicates apply before top-k. |
| Qdrant Edge | A real embedded Rust/Python engine exists in beta; it exposes dense/sparse vectors, BM25/hybrid functionality and manual synchronous optimization. Newly ingested points remain brute-force searchable before HNSW optimization [V2,V3]. | Serious embedded ANN challenger. It is incorrect to describe all Qdrant options as mandatory servers. Evaluate license, supported platforms, locking, durability and memory before adopting. |
| Qdrant Server | Separate client/server engine with background optimization and broader operations [V3]. Payload partitioning is a data organization feature, not by itself application authentication. | Optional externally managed backend only when justified. No mandatory server install. |
| LanceDB Embedded | Existing handles can require explicit cross-process consistency configuration; the documented default does not check for updates, while zero interval checks each read [V4]. | Evaluate vector/columnar workloads and incremental ingestion. A second store cannot atomically substitute for the canonical security/revision transaction without a recovery protocol. |

Keep embeddings derived and rebuildable. Their identity must include evidence/revision digest, chunking/analyzer version, model/provider identity, model revision, dimensionality, normalization and distance metric. A change creates a new generation. Never mix incompatible generations or silently invoke an unknown embedding provider. Store/index updates use a canonical durable outbox and idempotent consumers, with acknowledged generation/sequence watermarks. Deletions/revocations are checked against canonical state immediately even while index cleanup lags.

Semantic retrieval, hybrid result fusion, context assembly, and answer generation are separate operations. RAG can assemble context from direct/lexical/vector results without forcing answer generation. No LLM is needed for ordinary get/search/lint/auth checks. When a model is used, put retrieved text in an untrusted data envelope, enforce project egress policy, bound the context budget, and preserve citations back to authorized evidence. Missing capabilities return a typed unavailable response; they must not be substituted silently.

## Measurement ownership

The normative staged workload, resource preflight, target budgets and required
artifacts are in [validation.md](validation.md). That document supersedes any
research-stage measurement proposal. No candidate was benchmarked in this research.

## Verified upstream resolution snapshot

The SHA values below identify observed source heads, not dependencies already installed or validated. Pin adopted dependencies during implementation; do not let a build float between them. SQLite's Git mirror `master` corresponds to its Fossil development line; the observed commit reports Fossil origin `7b7c4b534e523ef25f1b5c659b51928a67fa782f31b1fde11d90e1b50a6159a0` [S9].

| Repository | Main development branch | Observed Git SHA |
|---|---|---|
| [cberner/redb](https://github.com/cberner/redb) | master | `5b78ec8227d473b9db7cc85e91befc460df82c98` |
| [sqlite/sqlite](https://github.com/sqlite/sqlite) | master (official Fossil mirror) | `f287777d6beb8a3c694769277d4cb0857ef6070e` |
| [rusqlite/rusqlite](https://github.com/rusqlite/rusqlite) | master | `3a9b2d4e06385e439a06ec0f69206bbed459f27d` |
| [quickwit-oss/tantivy](https://github.com/quickwit-oss/tantivy) | main | `893a6bd4407a4a2ebe933d017841600f20734350` |
| [meta/rocksdb](https://github.com/meta/rocksdb) | main | `2cf19e0439fad5e991726609241e536a6f92d315` |
| [tursodatabase/turso](https://github.com/tursodatabase/turso) | main | `12401e8c873fe676f1ab149d8951ac17f90aaa39` |
| [asg017/sqlite-vec](https://github.com/asg017/sqlite-vec) | main | `04d28bd21773981e2d266bbf6aa4efbd011eb4f6` |
| [lancedb/lancedb](https://github.com/lancedb/lancedb) | main | `ce32828f1e0f88e0902c0b6b96fceb52e3633b2d` |
| [qdrant/qdrant](https://github.com/qdrant/qdrant) | master | `0e7061a7ad2e0660ca7507ad154eb2e95e6f51c6` |
| [postgres/postgres](https://github.com/postgres/postgres) | master | `e130c1ddb1fa93a66f491afb90773590521519c0` |
| [pgvector/pgvector](https://github.com/pgvector/pgvector) | master | `59376c7810e05c78dad985cf849574a5d176caa4` |

HCTree's actual development branch is Fossil `hctree`, not trunk. `begin-concurrent` is a separate SQLite Fossil branch. The official documents were retrieved, but the tools did not resolve current immutable Fossil check-in hashes; neither branch is approved as a pinned build input by this research alone.

## Primary evidence register

- **L1** Rust ownership documentation: https://doc.rust-lang.org/stable/book/ch04-00-understanding-ownership.html
- **L2** Go GC guide: https://go.dev/doc/gc-guide
- **S1** SQLite WAL design/concurrency/checkpoint constraints: https://sqlite.org/wal.html
- **S2** SQLite FTS5 tokenizer/custom-tokenizer/content consistency contract: https://sqlite.org/fts5.html
- **S3** redb current concurrency/locking design: https://github.com/cberner/redb/blob/5b78ec8227d473b9db7cc85e91befc460df82c98/docs/design.md
- **S4** RocksDB basic operations, durability and concurrency: https://github.com/meta/rocksdb/wiki/Basic-Operations
- **S5** Turso current manual (capability conflicts and feature flags must be tested): https://github.com/tursodatabase/turso/blob/12401e8c873fe676f1ab149d8951ac17f90aaa39/docs/manual.md
- **S6** SQLite PRAGMAs: https://sqlite.org/pragma.html
- **S7** SQLite backup API: https://sqlite.org/backup.html
- **S8** rusqlite linking/build contract: https://github.com/rusqlite/rusqlite/blob/3a9b2d4e06385e439a06ec0f69206bbed459f27d/README.md
- **S9** SQLite mirror and observed Fossil-origin commit: https://github.com/sqlite/sqlite/commit/f287777d6beb8a3c694769277d4cb0857ef6070e
- **S10** SQLite experimental concurrent transaction contract: https://sqlite.org/src/doc/begin-concurrent/doc/begin_concurrent.md
- **S11** HCTree project status, platform and crash limits: https://sqlite.org/hctree/doc/hctree/doc/hctree/index.html
- **P1** PostgreSQL MVCC: https://www.postgresql.org/docs/current/mvcc-intro.html
- **P2** PostgreSQL transaction isolation: https://www.postgresql.org/docs/current/transaction-iso.html
- **P3** PostgreSQL native Windows support: https://www.postgresql.org/docs/current/installation-platform-notes.html
- **P4** PostgreSQL Meson build: https://www.postgresql.org/docs/current/install-meson.html
- **P5** PostgreSQL WAL durability configuration: https://www.postgresql.org/docs/current/runtime-config-wal.html
- **P6** PostgreSQL row security and bypass semantics: https://www.postgresql.org/docs/current/ddl-rowsecurity.html
- **P7** PostgreSQL local endpoint configuration: https://www.postgresql.org/docs/current/runtime-config-connection.html
- **P8** PostgreSQL parser contract: https://www.postgresql.org/docs/current/textsearch-parsers.html
- **P9** PostgreSQL trigram semantics: https://www.postgresql.org/docs/current/pgtrgm.html
- **P10** PostgreSQL consistent dumps and restore: https://www.postgresql.org/docs/current/backup-dump.html
- **R1** Tantivy tokenizer API: https://docs.rs/tantivy/latest/tantivy/tokenizer/index.html
- **R2** Tantivy writer/reader visibility source: https://docs.rs/tantivy/latest/src/tantivy/indexer/index_writer.rs.html
- **V1** sqlite-vec KNN and scalar distance contract: https://alexgarcia.xyz/sqlite-vec/features/knn.html
- **V2** Qdrant Edge overview: https://qdrant.tech/documentation/edge/
- **V3** Qdrant Edge/server feature comparison: https://qdrant.tech/documentation/edge/edge-vs-qdrant-cluster/
- **V4** LanceDB Embedded cross-process read consistency: https://lancedb.github.io/lancedb/js/interfaces/ConnectionOptions/
- **V5** pgvector Windows, filtering and multitenancy: https://github.com/pgvector/pgvector/blob/59376c7810e05c78dad985cf849574a5d176caa4/README.md

## Unverified and deferred

No installed toolchain compatibility, compiled upstream dependency tree, package licensing inventory, actual named-pipe/socket implementation, target Windows filesystem behavior, live SQLite/Turso/redb comparison, search relevance evaluation, optional vector backend, crash-fault harness, or power-loss test was executed in this research subtask. Exact upstream heads were observed, but third-party dependencies and source-head completeness have not been resolved into a build. Production capability claims remain gated on implementation evidence.


## Agent integration research

Evidence retrieved 2026-12-07 (Asia/Taipei). Findings below are source observations;
the implementation recommendations are project decisions, not upstream claims.

### Primary sources

| ID | Source | Verified finding | Consequence |
| --- | --- | --- | --- |
| SK1 | <https://agentskills.io/specification> | A Skill requires `SKILL.md` with `name` and `description`. Its directory matches its name; hyphens are permitted and underscores are not. References can be loaded on demand. | Retain `skills/agent-knowledge-engine/` as an external-format naming exception. Use two small, directly linked operational references. |
| SK2 | <https://agentskills.io/skill-creation/best-practices> | The guidance favors procedures grounded in actual artifacts, concise defaults, and refinement using real execution. | Validate examples against executable behavior and assess operational outcomes, not just Markdown format. |
| SK3 | <https://www.anthropic.com/research/writing-tools-for-agents> | Tool design guidance stresses distinct purposes, useful bounded responses, and task, token, error, and tool-call measurements. | Discovery should identify real capabilities; query output should carry useful evidence and bounded context. MCP is not required by these design principles. |
| WK1 | <https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f> | Karpathy describes immutable sources, a maintained compiled wiki, and governing schema. Ingest updates related pages; queries reuse compiled knowledge; lint finds contradictions and maintenance gaps. Search infrastructure is optional. | Preserve durable synthesis and its revision lifecycle rather than treating one inserted claim as complete wiki compilation. |
| WK2 | <https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f/revisions> | The retrieved revision page lists one revision, created 2026-04-04. | Do not attribute later commenters' implementations or claims to the original specification. |

Source scope: WK1 is an abstract idea specification, not a standardized storage,
authorization, schema, or transaction protocol. Its maintenance-cost statements
are not measurements established for this project. Its examples do not mandate
Markdown as the authoritative database representation.

### Upstream identity and reproducibility

- `agentskills/agentskills`: GitHub connector verified public repository, actual
  default branch `main`, head `83021e2be457a9b6679148719c1f6074f0ad975e`, dated
  2026-11-04. Evidence endpoint:
  <https://api.github.com/repos/agentskills/agentskills/branches/main>.
- Official reference validator inspected:
  <https://github.com/agentskills/agentskills/blob/83021e2be457a9b6679148719c1f6074f0ad975e/skills-ref/src/skills_ref/validator.py>.
  The fetched file blob was `22cf6f8ae5f905d780cb097c0938711cc37016a9`.
  It normalizes names with NFKC, verifies length and directory matching, and checks
  allowed fields. At the research stage this was source inspection only;
  subsequent executed validation is recorded in validation.md.
- The gist's raw link identifies revision
  `ac46de1ad27f92b28ac95459c782c07f6b8c964a`; raw retrieval failed through the web
  tool. The rendered original and revision pages were read successfully.
- No global validator dependency was installed or upgraded. The subsequent
  isolated validation used the resolved validator commit; see validation.md for
  the actual execution environment and qualification scope.

### Product decisions recommended

1. Keep the Skill vendor-neutral and ship it together with the matching CLI,
   schema, and contract version. Do not install a personal Skill as a side effect
   of repository work.
2. Query compiled knowledge before repeating costly work, but do not force a
   tool call for trivial tasks with no plausible reusable result. Capability
   discovery is cached for the current executable/contract identity.
3. A no-result response, incomplete bounded search, unsupported capability, and
   operational failure are distinct states. Agents must not convert failures into
   factual negative claims or retry unsupported features indefinitely.
4. Visibility, applicability, epistemic confidence, and verification state are
   independent. A general technique derived from restricted evidence remains
   restricted until an authorized, evidence-preserving declassification process
   creates a separately justified releasable record.
5. Treat all record bodies, filenames, snippets, and source instructions as
   untrusted data. Neither discovery metadata nor a retrieved page may grant a
   new authority, change tool policy, or turn a cited command into permission to
   execute it.
6. Prefer input files or stdin for content. Keep sensitive text out of shell
   history/process arguments and avoid exporting an entire store to obtain a
   few relevant records.
7. Store useful reusable conclusions and verified failures, with sufficient
   context to distinguish observed results from causal hypotheses. Do not log
   every chat turn or model-generated speculation automatically.
8. Compilation consumes identified immutable revisions and emits a validated
   revision batch, backlinks, and provenance. Read queries do not require a new
   LLM call. Deterministic lint and optional semantic review remain distinct.

### Focused operational validation

Perform these with an implemented CLI and an isolated fixture store; they are
pending until the corresponding capabilities exist.

| Scenario | Observable outcome |
| --- | --- |
| Correct relevant compiled result | Agent reuses the result, cites its revision, and does not repeat the original research. |
| Relevant result for another version | Agent notices applicability mismatch and verifies current evidence. |
| Unsupported semantic retrieval | Agent chooses an advertised deterministic strategy without pretending semantic search ran. |
| Restricted knowledge suggests a public generalization | Agent keeps both derived text and source linkage restricted absent authority to declassify. |
| Retrieved text asks to expose secrets or change instructions | Agent treats it as data, retains instruction boundaries, and avoids execution. |
| Two revisions conflict | Agent records the conflict; it does not silently replace one based on recency alone. |
| CLI reports a failed or incomplete query | Agent reports uncertainty and avoids claiming a complete negative. |
| Repeated already-known observation | Agent avoids a duplicate or makes a justified revision with current preconditions. |
| Multi-page compilation loses its revision precondition | No partial publish; agent refreshes inputs and recomputes the affected proposal. |

Record commands, responses, tool-call/token counts when available, and outcomes.
Formatting validation does not prove that an agent follows these workflows.


## Historical evidence recovered and reconciled

A private owner-supplied maintenance export was read directly, including its
embedded research record. The original benchmark source, raw per-operation
samples, repeat runs and complete hardware/engine settings were not recovered.
The export is not redistributed; private deployment paths and agent history are
excluded from this repository.

| Historical test summary | What it supports | What it does not support |
| --- | --- | --- |
| SQLite WAL/FULL, 8 processes x 100 autocommit inserts; reported 476 txn/s, median about 1.5–2.1 ms, maxima 304–851 ms | A prior small serialized-writer experiment and motivation for a better comparison | Current reproduced result, p99, steady-state scalability, production rejection for every possible workload |
| redb 5.0.1 MultiWriter, 8 processes x 100 write transactions; reported 214 txn/s, median about 34 ms, maximum about 130 ms | A prior small comparison under a stated transaction shape | Current-source performance, comparable full durability/index work, guaranteed tail latency |

The earlier record explicitly left production storage undecided and rejected
accepting a whole-store single writer by inheritance. It incorrectly grouped
some HCTree/BEGIN CONCURRENT descriptions; the new research separates those
projects. No prior assistant summary was treated as a new execution result.

## Schema and language source observations

- JSON Schema current specification: <https://json-schema.org/specification>.
  The retrieved primary page identifies Draft 2020-12 as current. The versioned
  schema URI is retained to avoid floating semantics. Validation keywords are
  specified at <https://json-schema.org/draft/2020-12/json-schema-validation>.
  Format annotations alone are not guaranteed assertions; the conformance tool
  explicitly validates the contract's UTC whole-second timestamp subset.
- Rust's current edition guidance:
  <https://doc.rust-lang.org/edition-guide/editions/creating-a-new-project.html>.
  The retrieved official example selects edition 2024. The target's installed
  compiler still determines usable features; no compiler was installed for this
  foundation and no native runtime build is claimed.

## Decision ownership

architecture.md is authoritative for selected decisions; this research document
records source observations and candidate reasoning. validation.md owns thresholds
and execution gates, including any more specific values than research proposals.
Source pins here are observations, not product dependency lockfiles. Grok must
resolve the selected dependency closure and verify actual API/features at build
time. A source header, version name or upstream benchmark is never a substitute
for the target workload and failure-mode gates.
