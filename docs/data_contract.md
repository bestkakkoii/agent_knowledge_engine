# Data and lifecycle contract

JSON Schema in contracts/wire_record_schema.json owns structural validation. This
document owns cross-record semantics, transaction rules and derived behavior.
Schema conformance alone never establishes authorization or truth.

## Identity and boundary

IDs are opaque 128-bit values rendered as 32 lowercase hexadecimal characters,
created from an OS cryptographic random source. They are not content digests.
Uniqueness is enforced transactionally; collision retries are bounded and diagnosed.
All authoritative lookups start with a server-authorized `namespace_id`.
A namespace groups records with one access policy; it is not inferred from cwd.

`namespace_policy` is administrator-controlled configuration, never imported
alongside a knowledge bundle. Grants name authenticated principals and explicit
actions; absence denies. `policy_revision` supports concurrency control and cache
invalidation. The default classification is private or restricted, never public.
Classification order is private > restricted > public; labels describe disclosure
constraints and do not grant read permission. Ordinary derivation cannot lower
classification relative to any source or parent. Declassification is a separate
authorized workflow that creates sanitized evidence and a private audit bridge.

Applicability identifies project/environment conditions for useful reuse. An empty
condition list is broad applicability, not permission to publish. Source secrecy
is retained even when a conclusion is relevant to unrelated projects.

## Namespace administration and safe generalization

Owner-authorized namespace creation installs its initial policy and random epoch
atomically. Policy replacement requires expected epoch/revision, increments policy
revision and publication generation, records an audit event and invalidates the
affected credentials/cursors/cache entries. A request body cannot supply owner
authority. Imported policy documents are never applied by content import.

Generalization is a distinct administrative application transaction, not two
ordinary commit batches. Its prepared input binds both namespace IDs, both
policy revisions/epochs, exact source evidence/revision references, the sanitized
target write set and a disclosure rationale. Transaction-time authorization checks
source read/export/declassify and destination write/import/declassify authority,
and revalidates all source heads/admissibility and target preconditions.

The same atomic transaction writes the restricted source-to-target audit bridge,
target evidence/revisions, idempotency receipt and both affected namespace journal
entries. Target content becomes visible only when that bridge and all checks
commit. Acquire namespace publication locks in deterministic ID order and measure
contention. If a backend cannot support this atomic unit, use a specifically
reviewed staging protocol whose target stays inaccessible until audit/policy
commit; never compose two independently public ordinary commits.

The target's portable content contains only sanitized target evidence/provenance.
Private source IDs, hashes, paths, quotations and actor identities stay in the
restricted bridge and cannot be returned by target query, export or lint. An
external agent's claim that a paraphrase is harmless does not establish authority
or that sanitization is correct. Unresolved disclosures stay restricted.

## Evidence

An evidence record is immutable after insertion. `body_sha256` hashes exact raw
bytes: UTF-8 bytes for `encoding=utf8`, strictly decoded canonical RFC 4648 base64
for `encoding=base64`. Neither Unicode nor line endings are normalized for hashes.
No embedded content is executed, decompressed, fetched or decoded recursively.
Maximum decoded evidence body is 4 MiB per object; larger raw inputs require a
future explicitly versioned chunk/container extension, not silent truncation.

IDs and deduplication are scoped to the namespace. Deduplication may save storage
but must first authorize access and must not reveal another namespace's digest,
existence, identifier, body or timing-sensitive count. Imported hashes are checked.
Source URIs are inert provenance strings; ingestion does not automatically fetch
them. Capture strips credentials/query secrets while preserving meaningful source
identity. Source timestamps/versions are claims until verified against evidence.

Withdrawal appends `evidence_withdrawal`: evidence ID/digest, unique event ID,
reason and time. It never edits raw bytes. Withdrawal is terminal for that ID;
a new source capture gets a new evidence record. Every stored withdrawal is
namespace-bound by its enclosing transaction/bundle and references local evidence.
The operation invalidates dependent retrieval immediately and schedules recompilation.
Historical revisions may still cite the withdrawn source for auditing.

