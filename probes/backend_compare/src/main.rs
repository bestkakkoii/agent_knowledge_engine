//! Screening probes for Turso MVCC and redb. Not a product backend.
//! Prints one JSON object per engine. Paths are omitted.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use redb::{Database, ReadableDatabase, ReadableTableMetadata, TableDefinition};
use turso::transaction::TransactionBehavior;
use turso::{Builder, Value};

const TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("records");

fn json_escape(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            ch if ch.is_control() => out.push(' '),
            ch => out.push(ch),
        }
    }
    out
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ake-probe-{name}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("scratch directory");
    dir
}

#[tokio::main(flavor = "multi_thread", worker_threads = 8)]
async fn main() {
    let mut args = std::env::args().skip(1);
    if let Some(mode) = args.next() {
        match mode.as_str() {
            "turso-child-commit" => turso_child(true).await,
            "turso-child-abort" => turso_child(false).await,
            "redb-child-commit" => redb_child(true),
            "redb-child-abort" => redb_child(false),
            other => {
                eprintln!("unknown mode {other}");
                std::process::exit(2);
            }
        }
        return;
    }
    let turso_report = turso_screen().await;
    let redb_report = redb_screen();
    println!("{turso_report}");
    println!("{redb_report}");
}

async fn turso_child(commit: bool) {
    let dir = std::env::args().nth(2).expect("dir");
    let path = PathBuf::from(&dir).join("child.db");
    let db = Builder::new_local(path.to_str().expect("utf8"))
        .build()
        .await
        .expect("open");
    let conn = db.connect().expect("connect");
    let _ = conn.execute("PRAGMA journal_mode = mvcc", ()).await;
    let _ = conn.execute("PRAGMA synchronous = FULL", ()).await;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS records (id TEXT PRIMARY KEY, body BLOB NOT NULL)",
        (),
    )
    .await
    .expect("schema");
    let mut conn = conn;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Concurrent)
        .await
        .expect("begin");
    tx.execute(
        "INSERT INTO records (id, body) VALUES (?1, ?2)",
        turso::params::Params::Positional(vec![
            Value::Text("child".to_string()),
            Value::Blob(vec![7; 64]),
        ]),
    )
    .await
    .expect("insert");
    if commit {
        tx.commit().await.expect("commit");
        std::process::exit(0);
    }
    std::process::exit(9);
}

