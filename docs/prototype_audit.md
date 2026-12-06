# Prototype audit

Review date: 2026-12-07 (Asia/Taipei). Scope: all 14 files in the supplied prototype archive. The prototype was read as immutable evidence; no source file was edited. Findings below concern the imported prototype, not replacement foundation code.

## Evidence and execution limits

- Archive SHA-256: `e21e2fd72799be2677e94f646a2fb710d06c1e42e8e835b71bed71f2a882da73`.
- All 14 extracted files were byte-compared with their ZIP entries: exact matches.
- All files decode as UTF-8; none has a BOM. This is an observation, not a defect: BOM use depends on the format/toolchain.
- `Cargo.toml` and `Cargo.lock` parsed successfully with Python `tomllib`; the lock contains 23 packages including the root package.
- All source, test, documentation, example, license, dependency and workflow lines were read. Line references in this report refer to these exact original bytes.
- `command -v rustc cargo python git`, `rustc --version`, and `cargo --version` found Python and Git but no Rust compiler/Cargo. A file search of standard system and toolchain executable directories found no Rust/Cargo executable. No toolchain was installed or upgraded.
- Therefore Rust compilation, Clippy, rustfmt, Cargo tests, database execution, crash tests and multiprocess benchmarks were **not executed**. Security and behavior findings are source-confirmed control-flow/data-flow findings, not claims of completed runtime exploits. Suggested regression cases below are requirements for the replacement implementation, not passing tests.
- No benchmark raw data, command, corpus, storage configuration or result log is included. Historical throughput/tail numbers and external version/platform assertions remain unverified. Registry package availability, checksum authenticity, upstream licensing and current dependency versions were not independently fetched in this audit.

## Disposition

Do not retain this prototype as the active implementation. The defects share a common cause: storage keys, returned objects, mutation APIs and agent instructions do not implement a coherent authorization/provenance/lifecycle contract. Preserve the imported commit as evidence; replace the active contracts and affected implementation together. Keep the MIT license unchanged.

## Critical authorization and integrity findings

| ID | Severity | Original source | Verified behavior and consequence | Required correction |
| --- | --- | --- | --- | --- |
| A01 | Critical | `src/lib.rs:398–400`; `src/main.rs:65–81` | Evidence/experience deduplication uses a global body hash and returns the existing full record without checking its authorization, deletion or expiry. An ingestion from another project can receive the original title, project ID, provenance/history and metadata. Identical evidence and experience bodies also collapse across kinds. | Deduplicate only within an explicit security domain and immutable object type; authorize every returned object. Preserve separate records/receipts where metadata differs. |
| A02 | Critical | `src/lib.rs:447–467`; `242–255` | The global key index is consulted without caller authorization during ingest. Same-body ingestion returns the existing full restricted record; different-body ingestion overwrites its current body and returns its history. The old authorization remains, so a write from project B can mutate project A even though a later ordinary B query hides it. | Namespace keys by domain and kind; authorize inside the write transaction; use an expected revision to reject stale writers. |
| A03 | Critical | `src/lib.rs:293–310,349–385`; `src/main.rs:140–174` | Revoke, export and import accept no caller/project authorization context. Export returns every record including restricted bodies and histories. Import can introduce arbitrary authorization metadata and key/hash mappings; revoke can delete any known ID. | Give every operation a verified principal/capability and explicit domain. Separate limited export/import from administrative backup/restore. |
| A04 | Critical | `src/lib.rs:212–215,329–343,476–480`; tests `846–889` | Claims may cite absent, wrong-kind, revoked or unauthorized evidence. A general claim can copy restricted content and remains queryable; lint only notices a literal full-body copy for `applicability == "general"`. Test line 887 explicitly asserts that the leaked body is publicly retrievable. | Enforce provenance existence/type/version and confidentiality inheritance before publication. Make declassification an explicit authorized workflow; a warning after publication is insufficient. |
| A05 | High | `src/lib.rs:552–557,614–628`; `src/main.rs:64,98,134` | For imported `scope=project, project_id=null`, `visible(record, None)` compares `None == None` and grants access. Broken/unreadable project configuration and current-directory failures are converted to absence; an omitted scope then defaults to general. `host` has the same visibility as general and no host identity. | Validate security metadata and fail closed on unknown/corrupt context. Separate local authorization from applicability and deployment labels. |
| A06 | High | `src/lib.rs:360–385` | Import trusts all record fields, supplied hashes, IDs, statuses, derived references and history. Different IDs with the same key replace the global key mapping; duplicate IDs are silently skipped even if content conflicts. Each record commits independently, so a later failure leaves a partial import. | Prevalidate a bounded import, verify checksums and references, report conflicts explicitly, and use an atomic transaction or a durable staged import protocol with resumable status. |
| A07 | High | `src/lib.rs:403,429–430,470,496–497` | IDs retain only 16 hexadecimal hash characters (64 bits), while record insertion does not compare an existing object before replacement. Distinct full hashes sharing that prefix can overwrite the same record ID and leave stale mappings. Evidence IDs also expose body-derived identifiers. | Use an adequate collision-resistant identifier and verify identity/content on conflict; scope digest indexes and avoid observable cross-domain deduplication. |

