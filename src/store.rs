//! Log-structured store with one writer and group commit.
//!
//! On the target hosts a durable commit of scattered B-tree pages costs
//! about 0.15 ms per page, and one sequential journal append costs about
//! 3 ms whatever its size. A page-oriented engine therefore paid 10 to 20 ms
//! per write and collapsed under concurrent writers. Here every mutation is
//! a job on one writer thread. The thread runs all queued jobs against an
//! in-memory overlay, appends their combined changes to the journal once,
//! syncs once, and then answers all of them. Writers never conflict and
//! never retry. Readers use snapshots and never wait for the writer.

use crate::error::{self, Result, corrupt, unavailable};
use crate::hashes_and_random_ids;
use crate::json::{self, Value};
use crate::text_tokens;
use crate::time_utc;
use crate::trace_id;
use fjall::{Database, Keyspace, KeyspaceCreateOptions, PersistMode, Readable};
use std::any::Any;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, mpsc};
use std::time::{Duration, Instant};

/// Most jobs one journal append may carry.
const MAX_GROUP: usize = 256;
/// Must hold the filter and index blocks of every table file, about 1.7 MB
/// each, beside the data blocks. Below the top levels they are read through
/// this cache, and with 32 MB each lookup read them from disk again: one
/// recall over 29,000 pages read 40 GB.
const CACHE_BYTES: u64 = 128 * 1024 * 1024;
const JOURNAL_BYTES: u64 = 128 * 1024 * 1024;

pub fn request_deadline(deadline_ms: i64) -> Instant {
    Instant::now() + Duration::from_millis(u64::try_from(deadline_ms.max(1)).unwrap_or(30_000))
}

pub fn database_path(root: &Path) -> PathBuf {
    root.join("store")
}

/// A lost device, simulated with `AKE_FAULT=lost_device:<file>`. While
/// `<file>` exists and is empty, the volume is gone: every store read,
/// commit and volume probe fails as Windows does. When `<file>` holds
/// process ids, only those processes fail: their handles died with a
/// volume that is back, while data_root and a new broker work.
fn simulated_loss() -> Option<std::io::Error> {
    let fault = std::env::var("AKE_FAULT").ok()?;
    let marker = fault.strip_prefix("lost_device:")?;
    let held = std::fs::read_to_string(marker).ok()?;
    let me = std::process::id().to_string();
    let hit = held.trim().is_empty() || held.split_whitespace().any(|pid| pid == me);
    hit.then(|| std::io::Error::from_raw_os_error(21))
}

/// Before each store read: a process whose store is lost reads nothing
/// more through its dead handles.
fn read_guard() -> Result<()> {
    if is_lost() {
        return Err(store_lost());
    }
    match simulated_loss() {
        Some(io) => Err(storage(fjall::Error::Io(io))),
        None => Ok(()),
    }
}

/// Exit at a named commit boundary. Crash tests set `AKE_FAULT`.
pub fn fault(boundary: &str) {
    if std::env::var("AKE_FAULT").ok().as_deref() == Some(boundary) {
        std::process::exit(91);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Space {
    /// Canonical rows.
    Rows,
    /// Derived entries: secondary indexes, postings, term statistics, vectors.
    Index,
    /// Append-mostly rows: audit entries and idempotency receipts.
    Log,
}

pub struct Index {
    pub name: &'static str,
    tag: &'static str,
    columns: &'static [&'static str],
}

/// A row layout. The first `key` columns are the primary key.
pub struct Table {
    pub name: &'static str,
    space: Space,
    tag: &'static str,
    pub columns: &'static [&'static str],
    key: usize,
    indexes: &'static [Index],
}

pub static META: Table = Table {
    name: "meta",
    space: Space::Rows,
    tag: "m",
    columns: &["key", "value"],
    key: 1,
    indexes: &[],
};
pub static NAMESPACES: Table = Table {
    name: "namespaces",
    space: Space::Rows,
    tag: "n",
    columns: &[
        "namespace_id",
        "epoch",
        "policy_revision",
        "generation",
        "default_classification",
        "policy_json",
        "active_records",
        "created_at",
    ],
    key: 1,
    indexes: &[],
};
pub static CREDENTIALS: Table = Table {
    name: "credentials",
    space: Space::Rows,
    tag: "c",
    columns: &[
        "credential_id",
        "principal_id",
        "token_hash",
        "namespace_id",
        "actions_json",
        "owner_admin",
        "expires_at",
        "revoked_at",
        "created_at",
    ],
    key: 1,
    indexes: &[Index {
        name: "token_hash",
        tag: "ch",
        columns: &["token_hash"],
    }],
};
pub static EVIDENCE: Table = Table {
    name: "evidence",
    space: Space::Rows,
    tag: "e",
    columns: &[
        "namespace_id",
        "evidence_id",
        "classification",
        "body",
        "body_sha256",
        "media_type",
        "source_json",
        "encoding",
        "created_at",
        "content_sha",
        "withdrawn",
    ],
    key: 2,
    indexes: &[Index {
        name: "content",
        tag: "ec",
        columns: &["namespace_id", "content_sha"],
    }],
};
pub static WITHDRAWALS: Table = Table {
    name: "withdrawals",
    space: Space::Rows,
    tag: "w",
    columns: &[
        "namespace_id",
        "event_id",
        "evidence_id",
        "body_sha256",
        "reason",
        "recorded_at",
    ],
    key: 2,
    indexes: &[],
};
pub static RECORDS: Table = Table {
    name: "records",
    space: Space::Rows,
    tag: "r",
    columns: &[
        "namespace_id",
        "record_id",
        "key",
        "head_revision_id",
        "head_number",
        "lifecycle",
        "document_json",
        "eligible",
    ],
    key: 2,
    indexes: &[Index {
        name: "key",
        tag: "rk",
        columns: &["namespace_id", "key"],
    }],
};
pub static REVISIONS: Table = Table {
    name: "revisions",
    space: Space::Rows,
    tag: "v",
    columns: &[
        "namespace_id",
        "revision_id",
        "record_id",
        "revision_number",
        "document_json",
    ],
    key: 2,
    indexes: &[],
};
pub static CITATIONS: Table = Table {
    name: "citations",
    space: Space::Index,
    tag: "ce",
    columns: &["namespace_id", "evidence_id", "record_id"],
    key: 3,
    indexes: &[Index {
        name: "record",
        tag: "cr",
        columns: &["namespace_id", "record_id"],
    }],
};
pub static IDEMPOTENCY: Table = Table {
    name: "idempotency",
    space: Space::Log,
    tag: "i",
    columns: &[
        "namespace_id",
        "principal_id",
        "operation",
        "idempotency_key",
        "request_hash",
        "receipt_json",
        "created_at",
    ],
    key: 4,
    indexes: &[],
};
pub static PLANS: Table = Table {
    name: "plans",
    space: Space::Rows,
    tag: "pl",
    columns: &[
        "namespace_id",
        "plan_id",
        "principal_id",
        "manifest_json",
        "created_at",
        "consumed",
    ],
    key: 2,
    indexes: &[],
};
pub static JOBS: Table = Table {
    name: "jobs",
    space: Space::Rows,
    tag: "j",
    columns: &[
        "namespace_id",
        "job_id",
        "kind",
        "state",
        "attempts",
        "detail_json",
    ],
    key: 2,
    indexes: &[],
};
pub static AUDIT: Table = Table {
    name: "audit_log",
    space: Space::Log,
    tag: "a",
    columns: &[
        "audit_id",
        "namespace_id",
        "at",
        "actor",
        "action",
        "detail_json",
    ],
    key: 1,
    indexes: &[],
};
pub static BRIDGES: Table = Table {
    name: "bridges",
    space: Space::Rows,
    tag: "b",
    columns: &[
        "bridge_id",
        "source_namespace_id",
        "target_namespace_id",
        "detail_json",
        "created_at",
    ],
    key: 1,
    indexes: &[],
};