async fn turso_screen() -> String {
    let dir = scratch("turso");
    let path = dir.join("screen.db");
    let path_text = path.to_str().expect("utf8").to_string();
    let started = Instant::now();
    let open_result = Builder::new_local(&path_text).build().await;
    let db = match open_result {
        Ok(db) => db,
        Err(error) => {
            return format!(
                "{{\"engine\":\"turso\",\"status\":\"open_failed\",\"error\":\"{}\"}}",
                json_escape(&error.to_string())
            );
        }
    };
    let conn = match db.connect() {
        Ok(conn) => conn,
        Err(error) => {
            return format!(
                "{{\"engine\":\"turso\",\"status\":\"connect_failed\",\"error\":\"{}\"}}",
                json_escape(&error.to_string())
            );
        }
    };
    let journal = match apply_pragma(&conn, "journal_mode", "mvcc").await {
        Ok(value) => value,
        Err(error) => {
            return format!(
                "{{\"engine\":\"turso\",\"status\":\"pragma_failed\",\"pragma\":\"journal_mode\",\"error\":\"{}\"}}",
                json_escape(&error)
            );
        }
    };
    let synchronous = match apply_pragma(&conn, "synchronous", "FULL").await {
        Ok(value) => value,
        Err(error) => {
            return format!(
                "{{\"engine\":\"turso\",\"status\":\"pragma_failed\",\"pragma\":\"synchronous\",\"journal_mode\":\"{}\",\"error\":\"{}\"}}",
                json_escape(&journal),
                json_escape(&error)
            );
        }
    };
    if let Err(error) = conn
        .execute(
            "CREATE TABLE records (id TEXT PRIMARY KEY, body BLOB NOT NULL)",
            (),
        )
        .await
    {
        return format!(
            "{{\"engine\":\"turso\",\"status\":\"schema_failed\",\"journal_mode\":\"{}\",\"synchronous\":\"{}\",\"error\":\"{}\"}}",
            json_escape(&journal),
            json_escape(&synchronous),
            json_escape(&error.to_string())
        );
    }
    drop(conn);

    let max_in_flight = Arc::new(AtomicUsize::new(0));
    let current = Arc::new(AtomicUsize::new(0));
    let failures = Arc::new(AtomicUsize::new(0));
    let mut tasks = Vec::new();
    let overlap_started = Instant::now();
    for worker in 0..8u32 {
        let db = db.clone();
        let max_in_flight = Arc::clone(&max_in_flight);
        let current = Arc::clone(&current);
        let failures = Arc::clone(&failures);
        tasks.push(tokio::spawn(async move {
            let mut conn = match db.connect() {
                Ok(conn) => conn,
                Err(_) => {
                    failures.fetch_add(1, Ordering::SeqCst);
                    return;
                }
            };
            for row in 0..4u32 {
                let begin = conn
                    .transaction_with_behavior(TransactionBehavior::Concurrent)
                    .await;
                let tx = match begin {
                    Ok(tx) => tx,
                    Err(_) => {
                        failures.fetch_add(1, Ordering::SeqCst);
                        return;
                    }
                };
                let now = current.fetch_add(1, Ordering::SeqCst) + 1;
                max_in_flight.fetch_max(now, Ordering::SeqCst);
                let id = format!("w{worker}-r{row}");
                let inserted = tx
                    .execute(
                        "INSERT INTO records (id, body) VALUES (?1, ?2)",
                        turso::params::Params::Positional(vec![
                            Value::Text(id),
                            Value::Blob(vec![1; 256]),
                        ]),
                    )
                    .await;
                tokio::time::sleep(Duration::from_millis(30)).await;
                current.fetch_sub(1, Ordering::SeqCst);
                if inserted.is_err() || tx.commit().await.is_err() {
                    failures.fetch_add(1, Ordering::SeqCst);
                }
            }
        }));
    }
    for task in tasks {
        let _ = task.await;
    }
    let overlap_ms = overlap_started.elapsed().as_millis();

    let durable = match count_rows(&db).await {
        Ok(count) => count,
        Err(_) => -1,
    };
    drop(db);
    let reopened = match Builder::new_local(&path_text).build().await {
        Ok(db) => count_rows(&db).await.unwrap_or(-2),
        Err(_) => -3,
    };

    let commit_child = turso_child_visible("turso-child-commit", &dir.join("commit")).await;
    let abort_child = turso_child_visible("turso-child-abort", &dir.join("abort")).await;
    let elapsed_ms = started.elapsed().as_millis();
    let _ = std::fs::remove_dir_all(&dir);
    format!(
        "{{\"engine\":\"turso\",\"status\":\"measured\",\"journal_mode\":\"{}\",\"synchronous\":\"{}\",\"workers\":8,\"transactions_per_worker\":4,\"payload_bytes\":256,\"sleep_inside_txn_ms\":30,\"max_in_flight\":{},\"overlap_failures\":{},\"overlap_ms\":{},\"rows_before_reopen\":{},\"rows_after_reopen\":{},\"child_commit_visible\":{},\"child_abort_visible\":{},\"elapsed_ms\":{}}}",
        json_escape(&journal),
        json_escape(&synchronous),
        max_in_flight.load(Ordering::SeqCst),
        failures.load(Ordering::SeqCst),
        overlap_ms,
        durable,
        reopened,
        commit_child,
        abort_child,
        elapsed_ms
    )
}

async fn apply_pragma(
    conn: &turso::Connection,
    name: &str,
    value: &str,
) -> Result<String, String> {
    conn.execute(format!("PRAGMA {name} = {value}"), ())
        .await
        .map_err(|error| error.to_string())?;
    let mut rows = conn
        .query(format!("PRAGMA {name}"), ())
        .await
        .map_err(|error| error.to_string())?;
    let Some(row) = rows.next().await.map_err(|error| error.to_string())? else {
        return Err("pragma returned no row".to_string());
    };
    match row.get_value(0).map_err(|error| error.to_string())? {
        Value::Text(text) => Ok(text),
        Value::Integer(value) => Ok(value.to_string()),
        other => Ok(format!("{other:?}")),
    }
}

async fn count_rows(db: &turso::Database) -> Result<i64, ()> {
    let conn = db.connect().map_err(|_| ())?;
    let mut rows = conn
        .query("SELECT count(*) FROM records", ())
        .await
        .map_err(|_| ())?;
    let row = rows.next().await.map_err(|_| ())?.ok_or(())?;
    match row.get_value(0).map_err(|_| ())? {
        Value::Integer(value) => Ok(value),
        _ => Err(()),
    }
}

fn redb_child(commit: bool) {
    let dir = std::env::args().nth(2).expect("dir");
    std::fs::create_dir_all(&dir).expect("dir");
    let path = PathBuf::from(&dir).join("child.redb");
    let db = Database::create(&path).expect("create");
    let txn = db.begin_write().expect("write");
    {
        let mut table = txn.open_table(TABLE).expect("table");
        table.insert("child", &vec![7u8; 64].as_slice()).expect("insert");
    }
    if commit {
        txn.commit().expect("commit");
        std::process::exit(0);
    }
    std::process::exit(9);
}