## Knowledge revisions

Each record has a unique key within its namespace and immutable revisions. Revision
numbers start at 1 and advance by exactly one, with a parent in the same record.
A new record requires an expected null head; a revision requires the exact previous
head. A batch contains at most one new revision per record. Object IDs for evidence,
records, revisions and withdrawal events occupy disjoint identity sets. Keys remain stable
through revisions; a key change is a separately audited operation, not implicit
alias creation. No two record heads may own the same key.

Every knowledge revision, including facts, decisions and failed approaches, cites
at least one evidence item. An observed failure can cite a captured command result
or observation; unsupported speculation stays unverified with an explicit source.
Citations carry evidence ID, digest, relation and optional source locator. Validate
existence, digest and namespace in the same transaction. Reject invalid references
instead of storing a broken graph for a later lint to discover.

| Dimension | Meaning |
| --- | --- |
| kind | fact, procedure, decision, experience, failed_approach, constraint, research or concept |
| compiled | durable synthesis rather than a direct stored record; does not select a retrieval algorithm |
| lifecycle | active, superseded or revoked; a state change is a new immutable revision |
| disputed | contradictory support remains unresolved, independently of lifecycle |
| validation | unverified, source_checked or reproduced with method/time; not a numeric probability. An agent page is source_checked only when its writer passes `--checked <how>`, and each revision states its own |
| applicability | project, platform, exact component observation, assumptions and validity interval |
| freshness | computed current/stale/unknown from source/admissibility/expiry/dependency state |

No uncalibrated confidence score is stored. A model assertion cannot grant
`reproduced`; require captured validation evidence and its test/environment
identity. The service checks a claimed validation method against referenced
support; cryptographic integrity does not prove semantic accuracy.

Superseded records name an existing successor revision, not themselves. Ordinary
queries exclude superseded/revoked heads. History access is an explicit authorized
operation; it does not make previous secrets visible after policy changes.
Revision dependency references name both record and immutable revision. Causal
`depends_on` edges, parent lineage and compiler inputs are acyclic; `contradicts`
and `related_to` are noncausal semantic links and may be symmetric. Related wiki
pages can therefore cross-link without fabricating circular derivation. Parent lineage, compiler input references and supersession references
must resolve coherently. Contradictions are recorded, never resolved by overwrite.

## Compilation and incremental maintenance

Evidence ingestion commits immediately without requiring a model. The same
transaction records affected work. A compilation plan reads authorized evidence,
current relevant revisions and the governing schema/rules digest; it names exact
input revisions and all expected target heads. Models or agents propose changes
outside a database transaction. Deterministic transforms use the same plan/commit
contract. Their implementation identity/version and job ID remain traceable.

A compiled revision stores `compilation` with method, compiler identity/version,
job ID, rules digest and input revisions. The proposal's read set includes every
input revision and causal dependency. A compiler cannot authenticate itself merely
by setting this metadata; the service audits the actual authenticated caller.

The service validates policy, still-current read sets, heads, citations,
classification, graph invariants and input budgets inside one transaction, then
writes all pages, lineage, generation, idempotency receipt and outbox together.
It either commits the entire bounded batch or changes nothing. A stale read set
returns conflict and identifies only authorized conflicts. Retrying a stale
proposal does not silently merge text. The agent re-reads changed inputs and
prepares a new plan with bounded retries.

Persistent maintenance jobs are deduplicated by affected record/input generation.
Jobs have queued/running/succeeded/failed/conflicted states, lease ownership,
bounded retry count, next attempt and causal diagnostics. A crashed worker's lease
can expire; repeated execution must be idempotent. Job and audit storage are
internal schemas to implement after backend selection, not invented wire fields.
Dependency impact is incremental. Revocation safety never waits for those jobs.

## Atomic mutation and idempotency

`commit_batch` is a proposed write set, not a trusted database dump. It carries
one namespace, policy revision, idempotency key, expected heads, read set, evidence,
revisions and withdrawals. Admission validates shape and limits; transaction-time
checks provide authority and consistency. An empty batch is invalid.

