# Architecture

Decision date: 2026-12-06. This is the v0.1 store, not a claim that embedded
single-writer storage is the final high-concurrency engine.

## Selected for this release

One Rust CLI and one redb 5.0.1 file, opened `MultiWriter`.

Verified from upstream and from a local measurement:

- SQLite WAL allows one writer. Eight processes on this class of machine
  produced tails of 304–851 ms. Rejected as the concurrent-writer store.
- redb 5 MultiWriter still holds one write transaction. The same eight-process
  shape produced about 214 txn/s and tails near 130 ms. Chosen because it is
  one embeddable ACID file, pure Rust, and has a tighter tail than SQLite.
- Fjall 3, LMDB, and RocksDB allow one writing process. Not opened from every
  agent.
- FoundationDB 8.0.1 provides strict serializability, but current Windows
  server packages stop at 6.3.12 and the Windows service is unmaintained.
  Not bundled.
- SQLite `BEGIN CONCURRENT` is still an experimental branch.
- Tantivy is a single-writer index, not the system of record. Not bundled.
- SPLADE-v3 reports better retrieval than BM25 on public query sets. Not
  reproduced here, so lexical tokens remain the default.
- Karpathy's LLM Wiki keeps raw sources immutable and compiles a durable
  layer. Compilation is an explicit `claim` ingest. It is not run on every query.

PostgreSQL MVCC remains the integrated multi-writer candidate. It was not
installed or measured for this release, so it is not a dependency.

## Failure behavior

A failed write transaction is not committed. A crash during commit is repaired
by redb on the next open. Hidden project records are omitted without a distinct
error. `ake lint` reports empty bodies and claims that cite no evidence.
