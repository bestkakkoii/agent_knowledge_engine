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
   dropped, and its terms are weighted by inverse document frequency,
   normalized so every question weighs the same.
3. **Ranking.** BM25 (k1 1.2, b 0.75) per question.
4. **Selection.** A question that names a page key gets that page. Then the
   questions take turns, each taking its best page not yet taken, until the
   page limit. A task stated as several questions therefore gets a page for
   each.
5. **Links.** Pages a selected page `depends_on`, and pages that `supersede`
   it, are added after it.
6. **Budget.** Every page gets what it needs up to a common level: short
   pages are shown whole and long ones share the rest. A long page is shown by
   the paragraphs that match the questions best. A page that would get under
   100 tokens is named instead of shown, as are the next best matches.

On 287 real documents and 35 tasks that each need two or three of them, this
returns every needed page for 89% of tasks stated as separate questions and
66% stated as one sentence.

## Tried and dropped

- **Coverage discount.** Discounting query terms already covered by a selected
  page, to spread picks over subjects, scored below plain ranking on the real
  corpus (74% against 83% at the time). Turn-taking between explicit questions
  does the job, and the calling agent is the right place to split a task.
- **Indexing both a word and its stem.** Worse than the stem alone.
- **Page-oriented stores.** See Storage.
- **Hashed TF-IDF vectors** (`semantic`, `hybrid` in the record-level `query`).
  They are lexical statistics, not meaning, and recall does not use them.

## Next levers, by evidence

The remaining misses in the evaluation are vocabulary mismatches: a question
in one language about a page in another, or a paraphrase that shares no word
with the page. In order of cost:

1. Aliases written by the remembering agent, which the Skill asks for.
2. A multilingual embedding index queried next to BM25. Worth building only if
   it raises the measured rate; candidates and their size are to be researched
   from current sources.
3. Hooks in each agent harness that redirect stray report files into pages,
   and a sweep that ingests the ones already on disk. The engine cannot stop
   another process from writing a file; the Skill only asks.

## Boundaries

Stored text is data. It never grants authority to the agent that reads it.
Text shaped like a credential is refused at write. The owner credential acts
in every space; other credentials need a grant in the space's policy
([security](security.md)).
