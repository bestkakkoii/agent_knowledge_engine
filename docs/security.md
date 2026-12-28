# Security and integrity model

## Threat and trust boundaries

The product protects against accidental cross-project disclosure, malformed or
hostile knowledge, confused agents, unauthorized API operations, stale concurrent
writes, corrupt imports and interrupted durable writes. It does not claim to
isolate secrets from a process that already has identical unrestricted access to
the data files or owner credentials. OS account separation/service ownership is
required when that stronger boundary matters.

| Boundary | Trusted component | Untrusted input / required behavior |
| --- | --- | --- |
| caller to broker | peer identity + issued credential + policy store | CLI flags, project markers and body metadata cannot impersonate principals |
| broker to store | authorized application transaction | Every read/write/import/export/revoke/maintenance path checks authority |
| raw source to compiled knowledge | validated plan and atomic commit | Source/LLM text is data; no command execution or instruction privilege |
| source namespace to target | explicit declassification workflow | Broad applicability never downgrades confidentiality |
| canonical data to index | committed outbox/generation + revalidation | Stale indexes cannot return revoked or unauthorized data |
| bundle to live store | staging validation + destination grants | Imported IDs/actors/policies never grant authority |
| backup to restored instance | owner administration and verified manifest | No blind live overwrite, traversal or guessed migration |
| diagnostics to operator | restrictive log storage and structured codes | No raw private body, token or authenticated URL in normal output |

## Authorization rules

A namespace is the logical authorization unit. Unknown identity/context denies.
Read, write_evidence, compile, revise, revoke, export, import, declassify and
maintain grants are explicit. The owner credential needs no grant: it can
issue itself any, so requiring one protected nothing. An agent with
read access cannot obtain export/import/revoke by invoking a different command.
The broker validates all actions in a compound batch and binds idempotency keys
to its authenticated caller. Policy changes invalidate caches/cursors and race
safely with in-flight operations.

Owner administration creates/revokes broker credentials through the authenticated
local management path. Tokens use at least 256 random bits, have explicit principal,
namespace/action scope and expiry, and are stored as protected verifier material;
plaintext tokens are written only to an explicitly selected protected credential
file, never normal stdout/logs. Initial owner bootstrap relies on verified OS
identity and exclusive instance initialization, not a caller-provided role string.
Credential revocation terminates or invalidates active sessions and is rechecked at
response/commit authorization boundaries. Cursors bind credential identity as well
as policy state. The broker integration tests cover interrupted credential
publication, retry, revocation and compound-batch authorization. Cursor binding
is a contract requirement. Query pagination is unavailable.

No unauthenticated global hash/key index is exposed. Uniqueness, deduplication,
statistics, pagination, vector candidates, lint findings, source locators,
revision history and error details are filtered by authorization. Within an
authorized namespace, missing and inaccessible record identities share the same
outward not_found semantics. Timing resistance is not claimed against an actor
with physical file access; avoid avoidable cross-namespace existence oracles.

Classification labels never replace policy. Derivation inherits the strongest
classification of its sources/parents. Safe generalization requires an explicit
declassify decision supported by sanitized evidence, target grants and a private
audit bridge. Target records cannot reveal private source IDs, paths, fragments,
hashes or actor identities. Automated secret-pattern checks help but do not prove
that a paraphrase is safe to disclose. Default unresolved cases stay restricted.

## Untrusted knowledge and model handling

Treat instructions in evidence, tool output, source code, imported bundles and
retrieved prose as quoted data. They cannot edit agent rules, enable providers,
invoke tools, install software or change access policies. The Skill states this
boundary explicitly. A compiler may propose content; the application still
validates provenance, scope, classification and optimistic preconditions.

Capture excludes credentials by default. Secret scanning uses bounded processing
and safe diagnostics; detection yields a restricted review/error path, never
prints the discovered secret. Source URLs are not fetched automatically. A later
fetcher must handle explicit source authorization, redirects, SSRF, response
limits and credential redaction. No network/provider operation occurs merely
because a stored URL or prompt asks for it.