/// Agent-facing names for namespaces.
pub static SPACES: Table = Table {
    name: "spaces",
    space: Space::Rows,
    tag: "s",
    columns: &["name", "namespace_id"],
    key: 1,
    indexes: &[],
};

/// Tables an administrative backup carries. Derived entries are rebuilt.
pub static BACKUP_TABLES: &[&Table] = &[
    &META,
    &NAMESPACES,
    &SPACES,
    &CREDENTIALS,
    &EVIDENCE,
    &REVISIONS,
    &RECORDS,
    &WITHDRAWALS,
    &IDEMPOTENCY,
    &JOBS,
    &PLANS,
    &BRIDGES,
    &AUDIT,
];

const POSTING: &str = "p";
const RECORD_TERMS: &str = "pt";
const TERM_DF: &str = "d";
const VECTOR: &str = "x";
/// `(ns, record)` -> weighted term count of the record.
const DOC_LEN: &str = "dl";
/// `(ns)` -> sum of every indexed record's length.
const LEN_TOTAL: &str = "dt";
/// `(ns, source, relation, target)` and its mirror `(ns, target, relation, source)`.
const EDGE_OUT: &str = "go";
const EDGE_IN: &str = "gi";
/// `(ns, page key)` -> listing entry of a visible page.
const CATALOG: &str = "k";

#[derive(Clone)]
pub struct Row {
    table: &'static Table,
    cells: Vec<Value>,
}

impl Row {
    pub fn new(table: &'static Table, cells: Vec<Value>) -> Self {
        debug_assert_eq!(table.columns.len(), cells.len());
        Self { table, cells }
    }

    fn position(&self, column: &str) -> Result<usize> {
        self.table
            .columns
            .iter()
            .position(|name| *name == column)
            .ok_or_else(|| error::internal("storage", format!("Unknown column {column}.")))
    }

    pub fn cell(&self, column: &str) -> Result<&Value> {
        let index = self.position(column)?;
        self.cells
            .get(index)
            .ok_or_else(|| corrupt("storage", "A stored row is shorter than its layout."))
    }

    pub fn str(&self, column: &str) -> Result<&str> {
        self.cell(column)?
            .as_str()
            .ok_or_else(|| corrupt("storage", "Expected a text column."))
    }

    pub fn text(&self, column: &str) -> Result<String> {
        self.str(column).map(str::to_string)
    }

    pub fn integer(&self, column: &str) -> Result<i64> {
        self.cell(column)?
            .as_i64()
            .ok_or_else(|| corrupt("storage", "Expected an integer column."))
    }

    pub fn is_null(&self, column: &str) -> Result<bool> {
        Ok(matches!(self.cell(column)?, Value::Null))
    }

    pub fn set(&mut self, column: &str, value: Value) -> Result<()> {
        let index = self.position(column)?;
        self.cells[index] = value;
        Ok(())
    }

    /// The row as an object keyed by column name.
    pub fn to_object(&self) -> Value {
        Value::Object(
            self.table
                .columns
                .iter()
                .zip(&self.cells)
                .map(|(name, cell)| ((*name).to_string(), cell.clone()))
                .collect(),
        )
    }

    pub fn from_object(table: &'static Table, object: &Value) -> Self {
        Self::new(
            table,
            table
                .columns
                .iter()
                .map(|name| match object.get(name) {
                    Some(Value::Bool(flag)) => Value::from(i64::from(*flag)),
                    Some(value) => value.clone(),
                    None => Value::Null,
                })
                .collect(),
        )
    }

    fn part(&self, column: &str) -> Result<Option<String>> {
        Ok(match self.cell(column)? {
            Value::String(text) => Some(text.clone()),
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        })
    }

    fn primary(&self) -> Result<Vec<String>> {
        self.table.columns[..self.table.key]
            .iter()
            .map(|column| {
                self.part(column)?
                    .ok_or_else(|| error::internal("storage", "A key column is null."))
            })
            .collect()
    }

    fn encode(&self) -> Vec<u8> {
        Value::Array(self.cells.clone()).canonical().into_bytes()
    }

    fn decode(table: &'static Table, bytes: &[u8]) -> Result<Self> {
        match json::parse(bytes)? {
            Value::Array(cells) if cells.len() == table.columns.len() => Ok(Self { table, cells }),
            _ => Err(corrupt(
                "storage",
                "A stored row does not match its layout.",
            )),
        }
    }
}

/// `tag`, then each part behind a zero byte. Zero and one bytes inside a
/// part are escaped, so a part can never end early or run into the next.
fn key_of(tag: &str, parts: &[&str]) -> Vec<u8> {
    let mut key =
        Vec::with_capacity(tag.len() + parts.iter().map(|part| part.len() + 1).sum::<usize>());
    key.extend_from_slice(tag.as_bytes());
    for part in parts {
        key.push(0);
        for byte in part.bytes() {
            match byte {
                0 => key.extend_from_slice(&[1, 1]),
                1 => key.extend_from_slice(&[1, 2]),
                other => key.push(other),
            }
        }
    }
    key
}

