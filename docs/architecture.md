# Architecture decisions

Status: implementation foundation, 2026-12-07 (Asia/Taipei).
Evidence and observed upstream commits are in research.md. Decisions below are
engineering judgments; measurements not yet performed remain gates.

## ADR: durable knowledge before retrieval machinery

Preserve three layers: immutable evidence, persistent compiled knowledge, and a
versioned governing schema. Ingestion stores evidence and marks affected work;
compilation creates durable revisions with cross-references and provenance.
Queries read those revisions. They do not implicitly recompile or call a model.
This retains the original LLM Wiki semantics while allowing a transactional
representation instead of making loose Markdown files the authority.

Canonical content is structured records with UTF-8 Markdown or text bodies.
Raw binary evidence remains exact bytes. Markdown exports are views, not a second
writable source of truth. This avoids cross-file atomicity and provenance drift.
The representation can evolve through explicit migrations; the prototype format
has no compatibility guarantee.

## ADR: one local broker, concurrently capable transactions

A native CLI contacts one explicitly started local broker for an instance. The
broker owns authentication, policy, configuration, bounded admission, transaction
coordination and index lifecycle. Independent agents never each initialize the
same database or independently run migrations. No HTTP listener, remote service,
GUI, plugin framework or MCP server is required.

**A broker does not imply one global writer.** Its transaction scheduler permits
concurrent independent transactions when the selected backend supports them.
Use per-record optimistic preconditions and backend isolation, not a global
application mutex. The scheduler bounds queues, transaction duration, concurrent
workers, per-principal work and maintenance interference. Group commit is a
measured optimization, not permission to acknowledge unflushed data.

The direct-file architecture is rejected for the initial implementation because
it multiplies policy/migration/compaction ownership across clients and cannot
provide one enforced API boundary. This is a consistency and lifecycle decision,
not a claim that every embedded engine lacks multiprocess support.

## ADR: storage winner remains gated

| Candidate | Role | Required evidence / rejection condition |
| --- | --- | --- |
| PostgreSQL upstream master | Leading integrated concurrent-writer candidate | Native Windows build/run with installed tools; whole-process-tree memory/startup, latency, WAL, pooling, checkpoint/autovacuum costs; all correctness gates |
| Turso upstream main | Embedded concurrent-writer challenger | Current supported Windows path, MVCC/transaction/isolation behavior, durability and recovery; feature gaps are hard blockers |
| SQLite WAL / redb current upstream | Serialized-writer control measurements | May win only through explicit target-workload evidence and accepted contention/resource budgets, never by inheriting prototype choice |
| RocksDB with transactional adapter | Secondary challenger if integrated choices fail | Own relational/graph constraints, transaction isolation and index consistency must be implemented and measured; unnecessary complexity counts against it |
| SQLite BEGIN CONCURRENT | Experimental comparison if tooling permits | Optimistic work still has serialized commit and conflict/retry costs; do not confuse it with HCTree |
| HCTree current documented state | Excluded for this target now | Officially POSIX-only, same-process clients and no power/OS-crash recovery; revisit only when those concrete limits change |

No current runtime dependency, on-disk format or schema migration is committed to
a winner. Retaining a language-neutral transaction/data contract is deliberate.
Historical SQLite/redb maxima cannot establish p99 or a production winner. A
serialized backend must satisfy the same requirements; it does not get a reduced
bar. If no candidate passes, document a blocked backend gate and preserve the
requirements instead of silently accepting serial writes or mandatory Docker.

## ADR: runtime language and installed environment

Choose Rust for explicit resource ownership, native packaging, controllable
lifetimes and a strong relevant ecosystem. These are suitability judgments, not
measured speed/memory comparisons. Go's simple deployment is a credible option
but brings GC behavior to measure and no known gain justifies a second runtime;
Python is suitable for offline conformance tools, not the selected broker;
C++ could meet low-level needs but has no demonstrated advantage sufficient to
justify the additional memory-safety and integration work. Java/.NET servers
remain possible only if the chosen store/target evidence requires reconsideration.

The foundation environment has no Rust/Cargo and cannot responsibly claim a
compiled native implementation. Obsolete Cargo/source files were removed rather
than replaced by empty crates. Grok must inventory the target's installed tools,
choose the newest supported actual edition and compile an initial vertical slice.
Current official Rust documentation establishes edition 2024. Do not pin a
fictional compiler, force a large installation, or use the missing compiler as
permission to rewrite the runtime in the validation utility's language.