These findings concern the promised logical isolation. The prototype itself correctly acknowledges that same-user processes with direct unrestricted filesystem access can bypass its checks (`SECURITY.md:6–9`). The replacement must preserve that honest threat-boundary statement, rather than claim OS-enforced isolation from application checks alone.

## Retrieval, lifecycle and provenance findings

| ID | Severity | Original source | Verified issue | Required correction |
| --- | --- | --- | --- | --- |
| A08 | High | `src/lib.rs:258–260,280–288` | `compiled()` asks `lexical()` for at most N hits, then removes noncompiled records. It can return no compiled result even when a lower-ranked eligible compiled record exists. `limit=0` still adds the first eligible result before checking the limit. | Apply all authorization/lifecycle/kind filters before top-k and validate the limit range. |
| A09 | High | `src/lib.rs:227–239,252,282` | `get()` filters deletion and authorization but ignores expiry, unlike exact/lexical retrieval. Exact/lexical results include the entire `revisions` vector; only `get(history=false)` removes history. Responses can grow without a token/byte bound and expose more old information than requested. | Use shared eligibility logic; define explicit historical access and bounded projections/pagination. |
| A10 | High | `src/lib.rs:449–467,476–490` | Fact/claim creation and updates assign `validated` without a validation act or evidence requirement. A changed body does not update confidence/title/applicability/classification/kind/strategy; same-body requests ignore metadata changes. `expires_at.or(old)` cannot clear expiry. | Separate assertion, evidence, validation, confidence and lifecycle states. Require explicit, recorded transition rules and defined field update semantics. |
| A11 | High | `src/lib.rs:454–459,486–492` | A revision adds the **previous** body with a new number while the current new body is outside the revision list. The first old body is duplicated under rev1/rev2. No actor, expected parent revision, operation reason or validation evidence is recorded. | Use immutable complete revisions, a clear current pointer, actor/operation metadata and compare-and-swap concurrency. |
| A12 | High | `src/lib.rs:199–218,447–452` | Facts and claims share `BY_KEY`; an existing fact ingested as a claim keeps the old `kind`, `compiled` and strategy but can gain provenance. Existing claims can be revised through fact ingestion. | Define separate object identities or an explicit typed conversion; reject accidental cross-kind collisions. |
| A13 | High | `src/lib.rs:293–306,398–400,450–452,517–531` | Revocation writes a tombstone without audit reason/revision and calls `save(..., Some(""))`; old token postings are not removed. Key/hash entries remain, and reingestion can return a deleted object rather than create or explicitly restore it. Derived claims are not invalidated when a source is revoked. | Define revocation, restoration and dependent-staleness rules; update relevant indexes atomically and record the action. |
| A14 | Medium | `src/lib.rs:313–345` | Lint scans an unrestricted export, exposing record IDs from all domains. Missing provenance is skipped. Any superseded revision is described as a contradiction, including ordinary corrections/facts. It does not verify hashes, index consistency, malformed authorization, reference cycles or lifecycle consistency. | Scope lint; use typed findings and validate actual invariants. Distinguish contradiction from revision/supersession. |
| A15 | High | `src/lib.rs:564–583` | Tokenization only preserves ASCII letters/digits plus `_./`; non-ASCII letters are dropped. Chinese handling includes only U+4E00–U+9FFF and emits three-character windows after deleting all other characters. One/two-character Chinese queries have no tokens; punctuation and Latin text can be crossed to create nonexistent CJK phrases. `C++` becomes an ignored single `c`. | Version a Unicode-aware analyzer; test Traditional Chinese short queries, extensions, mixed identifiers, normalization and delimiter boundaries. |
| A16 | Medium | `src/lib.rs:264–289,517–547` | Each token stores a JSON vector of all record IDs. Updating a common token reads/rewrites the full posting list; retrieval constructs and sorts every matching candidate before filtering. Only the body is indexed, not the title/key. No corpus, latency, memory or quality bounds exist. | Define bounded retrieval/indexing contracts and measure real corpus/concurrency workloads; do not select a backend from this implementation's unmeasured behavior. |
| A17 | High | `src/lib.rs:43–80,88–101,198–218` | Provenance is an unchecked list of IDs. There is no source locator/digest span, source revision, observation time, environment/version applicability, compiler recipe/schema, validation record, contradictory relation, supersession graph or incremental invalidation. Evidence is a UTF-8 body, not a general raw-byte ingestion contract. | Define evidence and compiled-knowledge schemas with versioned provenance, lifecycle and applicability; let agents compile externally while publication remains deterministic and validated. |

