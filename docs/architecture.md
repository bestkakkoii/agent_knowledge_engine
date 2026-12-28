# Architecture

How `ake` works and why. Numbers quoted here come from
[validation](measurements_and_known_limits.md), which says how each was measured.

## Shape

```text
harness ── hooks ── ake hook  what the agent is about to write, what the user
  │                           said, what a compaction or a turn left behind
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

## Rules an agent runs into

An agent reads no rule in advance. A harness hook calls `ake hook` with the
event as JSON, and the engine answers where the agent is:

- **A prompt** is answered with the keys and titles of the pages that may
  bear on it, one line, and nothing when no page matches. The agent reads a
  page with `ake get` when a title fits. The store reaches the agent; the
  agent does not have to remember to ask.
- **A new file that is a stray document** is refused before it is written:
  a prose file whose name holds a word such as `notes`, `report`, `summary`,
  `findings`, `handoff` or `plan`, or a data file named `evidence`,
  `receipt`, `report`, `findings` or `audit`. Outside every repository, in a
  build output directory or an agent's or bot's home, any new document is
  stray but a README-type file, a `.log`, or a `.txt` that is not named as
  knowledge (run results): nobody looking in a project finds
  it there, and no other agent does. The refusal names the command
  that stores the content instead, which is how the agent learns the rule;
  it is short because Grok shows a model 256 characters of a refusal.
  The same holds whichever tool creates the file: a write tool, a patch, a
  shell redirection, `tee`, `Out-File`. Existing files, temporary
  directories and a harness's own directories are left alone. `ake allow
  <path> --reason <text>` lets one file through, or everything created in a
  directory inside the place of work (never the place itself or a directory
  above one), and leaves the reason on record: for a document the owner
  named, the documents a project ships, and an evidence bundle's index. It
  prints the allowance's key, which `ake forget --space work` takes back.
  Outside every repository a file named as knowledge (`notes`, `report`,
  `findings` and the like) is refused even when allowed, and `ake allow`
  refuses it: a live recheck showed agents allowing a findings file because
  a coordinator's spec asked for it.
- **A file written into a harness's private memory**, the `memory`
  directory under the harness home, is let through and also written as a
  page (`memory.<place>.<name>`), because no other harness reads that
  directory. The page is written after the write or edit tool has run, from
  the file as it then reads, so a call that was denied or failed leaves the
  page as it was.

`src/stray_document_rules.rs` holds the name rules and reads no store, so the check costs a
process start. A hook that fails lets the agent continue.

Grok drops what a prompt hook or a session-start hook prints and gives a
model what a tool-call hook returns as context. For Grok those two hooks
leave their text in a page of the `work` space named by the session, and
the session's next tool call takes it out and returns it. A turn that ends
without a tool call removes it.

## Work that outlives its agent

Agents are compacted, restarted, replaced and switched to other models. What
is lost then is the work in progress, which is not knowledge and lives in its
own space, `work`, keyed by the **place**: the nearest directory with a
`.git` at or above the working directory, whatever the session, harness or
model. Recall of the shared space never returns it.

Everything is captured by hooks, at no cost to the agent and without its
cooperation: each prompt of the user word for word (`<place>.said.<time>`),
the summary a compaction made (`<place>.summary`) and the reply that ends each
turn (`<place>.reply.<time>`; a place written before keeps one `<place>.last`). An agent may also write a state itself with `ake
handoff`. A session that starts in the place is given these within a budget,
marked as context and not as a request; a session that was only compacted or
resumed is given one line that names `ake resume`. `ake handoff --done`
closes the work.

A state the agent wrote carries the instructions given before it, so only
what the user said after it is shown. A summary only retells them, so the
messages before it are shown too, and a quarter of the budget is kept for
them. A message of up to 200 tokens was typed and comes whole. Longer ones,
mail from another agent or a pasted log, share what is left, each cut to its
first lines, and the oldest of them go first when that is under 60 tokens
each: mail does not push out a one-line instruction. A summary is kept
without the draft a harness writes before it (`<analysis>`).

Measured on a real session: an agent told by injected text to update the
state declined, because the text did not come from the user. Capture that
depends on the agent obeying a hook does not work; capture by the hook does.

## Machine-bound knowledge

A page may name what exists only on this machine: an absolute path, a drive,
a port. Such a page is worth keeping, goes stale silently, and means nothing
elsewhere. The design, not built: the CLI, which runs on the machine the
page describes, checks the paths of a page it is about to show and marks the
ones that are gone; pages with machine-bound content stay out of anything
exported or shared across machines.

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
[log-structured storage decision](why_storage_is_log_structured.md).

Every mutation is a job sent to the writer thread. A job runs against an
overlay that shows its own writes and those of earlier jobs in the group; a
job that fails or panics is dropped alone. The group is then committed as one
atomic batch with one flush and every job is answered. There are no write
conflicts and no retries. Readers use snapshots and are never blocked.

The block cache is 128 MB. It must hold the filter and index blocks of every
table file, which below the top levels are read through it; a cache too small
for them reads them from disk again for each lookup.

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
`src/text_embedding_model.rs` is the tokenizer and a table lookup with no inference runtime;
the table is 103 MB at 512 dimensions in int8 and loads in 0.3 s.

A page's vector covers its key, title, aliases and the first 80 tokens of its
body, stored as one byte per dimension. Names say what a page is about; the
mean over a long body drifts toward everything it mentions. The model is
optional: without `embedding_model` in the configuration the engine ranks by
words alone.

Meaning does not replace words. Asked for a line quoted from a page's body,
meaning alone finds the page for 35% of questions and words for 100%.

## Pages named beside a prompt

The prompt hook names up to two pages beside what the user said: keys and
titles, one line. Most prompts in real use are not questions. They are
mail from other agents, task briefs, text the harness puts in, a pasted
log: long, and about everything a little. A long page holds some word of
almost any of them, so ranking by words names pages for nearly all, wrongly.

Meaning as it stands does no better. The vector of a text is a mean, so
every text leans toward the mean of all words and a long text most, and two
long texts on different subjects look alike: mail of 2,000 characters scored
0.3 to 0.45 against pages it had nothing to do with, above a short question
against the page that answers it in another language. The **middle** of a
space is the mean of its pages' unit vectors. Taken out of the prompt and of
each page before the cosine, it leaves what each is about: the same mail
scores under 0.35 and the pages a prompt is about 0.37 to 0.63. The mean of
a few pages is mostly their subjects, so the middle counts in full only as
pages become many: it is the sum divided by the number of pages plus eight.

A page is named when this cosine is at least 0.35 and half that of the
nearest page, or when the prompt holds its key. Linked pages do not follow.
Without a model the words decide. A page another page `supersedes` is not
named. A page named to five prompts in a row that nobody then reads is left
out until an agent reads or writes it; the count is per space, in the
broker's memory. What this misses, a question in another
language that scores 0.2 to 0.35, the agent finds with `ake recall`.

## Pages named instead of shown

A recall page that holds under a fifth of its question's words and is not
near it in meaning (under 0.5) goes to the `also` line, and the pages that
fit get its room. When no page fits better, they are shown and the answer
opens by saying so (`loose` in JSON). A page a fitting page depends on stays.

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
- **Taking the middle out for a question asked on purpose.** It is what
  makes a hint right, and for `ake recall` it lost one task of 35 stated as
  one sentence, in each of three configurations, and gained nothing in the
  other forms.
- **Other models.** `potion-multilingual-128M` is 512 MB and its published
  retrieval scores are lower. A small transformer encoder would score higher
  and needs an inference runtime in every broker; it is the next step only if
  measurements ask for it.

## Next levers, by evidence

The bar is a clear gain over working without the engine in quality, time,
tokens and files left on disk, not a perfect match rate. In order:

1. The same tasks run by different agents with and without the engine,
   compared on those four measures, on a store that already holds a body of
   knowledge: an empty store shows no difference.
2. A sweep that turns the stray documents already on disk into pages and
   removes them, and the check of machine-bound paths described above.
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