## ADR: lexical retrieval and optional vectors

Exact lookup uses `(namespace_id, key)` and returns a current eligible head.
Lexical analysis preserves original bytes, indexes an NFC-normalized copy,
retains full code identifiers and produces identifier subwords. Latin matching
uses Unicode case handling. CJK needs tested one-character and two-character
paths plus longer segmentation; neither whitespace splitting nor FTS5 trigram
alone satisfies the contract. No Traditional/Simplified conversion or NFKC
folding silently changes meaning. Analyzer identity/version is persisted.

Prefer an integrated transactional lexical index if its measured relevance and
incremental cost pass. Tantivy is a derived index candidate if there is a concrete
gap; its index writer is not the canonical transaction authority. Derived indexes
consume a transactional outbox, publish atomic generations and are rebuildable.
Ranking statistics and candidate selection cannot span unauthorized data.

Vectors are optional derived data keyed by namespace, immutable revision,
model/source revision, dimensions, normalization and distance metric. The initial
semantic reference is exact vector search over the authorized candidate set;
ANN is enabled only after recall and isolation measurements. Consider pgvector
if PostgreSQL wins, or Qdrant Edge/LanceDB if justified. Qdrant Edge is an actual
embedded beta; do not describe every Qdrant deployment as a separate server.
Avoid shared ANN structures where other namespaces affect recall or disclose
statistics. Candidate pruning must not quietly turn an incomplete scan into a miss.

Embedding/model execution requires an explicit capability and provider policy.
Local embedding is preferred when feasible; remote disclosure requires explicit
configured authorization. RAG context assembly can use direct, lexical or vector
retrieval and remains separate from answer generation.

## Module boundaries and ownership

These are implementation boundaries, not instructions to generate empty crates.
Start with a small Rust package and extract modules when behavior exists.

| Module | Owns | May depend on | Must not do |
| --- | --- | --- | --- |
| domain | IDs, revisions, lifecycle, semantic invariants | standard types | filesystem, transport, database or model calls |
| policy | authenticated context, grants, confidentiality checks | domain | trust CLI project names as identity |
| application | use cases, transaction/read-set planning, receipts | domain, policy, store contract | bypass policy through special admin helpers |
| store | atomic canonical records, heads, grants, journal/outbox | domain, selected driver | model inference or silent corruption recovery |
| retrieval | authorized query plans, analyzers, budget/cursor rules | domain, snapshot/index ports | rank hidden records, silently scan without limits |
| compilation | change impact, durable jobs, input manifests, CAS commit | application, domain | treat model output as commands or trusted validation |
| service | IPC, credentials, deadlines, scheduling, shutdown | application | global writer lock unrelated to backend needs |
| cli | parsing, explicit config, formatting, exit codes | protocol client | direct store writes, implicit init/migration |
| exchange | closed-graph export/import, backup/restore procedures | authorized application/admin API | restore permissions from untrusted metadata |
| tools | offline developer conformance/source resolution | documented verification dependencies | masquerade as production implementation |

Application-owned operation/snapshot/index ports are dependency-neutral interfaces.
The application calls those interfaces; store and retrieval implementations satisfy
them. The service composition root wires implementations. Do not make application
import concrete retrieval while retrieval imports application: no module cycle.
Introduce a port only with an actual use case, not an empty generic framework.

## Storage transaction contract

A backend must support a coherent authorized read snapshot and an atomic write
unit containing evidence, revision history, expected-head comparisons, current
heads, withdrawals, idempotency receipt, policy checks, change generation and
outbox work. Constraints are checked in the transaction, not by a preceding
unprotected read. Durable acknowledgement occurs after the backend's documented
flush barrier. Identical retry keys with different request content conflict.

Policy changes and withdrawal/revocation are visible to all new reads immediately.
In-flight reads linearize at their final policy/eligibility check before response
serialization; data already delivered cannot be recalled. Async indexes may lag,
but candidate hydration consults canonical current eligibility in that snapshot.
Index publication never resurrects revoked content. Concurrent compilation uses
exact read sets and expected heads; a stale plan conflicts without partial output.

## Resource and deployment policy

One instance owns a portable, explicit absolute data root and endpoint. No cwd,
home-directory or project-parent fallback creates databases. Service registration
and automatic startup are explicit installation actions. Keep OS-specific IPC
adapters narrow, use event-driven waits and bounded worker pools, and close idle
model/index resources. Deployments independently choose reliable media and backups;
no owner's drive letters enter defaults or repository configuration.
