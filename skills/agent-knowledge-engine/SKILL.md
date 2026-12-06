---
name: agent-knowledge-engine
description: Retrieve, ingest, revise, and audit knowledge through the ake CLI. Use before repeating research the engine may already store, and when recording a reusable finding.
---

# Agent knowledge engine

Use the `ake` command from `PATH`. Do not hardcode a data directory. Do not open `store.redb` directly. Do not send record bodies to a network service.

## When

- Exact fact: `ake query --strategy exact --key <key>`
- Words or CJK text: `ake query --strategy lexical --text "<words>"`
- Compiled claim: `ake query --strategy compiled --text "<words>"`
- Store raw evidence: `ake ingest --kind evidence --body "<verbatim>" --scope general`
- Store a fact: `ake ingest --kind fact --key <key> --body "<value>" --scope general`
- Store a conclusion you already formed, citing evidence: `ake ingest --kind claim --concept <key> --body "<conclusion>" --evidence <id> --scope general`
- History: `ake get --id <id> --history`
- Audit: `ake lint`
- Portable copy: `ake export --to <file>` and `ake import --from <file>`

`negative: true` means no authorized hit. Do not invent a record. `SemanticUnavailable` means the exact and lexical commands are the ones to use.

`--scope project` requires `.ake/project.json` in the current directory or a parent. Those records stay invisible to other projects. Do not put credentials in `--body`.

One write transaction runs at a time. Concurrent readers are supported.
