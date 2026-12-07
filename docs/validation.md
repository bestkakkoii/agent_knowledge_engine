# Validation

The status of the engine: what is checked on every change, what was measured,
and what is still open. Replace a number when it is measured again and remove
a gap when its fix and test land. Do not append run records.

## Checked on every change

```text
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test                                  # unit, agent commands, broker round trip
python tools/check_contracts.py             # record-level schema, example bundle, Skill metadata
python -m unittest discover -s tests
python tools/resolve_sources.py --check
python -m ruff format --check tools tests dependencies
python -m ruff check tools tests dependencies
python -m mypy tools tests dependencies
```

`cargo test` covers, among others: a failed or panicking write job changes
nothing; concurrent revisions all commit; a broker that exits just before the
group commit leaves none of the group and one that exits just after leaves all
of it; a batch needs every grant for its contents; the agent commands end to
end with the broker started by the CLI, including right after a stop; a page
found by meaning with no word in common, on a model built by the test; a
question the store cannot answer returning nothing; a 200,000-member JSON
object parsed at once.

## Measured

Host: Windows 11, NTFS, USB NVMe and SATA SSD (same figures on both), release
build, clients are separate `ake` processes.

### Durable write cost of the host

| Operation, each followed by a flush | Time |
| --- | --- |
| 4 KiB append | 2.6 ms |
| 1 MiB sequential | 7 ms |
| 100 random 4 KiB pages | 18 ms |
| 1000 random 4 KiB pages | 140 ms |

### Writes through the broker (`tools/workload.py`)

Each write is one record revision with its evidence, about 70 keys.

| Clients | Writes/s | p50 | p99 | Failures |
| --- | --- | --- | --- | --- |
| 1 | 279 | 3.5 ms | 4.1 ms | 0 |
| 8 | 792 | | 11.7 ms | 0 |
| 32 | 1256 | | 30.9 ms | 0 |
| 128 | 1551 | | 93.9 ms | 0 |

Record-level reads at 16 clients over 5000 records: exact p50 0.8 ms, p99
1.9 ms; lexical p50 1.2 ms, p99 2.0 ms. Broker working set after loading
5000 records: 85 MB. These were measured before the agent commands and the
stemmer were added and have not been repeated since.

### Recall on a real corpus (`tools/recall_eval.py`)

Corpus: 287 real instruction documents, 2.5 MB, English with some Chinese,
most of them long. Four sets of questions, eight pages at most:

- **split**: 35 tasks that each need two or three specific documents,
  written without their names, given as their two or three questions;
- **one sentence**: the same tasks as written;
- **quoted line**: 40 lines taken from document bodies, each holding a word
  no other document has; one document needed;
- **unanswerable**: 8 questions about subjects the corpus does not hold.

The share of tasks for which every needed page came back, and what an
unanswerable question costs:

| Ranking | Budget | Split | One sentence | Quoted line | Unanswerable | p50, whole command |
| --- | --- | --- | --- | --- | --- | --- |
| words and meaning, 512 dimensions | 1500 tokens | 97.1% | 88.6% | 100% | 1.4 pages, 937 tokens | 41 ms |
| words and meaning, 512 dimensions | 800 tokens | 85.7% | 74.3% | 97.5% | 1.2 pages, 500 tokens | 33 ms |
| words and meaning, 256 dimensions | 1500 tokens | 100% | 85.7% | 100% | 2.0 pages, 942 tokens | 40 ms |
| words only | 1500 tokens | 88.6% | 65.7% | 100% | 5.1 pages, 1110 tokens | 42 ms |
| words only | 800 tokens | 77.1% | 48.6% | 97.5% | 2.6 pages, 599 tokens | 32 ms |

One task is 2.9 points, so differences of one or two tasks between rows are
not findings. The first version of recall scored 34% on the split form. The
broker starts in 0.3 s with the 103 MB model. The corpus and tasks are
private to the development host; the tool takes any corpus and `--model`.
The tasks were written by the developer of the engine from the documents'
descriptions, which favours a ranking by names; agents asking in their own
words have not been measured.

### Installation (`tools/install.py`)

Into an empty directory, with the 256-dimension model downloaded: 4.7 s, then
`remember`, `recall` and `index` answer from the installed copy with no
configuration in the environment. A second run keeps the store. `uninstall
--delete-data` leaves no file and no process.

## Not measured

- Behaviour on power loss. The journal is flushed on every group; no pulled
  plug has tested it.
- A store of 100,000 pages or more, where the vector comparison is the
  first thing expected to slow down.
- The working set of the broker with the model loaded.
- The Unix socket transport. Only the Windows named pipe is exercised.
- Whether agents follow the Skill: recall before work, split questions,
  pages instead of files. This needs different agents doing unrelated tasks.
- Token savings, time and files left on disk in real sessions, against the
  same tasks done without the engine. This comparison is the acceptance bar.

## Open gaps

| Gap | Location |
| --- | --- |
| `backup create` writes the destination in place and records no audit entry. | `src/app/work.rs` `backup_create` |
| `backup restore` creates the store in place, keeps the old generation epochs and leaves an uninitialized store when it fails. | `src/app/work.rs` `restore_backup` |
| `schema migrate` accepts only version 1 to 1 and changes nothing. | `src/app/work.rs` `schema_migrate` |
| `compile prepare` is not idempotent: a repeated call stores a second plan. | `src/app/work.rs` `compile_prepare` |
| `query` never returns a continuation cursor. | `src/app/work.rs` `query` |
| An unanswerable question that still matches a page gives that page the whole budget. | `src/app/agent.rs` `recall` |
| The ranking by meaning reads every vector of the space for each recall. | `src/app/agent.rs` `recall` |
| A page chosen by meaning is excerpted by the question's words, which it may not contain. | `src/app/agent.rs` `excerpt` |
| Pages written before a model was configured have no vector until they are written again. | not built |
| Recall searches one space; there are no role, project and global layers, no filter by kind and no listing of spaces. | not built |
| Every `remember` leaves an idempotency row that is never removed. | `src/app/agent.rs` `commit` |
| Agents other than the owner credential cannot use a space until a grant is written by hand. | `src/app/agent.rs` `create_space` |
| Nothing stops or collects stray report files written by agents; the Skill only asks. | not built |
| The installer does not put `ake` on PATH and places the Skill only where it is told; each agent harness still has to be pointed at it. | `tools/install.py` |
| `tools/workload.py` reuses the warm-up keys in the measured round, which shows as conflicts when a warm-up is requested. | `tools/workload.py` |
| CI runs no native build, lint or test step. | `.github/workflows/ci.yml` |