/// Every key under `tag` whose leading parts equal `parts`.
fn prefix_of(tag: &str, parts: &[&str]) -> Vec<u8> {
    let mut prefix = key_of(tag, parts);
    prefix.push(0);
    prefix
}

fn parts_of(key: &[u8]) -> Result<Vec<String>> {
    let mut parts = Vec::new();
    for raw in key.split(|byte| *byte == 0).skip(1) {
        let mut part = Vec::with_capacity(raw.len());
        let mut bytes = raw.iter();
        while let Some(byte) = bytes.next() {
            if *byte == 1 {
                match bytes.next() {
                    Some(1) => part.push(0),
                    Some(2) => part.push(1),
                    _ => return Err(corrupt("storage", "A stored key has a broken escape.")),
                }
            } else {
                part.push(*byte);
            }
        }
        parts.push(
            String::from_utf8(part)
                .map_err(|_| corrupt("storage", "A stored key is not valid text."))?,
        );
    }
    Ok(parts)
}

fn index_key(index: &Index, row: &Row) -> Result<Option<Vec<u8>>> {
    let mut parts = Vec::new();
    for column in index.columns {
        match row.part(column)? {
            Some(part) => parts.push(part),
            // A null column is not indexed.
            None => return Ok(None),
        }
    }
    parts.extend(row.primary()?);
    let refs = parts.iter().map(String::as_str).collect::<Vec<_>>();
    Ok(Some(key_of(index.tag, &refs)))
}

fn storage(error: fjall::Error) -> error::Error {
    let with_storage_cause = |mapped: error::Error| match &error {
        fjall::Error::Io(io) | fjall::Error::Storage(fjall::LsmError::Io(io)) => {
            mapped.with_io("storage", io)
        }
        _ => mapped.with_cause("storage", error.to_string()),
    };
    if lost(&error) {
        let failure = with_storage_cause(store_lost());
        if !STORE_LOST.swap(true, Ordering::SeqCst)
            && let Some(notify) = ON_LOST.get()
        {
            notify(&trace_id::current_or_new(), &failure);
        }
        return failure;
    }
    let mut mapped = with_storage_cause(unavailable("storage", "Storage operation failed."));
    mapped.retryable = false;
    mapped
}

/// Set once a store operation failed because the volume or the open file
/// handles are gone. Never cleared: the process that saw it stops serving.
static STORE_LOST: AtomicBool = AtomicBool::new(false);
type LossHandler = Box<dyn Fn(&str, &error::Error) + Send + Sync>;
static ON_LOST: OnceLock<LossHandler> = OnceLock::new();

/// The broker registers how it stops when the store is lost.
///
/// Design: the broker leaves and the next call starts a new one, instead of
/// reopening the store in place. Fjall poisons the database after a failed
/// journal write or flush and refuses every later write; its own advice is
/// to let the process end and recover by replaying the journal. A new
/// process does exactly that, with the code that already runs at every
/// start, and drops every handle of the lost volume at once.
pub fn on_lost(notify: LossHandler) {
    let _ = ON_LOST.set(notify);
}

pub fn is_lost() -> bool {
    STORE_LOST.load(Ordering::SeqCst)
}

/// Nothing of the call was written: safe to ask a new broker again.
pub fn store_lost() -> error::Error {
    unavailable(
        "storage",
        "The store volume is lost; the next call starts a new broker once it is back.",
    )
}

/// The journal write had begun when the volume left. Replay on the next
/// start may still apply it, so the call is not repeated.
fn write_uncertain(lost: &error::Error) -> error::Error {
    unavailable(
        "storage",
        "The store volume was lost during this write; it may still appear. Read the page before writing again.",
    )
    .with_error(lost)
}

/// The store cannot be used any more through the handles this process holds.
fn lost(error: &fjall::Error) -> bool {
    match error {
        // A journal write or flush failed before: Fjall refuses all writes.
        fjall::Error::Poisoned => true,
        fjall::Error::Io(io) | fjall::Error::Storage(fjall::LsmError::Io(io)) => device_gone(io),
        _ => false,
    }
}

/// Windows codes seen when a volume leaves under open handles:
/// 21 device not ready, 1006 volume changed externally, 1167 device not
/// connected, 433 no such device, 55 network resource gone.
pub fn device_gone(error: &std::io::Error) -> bool {
    matches!(error.raw_os_error(), Some(21 | 55 | 433 | 1006 | 1167))
}

/// Fail with the lost-store code when the volume of `root` is gone: a code
/// of a lost device, or a drive whose root itself is missing.
pub fn probe_volume(root: &Path) -> Result<()> {
    let simulated = simulated_loss();
    let Err(io) = simulated.map_or_else(|| std::fs::metadata(root).map(|_| ()), Err) else {
        return Ok(());
    };
    let drive_gone = root.ancestors().last().is_some_and(|top| !top.exists());
    if device_gone(&io) || drive_gone {
        return Err(store_lost().with_io("probe_volume", &io));
    }
    Ok(())
}

fn number(bytes: &[u8]) -> Result<i64> {
    bytes
        .try_into()
        .map(i64::from_le_bytes)
        .map_err(|_| corrupt("storage", "A stored counter is malformed."))
}

/// A consistent view of the store.
pub trait Reader {
    fn raw_get(&self, space: Space, key: &[u8]) -> Result<Option<Vec<u8>>>;

    /// Entries whose key starts with `prefix`, in key order, at most `limit`.
    fn raw_scan(
        &self,
        space: Space,
        prefix: &[u8],
        limit: usize,
    ) -> Result<Vec<(Vec<u8>, Vec<u8>)>>;