An external agent supplying compiled content is compatible with the mission. An internal LLM call is not required. The defect is that the prototype labels arbitrary keyed text as validated compiled knowledge without the necessary contracts and transitions.

## Initialization, CLI, diagnostics and transfer findings

| ID | Severity | Original source | Verified issue | Required correction |
| --- | --- | --- | --- | --- |
| A18 | High | `src/lib.rs:115–151`; `src/main.rs:20,30–39,47,99,135,149` | Almost every ordinary read calls `Engine::open`, which creates directories/database and commits `ensure_schema`. No-argument CLI defaults to mutating `doctor`. Read-only calls can create a store and always request a write transaction. | Separate explicit initialization/migration from opening/reading; status/help/capabilities must not create persistent data. |
| A19 | Medium | `src/lib.rs:596–611` | Relative `AKE_HOME`, empty/relative platform variables and a relative fallback can select unintended locations. `LOCALAPPDATA` is checked regardless of OS. The fallback creates a directory under current working directory. No permission validation or canonical store identity exists. | Resolve/validate a portable explicit configuration; reject ambiguity. Do not silently create a new store on a read miss. |
| A20 | High | `src/lib.rs:121–126,271,537,593,623–624`; `src/main.rs:64,75,98,100,134` | Database create errors are replaced by a second open error; corrupt posting JSON becomes an empty vector; invalid project config becomes no project; invalid expiry is ignored and invalid limit becomes 10; time failure becomes epoch zero. Stringified errors generally lack phase/path/operation context. | Preserve root causes and structured diagnostic codes; fail on corrupt state and invalid inputs. Separate authorized absence from operational failure. |
| A21 | Medium | `src/main.rs:178–184` and command dispatch | The parser accepts unknown/duplicate flags and treats a following flag as a value. For example, `--body --scope general` makes the body `--scope`. There is no size bound, mutually-exclusive option checking, argument-specific help or explicit strict schema. `version`/`init`/`doctor` ignore trailing input. | Implement one authoritative strict command grammar and bounded request schema; report invalid arguments before side effects. |
| A22 | High | `src/main.rs:147–175` | Export materializes all records and JSONL in memory and uses unguarded `fs::write`, which truncates an existing target and is not atomic. Import reads an entire file in memory with no record/byte limits. Neither operation carries a versioned manifest, verified source identity, privacy scope or restore target precondition. | Define atomic export, bounded streaming/staging, checksum/schema manifest, secure destination handling and distinct backup/restore semantics. |
| A23 | Medium | `src/main.rs:11–13,49,89–97,119,121–128,186–188` | Success/error envelopes and exit codes are ad hoc; errors are usually free-text while semantic failure is a special shape. `println!` and Unicode-only argument collection have no explicit boundary handling. There is no request/correlation ID, schema/capability negotiation, truncation marker or retryability contract. | Define stable machine-readable output, exit categories, stdout/stderr behavior, capability discovery and bounded diagnostics. |
| A24 | Medium | `src/main.rs:51–52`; `README_AI.md:14` | `backup` aliases export and `restore` aliases import although import merges/skips objects and cannot reproduce an existing target exactly. JSONL lacks store/schema metadata and administrative restore guarantees. | Remove misleading aliases or implement separate, verified operations with explicit recovery guarantees. |