Idempotency is scoped to authenticated principal, namespace and operation. The
server hashes canonical validated request content with an explicitly pinned
canonicalization policy, stores the hash and receipt atomically, and rejects reuse
with different content. Receipts are kept until `maintain run` with
`expire_days` removes those older than that from its namespace, which space
`main` refuses; an expired token never silently proves a former commit absent.
Clients retry a timeout with the same token, then inspect the durable receipt.
Exactly-once external/model side effects are not promised.

`commit_receipt` returns generation, policy revision, IDs/new heads, withdrawn IDs
and whether this was a replay. It is success only after durable commit. The receipt
contains no raw body. Every runtime mutation, including grant changes and backup
administration, needs an auditable actor and outcome; export must not expose
privileged audit identities without authorization.

## Generation ordering and epochs

All numeric generations are scoped to one namespace and its opaque
`generation_epoch`. Never compare generations from different epochs/namespaces.
A new namespace receives a random epoch. Restore/replacement creates a new epoch
before accepting clients; old cursors, receipts/preconditions and caches cannot
pretend to refer to the restored history. An imported bundle's epoch is source
metadata and is not adopted as destination authority.

Within an epoch, each committed canonical mutation publishes a monotonically
increasing generation in **commit visibility order**. The backend must provide
an atomic namespace publication record/journal with no undecided earlier entry
below a published watermark. Allocating a sequence at transaction start is not
sufficient: a later transaction must not publish a caught-up watermark while an
earlier allocated transaction can still become visible afterward. A short final
namespace publication critical section is permitted; serializing complete
transactions behind a global application mutex is not. Its contention is measured
in G02. Aborted transactions cannot leave ambiguous visible journal entries.

A transaction atomically publishes its canonical changes, ordered journal/outbox
entry and commit receipt. `committed_generation` is that visibility point.
A query's `snapshot_generation` is the coherent canonical prefix it observed;
policy changes, withdrawals and other eligibility changes participate in this
ordering. `index_generation` is the largest contiguous committed prefix fully
applied and durably published by that index. Merely processing the numerically
largest queued item does not advance this prefix past missing work.

`minimum_generation` requests read-your-write within `expected_generation_epoch`;
a positive minimum requires that epoch. A mismatch is conflict, not a lower-bound
check against unrelated history. Commit batches likewise require the expected
epoch. Initial queries may use null expected epoch and zero minimum and receive
the actual epoch. All receipts/results/bundles record their epoch.

An index rebuild starts from a known canonical snapshot, then replays the complete
ordered suffix. It gets a new `index_epoch` and atomically swaps its published
pointer/watermark; it never changes canonical generation history. Old index
cursors are invalidated. Index-free exact results use null index generation/epoch.
A derivative cannot claim a generation later than its canonical snapshot. Crash
and concurrency tests must cover out-of-order worker completion, a paused earlier
transaction, replay duplicates, restore and rebuild publication.

## Query semantics

Exact retrieval and lexical retrieval require no model or embedding. `compiled_only`
is an independent filter usable with exact/lexical/semantic/hybrid. Query planning
applies namespace authorization, current lifecycle, confidentiality, freshness,
applicability and compiled filters before final ranking/limit. Authorized candidates
are hydrated from a coherent canonical snapshot. No total count or ranking statistic
from hidden data is returned.

`applicability_context` is explicit target information, never an access credential.
Missing required context yields unknown. Exact component versions/commits can be
compared directly; richer version ranges need a specified parser before schema
extension. Assumption satisfaction is caller-declared context and is shown as such,
not treated as verified observation. `current_only` excludes stale and unknown
freshness; `allow_stale` returns their flags so the agent can research again.

Freshness evaluation is deterministic under the versioned namespace freshness
policy, with this precedence:

1. Revoked/superseded heads, withdrawn evidence and their unsafe dependents are
   ineligible for normal results. `allow_stale` never bypasses this exclusion.