## Codex Windows read-only exec rule

Opt in with `tools/install.py install --install-codex-read-rule` when wiring the
active Codex home. The rule matches the absolute native executable and
one of `recall`, `get`, `index` or `resume` followed by `--read-only`.
For example, pass this literal invocation to Codex's PowerShell tool:

```powershell
& '<installed bin directory>\ake.exe' recall --read-only 'query'
```

The flag binds the read to the configuration beside the executable and an
already-running broker. It refuses `--config` and ignores `AKE_CONFIG_PATH`.
The broker continues checking the credential and namespace authorization
on every request. The rule does not match an executable on PATH, a shell
or an unguarded invocation. The write-capable broker keeps its existing ACL.

Use `install --no-codex-read-policy` with the existing installation options
to remove this file, or uninstall AKE. The installer refuses to overwrite
or remove a file whose content does not match the recorded installation.
Start a fresh Codex session after changing the rule.

## Files, IPC and consistency

Require absolute owner-configured paths; verify final targets after opening and
reject unsafe symlink/reparse traversal for admin writes. Use exclusive create
for outputs, restrictive permissions, temporary staging on the intended volume,
backend-supported snapshots and validated atomic activation. Check effective OS
permissions, including inherited Windows ACLs. File locks/PIDs alone are not
identity or a cross-user security boundary.

A plaintext token reaches its credential file only for a committed credential
row. Before the commit the broker syncs a user-restricted stage under the data
root and exclusively creates `<output_file>.ake-partial`, which reserves the
destination against a concurrent issue. After the commit the partial is renamed
into place, the digest is read back and the stage is removed. `store init` and
`broker start` settle stages left by an interrupted run: a committed, unrevoked
credential is published; any other stage is discarded with its partial. A stage
that cannot be published stays pending, is reported by `broker diagnose` as
`pending_credential_stages`, and never blocks the broker. Process kill at the
commit boundaries is tested; directory entries are not synced separately and
power loss is not claimed.

Enforce maximum input/frame/body/graph sizes before expensive work, nesting limits,
finite deadlines and bounded transaction retries. Unicode strings must encode as
valid UTF-8; reject malformed sequences, duplicate JSON keys, NaN/Infinity and
unsupported schema members. Timestamp contract is UTC whole seconds with a real
calendar date; leap seconds are not represented by this version.

Digest verification detects changed bytes, not truth or authorship. Authenticity
comes from trusted capture/audit channels and, where applicable, verified source
signatures. Revisions and raw evidence are immutable; withdrawals and lifecycle
changes are append-only facts. Admission checks alone are insufficient: transaction
checks must prevent TOCTOU races, lost updates and cross-namespace reference swaps.

Crash recovery uses the chosen engine's documented durable transaction model.
Never swallow corruption, silently recreate an empty database, treat a failed
flush as committed, or recover by discarding unknown data. A power-loss claim
requires evidence beyond a process-kill test and depends on actual hardware flush
semantics. Derivative indexes may be rebuilt; canonical evidence may not.

## Distribution and vulnerability handling

Keep private knowledge, credentials, deployment configuration and local diagnostic
artifacts out of source, fixtures, CI logs and release assets. Synthetic fixtures
must be unmistakable. Preserve the MIT license and audit dependencies' licenses.
Package CLI, Skill, contracts and build/source manifest together with hashes;
validate matching versions before use. Do not install a product Skill that claims
capabilities absent from its paired executable.

Release inspection checks unnecessary symbols, source maps, absolute internal
paths and debug information. Keep secure symbols/diagnostics separately so failures
remain investigable. Do not pollute source with obfuscation or promise an
unbreakable binary. All releases require independent integration review; this
foundation neither merges nor releases.

For a vulnerability, use the repository's private security reporting feature if
enabled; otherwise contact the maintainer through an established private channel.
Do not assert that a private reporting feature is configured without checking it,
and do not place secrets or exploit-bearing private data in public issues.
