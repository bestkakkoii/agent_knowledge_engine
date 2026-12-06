//! Turso MVCC store. Lexical postings commit in the same transaction as
//! the canonical rows, so the production index does not need an outbox.

use crate::analyzer;
use crate::crypto;
use crate::error::{map_db, unavailable, Result};
use crate::time_utc;
use std::collections::BTreeMap;
use std::path::Path;
use turso::transaction::TransactionBehavior;
use turso::{Builder, Connection, Database, Value};

pub const SCHEMA: &str = "
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE namespaces (
  namespace_id TEXT PRIMARY KEY,
  epoch TEXT NOT NULL,
  policy_revision INTEGER NOT NULL,
  generation INTEGER NOT NULL,
  default_classification TEXT NOT NULL,
  policy_json TEXT NOT NULL,
  active_records INTEGER NOT NULL,
  created_at TEXT NOT NULL
);
CREATE TABLE credentials (
  credential_id TEXT PRIMARY KEY,
  principal_id TEXT NOT NULL,
  token_hash TEXT NOT NULL UNIQUE,
  namespace_id TEXT,
  actions_json TEXT NOT NULL,
  owner_admin INTEGER NOT NULL,
  expires_at TEXT NOT NULL,
  revoked_at TEXT,
  created_at TEXT NOT NULL
);
CREATE TABLE evidence (
  namespace_id TEXT NOT NULL,
  evidence_id TEXT NOT NULL,
  classification TEXT NOT NULL,
  body TEXT NOT NULL,
  body_sha256 TEXT NOT NULL,
  media_type TEXT NOT NULL,
  source_json TEXT NOT NULL,
  encoding TEXT NOT NULL,
  created_at TEXT NOT NULL,
  content_sha TEXT NOT NULL,
  withdrawn INTEGER NOT NULL,
  PRIMARY KEY (namespace_id, evidence_id)
);
CREATE TABLE withdrawals (
  namespace_id TEXT NOT NULL,
  event_id TEXT NOT NULL,
  evidence_id TEXT NOT NULL,
  body_sha256 TEXT NOT NULL,
  reason TEXT NOT NULL,
  recorded_at TEXT NOT NULL,
  PRIMARY KEY (namespace_id, event_id)
);
CREATE TABLE records (
  namespace_id TEXT NOT NULL,
  record_id TEXT NOT NULL,
  key TEXT NOT NULL,
  head_revision_id TEXT NOT NULL,
  head_number INTEGER NOT NULL,
  lifecycle TEXT NOT NULL,
  document_json TEXT NOT NULL,
  eligible INTEGER NOT NULL,
  PRIMARY KEY (namespace_id, record_id)
);
CREATE UNIQUE INDEX records_key ON records (namespace_id, key);
CREATE TABLE revisions (
  namespace_id TEXT NOT NULL,
  revision_id TEXT NOT NULL,
  record_id TEXT NOT NULL,
  revision_number INTEGER NOT NULL,
  document_json TEXT NOT NULL,
  PRIMARY KEY (namespace_id, revision_id)
);
CREATE TABLE citations (
  namespace_id TEXT NOT NULL,
  evidence_id TEXT NOT NULL,
  record_id TEXT NOT NULL,
  PRIMARY KEY (namespace_id, evidence_id, record_id)
);
CREATE TABLE postings (
  namespace_id TEXT NOT NULL,
  term TEXT NOT NULL,
  record_id TEXT NOT NULL,
  revision_id TEXT NOT NULL,
  tf INTEGER NOT NULL,
  PRIMARY KEY (namespace_id, term, record_id)
);
CREATE TABLE term_df (
  namespace_id TEXT NOT NULL,
  term TEXT NOT NULL,
  df INTEGER NOT NULL,
  PRIMARY KEY (namespace_id, term)
);
CREATE TABLE vectors (
  namespace_id TEXT NOT NULL,
  record_id TEXT NOT NULL,
  revision_id TEXT NOT NULL,
  vector BLOB NOT NULL,
  PRIMARY KEY (namespace_id, record_id)
);
CREATE TABLE idempotency (
  namespace_id TEXT NOT NULL,
  principal_id TEXT NOT NULL,
  operation TEXT NOT NULL,
  idempotency_key TEXT NOT NULL,
  request_hash TEXT NOT NULL,
  receipt_json TEXT NOT NULL,
  created_at TEXT NOT NULL,
  PRIMARY KEY (namespace_id, principal_id, operation, idempotency_key)
);
CREATE TABLE plans (
  namespace_id TEXT NOT NULL,
  plan_id TEXT NOT NULL,
  principal_id TEXT NOT NULL,
  manifest_json TEXT NOT NULL,
  created_at TEXT NOT NULL,
  consumed INTEGER NOT NULL,
  PRIMARY KEY (namespace_id, plan_id)
);
CREATE TABLE jobs (
  namespace_id TEXT NOT NULL,
  job_id TEXT NOT NULL,
  kind TEXT NOT NULL,
  state TEXT NOT NULL,
  attempts INTEGER NOT NULL,
  detail_json TEXT NOT NULL,
  PRIMARY KEY (namespace_id, job_id)
);
CREATE TABLE audit_log (
  audit_id TEXT PRIMARY KEY,
  namespace_id TEXT,
  at TEXT NOT NULL,
  actor TEXT NOT NULL,
  action TEXT NOT NULL,
  detail_json TEXT NOT NULL
);
CREATE TABLE bridges (
  bridge_id TEXT PRIMARY KEY,
  source_namespace_id TEXT NOT NULL,
  target_namespace_id TEXT NOT NULL,
  detail_json TEXT NOT NULL,
  created_at TEXT NOT NULL
);
";

