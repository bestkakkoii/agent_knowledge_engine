# ADR-0001: Production storage is a log-structured store with group commit

## Status

Accepted for implementation. It replaces the provisional Turso MVCC decision.
It is not a G02 pass and it does not authorize a production release.

## Context

The engine serves many agents on one host through one broker process. Writers
must not slow each other down, readers must never wait for a writer, and an
acknowledged write must survive a crash.

Measured on the development host (Windows, NTFS, SATA SSD and USB NVMe, same
result on both): a 4 KiB append followed by a flush costs about 2.6 ms, 1 MiB
appended and flushed costs about 7 ms, and 100 scattered 4 KiB pages followed
by a flush cost about 18 ms. A durable commit that rewrites scattered pages is
therefore several times more expensive than one that appends to a log, and the
gap grows with the number of pages a write touches.

One record write touches about 70 keys (rows, postings, term statistics,
receipt, audit entry). The same write load on three engines:

| Engine | 1 writer | 8 writers | 32 writers |
| --- | --- | --- | --- |
| Turso MVCC, `BEGIN CONCURRENT`, end to end | 53/s, p99 32 ms | 49/s, p99 380 ms | 35/s, p99 2152 ms |
| redb (copy-on-write B-tree), one writer thread, in process | 88/s | 106/s, p99 89 ms | 141/s, p99 353 ms |
| fjall (LSM), one writer thread, in process | 349/s | 1117/s, p99 8 ms | 2253/s, p99 27 ms |

Turso's own maintainers describe the Rust engine as beta. Its optimistic
transactions abort when two writers touch the same row, and every mutation of
a namespace touches the same generation row, so concurrent writers could only
finish by retrying.

## Decision

The store is fjall `3.1.13`, an LSM tree with a journal, used through
`src/store.rs`:

- One writer thread owns all mutations. Each mutation is a job. The thread
  runs every queued job against an in-memory overlay, appends the combined
  changes to the journal as one atomic batch, syncs once, and then answers
  every job. A job that fails changes nothing and does not affect the others
  in its group.
- Readers use snapshots. They never queue behind the writer.
- Rows, secondary indexes, postings and term statistics are written in the
  same batch, so an index can never disagree with its rows.
- There is no retry loop and no write conflict. A job that has not started by
  its request deadline is refused.

## Consequences

End to end through the broker with separate CLI clients on the same host:
1 client 279 writes/s (p99 4 ms), 8 clients 792/s (p99 12 ms), 32 clients
1256/s (p99 31 ms), 128 clients 1551/s (p99 94 ms), with no failed, missing or
duplicated write. `tools/measure_broker_load.py` reproduces these figures.

The engine no longer needs the nightly-only `branches` pin. A cold release
build takes under a minute instead of about thirteen.

One process owns the store directory. Every other process goes through the
broker. PostgreSQL was not measured and is not needed for one host; it remains
the candidate if the store must be shared across machines. Power-loss
behaviour, a 100k-record run, idle memory and Unix socket performance remain
unmeasured. Linux CI exercises the Unix socket transport in integration tests.
