# Grok implementation handoff

## Mission, repository and authority

Implement the actual local-first, agent-agnostic knowledge engine on top of this
foundation. The required behavior, security invariants, transaction/lifecycle
contracts and acceptance gates are authoritative; this document sequences work.
Read README_AI.md first, then its contract map. Inherit current owner instructions
and pass the applicable rules and explicit ownership boundaries to every delegate.
Internal collaboration/handoffs use technical English.

Repository: `bestkakkoii/agent_knowledge_engine`.
Work branch: `development`. Integration branch: `main` (do not modify or merge).
Original import: `00e6f761ed47ae252400fd6b799c52658b6cc677`.
Original main: `9bf10b453eaca9443f37813bb930b6337d5f9c4a`.

Use the owner's existing Orca worktree for `development`. Establish its actual root
with Git, verify the origin repository and current branch, then fetch and fast-forward
to the foundation head. Do not create an unrelated clone/worktree or replace local
history. Private absolute deployment paths are intentionally not published here;
Git's worktree metadata establishes the actual existing location. If local changes
exist, preserve them and reconcile ownership instead of resetting them away.

The foundation baseline is the committed `development` tree containing this handoff;
record its full HEAD SHA before editing. The owner-facing handoff supplies that SHA.
Verify it against the remote ref. Commit new implementation in coherent increments.
Never force-push. The separate merge expert owns integration when activated.
Existing coordination automation may be present; inspect it, do not overwrite it.

## What exists and what does not

The previous 14-file prototype was completely audited and removed from the active
implementation because its authorization/provenance/lifecycle defects share an
architectural cause. Its history and byte identity remain available. Do not restore
its storage defaults, command aliases, redb lockfile or tests permitting disclosure.

Implemented foundation: strict JSON Schema, synthetic closed-graph bundle,
read-only offline conformance utility, meaningful negative regression cases,
source-resolution tooling/records, CI/static configuration, rewritten product
Skill, authoritative contracts, research and audit evidence. Offline graph checking
is not a production authorization engine. Foundation tooling does not implement
`ake`, a broker, a database, embeddings, compilation jobs or model execution.

All native runtime, target-machine performance, OS IPC/security, durability and
Skill-with-real-engine gates remain pending. Current toolchain/source qualification
limits and actual foundation commands/results are in validation.md and
dependencies.md. Do not claim foundation tests establish runtime correctness.

## Settled decisions

- Separate immutable evidence, persistent compiled knowledge and governing schema.
  Compile incrementally; ordinary queries reuse revisions without model calls.
- One local broker owns identity, policy, state and lifecycle; bounded transactional
  workers permit genuine concurrent writes. No mandatory HTTP/MCP/GUI/plugin layer.
- Runtime language Rust, qualified against the newest suitable already installed
  toolchain. Do not install/upgrade a large toolchain to avoid a blocked prerequisite.
- Namespace authorization is explicit and independent of project applicability and
  disclosure labels. Default uncertainty stays private/restricted.
- Scoped random IDs/deduplication, immutable revisions, checked provenance, CAS,
  transactional receipts/outbox and immediate withdrawal/revocation exclusion.
- Deterministic exact/lexical, compiled filtering, optional semantic/hybrid and RAG
  are separate. Current/partial/missing/unavailable/error states remain distinct.
- CLI+Skill+contracts+manifest are one versioned deliverable; no personal Skill
  installation or private deployment migration is implied by repository work.

## Decisions you must resolve with evidence

1. **Production store:** measure PostgreSQL as the leading integrated concurrent-
   writer candidate and eligible Turso as an embedded challenger, with current
   SQLite/redb serialized controls. No whole-store lock accepted by inheritance.
   Use research.md and G02; choose one production backend after the comparison.
2. **Actual installed tools:** verify native Windows toolchain/SDK capability,
   optional Linux CI capability and exact supported Rust edition/features. Do not
   infer availability from old inventories. Required unavailable tools block their
   gate; do not silently choose older language/framework behavior.
3. **Lexical analyzer/index:** satisfy Chinese/code fixtures and atomic visibility.
   Use integrated indexes if measured adequate; separate Tantivy requires a durable
   outbox/generation/reauthorization protocol and a measured reason.
