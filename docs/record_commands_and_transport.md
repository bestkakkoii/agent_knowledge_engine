# CLI and local protocol contract

This document owns the record-level commands: the ones that take and return
contract JSON. Agents use the five page commands instead (`recall`, `remember`,
`get`, `index`, `forget`), which are described in the product Skill and in
`ake --help` and are built on the operations below. Known limits of individual
commands are listed in measurements_and_known_limits.md.

## Invocation and configuration

The target native executable is `ake`. No arguments prints help without opening a
store. `--help` and build-level `capabilities` have no configuration or filesystem
write side effects. Other operations require one absolute configuration path:
`--config`, then `AKE_CONFIG`, then `ake.config.json` beside the executable,
which the installer writes. An unset, unreadable, malformed or conflicting
configuration is an error, not a request to initialize storage.
There are no automatic cwd/parent-directory/project-marker or home fallbacks.

Configuration includes instance identity, absolute data root, local endpoint,
authentication source, policy location, size/deadline limits and explicitly
enabled optional capabilities. Optional `command` is how agents on this
machine run the engine, `ake` by default; messages to agents name it. Secrets are loaded from a protected credential
file or OS facility; no bearer token/body is required in command arguments.
Do not echo secret-bearing configuration. `--namespace` selects scope but grants
nothing. Unknown, duplicate, malformed and incompatible flags are rejected.

Mutation data is UTF-8 JSON from `--input <absolute_path>` or `--input -` (stdin).
Requests reject BOM, duplicate members, nonfinite numbers, invalid Unicode,
unknown fields, unsupported schema versions and bounded-depth/size violations.
No shell evaluation, arbitrary executable hook or automatic URL fetch is implied.
Output is one UTF-8 JSON object plus LF on stdout. Interactive progress goes to
stderr and updates in place; `--quiet` suppresses progress, never failure status.

## Target commands and authority

The table is the normative operation vocabulary. It is not an installation guide.
Each implementation must extend schemas for its operation-specific payloads and
receipts before exposing the capability. No permissive catch-all request object.

| Command | Inputs / required authority | Result and side effects |
| --- | --- | --- |
| `capabilities` | none | Build commit, contract version and compiled-in capability support; no store IO |
| `doctor` | config, authenticated connection | Read-only instance readiness, configured capabilities, policy and resource diagnostics; no repair/init |
| `credential issue` | verified owner administration, explicit scoped principal/actions/expiry and protected output file | Issue a credential atomically; never emit the plaintext token in normal JSON/logs |
| `credential revoke` | verified owner administration, credential ID | Revoke credential/session authority and invalidate bound cursors; auditable outcome |
| `namespace create` | owner administration, explicit namespace_policy | Create fresh namespace/epoch and initial grants atomically; no inferred project identity |
| `policy apply` | owner administration, namespace_policy, expected policy revision/epoch | Atomic grant replacement with next policy revision, audit and generation; invalidate affected sessions/cursors |
| `store init` | config, explicit owner administration and absolute empty target | Create instance, schema, owner credential/grants atomically; fail for existing/conflicting target |
| `serve start` | config, instance owner | Acquire exclusive instance ownership, validate schema, start local broker; no implicit migration |
| `serve status` | config, authenticated connection | State of broker; never starts it |
| `serve stop` | config, owner administration | Stop admission; bounded drain/cancel, durable close; no unauthenticated shutdown |
| `evidence put` | evidence payload, write_evidence grant | Immutable insert/dedup within namespace and durable receipt |
| `evidence withdraw` | evidence_withdrawal, revoke grant | Terminal withdrawal, dependent exclusion and queued maintenance |
| `record get` | namespace, exact key or record/revision ID, read grant | Current eligible record or not_found; explicit history mode requires authorized history access |
| `query` | query_request, read grant | query_result; no model/compilation unless explicitly selected capability requires it |
| `compile prepare` | source IDs/affected record set, read+compile grants | Durable plan manifest with exact read set, rules digest and expected heads; no automatic model invocation |
| `compile commit` | commit_batch, compile plus every affected mutation grant | Atomic revision set and commit_receipt; conflicts leave no partial pages |
| `record revise` | commit_batch for one record, revise grant | Same CAS/provenance rules as compilation, immutable new revision |
| `record revoke` | record/head/reason, revoke grant | Append revoked revision; invalidate all derived retrieval paths |
| `record generalize` | explicit source/target namespaces and sanitized proposal; declassify, source read/export, target write/import grants | New sanitized target evidence and revision plus restricted audit bridge; no leaked source IDs in target bundle |
| `operation get` | own idempotency key, matching namespace/principal/operation | Durable commit outcome or explicitly unknown/expired; never fabricate a success after timeout |
| `lint` | namespace, read+maintain grants | Bounded integrity/freshness/contradiction/duplicate/orphan report; no implicit changes |
| `maintain run` | namespace or `space`, maintain plus affected action grants; optional `expire_days` 1 to 3650 | Bounded explicit job processing, lease/retry diagnostics; semantic judgment remains evidence-backed. With `expire_days`, removes records not changed for that many days with their whole history (decisions kept) and older receipts, at most 2,000 records a run (`more`); a kept record keeps every revision; space `main` is refused |
| `bundle export` | namespace, explicit destination, export+read grants | Complete authorized knowledge_bundle from a snapshot; exclusive new output file by default |
| `bundle import` | knowledge_bundle, explicit fresh destination namespace, import grant | Validate/stage/remap/commit atomically; no privilege import |
| `backup create` | owner administration, explicit destination | Consistent full administrative backup and integrity manifest; distinct from content export |
| `backup restore` | owner administration, stopped/exclusive instance, verified backup, empty target | Stage, validate, atomically activate with recoverable prior state; no live overwrite |
| `schema migrate` | owner administration, explicit source/target versions and backup | Bounded staged/transactional migration with rollback/recovery evidence |
| `rag context` | query plus context budget, read grant, enabled capability | Cited untrusted context pack from requested retrieval strategies; no automatic generation |

