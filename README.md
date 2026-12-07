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

## Set up for development

```text
cargo build --release
ake --config <absolute path to config.json> store init
```

The configuration names the data directory, the pipe and the owner credential
file; `AKE_CONFIG` can hold its path. The broker starts on first use. To rank
by meaning as well, set `semantic_enabled` and `embedding_model`, the path of
the model's int8 table with its `tokenizer.json` beside it
([dependencies](docs/dependencies.md)).

Contributors and agents start at [README_AI.md](README_AI.md). MIT licensed.
