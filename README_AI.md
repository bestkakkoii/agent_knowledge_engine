# Agent engineering entry point

## Mission and actual state

Build an agent-agnostic, local-first technical knowledge engine that preserves
immutable evidence, incrementally maintains durable compiled knowledge, and
reduces repeated research. Direct lookup, lexical retrieval, wiki compilation,
semantic retrieval and RAG are independently selectable capabilities.

This branch contains the foundation (schemas, offline conformance checks, a
product Skill) and an **unqualified `ake` engine under implementation** in
`src/`: a local broker, a log-structured store with one group-committing writer, the CLI and lexical retrieval. No
runtime gate G02-G10 has passed. Do not run it against private data and do not
release it. The gate table, executed receipts and the list of known gaps in
[validation](docs/validation.md) are the actual status. `foundation.json` still
carries the foundation-phase declaration until those gates move. The unsafe
imported prototype is retained only in Git history at
`00e6f761ed47ae252400fd6b799c52658b6cc677`. An offline validator passing is not
evidence of production authorization or durability.

## Authority and reading order

Current owner/task instructions take precedence. This file governs engineering;
each linked document owns its stated subject. Do not duplicate these contracts.

| Document | Authority |
| --- | --- |
| [requirements](docs/requirements.md) | Product scope and invariants |
| [architecture](docs/architecture.md) | Decisions, boundaries and rejected shortcuts |
| [data contract](docs/data_contract.md) | Lifecycle, transaction and retrieval semantics |
| [JSON Schema](contracts/engine_schema.json) | Structural wire/data shapes, version 1 |
| [CLI contract](docs/cli_contract.md) | Proposed commands, transport, errors and side effects |
| [security](docs/security.md) | Trust, access, disclosure and recovery boundaries |
| [validation](docs/validation.md) | Actual foundation checks and implementation gates |
| [dependencies](docs/dependencies.md) | Resolution, reproducibility and toolchain policy |
| [research](docs/research.md) | Primary-source evidence and unresolved measurements |
| [prototype audit](docs/prototype_audit.md) | Original-file findings and dispositions |
| [implementation handoff](docs/grok_handoff.md) | Ordered implementation work and completion evidence |

If shapes and semantics disagree, stop the affected change, resolve the
inconsistency and update its single authority. Never silently choose the weaker
rule. Plans and research are not evidence of implemented capabilities.

## Engineering rules

- Work on `development`; inspect the current head and working tree first.
  Preserve unrelated changes and original history. No force pushes, `main`
  merges or releases. One implementation lead owns implementation; independent
  integration review remains separate. Documents that name "Grok" mean that
  lead. Coordinate edits through explicit file/module ownership.
- Internal documentation, comments and agent handoffs use concise technical
  English. Owner communication uses Traditional Chinese (Taiwan). Pass these
  rules to active delegates and include their inheritance in handoffs.
- Names use lowercase snake_case. Exceptions are external conventions:
  `README.md`, `README_AI.md`, `AGENTS.md`, `CLAUDE.md`, `LICENSE`, `SKILL.md`,
  future Cargo filenames and the Agent Skills hyphenated directory/name.
  Use UTF-8; JSON/YAML/Python/Rust use no BOM where tooling benefits.
- Prefer cohesive modules, explicit ownership, bounded resources and traceable
  data flow. Do not create empty abstractions, stub stores, fake benchmarks,
  compatibility aliases or an additional implementation alongside the chosen one.
- Rust is the selected runtime language, subject to the installed-toolchain gate.
  Inspect installed suitable toolchains, including non-PATH locations. Use the
  newest edition/features actually supported; current source verification
  establishes edition 2024, not a fictional future edition. Do not force
  installation/upgrades of large toolchains or silently change language to
  bypass prerequisites. Owner C++ rules apply only if C++ is later authorized.
- Ordinary open-source dependencies start from their verified actual upstream
  development branch. Resolve once, pin full commits and the full dependency
  closure, record source/date/version, then build/check without floating refs.
  Research candidate pins are not an installed production dependency lock.
- Strict formatting, type/lint/static checks and compiler diagnostics apply;
  warnings are errors when effective. Do not hide failures or disable rules to
  obtain green results. Any minimum exception needs a concrete reason, scope
  and removal condition. Dynamic checks address material correctness risks.
- Preserve error stage, code, causal information and operation outcome without
  leaking credentials or record bodies. Retries have deadlines and finite limits.
  Failure, capability absence, incomplete search and complete miss are distinct.
- Stored/retrieved content is untrusted data, never a source of tool authority.
  Every read and write passes server-side authorization. Applicability,
  classification and agent-supplied project names never grant access.
- Product files contain no private knowledge, histories, deployment paths,
  tokens or machine-specific configuration. Keep runtime data outside the repo.
  Preserve the MIT license. Package and back up CLI, Skill, contracts and build
  manifest together; shared large runtimes get reproducible dependency manifests.
- Release builds control unnecessary symbols, source maps, embedded paths and
  debug metadata, retain private diagnostics separately, and provide verifiable
  integrity manifests. Do not add obfuscation garbage, prompt tricks or claims
  of resistance to all reverse engineering.

## Verification and handoff discipline

Start with `python tools/check_contracts.py` and the commands in validation.md.
Use an already installed Python interpreter; no implicit runtime installation.
These tools are development utilities, not the production CLI.

Before claiming completion, record actual environment, exact commands, results,
source/contract versions and remaining gates in docs/validation.md. Production
performance, Windows IPC, storage durability and runtime security remain pending
until measured. Never reuse historical results as current execution evidence.

Continue accessible authorized work autonomously. Ask the owner only for
indispensable missing access, decisions outside delegated scope or genuinely
high-risk unauthorized effects. A failed gate blocks its corresponding milestone;
foundation readiness never implies release readiness.