fn redb_screen() -> String {
    let dir = scratch("redb");
    let path = dir.join("screen.redb");
    let started = Instant::now();
    let db = match Database::create(&path) {
        Ok(db) => db,
        Err(error) => {
            return format!(
                "{{\"engine\":\"redb\",\"status\":\"open_failed\",\"error\":\"{}\"}}",
                json_escape(&error.to_string())
            );
        }
    };
    {
        let txn = match db.begin_write() {
            Ok(txn) => txn,
            Err(error) => {
                return format!(
                    "{{\"engine\":\"redb\",\"status\":\"schema_failed\",\"error\":\"{}\"}}",
                    json_escape(&error.to_string())
                );
            }
        };
        if let Err(error) = txn.open_table(TABLE) {
            return format!(
                "{{\"engine\":\"redb\",\"status\":\"schema_failed\",\"error\":\"{}\"}}",
                json_escape(&error.to_string())
            );
        }
        if let Err(error) = txn.commit() {
            return format!(
                "{{\"engine\":\"redb\",\"status\":\"schema_failed\",\"error\":\"{}\"}}",
                json_escape(&error.to_string())
            );
        }
    }
    let db = Arc::new(db);
    let max_in_flight = Arc::new(AtomicUsize::new(0));
    let current = Arc::new(AtomicUsize::new(0));
    let failures = Arc::new(AtomicUsize::new(0));
    let overlap_started = Instant::now();
    let mut threads = Vec::new();
    for worker in 0..8u32 {
        let db = Arc::clone(&db);
        let max_in_flight = Arc::clone(&max_in_flight);
        let current = Arc::clone(&current);
        let failures = Arc::clone(&failures);
        threads.push(std::thread::spawn(move || {
            for row in 0..4u32 {
                let txn = match db.begin_write() {
                    Ok(txn) => txn,
                    Err(_) => {
                        failures.fetch_add(1, Ordering::SeqCst);
                        return;
                    }
                };
                let now = current.fetch_add(1, Ordering::SeqCst) + 1;
                max_in_flight.fetch_max(now, Ordering::SeqCst);
                let key = format!("w{worker}-r{row}");
                let body = vec![1u8; 256];
                let inserted = (|| {
                    let mut table = txn.open_table(TABLE)?;
                    table.insert(key.as_str(), body.as_slice())?;
                    Ok::<(), redb::Error>(())
                })();
                std::thread::sleep(Duration::from_millis(30));
                current.fetch_sub(1, Ordering::SeqCst);
                if inserted.is_err() || txn.commit().is_err() {
                    failures.fetch_add(1, Ordering::SeqCst);
                }
            }
        }));
    }
    for thread in threads {
        let _ = thread.join();
    }
    let overlap_ms = overlap_started.elapsed().as_millis();
    let rows_before_reopen = redb_count(&db).unwrap_or(-1);
    drop(db);
    let rows_after_reopen = Database::open(&path)
        .ok()
        .and_then(|db| redb_count(&db).ok())
        .unwrap_or(-3);
    let commit_child = run_child("redb-child-commit", &dir.join("commit"));
    let abort_child = run_child("redb-child-abort", &dir.join("abort"));
    let elapsed_ms = started.elapsed().as_millis();
    let _ = std::fs::remove_dir_all(&dir);
    format!(
        "{{\"engine\":\"redb\",\"status\":\"measured\",\"writer_model\":\"single_write_transaction\",\"workers\":8,\"transactions_per_worker\":4,\"payload_bytes\":256,\"sleep_inside_txn_ms\":30,\"max_in_flight\":{},\"overlap_failures\":{},\"overlap_ms\":{},\"rows_before_reopen\":{},\"rows_after_reopen\":{},\"child_commit_visible\":{},\"child_abort_visible\":{},\"elapsed_ms\":{}}}",
        max_in_flight.load(Ordering::SeqCst),
        failures.load(Ordering::SeqCst),
        overlap_ms,
        rows_before_reopen,
        rows_after_reopen,
        commit_child,
        abort_child,
        elapsed_ms
    )
}

fn redb_count(db: &Database) -> Result<i64, ()> {
    let txn = db.begin_read().map_err(|_| ())?;
    let table = txn.open_table(TABLE).map_err(|_| ())?;
    Ok(table.len().map_err(|_| ())? as i64)
}

fn run_child(mode: &str, dir: &std::path::Path) -> i64 {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).expect("child dir");
    let exe = std::env::current_exe().expect("exe");
    let status = Command::new(exe)
        .arg(mode)
        .arg(dir)
        .status()
        .expect("spawn child");
    if mode.ends_with("commit") && !status.success() {
        return -4;
    }
    let path = dir.join("child.redb");
    match Database::open(&path) {
        Ok(db) => redb_count(&db).unwrap_or(-2),
        Err(_) => -3,
    }
}

async fn turso_child_visible(mode: &str, dir: &std::path::Path) -> i64 {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).expect("child dir");
    let exe = std::env::current_exe().expect("exe");
    let status = Command::new(exe)
        .arg(mode)
        .arg(dir)
        .status()
        .expect("spawn child");
    if mode.ends_with("commit") && !status.success() {
        return -4;
    }
    let path = dir.join("child.db");
    let Some(path_text) = path.to_str() else {
        return -3;
    };
    match Builder::new_local(path_text).build().await {
        Ok(db) => count_rows(&db).await.unwrap_or(-2),
        Err(_) => -3,
    }
}