    /// The last `limit` entries whose key starts with `prefix`, in key order.
    fn raw_last(
        &self,
        space: Space,
        prefix: &[u8],
        limit: usize,
    ) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        let mut all = self.raw_scan(space, prefix, usize::MAX)?;
        Ok(all.split_off(all.len().saturating_sub(limit)))
    }

    fn get(&self, table: &'static Table, key: &[&str]) -> Result<Option<Row>> {
        self.raw_get(table.space, &key_of(table.tag, key))?
            .map(|bytes| Row::decode(table, &bytes))
            .transpose()
    }

    fn exists(&self, table: &'static Table, key: &[&str]) -> Result<bool> {
        Ok(self
            .raw_get(table.space, &key_of(table.tag, key))?
            .is_some())
    }

    /// Rows whose leading key columns equal `prefix`.
    fn scan(&self, table: &'static Table, prefix: &[&str]) -> Result<Vec<Row>> {
        self.scan_limit(table, prefix, usize::MAX)
    }

    fn scan_limit(&self, table: &'static Table, prefix: &[&str], limit: usize) -> Result<Vec<Row>> {
        self.raw_scan(table.space, &prefix_of(table.tag, prefix), limit)?
            .iter()
            .map(|(_, bytes)| Row::decode(table, bytes))
            .collect()
    }

    /// Rows whose indexed columns equal `values`.
    fn find(&self, table: &'static Table, index: &str, values: &[&str]) -> Result<Vec<Row>> {
        let index = table
            .indexes
            .iter()
            .find(|candidate| candidate.name == index)
            .ok_or_else(|| error::internal("storage", "Unknown index."))?;
        let mut rows = Vec::new();
        for (key, _) in self.raw_scan(Space::Index, &prefix_of(index.tag, values), usize::MAX)? {
            let parts = parts_of(&key)?;
            let primary = parts[index.columns.len().min(parts.len())..]
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>();
            if let Some(row) = self.get(table, &primary)? {
                rows.push(row);
            }
        }
        Ok(rows)
    }

    fn meta(&self, key: &str) -> Result<Option<String>> {
        self.get(&META, &[key])?
            .map(|row| row.text("value"))
            .transpose()
    }

    fn term_df(&self, namespace_id: &str, term: &str) -> Result<i64> {
        self.raw_get(Space::Index, &key_of(TERM_DF, &[namespace_id, term]))?
            .map_or(Ok(0), |bytes| number(&bytes))
    }

    /// `(record_id, term frequency)` for one term.
    fn postings(&self, namespace_id: &str, term: &str) -> Result<Vec<(String, i64)>> {
        self.raw_scan(
            Space::Index,
            &prefix_of(POSTING, &[namespace_id, term]),
            usize::MAX,
        )?
        .iter()
        .map(|(key, value)| {
            let record_id = parts_of(key)?
                .pop()
                .ok_or_else(|| corrupt("storage", "A posting key is malformed."))?;
            Ok((record_id, number(value)?))
        })
        .collect()
    }

    fn doc_len(&self, namespace_id: &str, record_id: &str) -> Result<i64> {
        self.raw_get(Space::Index, &key_of(DOC_LEN, &[namespace_id, record_id]))?
            .map_or(Ok(0), |bytes| number(&bytes))
    }

    /// The length of every record of a namespace, in one pass over the
    /// index. A common word is in thousands of records, and one lookup for
    /// each of them took seconds.
    fn doc_lens(&self, namespace_id: &str) -> Result<HashMap<String, i64>> {
        self.raw_scan(
            Space::Index,
            &prefix_of(DOC_LEN, &[namespace_id]),
            usize::MAX,
        )?
        .iter()
        .map(|(key, value)| {
            let record_id = parts_of(key)?
                .pop()
                .ok_or_else(|| corrupt("storage", "A length key is malformed."))?;
            Ok((record_id, number(value)?))
        })
        .collect()
    }

    fn len_total(&self, namespace_id: &str) -> Result<i64> {
        self.raw_get(Space::Index, &key_of(LEN_TOTAL, &[namespace_id]))?
            .map_or(Ok(0), |bytes| number(&bytes))
    }

    /// `(relation, target record)` edges leaving a record.
    fn edges_out(&self, namespace_id: &str, record_id: &str) -> Result<Vec<(String, String)>> {
        self.edges(EDGE_OUT, namespace_id, record_id)
    }

    /// `(relation, source record)` edges arriving at a record.
    fn edges_in(&self, namespace_id: &str, record_id: &str) -> Result<Vec<(String, String)>> {
        self.edges(EDGE_IN, namespace_id, record_id)
    }

    #[doc(hidden)]
    fn edges(
        &self,
        tag: &str,
        namespace_id: &str,
        record_id: &str,
    ) -> Result<Vec<(String, String)>> {
        self.raw_scan(
            Space::Index,
            &prefix_of(tag, &[namespace_id, record_id]),
            usize::MAX,
        )?
        .iter()
        .map(|(key, _)| {
            let mut parts = parts_of(key)?;
            let other = parts.pop();
            let relation = parts.pop();
            relation
                .zip(other)
                .ok_or_else(|| corrupt("storage", "An edge key is malformed."))
        })
        .collect()
    }

    /// `(key, entry)` of visible pages whose key starts with `starts`, in
    /// key order. The entry is what a listing shows, so no document is read.
    fn catalog(
        &self,
        namespace_id: &str,
        starts: &str,
        limit: usize,
    ) -> Result<Vec<(String, Value)>> {
        // No closing separator: the last part is a prefix.
        let prefix = key_of(CATALOG, &[namespace_id, starts]);
        catalog_entries(&self.raw_scan(Space::Index, &prefix, limit)?)
    }

    /// The last `limit` entries of `catalog`, read from its end: a log of
    /// thousands of pages is asked for its newest few at every prompt.
    fn catalog_last(
        &self,
        namespace_id: &str,
        starts: &str,
        limit: usize,
    ) -> Result<Vec<(String, Value)>> {
        let prefix = key_of(CATALOG, &[namespace_id, starts]);
        catalog_entries(&self.raw_last(Space::Index, &prefix, limit)?)
    }

    fn catalog_entry(&self, namespace_id: &str, key: &str) -> Result<Option<Value>> {
        self.raw_get(Space::Index, &key_of(CATALOG, &[namespace_id, key]))?
            .map(|bytes| json::parse(&bytes))
            .transpose()
    }

    /// `(record_id, vector)` for every embedded record of a namespace.
    fn vectors(&self, namespace_id: &str) -> Result<Vec<(String, Vec<u8>)>> {
        self.raw_scan(
            Space::Index,
            &prefix_of(VECTOR, &[namespace_id]),
            usize::MAX,
        )?
        .into_iter()
        .map(|(key, value)| {
            let record_id = parts_of(&key)?
                .pop()
                .ok_or_else(|| corrupt("storage", "A vector key is malformed."))?;
            Ok((record_id, value))
        })
        .collect()
    }
}