## Tests and corrections to historical allegations

- `src/lib.rs:671–696` correctly checks ordinary exact/lexical authorization for two well-formed project contexts. It does not exercise ingestion/deduplication, imported malformed metadata, revoke or transfer bypasses.
- `846–889` is an actual security-negative test: line 887 requires leaked restricted content to be returned. Replace its success criteria; do not carry it forward as an authorization acceptance test.
- `785–843` allows a public claim derived from a restricted source without declassification authorization. It checks only the absence of a literal substring, not provenance metadata or authorized release.
- `699–781` treats every superseded body as a lint contradiction, encoding a lifecycle modeling error.
- `892–934` checks a long Chinese query and does not establish general Unicode support. It checks revoked visibility, not stale index cleanup or dependent claims.
- `937–964` establishes one-record happy-path export/import behavior only. It does not establish atomicity, complete recovery, conflicting imports or private-data filtering.
- `967–1000` runs two **threads sharing one Engine**. It is not a multi-process concurrency test and cannot support the documented eight-process throughput/tail claims.
- `1003–1037` implements an ad hoc temporary-directory helper; cleanup errors are discarded at line 1027. Failed cleanup is not diagnosed, and unique directory creation is not a secure atomic primitive. No production security claim is inferred from this test helper.
- Correction: the historical blanket statement that queries limit before authorization filtering is inaccurate for lexical queries. Authorization/deletion/expiry filtering occurs at `282–283`, before insertion/limit at `285–287`. The actual defect is the later compiled-kind filter at `259–260`, plus zero-limit handling.
- Correction: individual ingests and revocations do use one write transaction, including the modified record/index tables (`175–223`, `294–309`). It is not accurate to say all writes lack atomicity. Import commits per record (`363–383`); durability/crash guarantees were not verified here.
- Correction: semantic retrieval is explicitly rejected with exit 3 and `SemanticUnavailable` (`src/main.rs:89–97`). It is not implemented, but the CLI does not silently substitute lexical retrieval. `README_AI.md:12` incorrectly calls this a deliberate miss rather than an operational capability error.
- Correction: project defaults are not always general. An available parsed project context defaults to project (`src/lib.rs:155–159`). The problems are fail-open context discovery, general when context is absent, and explicit general defaults in examples.
- Correction: `SECURITY.md` does acknowledge the same-filesystem-user limitation. The inaccurate stronger claims occur in the README/Skill statements about project visibility and in incomplete application enforcement.

## Per-file review and disposition

