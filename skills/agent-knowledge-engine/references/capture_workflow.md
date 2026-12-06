# Capture and maintenance workflow

These workflows require advertised runtime support. The foundation itself has
no store, ingestion, compilation, export, or backup capability.

## Capture a reusable result

1. Decide whether the finding will avoid future research, diagnose a recurring
   failure, preserve a decision rationale, or improve a reusable procedure.
   Skip routine transient output and information already adequately represented.
2. Retrieve the relevant existing concept or revision to detect duplication and
   conflict. A matching body alone does not imply identical permissions or meaning.
3. Establish the authorized namespace independently from applicability. The
   `private`, `restricted`, and `public` labels do not themselves grant access. When
   confidentiality is unclear, keep the material restricted or leave it unsaved
   with an explicit reason if no restricted destination is available.
4. Preserve the source artifact or supported evidence representation, its origin,
   capture time, evidence identity and SHA-256 digest, exact relevant location, and software
   version/commit or measured environment. Do not claim a source was retained
   when only its URL was recorded. Keep restricted locators restricted too.
5. Record the conclusion and validation level: `unverified`, `source_checked`, or
   `reproduced`. Record actual method and time for checked/reproduced results. For a failure, include the
   conditions, attempted action, observed result, original diagnostic, recovery,
   and uncertainty about causality. One failed attempt does not establish that
   every version or configuration fails.
6. Submit only a valid operation supported by the installed contract. Keep input
   content out of shell history where possible, use the intended idempotency key,
   and supply the required expected revision. Confirm the committed receipt.

## Compile durable knowledge

- Identify the exact immutable inputs and relevant existing compiled revisions.
  Produce a proposal that states supported claims, provenance, applicability,
  conflicts, and changes to related concepts. A summary with no maintained
  relationships is insufficient for a multi-page compilation job.
- Maintain useful cross-references, not a complete graph of every word overlap.
  Preserve a contradiction unless evidence actually resolves it. Recency alone
  does not decide truth, and a source's revocation can invalidate dependents.
- Validate the entire proposed update, permissions, provenance links, and input
  revision preconditions before publication. Publish all required page revisions
  and relationships atomically through the runtime. If any input changed, refresh
  the affected proposal; do not partially apply it by hand.
- Keep the compiled result durable and independently retrievable. Reading it on
  the next task must not require rerunning the model. A compiler identity or model
  version records provenance; it is not evidence of correctness.

## Correct, supersede, or revoke

Append a new immutable revision for corrected content. Use `superseded` when a
new supported result replaces an old one under identified conditions, preserving
its replacement reference. Use `revoked` for invalid knowledge with
its reason, without rewriting the raw historical evidence. Track `disputed`
separately from the `active`/`superseded`/`revoked` lifecycle. Check dependent
compiled results so invalidated inputs cannot quietly remain current.

An optimistic conflict is another agent's update, not permission to overwrite it.
Refresh the current revision and re-evaluate the proposed change. Preserve useful
history and receipts according to the runtime retention policy.

## Generalize safely

General applicability changes where knowledge is useful; authorization determines
who can see it. Removing a project name does not necessarily remove a source's
identity, secrets, or distinguishing facts. Keep a derivation restricted unless
the responsible authority permits declassification and the release process
checks both content and provenance. Prefer independently acquired public evidence
for a public result. Do not copy private observations into a shared namespace as
an automatic convenience.

## Maintain without inventing certainty

Run advertised deterministic integrity/lifecycle checks first. Missing evidence,
broken references, stale dependencies, and orphan concepts can be reported without
a model. Use semantic review only for questions that require judgment; retain its
findings as proposals until supported. Do not refresh a verification date or push
an expiry date forward without actually revalidating the underlying claim.

Import, export, backup, and restore require their own authorized runtime paths.
A readable source file is not permission to import its audience or trust labels;
a portable export is not proof of complete crash-consistent recovery. Verify the
matching backup receipt and restore procedure before relying on a backup.
