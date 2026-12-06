# agent_knowledge_engine

Public product. Do not commit deployment data, credentials, or machine paths.

## Contract

- `ake` is the stable CLI. Resolve it from `PATH`.
- `AKE_HOME` selects the data directory. When unset, the platform data directory is used.
- Raw evidence is immutable and addressed by the SHA-256 of its body.
- Facts are exact records. Lookup uses the concept key and does not scan tokens.
- Claims are compiled knowledge supplied by the caller. The CLI does not call a model.
- `--strategy semantic` is a deliberate miss until an embedding index exists.
- Project authorization is separate from where a record was created.
- Export JSONL is the portable backup. The `store.redb` file is not a public format.

## Concurrency

`ConcurrencyMode::MultiWriter` in redb 5. One write transaction at a time.
Do not describe this as multi-writer MVCC.

## Layout

- `src/lib.rs` store and governance operations
- `src/main.rs` CLI
- `skills/agent-knowledge-engine/SKILL.md` agent instructions
- `ARCHITECTURE.md` decisions and rejected engines
