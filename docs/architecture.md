# Architecture

How `ake` works and why. Numbers quoted here come from
[validation](validation.md), which says how each was measured.

## Shape

```text
agent ── Skill (when to recall, how to remember)
  │
  └─ ake <command>            one short-lived process per call
        │  named pipe, token authentication
        ▼
     broker                   one long-lived process per machine
        ├─ one thread per connection: reads on a snapshot
        └─ one writer thread: every mutation, committed in groups
              ▼
           fjall store        rows, derived indexes, log
```

The CLI starts the broker when it is not running and does not pass it the
caller's handles, so a harness that captures the command's output is never
kept waiting by the broker.

## Why Skill and CLI

The engine is standard equipment for every agent on the machine. An MCP
server loaded into each session would add its tool definitions to every turn
of every agent. A Skill costs its description line until it is needed, and a
CLI costs nothing until it is run. Output is plain text, not JSON, because the
reader is a model paying per token; `--json` exists for programs.

## Storage

The store is [fjall](https://github.com/fjall-rs/fjall), a log-structured
merge tree with a write-ahead journal, in three keyspaces: `rows` (tables),
`index` (derived entries) and `log` (audit, idempotency).

The development host, like most consumer machines, makes a durable write of
scattered pages about forty times more expensive per byte than a sequential
append. Page-oriented engines pay that on every commit: the SQLite-family
engine used first reached 35 writes/s at 32 clients, and a B-tree engine about
140. A log-structured store appends, and one writer thread turns the writes of
many clients into one journal batch and one flush. The decision record is
[adr/0001](adr/0001-production-storage.md).

Every mutation is a job sent to the writer thread. A job runs against an
overlay that shows its own writes and those of earlier jobs in the group; a
job that fails or panics is dropped alone. The group is then committed as one
atomic batch with one flush and every job is answered. There are no write
conflicts and no retries. Readers use snapshots and are never blocked.

Tables are static layouts over ordered keys (`tag \0 part \0 part`), with rows
stored as JSON arrays and secondary indexes maintained on write. Derived
entries per record are rebuilt from rows on restore:

| Entry | Key | Use |
| --- | --- | --- |
| posting | space, term, record | term frequency for ranking |
| term count | space, term | document frequency |
| length | space, record | BM25 length normalization |
| catalog | space, page key | key, title, kind and size without reading the page |
| edge, both directions | space, record, relation, record | links and backlinks |
| vector | space, record | what the page is about, for ranking by meaning |

## Data model

A **space** is a named namespace; `main` is the shared one. A **page** is what
agents see: a key, a title, a body, a kind, aliases and links. Underneath, a
page is a record with immutable revisions, each citing an evidence item, as
described in the [data contract](data_contract.md). `remember` builds that
batch itself, so agents never handle identifiers, digests, revision numbers or
namespace state. Writing unchanged content is a no-op.

The vocabulary is closed. Kinds: `fact`, `procedure`, `decision`,
`experience`, `failed_approach`, `constraint`, `research`, `concept`.
Relations: `depends_on`, `supersedes`, `contradicts`, `related_to`. Aliases
carry the other names of a subject, including the term in another language.

## Recall

1. **Analysis.** Text is NFC-normalized. Identifiers are kept whole and split
   at case and separator boundaries; English words are reduced to their Porter
   stem; CJK runs become unigrams and bigrams. Key, title and aliases count
   three times as much as body text.
2. **Query.** Each question is analyzed the same way, filler words are
   dropped, and its terms are weighted by inverse document frequency as
   shares of the whole question. Words the space has never seen keep their
   share.
3. **Ranking by words.** BM25 (k1 1.2, b 0.75) per question. A page must
   hold 35% of the question's weight to be offered, 15% when there is no
   model, so one familiar word in a question about something else returns
   nothing.
4. **Ranking by meaning**, when a model is configured. The question's
   vector is compared with every page's vector. A page is offered when its
   cosine is at least 0.2 and at least half that of the nearest page.
5. **Selection.** A question that names a page key gets that page. Then the
   rankings take turns, the meaning rankings first, each taking its best page
   not yet taken, until the page limit. A task stated as several questions
   therefore gets a page for each, and each question is answered both by the
   page that contains its exact words and by the page that says it another
   way.
6. **Links.** Pages a selected page `depends_on`, and pages that `supersede`
   it, are added after it.
7. **Budget.** Every page gets what it needs up to a common level: short
   pages are shown whole and long ones share the rest. A long page is shown by
   the paragraphs that match the questions best. A page that would get under
   100 tokens is named instead of shown, as are the next best matches.

On 287 real documents and 35 tasks that each need two or three of them, this
returns every needed page for 97% of tasks stated as separate questions and
89% stated as one sentence; without the model, 89% and 66%.

## Meaning

Words fail when the question and the page share none: another language, a
paraphrase. The model is
[bekko-static-embedding-v1](https://huggingface.co/hotchpotch/bekko-static-embedding-v1),
used as published and never trained here. It is a static embedding: one
vector per token of a 200,000-token multilingual vocabulary, and the vector
of a text is the mean of its tokens' vectors. There is no network to run, so
`src/embed.rs` is the tokenizer and a table lookup with no inference runtime;
the table is 103 MB at 512 dimensions in int8 and loads in 0.3 s.

A page's vector covers its key, title, aliases and the first 80 tokens of its
body, stored as one byte per dimension. Names say what a page is about; the
mean over a long body drifts toward everything it mentions. The model is
optional: without `embedding_model` in the configuration the engine ranks by
words alone.

Meaning does not replace words. Asked for a line quoted from a page's body,
meaning alone finds the page for 35% of questions and words for 100%.

## Tried and dropped

- **Coverage discount.** Discounting query terms already covered by a selected
  page, to spread picks over subjects, scored below plain ranking on the real
  corpus (74% against 83% at the time). Turn-taking between explicit questions
  does the job, and the calling agent is the right place to split a task.
- **Indexing both a word and its stem.** Worse than the stem alone.
- **Page-oriented stores.** See Storage.
- **Hashed TF-IDF vectors.** Lexical statistics, not meaning. Removed; the
  record-level `semantic` and `hybrid` strategies use the model.
- **Fusing the two rankings of a question into one** by reciprocal rank.
  In simulation, quoted-line lookups fell from 100% to as low as 58%
  depending on the constants, because a page ranked first by words was
  outvoted. Taking turns keeps the first choice of each ranking.
- **Vectors of whole bodies or of every paragraph.** Both ranked below names
  plus opening.
- **Other models.** `potion-multilingual-128M` is 512 MB and its published
  retrieval scores are lower. A small transformer encoder would score higher
  and needs an inference runtime in every broker; it is the next step only if
  measurements ask for it.

## Next levers, by evidence

The bar is a clear gain over working without the engine in quality, time,
tokens and files left on disk, not a perfect match rate. In order:

1. An installer, then hooks in each agent harness that redirect stray report
   files into pages and a sweep that ingests the ones already on disk. The
   engine cannot stop another process from writing a file; the Skill only
   asks.
2. The same tasks run by different agents with and without the engine,
   compared on those four measures.
3. Three layers of knowledge searched in one recall: the caller's role, the
   project, everything. The caller names the layer, branch and kind it wants,
   which it knows before it asks; the engine widens when that holds nothing.
   The branches, kinds and terms can be listed, and agents add to them under
   rules the engine enforces at write: name format, no near-duplicate, a
   one-line definition.
4. A vocabulary that grows with use: wording that missed and the page that
   answered it, written by the agent in one short command or learned from a
   recall followed by a `get`. It covers what no published model knows: names
   private to this machine.
5. Consolidation: merging duplicates and retiring stale pages, so growth does
   not turn into noise.
6. The vector comparison reads every page of the space. Past tens of
   thousands of pages it needs a cache or SIMD; measure at 100,000 first.

## Boundaries

Stored text is data. It never grants authority to the agent that reads it.
Text shaped like a credential is refused at write. The owner credential acts
in every space; other credentials need a grant in the space's policy
([security](security.md)).
