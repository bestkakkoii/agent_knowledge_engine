# ADR-0001: Production storage is Turso MVCC

## Status

Provisional. This record is an unqualified work-in-progress checkpoint.
It is not a G02 pass and it does not authorize a production release.

## Context

The engine needs one local production backend. Writers must be able to overlap
when the backend allows it. Durability is `synchronous=FULL` (SQLite integer 2).
A global application mutex is not acceptable. The comparison on this Windows
host used the same shape for every candidate that could run: 8 workers, 4
transactions each, 256-byte payloads, and 30 ms of sleep inside the transaction.

PostgreSQL was the other concurrent-writer candidate. No `psql` client and no
server are installed. Building PostgreSQL from source with Meson, Ninja and
MSVC would be a large toolchain install, so that comparison is blocked. It is
not recorded as a pass or a failure of PostgreSQL itself.

## Decision Drivers

- Overlapping writers without a process-wide write lock
- A commit that remains visible after the database is reopened
- An aborted transaction that does not become visible
- Full synchronous durability
- One transactional lexical index, committed with the record

## Considered Options

### Turso `12401e8c873fe676f1ab149d8951ac17f90aaa39`

`journal_mode=mvcc` and `BEGIN CONCURRENT`. Screening reported `max_in_flight`
8, `overlap_failures` 0, `synchronous` `"2"`, 32 rows before and after reopen,
`child_commit_visible` 1 and `child_abort_visible` 0.

### redb `5b78ec8227d473b9db7cc85e91befc460df82c98`

Serialized control. One write transaction. `max_in_flight` 1. Commit child
visible. Abort child returned `-2`: the parent could open the database, and
the table read failed because the aborted transaction never committed the
table. That is not a visible row.

### SQLite WAL 3.54.1

Serialized control. Source id printed by the probe:
`2026-10-16 14:45:20 555e07ef33f69a0957d24d8e555b702464a131d6f1607f4c3c1e4551e8e6alt1`.
WAL, `synchronous` 2, one connection per thread, busy timeout 30000 ms.
`max_in_flight` 1. Reopen preserved 32 rows.

### PostgreSQL

Not measured. Client and server are absent. Source build was not forced.

## Decision

The production backend is Turso at the pinned revision above, with
`journal_mode=mvcc`, `synchronous=FULL`, and `BEGIN CONCURRENT`. redb and
SQLite WAL remain controls. Lexical postings stay in the same SQL transaction.
Tantivy is not added.

Direct dependency `branches = "=0.4.6"` is required. Turso requests `branches`
without default features, and that crate's nightly `no_std` path calls removed
`core::intrinsics::abort` on rustc 1.102. The exact crates.io version already
selected by Turso is pinned with its `std` feature so the build uses
`std::process::abort`. The crate is not forked.

## Consequences

Screening overlap is not a p99, a 100k-record benchmark, or a power-loss test.
PostgreSQL remains an unresolved comparison. The absence of `psql` is not a
final blocked verdict until an isolated build is attempted with toolchains
already installed. Unix IPC was not executed on this host. Idle RSS and the
primary latency budgets are still separate gates.

The product binary built before `src/store.rs::retry` was edited did not
sustain eight concurrent clients. A 1000-record parallel ingest acknowledged
367 writes and sampled 35 failures. A later reproduction of that binary
acknowledged 311 writes and sampled 39 failures whose text was `cannot
rollback - no transaction is active`. Each worker stops after 5 failures, so
those counts are sample caps. An 8-attempt cap then acknowledged 716 of 1000
writes, with 284 missing, 0 duplicates, and both the original conflict and
the rollback cleanup still visible. Raising the cap to 64, counting a
transient connect failure as an attempt, and using jittered backoff
acknowledged all 1000 writes: 0 failures, 0 missing keys, 0 duplicates.
That run is a correctness screen. Its write p99 was 2650 ms and it is not a
finalist percentile. `production_release_allowed` stays false. Details are
in `evidence/concurrency_retry_20261207.json`. The earlier unqualified
record remains in `evidence/wip_concurrency_20261207.json`.

## References

- `evidence/g02_backend_selection.json`
- `evidence/concurrency_retry_20261207.json`
- `evidence/wip_concurrency_20261207.json`
- `probes/backend_compare`
- `probes/sqlite_control/sqlite_probe.c`