#[derive(Clone)]
pub struct Store {
    pub db: Database,
    pub semantic_enabled: bool,
}

impl Store {
    pub async fn create(path: &Path) -> Result<Self> {
        if path.exists() {
            return Err(crate::error::conflict("store", "The database file already exists."));
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| unavailable("store", error.to_string()))?;
        }
        let db = open_db(path).await?;
        let conn = connect(&db).await?;
        conn.execute_batch(SCHEMA).await.map_err(|error| map_db("store", error))?;
        Ok(Self {
            db,
            semantic_enabled: false,
        })
    }

    pub async fn open(path: &Path, semantic_enabled: bool) -> Result<Self> {
        if !path.is_file() {
            return Err(crate::error::invalid(
                "store",
                "The configured database does not exist. Read-only commands do not create it.",
            ));
        }
        let db = open_db(path).await?;
        let conn = connect(&db).await?;
        let version = meta(&conn, "schema_version").await?;
        if version.as_deref() != Some("1") {
            return Err(crate::error::corrupt(
                "store",
                "Stored schema version is not the supported version.",
            ));
        }
        Ok(Self { db, semantic_enabled })
    }
}

pub async fn open_db(path: &Path) -> Result<Database> {
    let text = path
        .to_str()
        .ok_or_else(|| crate::error::invalid("store", "Database path must be valid Unicode."))?;
    Builder::new_local(text)
        .build()
        .await
        .map_err(|error| map_db("store", error))
}

pub async fn connect(db: &Database) -> Result<Connection> {
    let conn = db.connect().map_err(|error| map_db("store", error))?;
    conn.execute("PRAGMA journal_mode = mvcc", ())
        .await
        .map_err(|error| map_db("store", error))?;
    conn.execute("PRAGMA synchronous = FULL", ())
        .await
        .map_err(|error| map_db("store", error))?;
    Ok(conn)
}

/// Bounded storage attempts. This body was edited after the last passing
/// release tests and has not been rebuilt. The previous binary's eight-client
/// ingest failed with `cannot rollback - no transaction is active`.
pub async fn retry<T>(
    db: &Database,
    mut operation: impl AsyncFnMut(&Connection) -> Result<T>,
) -> Result<T> {
    let mut last = unavailable("storage", "Storage retries were exhausted.");
    for _ in 0..8 {
        let mut conn = connect(db).await?;
        let tx = match begin(&mut conn).await {
            Ok(tx) => tx,
            Err(error) if error.code == crate::error::Code::Unavailable => {
                last = error;
                continue;
            }
            Err(error) => return Err(error),
        };
        match operation(&tx).await {
            Ok(value) => {
                fault("before_commit");
                match tx.commit().await {
                    Ok(()) => {
                        fault("after_commit");
                        return Ok(value);
                    }
                    Err(error) => {
                        last = map_db("storage", error);
                        // Commit may already have aborted the transaction.
                        let _ = conn.execute("ROLLBACK", ()).await;
                    }
                }
            }
            Err(error) => {
                // A conflict can clear the transaction before this rollback.
                // The connection is dropped with the attempt, so a failed
                // rollback must not hide a retryable outcome.
                let _ = tx.rollback().await;
                if error.code == crate::error::Code::Unavailable {
                    last = error;
                } else {
                    return Err(error);
                }
            }
        }
    }
    Err(last)
}