fn catalog_entries(raw: &[(Vec<u8>, Vec<u8>)]) -> Result<Vec<(String, Value)>> {
    raw.iter()
        .map(|(key, bytes)| {
            let page = parts_of(key)?
                .pop()
                .ok_or_else(|| corrupt("storage", "A catalog key is malformed."))?;
            Ok((page, json::parse(bytes)?))
        })
        .collect()
}

struct Spaces {
    rows: Keyspace,
    index: Keyspace,
    log: Keyspace,
}

impl Spaces {
    fn of(&self, space: Space) -> &Keyspace {
        match space {
            Space::Rows => &self.rows,
            Space::Index => &self.index,
            Space::Log => &self.log,
        }
    }
}

pub struct Snapshot {
    spaces: Arc<Spaces>,
    view: fjall::Snapshot,
}

impl Reader for Snapshot {
    fn raw_get(&self, space: Space, key: &[u8]) -> Result<Option<Vec<u8>>> {
        read_guard()?;
        self.view
            .get(self.spaces.of(space), key)
            .map(|found| found.map(|value| value.to_vec()))
            .map_err(storage)
    }

    fn raw_scan(
        &self,
        space: Space,
        prefix: &[u8],
        limit: usize,
    ) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        read_guard()?;
        let mut out = Vec::new();
        for guard in self.view.prefix(self.spaces.of(space), prefix).take(limit) {
            let (key, value) = guard.into_inner().map_err(storage)?;
            out.push((key.to_vec(), value.to_vec()));
        }
        Ok(out)
    }

    fn raw_last(
        &self,
        space: Space,
        prefix: &[u8],
        limit: usize,
    ) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        read_guard()?;
        let mut out = Vec::new();
        let newest = self.view.prefix(self.spaces.of(space), prefix).rev();
        for guard in newest.take(limit) {
            let (key, value) = guard.into_inner().map_err(storage)?;
            out.push((key.to_vec(), value.to_vec()));
        }
        out.reverse();
        Ok(out)
    }
}

type Overlay = BTreeMap<(Space, Vec<u8>), Option<Vec<u8>>>;

/// One job's view while the writer runs it: its own changes, then the
/// changes of the jobs ahead of it in the same group, then the store.
pub struct WriteTxn<'a> {
    spaces: &'a Spaces,
    group: &'a Overlay,
    local: Overlay,
}

impl Reader for WriteTxn<'_> {
    fn raw_get(&self, space: Space, key: &[u8]) -> Result<Option<Vec<u8>>> {
        read_guard()?;
        let slot = (space, key.to_vec());
        if let Some(value) = self.local.get(&slot).or_else(|| self.group.get(&slot)) {
            return Ok(value.clone());
        }
        self.spaces
            .of(space)
            .get(key)
            .map(|found| found.map(|value| value.to_vec()))
            .map_err(storage)
    }

    fn raw_scan(
        &self,
        space: Space,
        prefix: &[u8],
        limit: usize,
    ) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        read_guard()?;
        let mut merged = BTreeMap::new();
        for guard in self.spaces.of(space).prefix(prefix) {
            let (key, value) = guard.into_inner().map_err(storage)?;
            merged.insert(key.to_vec(), value.to_vec());
        }
        for layer in [self.group, &self.local] {
            for ((_, key), value) in layer
                .range((space, prefix.to_vec())..)
                .take_while(|((at, key), _)| *at == space && key.starts_with(prefix))
            {
                match value {
                    Some(value) => merged.insert(key.clone(), value.clone()),
                    None => merged.remove(key),
                };
            }
        }
        Ok(merged.into_iter().take(limit).collect())
    }
}

