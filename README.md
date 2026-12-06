# agent_knowledge_engine

A local-first, agent-agnostic knowledge engine foundation for durable technical
knowledge, verified experience and incremental LLM Wiki maintenance.

**Status: foundation for implementation, not an installable knowledge engine.**
The previous prototype was retired after a full audit found authorization,
provenance and integrity defects. Its source remains in Git history. There is
currently no production `ake` executable, storage backend or embedding service.

## Intended behavior

- Preserve immutable raw evidence and explicit provenance.
- Compile discoveries into durable, revised knowledge that future queries reuse.
- Keep access authorization separate from where knowledge is applicable.
- Support independent exact, lexical, compiled and optional semantic/RAG paths.
- Handle contradictions, stale evidence, withdrawals and supersession explicitly.
- Bound output, indexing work and concurrent operations for many independent agents.
- Integrate through a native CLI and portable Skill, without a required MCP server,
  proprietary agent API, GUI, embedding model or remote model provider.

## What exists

The repository contains a strict JSON Schema, a synthetic portable bundle,
executable offline integrity checks, adversarial conformance tests, current
primary-source research, a complete prototype audit, security and CLI contracts,
quality configuration and an implementation-ready Grok handoff.

With the documented verification dependencies available:

```text
python tools/check_contracts.py
python -m unittest discover -s tests -v
python tools/resolve_sources.py --check
```

These commands validate the foundation. They do not create a knowledge store or
prove that a production storage implementation works. Dependency setup and exact
verification status are recorded in [validation](docs/validation.md).

## Start here

Agents and contributors: [README_AI.md](README_AI.md).
Implementation owner: [Grok handoff](docs/grok_handoff.md).
Architecture and storage decision gates: [architecture](docs/architecture.md).
The bundled [Skill](skills/agent-knowledge-engine/SKILL.md) is explicitly gated
on a future verified runtime; it does not advertise nonexistent commands.

The product is intended for public distribution. Repository visibility is an
owner deployment decision and is not changed by this foundation. MIT licensed.
