use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use agent_knowledge_engine::{data_home, project_at, Engine, Ingest, Record};

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(message) => {
            emit(&serde_json::json!({"ok": false, "error": message}));
            ExitCode::from(1)
        }
    }
}

fn run() -> Result<ExitCode, String> {
    let mut args = env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "doctor".into());
    match command.as_str() {
        "version" => {
            emit(&serde_json::json!({"ok": true, "version": env!("CARGO_PKG_VERSION")}));
            Ok(ExitCode::SUCCESS)
        }
        "data-path" => {
            emit(&serde_json::json!({"ok": true, "data_path": data_home()}));
            Ok(ExitCode::SUCCESS)
        }
        "init" | "doctor" => {
            let engine = Engine::open(&data_home())?;
            emit(&serde_json::json!({
                "ok": true,
                "data_path": data_home(),
                "store": engine.path,
                "schema": "1",
                "concurrency": "one write transaction at a time; concurrent readers",
                "version": env!("CARGO_PKG_VERSION")
            }));
            Ok(ExitCode::SUCCESS)
        }
        "ingest" => ingest(args.collect()),
        "query" => query(args.collect()),
        "get" => get(args.collect()),
        "revoke" => revoke(args.collect()),
        "lint" => {
            let issues = Engine::open(&data_home())?.lint()?;
            emit(&serde_json::json!({"ok": issues.is_empty(), "issues": issues}));
            Ok(if issues.is_empty() { ExitCode::SUCCESS } else { ExitCode::from(1) })
        }
        "export" | "backup" => export_cmd(args.collect()),
        "import" | "restore" => import_cmd(args.collect()),
        "help" | "--help" | "-h" => {
            println!("ake version|init|doctor|data-path|ingest|query|get|revoke|lint|export|import");
            Ok(ExitCode::SUCCESS)
        }
        other => Err(format!("unknown command {other}")),
    }
}

fn ingest(args: Vec<String>) -> Result<ExitCode, String> {
    let kind = required(&args, "--kind")?;
    let body = required(&args, "--body")?;
    let project = env::current_dir().ok().as_deref().and_then(project_at);
    let record = Engine::open(&data_home())?.ingest(
        Ingest {
            kind,
            body,
            title: optional(&args, "--title"),
            key: optional(&args, "--key"),
            concept: optional(&args, "--concept"),
            scope: optional(&args, "--scope"),
            evidence_id: optional(&args, "--evidence"),
            confidence: optional(&args, "--confidence"),
            expires_at: optional(&args, "--expires").and_then(|v| v.parse().ok()),
            applicability: optional(&args, "--applicability"),
            class_name: optional(&args, "--class"),
        },
        project.as_ref(),
    )?;
    emit(&serde_json::json!({"ok": true, "record": record}));
    Ok(ExitCode::SUCCESS)
}

fn query(args: Vec<String>) -> Result<ExitCode, String> {
    let strategy = optional(&args, "--strategy").unwrap_or_else(|| {
        if optional(&args, "--key").is_some() { "exact".into() } else { "lexical".into() }
    });
    if strategy == "semantic" {
        emit(&serde_json::json!({
            "ok": false,
            "error": "SemanticUnavailable",
            "strategy": "semantic",
            "message": "no embedding index is configured"
        }));
        return Ok(ExitCode::from(3));
    }
    let project = env::current_dir().ok().as_deref().and_then(project_at);
    let engine = Engine::open(&data_home())?;
    let limit = optional(&args, "--limit").and_then(|v| v.parse().ok()).unwrap_or(10);
    let (hits, indexes) = match strategy.as_str() {
        "exact" => {
            let key = required(&args, "--key")?;
            let hits = engine.exact(&key, project.as_ref())?.into_iter().collect::<Vec<_>>();
            (hits.into_iter().map(|record| serde_json::json!({"record": record, "score": 1})).collect::<Vec<_>>(), vec!["by_key"])
        }
        "lexical" => {
            let text = required(&args, "--text")?;
            let hits = engine.lexical(&text, project.as_ref(), limit)?;
            let json = hits.into_iter().map(|hit| serde_json::json!({"record": hit.record, "score": hit.score})).collect::<Vec<_>>();
            (json, vec!["tokens"])
        }
        "compiled" => {
            let text = required(&args, "--text")?;
            let hits = engine.compiled(&text, project.as_ref(), limit)?;
            let json = hits.into_iter().map(|hit| serde_json::json!({"record": hit.record, "score": hit.score})).collect::<Vec<_>>();
            (json, vec!["compiled"])
        }
        other => return Err(format!("unknown strategy {other}")),
    };
    emit(&serde_json::json!({
        "ok": true,
        "strategy": strategy,
        "indexes": indexes,
        "negative": hits.is_empty(),
        "hits": hits
    }));
    Ok(ExitCode::SUCCESS)
}

fn get(args: Vec<String>) -> Result<ExitCode, String> {
    let id = required(&args, "--id")?;
    let history = args.iter().any(|arg| arg == "--history");
    let project = env::current_dir().ok().as_deref().and_then(project_at);
    let hit = Engine::open(&data_home())?.get(&id, project.as_ref(), history)?;
    emit(&serde_json::json!({"ok": true, "negative": hit.is_none(), "record": hit}));
    Ok(ExitCode::SUCCESS)
}

fn revoke(args: Vec<String>) -> Result<ExitCode, String> {
    let id = required(&args, "--id")?;
    let changed = Engine::open(&data_home())?.revoke(&id)?;
    emit(&serde_json::json!({"ok": true, "revoked": changed, "id": id}));
    Ok(ExitCode::SUCCESS)
}

fn export_cmd(args: Vec<String>) -> Result<ExitCode, String> {
    let path = PathBuf::from(required(&args, "--to")?);
    let records = Engine::open(&data_home())?.export()?;
    let mut text = String::new();
    for record in &records {
        text.push_str(&serde_json::to_string(record).map_err(|e| e.to_string())?);
        text.push('\n');
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&path, text).map_err(|e| e.to_string())?;
    emit(&serde_json::json!({"ok": true, "records": records.len(), "path": path}));
    Ok(ExitCode::SUCCESS)
}

fn import_cmd(args: Vec<String>) -> Result<ExitCode, String> {
    let path = PathBuf::from(required(&args, "--from")?);
    let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut records = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        records.push(serde_json::from_str::<Record>(line).map_err(|e| e.to_string())?);
    }
    let imported = Engine::open(&data_home())?.import_records(&records)?;
    emit(&serde_json::json!({"ok": true, "imported": imported}));
    Ok(ExitCode::SUCCESS)
}

fn required(args: &[String], name: &str) -> Result<String, String> {
    optional(args, name).ok_or_else(|| format!("missing {name}"))
}

fn optional(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|arg| arg == name).and_then(|index| args.get(index + 1)).cloned()
}

fn emit(value: &serde_json::Value) {
    println!("{value}");
}
