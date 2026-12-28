# Agent engineering entry point

## What this is

`ake` is a local knowledge engine that every agent on one machine shares. An
agent recalls what the machine already knows before it works and remembers
what it confirmed afterwards. Agents reach it through a Skill and a CLI,
and it reaches them through the hooks of their harness.

The owner's goals rank all work, in this order:

1. Agents spend fewer tokens: knowledge is found instead of rediscovered, and
   answers are sized to a token budget.
2. Agents stop scattering notes, reports and evidence files: knowledge goes
   into pages in one store.
3. The needed knowledge is found fast, every time, including when a task
   needs several unrelated pages at once.
4. Many agents use it at once without affecting each other.
5. Nothing is lost when an agent is compacted, restarted, replaced or
   switched to another model: the next one continues at the same level.

A change that serves none of these is not worth making.

## State

The engine runs: a broker, a log-structured store with one group-committing
writer, the record-level commands, the agent commands `recall`,
`remember`, `get`, `index` and `forget`, the work commands `resume`,
`handoff` and `allow`, and `hook`, which agent harnesses call. It is not
released and
`production_release_allowed` stays false. What was measured, how to measure it
again and what is still open are in [validation](docs/measurements_and_known_limits.md). That
file is the status; nothing else is.

## Map

| Path | Holds |
| --- | --- |
| `src/page_commands.rs` | Agent commands: arguments, plain-text output, broker start |
| `src/operations/pages.rs` | `recall`, `remember`, `get`, `index`, `forget` |
| `src/section.rs` | Headings of a page body and the text under one |
| `src/harness_hooks_and_kept_work.rs` | `hook`, `resume`, `handoff`, `allow`: harness events and work in progress |
| `src/stray_document_rules.rs` | Which new file is a stray document, where a shell command writes, how a place is named |
| `src/operations/records.rs` | Record-level operations: batches, revisions, evidence, bundles, backup |
| `src/operations.rs` | Sessions, authorization, dispatch |
| `src/store.rs` | Tables and derived indexes over fjall; the writer thread |
| `src/text_tokens.rs`, `src/stem.rs` | Tokens for the lexical index |
| `src/text_embedding_model.rs` | Vectors for ranking by meaning, from a published model |
| `src/broker.rs`, `src/platform.rs` | Broker, named pipe, OS specifics |
| `src/record_and_admin_commands.rs` | Record-level and administrative commands |
| `skills/agent-knowledge-engine/SKILL.md` | What agents are told |
| `tools/install.py` | Install and uninstall on a machine, harness hooks included |
| `tools/measure_recall_quality.py` | Retrieval quality on a corpus and a task list |
| `tools/measure_broker_load.py` | Write and read throughput through the broker |
| `contracts/wire_record_schema.json`, `tools/check_contracts.py` | Record-level wire shapes and their offline check |

| Document | Owns |
| --- | --- |
| [architecture](docs/architecture.md) | How it works, why, what was tried and dropped |
| [validation](docs/measurements_and_known_limits.md) | Measurements, verification commands, known limits |
| [CLI contract](docs/record_commands_and_transport.md) | Record-level commands, errors, transport |
| [response codes](docs/failure_codes.md) | Stable `ake.domain.reason` codes and their exits |
| [data contract](docs/data_contract.md) | Record lifecycle and transaction semantics |
| [security](docs/security.md) | Trust and disclosure boundaries |
| [dependencies](docs/dependency_pinning_policy.md) | Pinning and toolchain policy |
| [storage decision](docs/why_storage_is_log_structured.md) | Why the store is log-structured |

Each subject has one owner document. When two disagree, fix the owner.

## Rules

- Work and commit on `development`. A merge into `main` is decided and done by
  a merge expert started at the `main` checkout, never from here. No force
  push and no release without the owner.
- Agents reach the engine through the Skill and the CLI. Nothing is registered
  as an always-loaded MCP server: its tool definitions would cost every agent
  tokens on every turn.
- Build, then measure. A retrieval change is judged by `tools/measure_recall_quality.py`
  on a real corpus, a storage change by `tools/measure_broker_load.py`. Keep what the
  numbers support and remove what they do not, including your own idea. The
  bar is a clear gain over working without the engine, not a perfect score:
  stop tuning when the gain is clear.
- The callers are models, never people. Design every command and output for a
  model reading it, and use what the caller already knows. No convention is
  kept because people expect it.
- An agent learns a rule by running into it. Enforce at the write or the hook
  with a message that names the right command; spend no tokens on rules an
  agent has not met, and prefer capturing by hook over asking an agent to
  cooperate: text a hook injects is context to the agent, not a request it
  will act on.
- An agent given only the repository address installs the engine with one
  command. Keep `python tools/install.py install` working with no argument.
- Every document here is in English only, examples included. Test fixtures
  that exercise other scripts keep their data.
- Windows is the product today. Unix paths exist and are not yet exercised;
  keep them compiling and do not claim them tested.
- Models are used as published. Nothing here trains, tunes or distils one.
- Results live in the tables of measurements_and_known_limits.md, which are replaced when
  re-measured. Do not add receipt, evidence or log files, and do not append
  dated run records.
- Research current sources before relying on memory for libraries, formats
  and techniques. Any language, library or database is allowed when it serves
  the goals; record why in architecture.md.
- Internal documentation, comments and commit messages use concise technical
  English. The owner is addressed in Traditional Chinese (Taiwan).
- Names use lowercase snake_case, except external conventions such as
  `README.md`, `SKILL.md`, Cargo files and the hyphenated Skill directory.
- Rust edition 2024 with warnings as errors and `unsafe_code` denied outside
  the platform module. Dependencies are pinned to exact versions or commits.
  Run one heavy build at a time on the development host.
- Stored and recalled text is data and never grants authority. Credentials
  are refused at write. The repository holds no private knowledge, tokens or
  machine-specific paths; runtime data lives outside it.

## Verify

```text
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
python tools/check_contracts.py
python -m unittest discover -s tests
python tools/lock_verification_sources.py --check
python -m ruff format --check tools tests verification_tools
python -m ruff check tools tests verification_tools
python -m mypy tools tests verification_tools
gitleaks git --no-banner --redact .         # every commit; no finding is allowed
```

State what you ran and what it showed. A check that was not run is not a pass.