impl WriteTxn<'_> {
    pub fn raw_put(&mut self, space: Space, key: Vec<u8>, value: Vec<u8>) {
        self.local.insert((space, key), Some(value));
    }

    pub fn raw_delete(&mut self, space: Space, key: Vec<u8>) {
        self.local.insert((space, key), None);
    }

    /// Store `row`, replacing the row with the same key, and keep its
    /// index entries current.
    pub fn put(&mut self, row: &Row) -> Result<()> {
        let table = row.table;
        let primary = row.primary()?;
        let refs = primary.iter().map(String::as_str).collect::<Vec<_>>();
        let key = key_of(table.tag, &refs);
        if !table.indexes.is_empty() {
            let previous = self
                .raw_get(table.space, &key)?
                .map(|bytes| Row::decode(table, &bytes))
                .transpose()?;
            for index in table.indexes {
                let stale = previous
                    .as_ref()
                    .map(|old| index_key(index, old))
                    .transpose()?
                    .flatten();
                let current = index_key(index, row)?;
                if stale == current {
                    continue;
                }
                if let Some(stale) = stale {
                    self.raw_delete(Space::Index, stale);
                }
                if let Some(current) = current {
                    self.raw_put(Space::Index, current, Vec::new());
                }
            }
        }
        self.raw_put(table.space, key, row.encode());
        Ok(())
    }

    /// `put` that refuses to replace an existing row.
    pub fn insert(&mut self, row: &Row) -> Result<()> {
        let primary = row.primary()?;
        let refs = primary.iter().map(String::as_str).collect::<Vec<_>>();
        if self.exists(row.table, &refs)? {
            return Err(error::conflict(
                "storage",
                "The write conflicted with stored state.",
            ));
        }
        self.put(row)
    }

    pub fn delete(&mut self, table: &'static Table, key: &[&str]) -> Result<()> {
        let Some(row) = self.get(table, key)? else {
            return Ok(());
        };
        for index in table.indexes {
            if let Some(entry) = index_key(index, &row)? {
                self.raw_delete(Space::Index, entry);
            }
        }
        self.raw_delete(table.space, key_of(table.tag, key));
        Ok(())
    }

    pub fn put_meta(&mut self, key: &str, value: &str) -> Result<()> {
        self.put(&Row::new(&META, vec![Value::from(key), Value::from(value)]))
    }

    pub fn audit(
        &mut self,
        namespace_id: Option<&str>,
        actor: &str,
        action: &str,
        detail_json: &str,
    ) -> Result<()> {
        self.put(&Row::new(
            &AUDIT,
            vec![
                Value::from(hashes_and_random_ids::random_id()?),
                namespace_id.map_or(Value::Null, Value::from),
                Value::from(time_utc::now()),
                Value::from(actor),
                Value::from(action),
                Value::from(detail_json),
            ],
        ))
    }

    /// Advance the namespace generation and return the new value.
    pub fn publish(&mut self, namespace_id: &str) -> Result<i64> {
        let mut row = self
            .get(&NAMESPACES, &[namespace_id])?
            .ok_or_else(|| error::missing("namespace"))?;
        let generation = row.integer("generation")? + 1;
        row.set("generation", Value::from(generation))?;
        self.put(&row)?;
        Ok(generation)
    }

    fn shift_df(&mut self, namespace_id: &str, term: &str, by: i64) -> Result<()> {
        let key = key_of(TERM_DF, &[namespace_id, term]);
        let df = self.term_df(namespace_id, term)? + by;
        if df > 0 {
            self.raw_put(Space::Index, key, df.to_le_bytes().to_vec());
        } else {
            self.raw_delete(Space::Index, key);
        }
        Ok(())
    }

    /// Index `text_value` for a record, or remove the record from the
    /// lexical and vector indexes when it is not eligible.
    pub fn replace_postings(
        &mut self,
        namespace_id: &str,
        record_id: &str,
        text_value: &str,
        eligible: bool,
    ) -> Result<()> {
        let mut counts = BTreeMap::new();
        if eligible {
            for token in text_tokens::tokens(text_value) {
                *counts.entry(token).or_insert(0) += 1;
            }
        }
        self.replace_terms(namespace_id, record_id, &counts)
    }

    /// Replace a record's postings with `current`. An empty map removes the
    /// record from the lexical and vector indexes.
    pub fn replace_terms(
        &mut self,
        namespace_id: &str,
        record_id: &str,
        current: &BTreeMap<String, i64>,
    ) -> Result<()> {
        let terms_key = key_of(RECORD_TERMS, &[namespace_id, record_id]);
        let mut previous = BTreeSet::new();
        if let Some(bytes) = self.raw_get(Space::Index, &terms_key)? {
            for term in json::parse(&bytes)?.as_array().unwrap_or(&[]) {
                if let Some(term) = term.as_str() {
                    previous.insert(term.to_string());
                }
            }
        }
        for term in &previous {
            if !current.contains_key(term) {
                self.raw_delete(
                    Space::Index,
                    key_of(POSTING, &[namespace_id, term, record_id]),
                );
                self.shift_df(namespace_id, term, -1)?;
            }
        }
        for (term, tf) in current {
            self.raw_put(
                Space::Index,
                key_of(POSTING, &[namespace_id, term, record_id]),
                tf.to_le_bytes().to_vec(),
            );
            if !previous.contains(term) {
                self.shift_df(namespace_id, term, 1)?;
            }
        }
        let length_key = key_of(DOC_LEN, &[namespace_id, record_id]);
        let total_key = key_of(LEN_TOTAL, &[namespace_id]);
        let length: i64 = current.values().sum();
        let total = self.len_total(namespace_id)? - self.doc_len(namespace_id, record_id)? + length;
        self.raw_put(Space::Index, total_key, total.max(0).to_le_bytes().to_vec());
        if current.is_empty() {
            self.raw_delete(Space::Index, terms_key);
            self.raw_delete(Space::Index, length_key);
            self.delete_vector(namespace_id, record_id);
        } else {
            let terms = Value::Array(
                current
                    .keys()
                    .map(|term| Value::from(term.as_str()))
                    .collect(),
            );
            self.raw_put(Space::Index, terms_key, terms.canonical().into_bytes());
            self.raw_put(Space::Index, length_key, length.to_le_bytes().to_vec());
        }
        Ok(())
    }

    /// Set or remove the listing entry of a page.
    pub fn set_catalog(&mut self, namespace_id: &str, key: &str, entry: Option<&Value>) {
        let stored = key_of(CATALOG, &[namespace_id, key]);
        match entry {
            Some(entry) => self.raw_put(Space::Index, stored, entry.canonical().into_bytes()),
            None => self.raw_delete(Space::Index, stored),
        }
    }

    /// Replace the edges leaving a record with `(relation, target)` pairs.
    pub fn replace_edges(
        &mut self,
        namespace_id: &str,
        record_id: &str,
        edges: &[(String, String)],
    ) -> Result<()> {
        for (relation, target) in self.edges_out(namespace_id, record_id)? {
            self.raw_delete(
                Space::Index,
                key_of(EDGE_OUT, &[namespace_id, record_id, &relation, &target]),
            );
            self.raw_delete(
                Space::Index,
                key_of(EDGE_IN, &[namespace_id, &target, &relation, record_id]),
            );
        }
        for (relation, target) in edges {
            self.raw_put(
                Space::Index,
                key_of(EDGE_OUT, &[namespace_id, record_id, relation, target]),
                Vec::new(),
            );
            self.raw_put(
                Space::Index,
                key_of(EDGE_IN, &[namespace_id, target, relation, record_id]),
                Vec::new(),
            );
        }
        Ok(())
    }

    pub fn put_vector(&mut self, namespace_id: &str, record_id: &str, vector: Vec<u8>) {
        self.raw_put(
            Space::Index,
            key_of(VECTOR, &[namespace_id, record_id]),
            vector,
        );
    }

    pub fn delete_vector(&mut self, namespace_id: &str, record_id: &str) {
        self.raw_delete(Space::Index, key_of(VECTOR, &[namespace_id, record_id]));
    }

    pub fn replace_citations(
        &mut self,
        namespace_id: &str,
        record_id: &str,
        evidence_ids: &[String],
    ) -> Result<()> {
        for row in self.find(&CITATIONS, "record", &[namespace_id, record_id])? {
            let evidence_id = row.text("evidence_id")?;
            self.delete(&CITATIONS, &[namespace_id, &evidence_id, record_id])?;
        }
        for evidence_id in evidence_ids {
            self.put(&Row::new(
                &CITATIONS,
                vec![
                    Value::from(namespace_id),
                    Value::from(evidence_id.as_str()),
                    Value::from(record_id),
                ],
            ))?;
        }
        Ok(())
    }
}