| File | Review result | Disposition |
| --- | --- | --- |
| `.github/workflows/ci.yml` | Lines 15–16 use mutable action references; stable toolchain floats without recorded resolution. Only `cargo test --locked` runs. There are no explicit workflow permissions, format/lint checks, dependency/source/license checks, schema/Skill checks, machine-output conformance, multiprocess/crash gates or release integrity checks. No run evidence was supplied. | Replace with meaningful foundation and implementation gates. Pin action commits after upstream verification; record toolchain/environment. |
| `.gitignore` | Four patterns exclude some database output but not exported JSONL, local diagnostics, secret-bearing configuration or alternate runtime output. Ignore rules cannot provide publication security. | Revise according to actual layout; add a targeted publication scan. |
| `ARCHITECTURE.md` | Lines 10–25 make version, platform, benchmark and engine-comparison claims with no citations or reproducible artifact. Lines 34–35 assert crash repair without evidence. Line 27 equates claim ingest with the full LLM Wiki compilation lifecycle. | Replace with sourced decisions, explicit pending measurements and a real lifecycle contract. Preserve claims only as unverified historical input. |
| `CONTRIBUTING.md` | Only testing and schema-bump advice. Lacks source resolution, static quality, ownership, contract and failure-evidence rules. The measured-gap rule at lines 5–6 should not silently redefine required independent capabilities. | Replace with concise contribution rules referencing the authoritative entry point. |
| `Cargo.lock` | Valid TOML with 23 packages and registry checksums. Reproducible registry resolution is present; provenance does not record actual mainline commits, resolution dates or exceptions required by owner policy. No authenticity/security/license validation was run. | Regenerate only after the architecture/dependency resolver is decided; never fabricate a successful build or verified package availability. |
| `Cargo.toml` | Uses edition 2021 and broad registry dependency ranges; no documented toolchain capability resolution, upstream-main pins, strict lint policy or release profile. The latest usable language/toolchain has not been established. | Replace with verified toolchain/dependency configuration. Do not install a large toolchain merely to satisfy this audit. |
| `LICENSE` | Standard MIT text with project contributors' copyright. No custom restriction or mismatch with manifest license was observed. Third-party compliance was not reviewed from upstream source. | Preserve byte-for-byte unless separately authorized. |
| `README.md` | General-scope examples at lines 24–25, false complete-isolation statement at 32–34, unsupported measurements at 40–42 and unverified validation/CI claims at 46–47. Model/network independence is a useful intended behavior; semantic absence is honestly disclosed at 49–50. | Rewrite to distinguish foundation, implemented capabilities and pending gates. |
| `README_AI.md` | Useful entry-point intent, but storage-specific contracts, incomplete lifecycle, wrong semantic-miss description, and no instruction precedence/ownership/gates. | Retain as the sole authoritative agent entry point, with links to precise contracts. |
| `SECURITY.md` | Correctly distinguishes logical from same-user filesystem isolation. Vulnerability-report availability is not established. Does not cover import/export, untrusted knowledge, prompt injection, source confidentiality, diagnostics or backup. | Expand threat model and verified reporting path; preserve the accurate filesystem caveat. |
| `examples/water.txt` | One simplified, unreferenced sentence; safe as artificial example content but not a validated scientific evidence record. It exercises no scope/provenance/encoding contract. | Replace with explicitly synthetic, schema-valid examples that demonstrate restricted defaults and source metadata. |
| `skills/agent-knowledge-engine/SKILL.md` | Lines 15–17 force general scope; 24 promises isolation not enforced by all APIs. Lines 8/26 hardcode storage/process details. No operational revision command, freshness/validation flow, contradiction handling, safe generalization, injection boundary, failure persistence or bounded retrieval workflow. Basic command examples correspond to prototype CLI; line 3 promises revision while only keyed reingestion provides implicit revision. | Rewrite alongside the actual CLI contract; keep the primary Skill concise with progressive-disclosure references. Do not advertise future commands as present. |
| `src/lib.rs` | All 1,037 lines reviewed, including tests/helper. A01–A20 describe the material issues. | Replace authorization/domain/lifecycle contracts before implementing a storage adapter. |
| `src/main.rs` | All 188 lines reviewed. A03/A18–A24 cover parsing, side effects, transfer and output. | Implement a strict, contract-derived CLI; keep read operations side-effect-free. |

## Minimum regression scenarios for the replacement