4. **Semantic path:** choose a real optional local or explicitly authorized provider,
   fingerprint models/chunking/vectors and verify quality/cost against exact/lexical
   baselines. No automatic model downloads or network disclosure for ordinary reads.
5. **Packaging and authentication:** verify Windows pipe ACLs, Unix permissions,
   connection credentials and installation/default resource budgets. Same-user
   filesystem access is not falsely presented as strong isolation.

Record unresolved outcomes and minimum deviations with reason, impact, owner and
restoration condition. Do not reinterpret a failing requirement as optional merely
to complete a milestone. Research implementation-specific APIs at pinned sources.

## Implementation sequence and ownership

| Stage | Deliverable | Depends on | Evidence before proceeding |
| --- | --- | --- | --- |
| P0 | Inventory, baseline checks, source/toolchain freeze, task ownership | foundation HEAD | Actual environment and all foundation checks; identify qualified-tool gaps |
| P1 | Small fair backend probes and one recorded selection | P0 | G02 measurements/settings/raw samples, durability/platform/resource gates |
| P2 | Native package, typed domain/invariants and CLI discovery/config parsing | P0/P1 | Strict build; no stores created by help/capabilities/invalid config |
| P3 | Broker identity/policy/local IPC, transactional store and receipts | P2 | G03/G04 isolation, CAS, idempotency, bounded concurrency and crash cases |
| P4 | Exact access, evidence/revisions/withdrawal, lexical analyzer/index | P3 | G05 corpus and visibility, no hidden-record statistics or false negatives |
| P5 | Compilation plan/jobs/atomic multi-page commit and lint | P4 | G06 durable reuse, conflicting plans, dependency invalidation and repair |
| P6 | Closed-graph exchange and full backup/restore/migration | P3/P5 | G07 staged/atomic integrity, fault recovery and no ACL import |
| P7 | Real optional semantic/hybrid and RAG context path | P4/P5 | G08 authorized exact reference, relevance/resource metrics, explicit egress |
| P8 | Paired Skill commands, packaging and independent review | P6/P7 | G09/G10, full requirement evidence map and remaining limitations |

Parallelize independent domain/corpus/CLI/IPC work after agreeing exact interfaces.
Keep policy/store/transaction integration under one owner to avoid divergent
invariants. Use the module boundaries in architecture.md; do not mechanically
create a crate per row. Disposable comparison probes are not parallel production
implementations and must not survive as confusing default backends.

## Quality and dependencies

Resolve ordinary OSS from its actual development branch and pin full commits,
including transitive dependencies and bundled native sources. Source pins here are
research or verification metadata, not a Rust build lock. Record selected source,
date, version/commit and license, then generate Cargo.lock using the chosen installed
toolchain. `cargo ... --locked` alone does not prove dependencies came from main.
Any narrow foundation-verifier exception does not authorize production exceptions.

Use strict Rust warnings, rustfmt, Clippy and relevant analysis with effective
rules; use warnings-as-errors where appropriate. Deny unsafe code in owned domain
code; isolate and justify any unavoidable platform/FFI unsafe boundary. Do not
hide a real diagnostic with a blanket allow. Define actual Cargo commands only
after a real package exists; no stub crate or fake passing engine tests.

Add risk-based runtime regressions from the prototype audit and G03–G10, not tests
that merely restate implementation. Preserve errors and causes; do not replace
I/O/parse failures with empty successful results. Keep instrumentation in diagnostics
and release-specific controls separate so production stays lightweight.

## Stop conditions and reporting

Continue all accessible authorized implementation work without routine approval
requests. Missing indispensable access or an unsupported hard prerequisite may
require owner intervention; record the evidence first. Do not touch existing private
stores or merge/release by default. A failed gate stays failed until resolved.

Before returning the branch for independent review, report exact HEAD, changed
modules, actual toolchain/dependency source lock, validation commands/results,
benchmark/recovery artifacts, implemented capabilities and precise pending limits.
Update foundation.json and the product Skill only when their runtime claims are
verified. Keep every required capability either implemented with evidence or
explicitly blocked; unavailable placeholders do not count as implementation.
The target completion is a reviewable implementation on development, not an
unapproved merge into main or a release.