type Outcome = Result<Box<dyn Any + Send>>;
type Job = Box<dyn FnOnce(&mut WriteTxn<'_>) -> Outcome + Send>;

struct Request {
    job: Job,
    deadline: Instant,
    trace_id: String,
    reply: mpsc::SyncSender<Outcome>,
}

struct Inner {
    db: Database,
    spaces: Arc<Spaces>,
    queue: Option<mpsc::Sender<Request>>,
    writer: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        // Closing the queue lets the writer finish what is queued and stop.
        self.queue.take();
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

#[derive(Clone)]
pub struct Store {
    inner: Arc<Inner>,
}

impl Store {
    /// Create an empty store. The path must not exist.
    pub fn create(path: &Path) -> Result<Self> {
        if path.exists() {
            return Err(error::conflict("store", "The store already exists."));
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| unavailable("store", error.to_string()))?;
        }
        Self::start(path)
    }

    /// Move what the journal holds into table files, so the next open has
    /// little to replay. For a store just filled at once, as a restore does.
    pub fn settle(&self) -> Result<()> {
        let spaces = &self.inner.spaces;
        for space in [&spaces.rows, &spaces.index, &spaces.log] {
            space.rotate_memtable_and_wait().map_err(storage)?;
        }
        self.inner.db.persist(PersistMode::SyncAll).map_err(storage)
    }

    /// Open an initialized store. Never creates one.
    pub fn open(path: &Path) -> Result<Self> {
        let store = Self::open_any(path)?;
        if store.snapshot().meta("schema_version")?.as_deref() != Some("1") {
            return Err(corrupt(
                "store",
                "Stored schema version is not the supported version.",
            ));
        }
        Ok(store)
    }

    /// Open a store that may have stopped before its first commit.
    pub fn open_any(path: &Path) -> Result<Self> {
        if !path.is_dir() {
            return Err(error::invalid(
                "store",
                "The configured store does not exist. Read-only commands do not create it.",
            ));
        }
        Self::start(path)
    }

    fn start(path: &Path) -> Result<Self> {
        let db = Database::builder(path)
            .cache_size(CACHE_BYTES)
            .max_journaling_size(JOURNAL_BYTES)
            .open()
            .map_err(storage)?;
        let space = |name: &str| {
            db.keyspace(name, KeyspaceCreateOptions::default)
                .map_err(storage)
        };
        let spaces = Arc::new(Spaces {
            rows: space("rows")?,
            index: space("index")?,
            log: space("log")?,
        });
        let (queue, pending) = mpsc::channel::<Request>();
        let writer = {
            let db = db.clone();
            let spaces = Arc::clone(&spaces);
            std::thread::Builder::new()
                .name("ake-writer".to_string())
                .spawn(move || write_loop(&db, &spaces, &pending))
                .map_err(|error| {
                    unavailable("store", "The store writer could not start.")
                        .with_io("spawn_writer", &error)
                })?
        };
        Ok(Self {
            inner: Arc::new(Inner {
                db,
                spaces,
                queue: Some(queue),
                writer: Some(writer),
            }),
        })
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            spaces: Arc::clone(&self.inner.spaces),
            view: self.inner.db.snapshot(),
        }
    }

    /// Run `job` on the writer thread and return once its changes are
    /// durable. A job that returns an error changes nothing. A job that has
    /// not started by `deadline` is refused.
    pub fn write<T: Send + 'static>(
        &self,
        deadline: Instant,
        job: impl FnOnce(&mut WriteTxn<'_>) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let stopped = || unavailable("storage", "The store writer has stopped.");
        let (reply, outcome) = mpsc::sync_channel(1);
        let request = Request {
            job: Box::new(move |txn| job(txn).map(|value| Box::new(value) as Box<dyn Any + Send>)),
            deadline,
            trace_id: trace_id::current_or_new(),
            reply,
        };
        self.inner
            .queue
            .as_ref()
            .ok_or_else(stopped)?
            .send(request)
            .map_err(|_| stopped())?;
        let value = outcome.recv().map_err(|_| stopped())??;
        value
            .downcast::<T>()
            .map(|boxed| *boxed)
            .map_err(|_| error::internal("storage", "The writer returned an unexpected value."))
    }
}

/// Commit one group, telling apart a loss before the journal from one
/// during it. A process already known lost, or a database Fjall poisoned
/// (checked under the journal lock before any byte is written), wrote
/// nothing: `store_lost`, which a client may repeat. Any other loss came
/// from the journal write or its flush: `write_uncertain`, never repeated.
fn commit(batch: fjall::OwnedWriteBatch) -> Result<()> {
    if is_lost() {
        return Err(store_lost());
    }
    let outcome = match simulated_loss() {
        Some(io) => Err(fjall::Error::Io(io)),
        None => batch.commit(),
    };
    match outcome {
        Ok(()) => Ok(()),
        Err(fjall::Error::Poisoned) => Err(storage(fjall::Error::Poisoned)),
        Err(other) => {
            let mapped = storage(other);
            if is_lost() {
                Err(write_uncertain(&mapped))
            } else {
                Err(mapped)
            }
        }
    }
}

