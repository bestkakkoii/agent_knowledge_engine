# agent_knowledge_engine

Local-first knowledge engine for any compatible agent. It stores raw evidence,
exact facts, and compiled claims in one file. Retrieval is exact or lexical
unless a caller explicitly asks for a strategy this build does not provide.

## Install

Requires a Rust toolchain.

```bash
cargo install --path .
ake init
```

The store is created at `%LOCALAPPDATA%\agent_knowledge_engine` on Windows,
`$XDG_DATA_HOME/agent_knowledge_engine` or `~/.local/share/agent_knowledge_engine`
elsewhere. Set `AKE_HOME` to choose another directory. The program does not
read credentials and does not send knowledge to a network service.

## Use

```bash
ake ingest --kind evidence --body "Water boils at 100 C at sea level." --scope general
ake ingest --kind fact --key science.water.boil_c --body "100" --scope general
ake query --strategy exact --key science.water.boil_c
ake query --strategy lexical --text "water boils"
ake export --to backup.jsonl
ake import --from backup.jsonl
```

A project directory may contain `.ake/project.json` with `id` and `name`.
Records ingested with `--scope project` are visible only in that project.
A miss and a hidden record return the same empty result.

## Concurrency

Many processes may open one store. Readers do not block the writer. Only one
write transaction runs at a time. This build does not provide row-level
multi-writer MVCC. Measured on one Windows host on 2026-12-06, eight processes
writing short transactions through redb 5.0.1 finished near 214 transactions
per second, with the slowest commit near 130 ms.

## Status

Windows is the validated development platform. Continuous integration also
compiles and tests on Linux. Other operating systems are not claimed.

Semantic retrieval returns `SemanticUnavailable`. Add it only when lexical
retrieval is shown to be insufficient.