1. Two security domains ingest the same evidence bytes and the same concept key. Neither receipt/query/mutation reveals or modifies the other's record, metadata, history, dedup state or counts.
2. Missing context, unreadable/malformed context, project authorization with a missing project ID, and unknown security fields fail closed; their errors cannot cause a general-scope write.
3. Claim publication rejects missing, unauthorized, wrong-kind or stale provenance and prevents disclosure through titles, citations, relations and snippets. Explicit declassification is independently authorized and audited.
4. An authorized writer using a stale revision cannot silently replace a newer edit. Revocation and source changes make dependent compiled knowledge stale according to an explicit rule.
5. Filtered top-k includes eligible compiled results behind ineligible records; zero/out-of-range limits are rejected; result bytes/tokens remain bounded without silently losing error/state metadata.
6. Chinese one/two-character queries, mixed Chinese/English text, Unicode normalization, extended ideographs and identifiers such as `C++`, `snake_case` and file paths have specified, tested behavior.
7. Read/help/status/capability operations neither create stores nor acquire schema-writing transactions. Invalid requests produce no persistent side effects.
8. Corrupt indexes, malformed imports and conflicting IDs/keys produce traceable failures. Failed imports cannot be reported as complete; export cannot truncate a store or silently overwrite an unrelated file.
9. Multi-process workloads and forced termination measure real correctness, acknowledged-durability, tail latency, busy/backpressure behavior, resource usage and recovery. The old thread test is not accepted as evidence for this gate.

## Exact file identity manifest

| File | Bytes | Lines | SHA-256 |
| --- | ---: | ---: | --- |
| `.github/workflows/ci.yml` | 300 | 17 | `5492cee228b3d7531bcf0c0b136c5bd65704d1e69c129880059c3858af593708` |
| `.gitignore` | 50 | 4 | `9076b21d232462f1d23e81e6b761cf51601fcdcf368b8fd78b91a5eb6c80cabe` |
| `ARCHITECTURE.md` | 1745 | 36 | `0521996f80ca5d3a92c5827bd3f6f4f2a9e46b8532ebb8d633adab82f50aae72` |
| `CONTRIBUTING.md` | 364 | 10 | `4e9d3f19420133e28e49a323c8c2e2915becab8534d4d58a87366b152b5e8ef7` |
| `Cargo.lock` | 5125 | 201 | `b7413164434f5a77d1c523279ad460873d6967147ddaad4282daa088922286a9` |
| `Cargo.toml` | 398 | 18 | `712eb6f390e93da0a92ab363e2932e1f9ef89bf4e9396f5d8f8755aa6e1ab255` |
| `LICENSE` | 1092 | 21 | `0a26b4a85e63eb7fea3c2bbda8c9a835e291a36caa075912bd82f7738fc95157` |
| `README.md` | 1845 | 50 | `83d014ddc00f5a721bdd2b77244b9462770196b67ee58341a12aa10b25e69908` |
| `README_AI.md` | 1056 | 26 | `849ae03b414ad9f412729a19396107a0ff6d35d55f1849068b39c0d8a52a6f50` |
| `SECURITY.md` | 397 | 9 | `1d05e1177097606d7981f0de6edbe0974a63de0d2fadf429ac4a314abc542d9b` |
| `examples/water.txt` | 35 | 1 | `a298f7c2613044b27a6c5c46a6879577ed5a506e69ae45be42545327c025a55e` |
| `skills/agent-knowledge-engine/SKILL.md` | 1447 | 26 | `399f54998182ea35b3f934edbf3646ed13cb194b826375e11c38e17e0ff4c1ff` |
| `src/lib.rs` | 38217 | 1037 | `4e3789640a435f3b84cf906ad655f45569b93c603ef8451378125b3ecba130fd` |
| `src/main.rs` | 7345 | 188 | `637a799f20414f3d2f941d16827558d8045c6e81e86ce05d856b280e8dc25101` |

## Integration verification

The remote development tree at `00e6f761ed47ae252400fd6b799c52658b6cc677`
was independently fetched after the owner synchronized the repository. All 14
archive blobs match its exact Git blob identities and tree
`d34e667f53e6cdd8fb80c9aa2ca27c2160fed981`. Its parent is
`9bf10b453eaca9443f37813bb930b6337d5f9c4a`. The MIT license is retained byte-for-byte.
Obsolete runtime source, Cargo manifests, legacy architecture/install/security
claims and example were removed from the active tree; replacement authorities
are linked from README_AI.md. The audit findings describe historical source,
not regressions in the new offline conformance tooling.