pub async fn begin(conn: &mut Connection) -> Result<turso::transaction::Transaction<'_>> {
    conn.transaction_with_behavior(TransactionBehavior::Concurrent)
        .await
        .map_err(|error| map_db("storage", error))
}

pub fn fault(boundary: &str) {
    if std::env::var("AKE_FAULT").ok().as_deref() == Some(boundary) {
        std::process::exit(91);
    }
}

pub async fn exec(conn: &Connection, statement: &str, params: Vec<Value>) -> Result<u64> {
    conn.execute(statement, turso::params::Params::Positional(params))
        .await
        .map_err(|error| map_db("storage", error))
}

pub async fn query(conn: &Connection, statement: &str, params: Vec<Value>) -> Result<Vec<Vec<Value>>> {
    let mut cursor = conn
        .query(statement, turso::params::Params::Positional(params))
        .await
        .map_err(|error| map_db("storage", error))?;
    let mut out = Vec::new();
    loop {
        match cursor.next().await.map_err(|error| map_db("storage", error))? {
            None => break,
            Some(row) => {
                let mut values = Vec::new();
                let mut index = 0;
                loop {
                    match row.get_value(index) {
                        Ok(value) => values.push(value),
                        Err(_) => break,
                    }
                    index += 1;
                }
                out.push(values);
            }
        }
    }
    Ok(out)
}

pub fn text(row: &[Value], index: usize) -> Result<String> {
    match row.get(index) {
        Some(Value::Text(value)) => Ok(value.clone()),
        _ => Err(crate::error::corrupt("storage", "Expected a text column.")),
    }
}

pub fn integer(row: &[Value], index: usize) -> Result<i64> {
    match row.get(index) {
        Some(Value::Integer(value)) => Ok(*value),
        _ => Err(crate::error::corrupt("storage", "Expected an integer column.")),
    }
}

pub fn t(value: &str) -> Value {
    Value::Text(value.to_string())
}

pub async fn meta(conn: &Connection, key: &str) -> Result<Option<String>> {
    let rows = query(conn, "SELECT value FROM meta WHERE key = ?1", vec![t(key)]).await?;
    match rows.first() {
        Some(row) => Ok(Some(text(row, 0)?)),
        None => Ok(None),
    }
}

pub async fn put_meta(conn: &Connection, key: &str, value: &str) -> Result<()> {
    exec(
        conn,
        "INSERT INTO meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        vec![t(key), t(value)],
    )
    .await?;
    Ok(())
}

pub async fn audit(
    conn: &Connection,
    namespace_id: Option<&str>,
    actor: &str,
    action: &str,
    detail_json: &str,
) -> Result<()> {
    let id = crypto::random_id()?;
    exec(
        conn,
        "INSERT INTO audit_log (audit_id, namespace_id, at, actor, action, detail_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        vec![
            t(&id),
            match namespace_id {
                Some(value) => t(value),
                None => Value::Null,
            },
            t(&time_utc::now()),
            t(actor),
            t(action),
            t(detail_json),
        ],
    )
    .await?;
    Ok(())
}

pub async fn publish(conn: &Connection, namespace_id: &str) -> Result<i64> {
    exec(
        conn,
        "UPDATE namespaces SET generation = generation + 1 WHERE namespace_id = ?1",
        vec![t(namespace_id)],
    )
    .await?;
    let rows = query(
        conn,
        "SELECT generation FROM namespaces WHERE namespace_id = ?1",
        vec![t(namespace_id)],
    )
    .await?;
    let row = rows
        .first()
        .ok_or_else(|| crate::error::missing("namespace"))?;
    Ok(integer(row, 0)?)
}

pub fn term_counts(text_value: &str) -> BTreeMap<String, i64> {
    let mut counts = BTreeMap::new();
    for token in analyzer::tokens(text_value) {
        *counts.entry(token).or_insert(0) += 1;
    }
    counts
}

