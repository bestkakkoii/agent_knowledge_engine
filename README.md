# agent_knowledge_engine

`ake` is a shared memory for the AI agents on one machine. An agent asks it
what is already known before starting a task and writes down what it confirmed
when the task is done, so the next agent does not rediscover it and does not
leave notes scattered across the disk.

**Status: working, not released.** Measurements and open gaps are in
[validation](docs/validation.md).

## What an agent does

```text
ake recall "deploy to Vercel from CI with an access token" "reduce cold start"
ake remember ops.vercel.ci-token --kind procedure --alias "部署權杖" < page.md
ake get ops.vercel.ci-token
ake index ops.
ake forget ops.vercel.ci-token --reason "token flow replaced"
```

- `recall` takes the questions of a task and returns the pages that answer
  them within a token budget: short pages whole, long pages by their most
  relevant paragraphs, and the pages they depend on.
- `remember` writes a page under a key. The engine keeps every revision and
  fills in all bookkeeping.
- `index` lists the store as a table of contents that folds to fit a budget.

Agents learn this from the bundled
[Skill](skills/agent-knowledge-engine/SKILL.md). There is no MCP server to
load: the Skill costs one description line until it is used.

## How it is built

A broker process owns a log-structured store ([fjall](https://github.com/fjall-rs/fjall))
and serves any number of agents over a local named pipe. All writes go through
one thread that commits them in groups, so writers never conflict and readers
never wait. Each question is ranked by its words (BM25 over stemmed English
and CJK n-grams) and, when a model is configured, by its meaning (a published
multilingual static embedding, read as a table with no inference runtime), so
a question in other words or another language still finds its page. See
[architecture](docs/architecture.md).

## Install

```text
cargo build --release
python tools/install.py install --root <absolute directory> \
    --binary target/release/ake --skill-root <directory of agent Skills>
```

This places the executable with its configuration beside it, creates the
store, fetches the embedding model and checks its hash, places the Skill, and
ends by asking the installed copy a question. The executable finds its
configuration from any process, so nothing is added to the environment; the
installer says whether `ake` on PATH is the installed one. Running it again
updates everything and keeps the store. `--model none` ranks by words only.

```text
python tools/install.py uninstall --root <absolute directory> [--delete-data]
```

removes what was placed and keeps the store unless told otherwise.

Contributors and agents start at [README_AI.md](README_AI.md). MIT licensed.
