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
of it; a batch needs every grant for its contents;
the agent commands end to end with the broker started by the CLI.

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
most of them long. Tasks: 35, each needing two or three specific documents,
written without their names. "Split" gives the task as its two or three
questions; "one sentence" gives it as written. Eight pages at most.

| Task form | Budget | Every needed page returned | Needed pages returned | Pages | p50, whole command |
| --- | --- | --- | --- | --- | --- |
| split | 1500 tokens | 88.6% | 90.0% | 8.0 | 39 ms |
| one sentence | 1500 tokens | 65.7% | 76.2% | 8.0 | 42 ms |
| split | 800 tokens | 77.1% | 83.3% | 4.1 | 31 ms |
| split | 3000 tokens | 88.6% | 90.0% | 8.0 | 43 ms |

The first version of recall scored 34% on the split form. The four split
tasks that still fail are vocabulary mismatches: a Chinese document asked for
in English, and paraphrases that share no word with the document. The corpus
and tasks are private to the development host; the tool takes any corpus.

## Not measured

- Behaviour on power loss. The journal is flushed on every group; no pulled
  plug has tested it.
- A store of 100,000 pages or more.
- The Unix socket transport. Only the Windows named pipe is exercised.
- Whether agents follow the Skill: recall before work, split questions,
  pages instead of files. This needs different agents doing unrelated tasks.
- Token savings in real sessions.

## Open gaps

| Gap | Location |
| --- | --- |
| `backup create` writes the destination in place and records no audit entry. | `src/app/work.rs` `backup_create` |
| `backup restore` creates the store in place, keeps the old generation epochs and leaves an uninitialized store when it fails. | `src/app/work.rs` `restore_backup` |
| `schema migrate` accepts only version 1 to 1 and changes nothing. | `src/app/work.rs` `schema_migrate` |
| `compile prepare` is not idempotent: a repeated call stores a second plan. | `src/app/work.rs` `compile_prepare` |
| `query` never returns a continuation cursor. | `src/app/work.rs` `query` |
| `capabilities` reports `semantic_query` and `hybrid_query`; they are hashed TF-IDF vectors, not a semantic model. | `src/cli.rs`, `src/store.rs` |
| Every `remember` leaves an idempotency row that is never removed. | `src/app/agent.rs` `commit` |
| Agents other than the owner credential cannot use a space until a grant is written by hand. | `src/app/agent.rs` `create_space` |
| Nothing stops or collects stray report files written by agents; the Skill only asks. | not built |
| No installer: configuration, `AKE_CONFIG` and the Skill are placed by hand. | not built |
| `tools/workload.py` reuses the warm-up keys in the measured round, which shows as conflicts when a warm-up is requested. | `tools/workload.py` |
| CI runs no native build, lint or test step. | `.github/workflows/ci.yml` |