pub async fn replace_postings(
    conn: &Connection,
    namespace_id: &str,
    record_id: &str,
    revision_id: &str,
    text_value: &str,
    eligible: bool,
) -> Result<()> {
    let existing = query(
        conn,
        "SELECT term FROM postings WHERE namespace_id = ?1 AND record_id = ?2",
        vec![t(namespace_id), t(record_id)],
    )
    .await?;
    for row in &existing {
        let term = text(row, 0)?;
        exec(
            conn,
            "UPDATE term_df SET df = df - 1 WHERE namespace_id = ?1 AND term = ?2 AND df > 0",
            vec![t(namespace_id), t(&term)],
        )
        .await?;
    }
    exec(
        conn,
        "DELETE FROM postings WHERE namespace_id = ?1 AND record_id = ?2",
        vec![t(namespace_id), t(record_id)],
    )
    .await?;
    exec(
        conn,
        "DELETE FROM term_df WHERE namespace_id = ?1 AND df <= 0",
        vec![t(namespace_id)],
    )
    .await?;
    if !eligible {
        exec(
            conn,
            "DELETE FROM vectors WHERE namespace_id = ?1 AND record_id = ?2",
            vec![t(namespace_id), t(record_id)],
        )
        .await?;
        return Ok(());
    }
    for (term, tf) in term_counts(text_value) {
        exec(
            conn,
            "INSERT INTO postings (namespace_id, term, record_id, revision_id, tf)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            vec![
                t(namespace_id),
                t(&term),
                t(record_id),
                t(revision_id),
                Value::Integer(tf),
            ],
        )
        .await?;
        exec(
            conn,
            "INSERT INTO term_df (namespace_id, term, df) VALUES (?1, ?2, 1)
             ON CONFLICT(namespace_id, term) DO UPDATE SET df = df + 1",
            vec![t(namespace_id), t(&term)],
        )
        .await?;
    }
    Ok(())
}

pub fn hash_embedding(tokens: &BTreeMap<String, i64>, df_lookup: &dyn Fn(&str) -> i64, documents: i64) -> Vec<u8> {
    let mut accum = [0_f32; 256];
    for (term, tf) in tokens {
        let digest = crypto::sha256(term.as_bytes());
        let bucket = u16::from_le_bytes([digest[0], digest[1]]) as usize % 256;
        let sign = if digest[2] & 1 == 0 { 1.0 } else { -1.0 };
        let df = df_lookup(term).max(0);
        let idf = ((documents as f32 + 1.0) / (df as f32 + 1.0)).ln() + 1.0;
        let weight = (1.0 + (*tf as f32).ln()) * idf * sign;
        accum[bucket] += weight;
    }
    let mut bytes = Vec::with_capacity(256 * 4);
    for value in accum {
        bytes.extend_from_slice(&((value * 1000.0) as i32).to_le_bytes());
    }
    bytes
}

pub fn cosine(left: &[u8], right: &[u8]) -> f32 {
    if left.len() != 256 * 4 || right.len() != 256 * 4 {
        return 0.0;
    }
    let mut dot = 0_f32;
    let mut left_norm = 0_f32;
    let mut right_norm = 0_f32;
    for index in 0..256 {
        let a = i32::from_le_bytes(left[index * 4..index * 4 + 4].try_into().unwrap_or([0; 4])) as f32;
        let b = i32::from_le_bytes(right[index * 4..index * 4 + 4].try_into().unwrap_or([0; 4])) as f32;
        dot += a * b;
        left_norm += a * a;
        right_norm += b * b;
    }
    if left_norm == 0.0 || right_norm == 0.0 {
        0.0
    } else {
        dot / (left_norm.sqrt() * right_norm.sqrt())
    }
}

pub fn database_path(root: &Path) -> std::path::PathBuf {
    root.join("knowledge.db")
}

pub async fn replace_citations(
    conn: &Connection,
    namespace_id: &str,
    record_id: &str,
    evidence_ids: &[String],
) -> Result<()> {
    exec(
        conn,
        "DELETE FROM citations WHERE namespace_id = ?1 AND record_id = ?2",
        vec![t(namespace_id), t(record_id)],
    )
    .await?;
    for evidence_id in evidence_ids {
        exec(
            conn,
            "INSERT INTO citations (namespace_id, evidence_id, record_id) VALUES (?1, ?2, ?3)",
            vec![t(namespace_id), t(evidence_id), t(record_id)],
        )
        .await?;
    }
    Ok(())
}
