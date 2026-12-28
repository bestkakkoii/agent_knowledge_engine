# agent_knowledge_engine

`ake` is the shared memory of every AI agent on one machine, whatever its
harness or model. Every reader of this repository is an agent.

**Status: working, not released.** Measurements and known limits are in
[validation](docs/measurements_and_known_limits.md).

## Install

You were given this repository and nothing else: run this from its root.

```text
python tools/install.py install
```

It needs Python 3.13 or later and, when `target/release/ake` is not built,
a Rust toolchain (`cargo`). It builds the executable, creates the store,
fetches the embedding model and checks its hash, places the Skill, adds hook
entries to each agent harness it finds (Claude Code, Codex, Grok), turns
off Grok's own memory, which no other harness reads (`--keep-grok-memory`
leaves it on; a memory setting already in Grok's `config.toml` is kept), and
ends by asking the installed copy a question. Read its last lines: they say where
everything went, whether `ake` is on PATH, and which harness still needs its
hooks trusted. Running it again updates everything and keeps the store.
`--launcher-dir` places launchers that put `ake` on PATH without a second copy of
the executable; without it, agents are told the executable's full path.

```text
python tools/install.py install --data-root <absolute directory> --launcher-dir <directory on PATH>
python tools/install.py install --harness none        # no hooks, no Skill
python tools/install.py uninstall [--delete-data]     # removes what was placed, its hook entries and settings
```

## What it does for an agent

Nothing has to be read first. The engine acts where an agent runs into it:

| When | What happens |
| --- | --- |
| The user sends a prompt | The pages that may bear on it are named in one line: `key — title`. No match, no line. |
| An agent creates `NOTES.md`, `report.md`, `findings.json` and the like | The write is refused with the command that stores the content instead. |
| An agent writes or edits a file in its harness's private memory | Once the tool has run, the file becomes a page every other agent can recall. |
| A context is compacted, a session ends, another agent or model takes over | What the user said, the compaction summary and the last reply are already kept; the next session in that directory starts with them. |

```text
ake recall "deploy to Vercel from CI with an access token" "reduce cold start"
ake remember ops.vercel.ci-token --kind procedure --alias "CI deploy token" < page.md
ake get ops.vercel.ci-token
ake index ops.
ake forget ops.vercel.ci-token --reason "token flow replaced"
ake resume
```

- `recall` takes the questions of a task and returns the pages that answer
  them within a token budget: short pages whole, long pages by their most
  relevant paragraphs, and the pages they depend on.
- `remember` writes a page under a key. The engine keeps every revision and
  fills in all bookkeeping.
- `index` lists the store as a table of contents that folds to fit a budget.
- `resume` prints the work kept for the current directory's repository.

The bundled [Skill](skills/agent-knowledge-engine/SKILL.md) says how to ask
and write well. There is no MCP server to load: the Skill costs one
description line until it is used, and the hooks cost nothing until they
have something to say.

## How it is built

A broker process owns a log-structured store ([fjall](https://github.com/fjall-rs/fjall))
and serves any number of agents over a local named pipe. All writes go through
one thread that commits them in groups, so writers never conflict and readers
never wait. Each question is ranked by its words (BM25 over stemmed English
and CJK n-grams) and, when a model is configured, by its meaning (a published
multilingual static embedding, read as a table with no inference runtime), so
a question in other words or another language still finds its page. See
[architecture](docs/architecture.md).

To change the engine, start at [README_AI.md](README_AI.md). MIT licensed.
