# Product requirements

Normative product scope. Status and evidence are owned by validation.md.

## Purpose and scope

Retain reusable technical knowledge across independent agents, sessions,
projects and model vendors. Reduce repeat research and re-derivation while
improving correctness and continuity. Measure those benefits; fewer tool calls
alone do not establish a better answer.

The first complete implementation includes deterministic direct access,
multilingual lexical search, durable wiki compilation, lifecycle maintenance,
logical access isolation, portable exchange and crash-safe local persistence.
Semantic retrieval, hybrid retrieval and RAG are independent required design
capabilities delivered after their quality/resource gates. Their absence must
be explicit and must not prevent ordinary access. Foundation status does not
claim that these runtime capabilities already exist.

## Functional requirements

| ID | Requirement | Acceptance evidence |
| --- | --- | --- |
| F01 | Immutable raw evidence; unchanged text and binary bytes | Digest and round-trip checks; rejected mutation |
| F02 | Evidence, compiled knowledge and governing schema are separate; queries reuse saved revisions | Compile once, query twice, same revision/digest and zero model calls |
| F03 | Exact keys are scoped to an authorized namespace | Same key in two namespaces; no cross-read/overwrite |
| F04 | Lexical search handles Traditional Chinese, English, mixed text and code identifiers | Golden corpus including one/two CJK characters, casing, underscores and NFC variants |
| F05 | Revisions cite immutable evidence and optional exact prior revisions | Reject missing, cross-namespace, mismatched-digest and cyclic causal references |
| F06 | Compilation changes all affected pages/provenance atomically under optimistic preconditions | Conflicting plans: one commits, one conflicts; no partial pages |
| F07 | Contradiction, validation, freshness, applicability and lifecycle are distinct | Disputed/stale/unknown never cause implicit confidence upgrades |
| F08 | Evidence withdrawal and knowledge revocation immediately exclude affected normal results | No invalidated result after commit through any index/cache |
| F09 | Agents capture useful discoveries/failures under configured authority | Reuse/capture/repair Skill scenarios; no routine human approval for authorized restricted writes |
| F10 | Import/export preserve an authorized closed graph and exact evidence | Bad import changes nothing; imported ACLs cannot grant privileges |
| F11 | Backup/restore recover authority, evidence, revisions and audit state | Kill/restart/restore verification; caches rebuild independently |
| F12 | CLI distinguishes success, miss, incomplete work and operational failure | Machine envelopes, bounded output, stable exits |
| F13 | Optional semantic/hybrid retrieval is requested and capability checked | Unsupported error without model/network/index work; supported mode separately verified |
| F14 | RAG assembles an authorized cited context pack; generation is separately selected | No mandatory LLM/embedding call during direct/lexical access |
| F15 | Skill and CLI ship from one verified build/contract manifest | Bundle hash/compatibility checks; mismatch stops operations |
| F16 | Explicit configuration controls store, endpoint and identity | Help/capabilities leave filesystem unchanged; absent config never creates a store |

## Nonfunctional requirements

| ID | Requirement | Gate |
| --- | --- | --- |
| N01 | Independent processes, small reads/writes, bounded queues/fair admission | 1/8/20/64-process matrix; overload diagnostics and no starvation |
| N02 | Low warm/cold/tail latency and resource use | Proposed budgets in validation.md; native target evidence |
| N03 | Durable acknowledgments and atomic transactions | Injected process kills, I/O failures and restart invariants |
| N04 | No accepted whole-store serialization without evidence against concurrent alternatives | Compare PostgreSQL, eligible embedded challenger and serialized controls |
| N05 | Portable Windows/Linux architecture, no forced Docker/WSL or host paths | Native build, IPC, permissions, Unicode paths and shutdown per platform |
| N06 | Bounded token/byte output and no silent incomplete negatives | Budget, cursor, long-record and index-lag cases |
| N07 | No idle polling loops or unbounded background work | Event-driven work; measured whole process-tree CPU/RSS |
| N08 | Strict static quality, reproducible sources and useful diagnostics | Effective lint/type/build checks; locked sources; causal errors |
| N09 | One authoritative store and defined recovery roles | Atomic journal/outbox; generation-aware rebuildable indexes |
| N10 | Safe public release artifacts with CLI+Skill consistency | License inventory, integrity manifest, private-path/debug/symbol checks |

## Scope boundaries

No GUI, always-on remote SaaS dependency, proprietary agent API, mandatory MCP,
plugin framework, conversation harvesting or automatic private-data publication.
No requirement to preserve prototype formats or command aliases. No isolation
claim against a process with identical unrestricted filesystem permissions. No
guessed performance guarantees or proof against all reverse engineering.

Deployment configuration is private and separate. A removable or historically
unreliable device is not the sole location for irreplaceable data. Do not migrate
any existing private knowledge store during foundation work.

## Reconciled history

Recovered requirements favored one unified store, independent wiki/RAG paths,
reusable technical experience, high concurrency and few durable containers. They
did not settle a production engine. Earlier benchmark summaries evidence previous
tests, not reproducible current results. The owner authorizes redesign and no
obligation to retain prototype behavior. See research.md for qualifications.