These commands map to application operations with one shared authorization gate.
No export/import/revoke/maintenance shortcut accesses the store directly. A
multi-action commit needs the union of grants, not merely generic compile access.
The owner credential acts in every namespace without a grant; input JSON
cannot confer owner administration. Remote providers and generation are later explicit integrations, not
hidden behavior of `query` or `rag context`.

## Errors and exit status

Every answer is one response. Success is `{"ok":true,"trace_id","data"}`. Failure is
`{"ok":false,"trace_id","code","cause","op","detail","version"}`. `version` is the
AKE package version. `code` is `ake.domain.reason`
from [response codes](failure_codes.md). `cause` is root first. `trace_id` is 32
lowercase hex characters. `--trace-id` wins over `TRACE_ID`; a missing id is created,
and a malformed one is replaced and logged as `ake.trace.replaced`.

Engine commands always print that one JSON envelope on stdout. Agent commands print
plain text on success. Their failures go to stderr as `error code=<code> trace_id=<id> op=<op> version=<version>`,
then one `cause` line per entry, unless `--json` is set, in which case stdout is the envelope.
`ake hook` prints the same stderr lines and then exits 0, because a non-zero hook exit
stops the harness. A harness deny decision is the harness JSON on stdout, not an envelope.

`ake doctor` includes up to 32 background failure codes from the current broker.
Each entry has a count and first and latest occurrences with timestamps, operation
names, and trace IDs. The broker retains the most recently seen codes and stores
only those diagnostic fields.

| Exit | Class | Meaning |
| --- | --- | --- |
| 0 | success | Completed operation or explicitly marked partial query; a complete miss is also 0 |
| 1 | internal | Broken store invariant or an unexpected failure |
| 2 | usage | Invalid CLI, config, JSON or schema, before mutation |
| 3 | refused | The state or a rule refuses a valid request, including a strategy that is not enabled, a conflict, and a budget |
| 4 | not_found or denied | The code string tells these apart. A denial reveals no hidden object |
| 6 | unavailable | Broker, storage or timeout; a committed outcome may be unknown |

There is no exit 5. Partial query success includes `complete=false` and a precise reason;
scripts must check that field. Ctrl+C cancels safely and never acknowledges an uncommitted
write; the process uses the platform's conventional interruption exit. Stdout carries no
stack trace, credential or secret. The detail text is the one line an agent can act on.

## Local IPC

Windows uses a local-only named pipe restricted to the intended OS identity and
explicit credentials; reject remote pipe clients. Unix-like systems use a Unix
domain socket in an owner-controlled directory with restricted permissions and
peer-credential checks. The Unix implementation is present in source. The
[repository workflow](../.github/workflows/ci.yml) runs the Rust build and engine
tests on Windows only. Paths are explicit. Do not expose an unauthenticated TCP
fallback when a pipe is unavailable.

Each frame is an unsigned 32-bit big-endian length followed by that many UTF-8
JSON bytes, maximum 8 MiB and depth 64. Parse no more than one framed request's
bound before dispatch. A connection handshake fixes protocol version 1 and
instance identity; unsupported versions fail without downgrade. Requests carry a
trace id, operation and schema-validated payload. Authentication binds
the connection before requests; caller-selected principal IDs are not accepted.
The broker allows ten seconds from connection to read an authentication frame.
After authentication, the ten-second deadline starts with the first byte of
each frame. Authenticated connections may stay idle between frames. On timeout,
the broker sends `ake.broker.frame_read_timeout` if the transport can accept
the reply and closes the connection.

Each response frame has a ten-second write deadline. On timeout, the broker
closes the connection and logs `ake.broker.frame_write_timeout` with the
response trace ID and I/O cause. The client sees a closed connection, possibly
after receiving part of the frame. A read-timeout reply is best effort and
does not wait for the client to drain the transport.

Use bounded in-flight requests, per-principal admission, monotonic deadlines and
cancellation. Recover partial writes as uncommitted transactions; a disconnected
client can inspect an idempotent receipt. A final authorization/eligibility check
linearizes each response. All request/response transport-envelope schemas and
pipe ACL behavior are implementation gates before any runtime capability is true.

## Output budgets and discovery

Default query budget: 20 results, 32 KiB serialized output, 2-second deadline.
Hard limits in the schema are 100 results, 256 KiB and 30 seconds. The backend
admission deadline includes queue time. Operators may lower defaults, not exceed
schema maxima without a version change. Excerpts are bounded and never grant
permission to fetch a hidden full record. Byte counts are not token estimates.

Build-level capabilities report compiled-in support only: `available=true` does
not assert that a store/provider is configured or ready. The authenticated
read-only `doctor` reports instance readiness and configured capability reasons.
Do not open private configuration from build-level capabilities.

Capabilities distinguish compiled retrieval from lexical/semantic strategies,
content exchange from administrative backup, and optional embeddings from core
access. Every unavailable capability has a reason. Capabilities must be tested
against real commands, build identity and packaged Skill before release.