fn write_loop(db: &Database, spaces: &Spaces, pending: &mpsc::Receiver<Request>) {
    while let Ok(first) = pending.recv() {
        let mut requests = vec![first];
        while requests.len() < MAX_GROUP {
            match pending.try_recv() {
                Ok(request) => requests.push(request),
                Err(_) => break,
            }
        }
        let mut group = Overlay::new();
        let mut commit_trace = None;
        let mut answers = Vec::with_capacity(requests.len());
        for request in requests {
            trace_id::set_trace(request.trace_id);
            let outcome = if Instant::now() >= request.deadline {
                Err(error::Error::new(
                    error::Code::BudgetExceeded,
                    "storage",
                    "The request deadline elapsed while waiting to write.",
                ))
            } else {
                let mut txn = WriteTxn {
                    spaces,
                    group: &group,
                    local: Overlay::new(),
                };
                // One job that panics fails alone. Its changes are dropped
                // with its overlay and the writer keeps serving.
                let job = request.job;
                let outcome =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&mut txn)))
                        .unwrap_or_else(|_| {
                            Err(error::internal(
                                "storage",
                                "A write job failed unexpectedly.",
                            ))
                        });
                let local = txn.local;
                if outcome.is_ok() {
                    if !local.is_empty() && commit_trace.is_none() {
                        commit_trace = Some(trace_id::current_trace());
                    }
                    group.extend(local);
                }
                outcome
            };
            answers.push((request.reply, outcome));
        }
        let committed = if group.is_empty() {
            Ok(())
        } else {
            trace_id::set_trace(commit_trace.expect("nonempty group has a contributing request"));
            fault("before_commit");
            let mut batch = db.batch().durability(Some(PersistMode::SyncAll));
            for ((space, key), value) in group {
                match value {
                    Some(value) => batch.insert(spaces.of(space), key, value),
                    None => batch.remove(spaces.of(space), key),
                }
            }
            let committed = commit(batch);
            if committed.is_ok() {
                fault("after_commit");
            }
            committed
        };
        for (reply, outcome) in answers {
            let outcome = match (&committed, outcome) {
                (Err(error), Ok(_)) => Err(error.clone()),
                (_, outcome) => outcome,
            };
            let _ = reply.send(outcome);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lost_device_is_its_own_code_and_other_failures_are_not() {
        // `storage` of a lost device marks this whole process lost, which
        // would fail every other test here; check the parts instead.
        let other = storage(fjall::Error::Locked);
        assert_eq!(other.stable, "ake.storage.storage_operation_rejected");
        assert!(!is_lost());
        assert!(lost(&fjall::Error::Io(std::io::Error::from_raw_os_error(
            21
        ))));
        assert!(lost(&fjall::Error::Poisoned));
        assert!(!lost(&fjall::Error::Io(std::io::Error::from_raw_os_error(
            5
        ))));
        let gone = store_lost();
        assert_eq!(gone.stable, "ake.storage.store_volume_lost");
        assert_eq!(gone.code.exit_code(), 6);
        let uncertain = write_uncertain(&gone.with_cause("storage", "os error 21"));
        assert_eq!(
            uncertain.stable,
            "ake.storage.store_volume_lost_write_uncertain"
        );
        assert_eq!(uncertain.cause[0].code, "ake.os.call_rejected");
    }

    /// A directory of one test, removed when the test ends, pass or fail.
    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Declare the guard before the store, so the store closes first.
    fn scratch(name: &str) -> (Scratch, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "ake-store-{name}-{}-{}",
            std::process::id(),
            hashes_and_random_ids::random_id().expect("id")
        ));
        std::fs::create_dir_all(&dir).expect("scratch");
        let path = dir.join("store");
        (Scratch(dir), path)
    }

    fn soon() -> Instant {
        Instant::now() + Duration::from_secs(30)
    }

    fn record(namespace: &str, id: &str, key: &str) -> Row {
        Row::new(
            &RECORDS,
            vec![
                Value::from(namespace),
                Value::from(id),
                Value::from(key),
                Value::from("rev"),
                Value::from(1),
                Value::from("active"),
                Value::from("{}"),
                Value::from(1),
            ],
        )
    }

    #[test]
    fn key_parts_survive_separator_bytes() {
        let key = key_of("r", &["a\0b", "c\u{1}d", ""]);
        assert_eq!(parts_of(&key).expect("parts"), vec!["a\0b", "c\u{1}d", ""]);
        // "ns1" must not be a prefix of "ns10".
        assert!(!key_of("r", &["ns10", "x"]).starts_with(&prefix_of("r", &["ns1"])));
    }

    #[test]
    fn failed_job_changes_nothing_and_later_jobs_see_earlier_ones() {
        let (_scratch, path) = scratch("group");
        let store = Store::create(&path).expect("create");
        store
            .write(soon(), |txn| txn.put(&record("ns", "one", "k1")))
            .expect("first");
        let failed: Result<()> = store.write(soon(), |txn| {
            txn.put(&record("ns", "two", "k2"))?;
            Err(error::invalid("test", "abandon"))
        });
        assert!(failed.is_err());
        let seen = store
            .write(soon(), |txn| {
                txn.put(&record("ns", "three", "k3"))?;
                Ok(txn.scan(&RECORDS, &["ns"])?.len())
            })
            .expect("third");
        assert_eq!(seen, 2);
        let view = store.snapshot();
        assert!(view.get(&RECORDS, &["ns", "two"]).expect("get").is_none());
        assert_eq!(
            view.find(&RECORDS, "key", &["ns", "k3"])
                .expect("find")
                .len(),
            1
        );
    }

    #[test]
    fn index_follows_a_changed_column_and_a_delete() {
        let (_scratch, path) = scratch("index");
        let store = Store::create(&path).expect("create");
        store
            .write(soon(), |txn| {
                txn.put(&record("ns", "one", "old"))?;
                txn.put(&record("ns", "one", "new"))
            })
            .expect("write");
        let view = store.snapshot();
        assert!(
            view.find(&RECORDS, "key", &["ns", "old"])
                .expect("old")
                .is_empty()
        );
        assert_eq!(
            view.find(&RECORDS, "key", &["ns", "new"])
                .expect("new")
                .len(),
            1
        );
        store
            .write(soon(), |txn| txn.delete(&RECORDS, &["ns", "one"]))
            .expect("delete");
        assert!(
            store
                .snapshot()
                .find(&RECORDS, "key", &["ns", "new"])
                .expect("gone")
                .is_empty()
        );
    }

    #[test]
    fn postings_keep_document_frequency_exact() {
        let (_scratch, path) = scratch("postings");
        let store = Store::create(&path).expect("create");
        store
            .write(soon(), |txn| {
                txn.replace_postings("ns", "one", "alpha beta", true)?;
                txn.replace_postings("ns", "two", "alpha gamma", true)?;
                txn.replace_postings("ns", "one", "alpha delta", true)
            })
            .expect("index");
        let view = store.snapshot();
        assert_eq!(view.term_df("ns", "alpha").expect("df"), 2);
        assert_eq!(view.term_df("ns", "beta").expect("df"), 0);
        assert_eq!(view.postings("ns", "delta").expect("postings").len(), 1);
        store
            .write(soon(), |txn| txn.replace_postings("ns", "one", "", false))
            .expect("remove");
        let view = store.snapshot();
        assert_eq!(view.term_df("ns", "alpha").expect("df"), 1);
        assert!(view.postings("ns", "delta").expect("postings").is_empty());
    }

    #[test]
    fn committed_rows_survive_reopen() {
        let (_scratch, path) = scratch("reopen");
        let store = Store::create(&path).expect("create");
        store
            .write(soon(), |txn| {
                txn.put_meta("schema_version", "1")?;
                txn.put(&record("ns", "one", "k1"))
            })
            .expect("write");
        drop(store);
        let store = Store::open(&path).expect("open");
        assert!(
            store
                .snapshot()
                .get(&RECORDS, &["ns", "one"])
                .expect("get")
                .is_some()
        );
    }
}