2. An expired `valid_until`, changed compiled input head or unresolved invalidated
   dependency makes otherwise eligible knowledge stale. A future `valid_from`
   makes applicability inapplicable. A direct disputed record retains its dispute
   flag; dispute alone is not silently converted to validation success.
3. Missing validation or an unresolved source-check requirement produces unknown.
   Mutable unversioned sources with no explicit review horizon remain unknown;
   a null expiry is not a promise of perpetual freshness.
4. Current means validated under recorded evidence and freshness policy, with
   admissible unchanged inputs and no expired required review horizon. Immutable
   pinned source versions/observations may have no expiry when their explicit
   applicability describes the observed environment. Current never means that an
   external website or upstream repository was just rechecked.

Return a bounded safe reason with each freshness/applicability result when the
response contract is extended for that metadata. A missing environment condition
produces unknown applicability, never automatic applicability or access authority.

Matching/ranking, returned digest and excerpt must identify the SAME immutable
revision. If an index scored r1 but the canonical eligible head is r2, do not
hydrate r2 under r1's score. Re-evaluate r2 within bounds or omit it and mark the
result incomplete for index lag. Consistency=indexed still does not authorize
returning an inactive or unauthorized historical revision. Canonical metadata
filtering after stale ranking is not a valid complete top-k implementation.

`consistency=current` must satisfy `minimum_generation` with canonical results or
wait only within the deadline. A lagging index cannot claim a complete current
answer. `indexed` may return an explicitly older index generation, but still
rechecks present authorization and eligibility before serialization. Index/corpus
lag, candidate/byte/item limits and deadlines produce `complete=false` with a
reason. A complete miss is exactly `complete=true` and empty hits. It never stands
for capability absence, access denial, corruption or exhausted budgets.

Pagination cursors are authenticated opaque tokens bound to normalized query,
namespace, principal, policy revision, snapshot/index generations, analyzer and
budget. Requests carry `cursor`; changed policy or expired snapshots reject the
cursor rather than silently skipping data. No cursor embeds source bodies or
unprotected private fields. A complete result has no continuation cursor.

The JSON envelope itself must fit `max_utf8_bytes`, measured after serialization.
Each hit includes IDs/digest, bounded excerpt and validation/freshness/applicability
metadata. Never cut UTF-8 inside a code point or output invalid JSON. If even the
minimum response cannot fit, return `ake.query.result_cannot_fit_byte_budget` instead of exceeding the
budget. Model-specific token budgets are an extension requiring exact tokenizer
identity; bytes are not falsely reported as tokens.

## Exchange, backup and migration

`knowledge_bundle` is a bounded, single-namespace, closed-graph content exchange:
evidence, immutable revisions, terminal withdrawals and exactly one latest head
per record at a snapshot generation. It contains no grants, credentials, endpoint
paths or trusted actor identities. All referenced revisions and evidence must be
present. Selective exports expand authorized closure or fail explicitly; they do
not leave hidden dangling identifiers. A graph exceeding the bounded exchange
format requires a future validated streaming/container version, not partial success.

Import validates the complete document in staging, authenticates destination
rights, maps into an explicitly chosen fresh namespace, checks every digest and
graph edge, and commits one visible transaction. Revisions are written parent
first, whatever order the bundle lists them in. Source namespace IDs are data,
not authority. Reusing an ID with different bytes is corruption/conflict. Existing
namespace merges require a separate reviewed conflict policy; the first runtime
supports fresh-destination import only. Do not import prototype JSONL as v1.

A content export is **not** a complete administrative backup. A consistent backup
also includes policy, audit, idempotency, schema and maintenance state under owner
control. Restore verifies manifest/digests/schema compatibility in staging and
switches only after validation while the instance is stopped or exclusively
controlled. Explicit destination selection, no symlink/reparse traversal, retained
old backup and rollback plan are required. Rebuild derived indexes from canonical
data and preserve generation semantics. Filesystem copying of a live database
without its backend-supported snapshot procedure is forbidden.

Migrations run only through explicit administration, with source-version checks,
backup, transactional or staged replacement, integrity checks and a recovery path.
Read-only operations do not initialize, repair, migrate or recreate missing stores.
