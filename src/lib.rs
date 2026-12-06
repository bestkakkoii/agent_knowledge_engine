//! Agent-agnostic knowledge store.
//!
//! Concurrency: many processes may open one store. Readers do not block the
//! writer. Only one write transaction runs at a time. This is not row-level
//! MVCC. See ARCHITECTURE.md.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use redb::{ConcurrencyMode, Database, ReadableDatabase, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const RECORDS: TableDefinition<&str, &str> = TableDefinition::new("records");
const BY_KEY: TableDefinition<&str, &str> = TableDefinition::new("by_key");
const BY_HASH: TableDefinition<&str, &str> = TableDefinition::new("by_hash");
const TOKENS: TableDefinition<&str, &str> = TableDefinition::new("tokens");
const META: TableDefinition<&str, &str> = TableDefinition::new("meta");
const SCHEMA: &str = "1";

fn default_applicability() -> String {
    "unspecified".into()
}

macro_rules! load_id {
    ($table:expr, $id:expr) => {
        match $table.get($id).map_err(|e| e.to_string())? {
            Some(raw) => Some(serde_json::from_str::<Record>(raw.value()).map_err(|e| e.to_string())?),
            None => None,
        }
    };
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Authorization {
    pub scope: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Revision {
    pub rev: u32,
    pub body: String,
    pub status: String,
    pub reason: String,
    pub at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    pub title: String,
    pub body: String,
    pub sha256: String,
    pub status: String,
    pub compiled: bool,
    pub strategy: String,
    pub authorization: Authorization,
    pub confidence: String,
    pub created_at: u64,
    pub updated_at: u64,
    pub deleted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<u64>,
    #[serde(default)]
    pub derived_from: Vec<String>,
    #[serde(default)]
    pub revisions: Vec<Revision>,
    /// Where the knowledge may be reused. Independent of who may read it.
    #[serde(default = "default_applicability")]
    pub applicability: String,
    #[serde(default)]
    pub class_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct Ingest {
    pub kind: String,
    pub body: String,
    pub title: Option<String>,
    pub key: Option<String>,
    pub concept: Option<String>,
    pub scope: Option<String>,
    pub evidence_id: Option<String>,
    pub confidence: Option<String>,
    pub expires_at: Option<u64>,
    pub applicability: Option<String>,
    pub class_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Hit {
    pub record: Record,
    pub score: u32,
}

pub struct Engine {
    db: Database,
    pub path: PathBuf,
}

impl Engine {
    pub fn open(home: &Path) -> Result<Self, String> {
        fs::create_dir_all(home).map_err(|e| e.to_string())?;
        let path = home.join("store.redb");
        let db = Database::builder()
            .set_concurrency_mode(ConcurrencyMode::MultiWriter)
            .create(&path)
            .or_else(|_| {
                Database::builder()
                    .set_concurrency_mode(ConcurrencyMode::MultiWriter)
                    .open(&path)
            })
            .map_err(|e| e.to_string())?;
        let engine = Self { db, path };
        engine.ensure_schema()?;
        Ok(engine)
    }

    fn ensure_schema(&self) -> Result<(), String> {
        let txn = self.db.begin_write().map_err(|e| e.to_string())?;
        {
            let mut meta = txn.open_table(META).map_err(|e| e.to_string())?;
            let current = meta
                .get("schema")
                .map_err(|e| e.to_string())?
                .map(|v| v.value().to_string());
            if current.as_deref() != Some(SCHEMA) && current.is_some() {
                return Err(format!("unsupported schema {current:?}"));
            }
            if current.is_none() {
                meta.insert("schema", SCHEMA).map_err(|e| e.to_string())?;
            }
            let _records = txn.open_table(RECORDS).map_err(|e| e.to_string())?;
            let _by_key = txn.open_table(BY_KEY).map_err(|e| e.to_string())?;
            let _by_hash = txn.open_table(BY_HASH).map_err(|e| e.to_string())?;
            let _tokens = txn.open_table(TOKENS).map_err(|e| e.to_string())?;
        }
        txn.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn ingest(&self, input: Ingest, project: Option<&Project>) -> Result<Record, String> {
        let scope = input
            .scope
            .clone()
            .unwrap_or_else(|| if project.is_some() { "project".into() } else { "general".into() });
        let authorization = match scope.as_str() {
            "general" => Authorization { scope, project_id: None },
            "host" => Authorization { scope, project_id: None },
            "project" => Authorization {
                scope,
                project_id: Some(
                    project
                        .map(|p| p.id.clone())
                        .ok_or("project scope requires a project context")?,
                ),
            },
            other => return Err(format!("unsupported scope {other}")),
        };
        let digest = sha256(&input.body);
        let now = now_secs();
        let txn = self.db.begin_write().map_err(|e| e.to_string())?;
        let record = {
            let mut records = txn.open_table(RECORDS).map_err(|e| e.to_string())?;
            let mut by_key = txn.open_table(BY_KEY).map_err(|e| e.to_string())?;
            let mut by_hash = txn.open_table(BY_HASH).map_err(|e| e.to_string())?;
            let mut tokens = txn.open_table(TOKENS).map_err(|e| e.to_string())?;
            match input.kind.as_str() {
                "evidence" | "experience" => ingest_evidence(
                    &mut records, &mut by_hash, &mut tokens, &input, &digest, &authorization, now,
                )?,
                "fact" => ingest_keyed(
                    &mut records,
                    &mut by_key,
                    &mut tokens,
                    &input,
                    &digest,
                    &authorization,
                    now,
                    "fact",
                    "exact",
                    false,
                    input.key.clone().ok_or("fact requires --key")?,
                )?,
                "claim" => {
                    let mut record = ingest_keyed(
                        &mut records,
                        &mut by_key,
                        &mut tokens,
                        &input,
                        &digest,
                        &authorization,
                        now,
                        "claim",
                        "compiled",
                        true,
                        input.concept.clone().ok_or("claim requires --concept")?,
                    )?;
                    if let Some(evidence) = &input.evidence_id {
                        if !record.derived_from.iter().any(|id| id == evidence) {
                            record.derived_from.push(evidence.clone());
                            save(&mut records, &mut tokens, &record, None)?;
                        }
                    }
                    record
                }
                other => return Err(format!("unsupported kind {other}")),
            }
        };
        txn.commit().map_err(|e| e.to_string())?;
        Ok(record)
    }

    pub fn get(&self, id: &str, project: Option<&Project>, history: bool) -> Result<Option<Record>, String> {
        let txn = self.db.begin_read().map_err(|e| e.to_string())?;
        let records = txn.open_table(RECORDS).map_err(|e| e.to_string())?;
        let Some(mut record) = load_id!(records, id) else {
            return Ok(None);
        };
        if !visible(&record, project) || record.deleted {
            return Ok(None);
        }
        if !history {
            record.revisions.clear();
        }
        Ok(Some(record))
    }

    pub fn exact(&self, key: &str, project: Option<&Project>) -> Result<Option<Record>, String> {
        let txn = self.db.begin_read().map_err(|e| e.to_string())?;
        let by_key = txn.open_table(BY_KEY).map_err(|e| e.to_string())?;
        let records = txn.open_table(RECORDS).map_err(|e| e.to_string())?;
        let Some(id) = by_key.get(key).map_err(|e| e.to_string())?.map(|v| v.value().to_string()) else {
            return Ok(None);
        };
        let Some(record) = load_id!(records, id.as_str()) else {
            return Ok(None);
        };
        if !visible(&record, project) || record.deleted || expired(&record) {
            return Ok(None);
        }
        Ok(Some(record))
    }

    pub fn compiled(&self, text: &str, project: Option<&Project>, limit: usize) -> Result<Vec<Hit>, String> {
        let mut hits = self.lexical(text, project, limit)?;
        hits.retain(|hit| hit.record.compiled);
        Ok(hits)
    }

    pub fn lexical(&self, text: &str, project: Option<&Project>, limit: usize) -> Result<Vec<Hit>, String> {
        let txn = self.db.begin_read().map_err(|e| e.to_string())?;
        let tokens = txn.open_table(TOKENS).map_err(|e| e.to_string())?;
        let records = txn.open_table(RECORDS).map_err(|e| e.to_string())?;
        let mut counts: BTreeMap<String, u32> = BTreeMap::new();
        for token in lexical_tokens(text) {
            if let Some(raw) = tokens.get(token.as_str()).map_err(|e| e.to_string())? {
                let ids: Vec<String> = serde_json::from_str(raw.value()).unwrap_or_default();
                for id in ids {
                    *counts.entry(id).or_default() += 1;
                }
            }
        }
        let mut ranked: Vec<(u32, String)> = counts.into_iter().map(|(id, n)| (n, id)).collect();
        ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut hits = Vec::new();
        for (score, id) in ranked {
            let Some(record) = load_id!(records, id.as_str()) else { continue };
            if !visible(&record, project) || record.deleted || expired(&record) {
                continue;
            }
            hits.push(Hit { record, score });
            if hits.len() >= limit {
                break;
            }
        }
        Ok(hits)
    }

    pub fn revoke(&self, id: &str) -> Result<bool, String> {
        let txn = self.db.begin_write().map_err(|e| e.to_string())?;
        let changed = {
            let mut records = txn.open_table(RECORDS).map_err(|e| e.to_string())?;
            let mut tokens = txn.open_table(TOKENS).map_err(|e| e.to_string())?;
            let Some(mut record) = load_id!(records, id) else {
                return Ok(false);
            };
            if record.deleted {
                return Ok(false);
            }
            record.deleted = true;
            record.updated_at = now_secs();
            save(&mut records, &mut tokens, &record, Some(""))?;
            true
        };
        txn.commit().map_err(|e| e.to_string())?;
        Ok(changed)
    }

    pub fn lint(&self) -> Result<Vec<String>, String> {
        let stored = self.export()?;
        let mut issues = Vec::new();
        for record in &stored {
            if record.deleted {
                continue;
            }
            if record.body.is_empty() {
                issues.push(format!("{}: empty body", record.id));
            }
            if record.kind == "claim" && record.derived_from.is_empty() {
                issues.push(format!("{}: compiled claim has no evidence", record.id));
            }
            if record.revisions.iter().any(|rev| rev.status == "superseded") {
                issues.push(format!("{}: superseded claim contradicts the current body", record.id));
            }
            if record.kind == "claim" && record.applicability == "general" {
                for evidence_id in &record.derived_from {
                    let Some(evidence) = stored.iter().find(|item| &item.id == evidence_id) else {
                        continue;
                    };
                    if evidence.authorization.scope == "project"
                        && !evidence.body.is_empty()
                        && record.body.contains(evidence.body.as_str())
                    {
                        issues.push(format!(
                            "{}: general applicability copies restricted evidence",
                            record.id
                        ));
                    }
                }
            }
        }
        Ok(issues)
    }

    pub fn export(&self) -> Result<Vec<Record>, String> {
        let txn = self.db.begin_read().map_err(|e| e.to_string())?;
        let records = txn.open_table(RECORDS).map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for item in records.iter().map_err(|e| e.to_string())? {
            let (_k, v) = item.map_err(|e| e.to_string())?;
            out.push(serde_json::from_str(v.value()).map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    pub fn import_records(&self, records_in: &[Record]) -> Result<usize, String> {
        let mut n = 0;
        for record in records_in {
            let txn = self.db.begin_write().map_err(|e| e.to_string())?;
            {
                let mut records = txn.open_table(RECORDS).map_err(|e| e.to_string())?;
                let mut by_key = txn.open_table(BY_KEY).map_err(|e| e.to_string())?;
                let mut by_hash = txn.open_table(BY_HASH).map_err(|e| e.to_string())?;
                let mut tokens = txn.open_table(TOKENS).map_err(|e| e.to_string())?;
                if load_id!(records, record.id.as_str()).is_some() {
                    continue;
                }
                save(&mut records, &mut tokens, record, None)?;
                if let Some(key) = &record.key {
                    by_key.insert(key.as_str(), record.id.as_str()).map_err(|e| e.to_string())?;
                }
                if record.kind == "evidence" {
                    by_hash
                        .insert(record.sha256.as_str(), record.id.as_str())
                        .map_err(|e| e.to_string())?;
                }
            }
            txn.commit().map_err(|e| e.to_string())?;
            n += 1;
        }
        Ok(n)
    }
}

fn ingest_evidence(
    records: &mut redb::Table<&str, &str>,
    by_hash: &mut redb::Table<&str, &str>,
    tokens: &mut redb::Table<&str, &str>,
    input: &Ingest,
    digest: &str,
    authorization: &Authorization,
    now: u64,
) -> Result<Record, String> {
    if let Some(existing) = by_hash.get(digest).map_err(|e| e.to_string())? {
        let id = existing.value().to_string();
        return load_id!(records, id.as_str()).ok_or("hash index points at a missing record".into());
    }
    let record = Record {
        id: format!("ev_{}", &digest[..16]),
        kind: input.kind.clone(),
        key: None,
        title: input.title.clone().unwrap_or_else(|| "evidence".into()),
        body: input.body.clone(),
        sha256: digest.into(),
        status: "observation".into(),
        compiled: false,
        strategy: "raw".into(),
        authorization: authorization.clone(),
        confidence: input.confidence.clone().unwrap_or_else(|| "observed".into()),
        created_at: now,
        updated_at: now,
        deleted: false,
        expires_at: input.expires_at,
        derived_from: Vec::new(),
        revisions: vec![Revision {
            rev: 1,
            body: input.body.clone(),
            status: "observation".into(),
            reason: "created".into(),
            at: now,
        }],
        applicability: input.applicability.clone().unwrap_or_else(|| authorization.scope.clone()),
        class_name: input.class_name.clone().unwrap_or_else(|| input.kind.clone()),
    };
    save(records, tokens, &record, None)?;
    by_hash.insert(digest, record.id.as_str()).map_err(|e| e.to_string())?;
    Ok(record)
}

fn ingest_keyed(
    records: &mut redb::Table<&str, &str>,
    by_key: &mut redb::Table<&str, &str>,
    tokens: &mut redb::Table<&str, &str>,
    input: &Ingest,
    digest: &str,
    authorization: &Authorization,
    now: u64,
    kind: &str,
    strategy: &str,
    compiled: bool,
    key: String,
) -> Result<Record, String> {
    if let Some(existing) = by_key.get(key.as_str()).map_err(|e| e.to_string())? {
        let id = existing.value().to_string();
        let mut record = load_id!(records, id.as_str()).ok_or("key index points at a missing record")?;
        if record.sha256 == digest {
            return Ok(record);
        }
        let previous = record.body.clone();
        record.revisions.push(Revision {
            rev: record.revisions.len() as u32 + 1,
            body: previous.clone(),
            status: "superseded".into(),
            reason: "revised".into(),
            at: now,
        });
        record.body = input.body.clone();
        record.sha256 = digest.into();
        record.status = "validated".into();
        record.updated_at = now;
        record.expires_at = input.expires_at.or(record.expires_at);
        save(records, tokens, &record, Some(&previous))?;
        return Ok(record);
    }
    let record = Record {
        id: format!("{kind}_{}", &sha256(&key)[..16]),
        kind: kind.into(),
        key: Some(key.clone()),
        title: input.title.clone().unwrap_or_else(|| key.clone()),
        body: input.body.clone(),
        sha256: digest.into(),
        status: "validated".into(),
        compiled,
        strategy: strategy.into(),
        authorization: authorization.clone(),
        confidence: input.confidence.clone().unwrap_or_else(|| "validated".into()),
        created_at: now,
        updated_at: now,
        deleted: false,
        expires_at: input.expires_at,
        derived_from: Vec::new(),
        revisions: vec![Revision {
            rev: 1,
            body: input.body.clone(),
            status: "validated".into(),
            reason: "created".into(),
            at: now,
        }],
        applicability: input.applicability.clone().unwrap_or_else(|| authorization.scope.clone()),
        class_name: input.class_name.clone().unwrap_or_else(|| kind.to_string()),
    };
    save(records, tokens, &record, None)?;
    by_key.insert(key.as_str(), record.id.as_str()).map_err(|e| e.to_string())?;
    Ok(record)
}

fn save(
    records: &mut redb::Table<&str, &str>,
    tokens: &mut redb::Table<&str, &str>,
    record: &Record,
    previous_body: Option<&str>,
) -> Result<(), String> {
    let old_text = previous_body.unwrap_or("");
    let new_text = if record.deleted { "" } else { &record.body };
    retoken(tokens, &record.id, old_text, new_text)?;
    let json = serde_json::to_string(record).map_err(|e| e.to_string())?;
    records
        .insert(record.id.as_str(), json.as_str())
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn retoken(tokens: &mut redb::Table<&str, &str>, id: &str, old_text: &str, new_text: &str) -> Result<(), String> {
    let old = lexical_tokens(old_text);
    let new = lexical_tokens(new_text);
    for token in old.difference(&new) {
        let mut ids = token_ids(tokens, token)?;
        ids.retain(|item| item != id);
        write_ids(tokens, token, &ids)?;
    }
    for token in new.difference(&old) {
        let mut ids = token_ids(tokens, token)?;
        if !ids.iter().any(|item| item == id) {
            ids.push(id.to_string());
        }
        write_ids(tokens, token, &ids)?;
    }
    Ok(())
}

fn token_ids(tokens: &redb::Table<&str, &str>, token: &str) -> Result<Vec<String>, String> {
    Ok(match tokens.get(token).map_err(|e| e.to_string())? {
        Some(raw) => serde_json::from_str(raw.value()).unwrap_or_default(),
        None => Vec::new(),
    })
}

fn write_ids(tokens: &mut redb::Table<&str, &str>, token: &str, ids: &[String]) -> Result<(), String> {
    if ids.is_empty() {
        tokens.remove(token).map_err(|e| e.to_string())?;
    } else {
        let json = serde_json::to_string(ids).map_err(|e| e.to_string())?;
        tokens.insert(token, json.as_str()).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn visible(record: &Record, project: Option<&Project>) -> bool {
    match record.authorization.scope.as_str() {
        "general" | "host" => true,
        "project" => project.map(|p| &p.id) == record.authorization.project_id.as_ref(),
        _ => false,
    }
}

fn expired(record: &Record) -> bool {
    record.expires_at.is_some_and(|at| at <= now_secs())
}

pub fn lexical_tokens(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut word = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' || ch == '/' {
            word.push(ch.to_ascii_lowercase());
        } else if word.len() >= 2 {
            out.insert(std::mem::take(&mut word));
        } else {
            word.clear();
        }
    }
    if word.len() >= 2 {
        out.insert(word);
    }
    let chars: Vec<char> = text.chars().filter(|ch| ('\u{4e00}'..='\u{9fff}').contains(ch)).collect();
    for window in chars.windows(3) {
        out.insert(window.iter().collect());
    }
    out
}

pub fn sha256(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    format!("{:x}", hasher.finalize())
}

pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn data_home() -> PathBuf {
    if let Ok(value) = std::env::var("AKE_HOME") {
        if !value.is_empty() {
            return PathBuf::from(value);
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("agent_knowledge_engine");
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("agent_knowledge_engine");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".local").join("share").join("agent_knowledge_engine");
    }
    PathBuf::from("agent_knowledge_engine_data")
}

pub fn project_at(start: &Path) -> Option<Project> {
    let mut current = Some(start);
    let mut seen = HashSet::new();
    while let Some(dir) = current {
        if !seen.insert(dir.to_path_buf()) {
            break;
        }
        let marker = dir.join(".ake").join("project.json");
        if marker.is_file() {
            let text = fs::read_to_string(marker).ok()?;
            return serde_json::from_str(&text).ok();
        }
        current = dir.parent();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;

    fn temp_engine() -> (tempfile_dir::Dir, Engine) {
        let dir = tempfile_dir::Dir::new();
        let engine = Engine::open(&dir.path).unwrap();
        (dir, engine)
    }

    #[test]
    fn empty_store_and_exact_fact() {
        let (_dir, engine) = temp_engine();
        assert!(engine.exact("missing", None).unwrap().is_none());
        engine
            .ingest(
                Ingest {
                    kind: "fact".into(),
                    body: "3.15".into(),
                    title: None,
                    key: Some("tool.python".into()),
                    concept: None,
                    scope: Some("general".into()),
                    evidence_id: None,
                    confidence: None,
                    expires_at: None,
                    applicability: None,
                    class_name: None,
                },
                None,
            )
            .unwrap();
        let hit = engine.exact("tool.python", None).unwrap().unwrap();
        assert_eq!(hit.body, "3.15");
        assert!(!hit.compiled);
    }

    #[test]
    fn project_secret_is_hidden() {
        let (_dir, engine) = temp_engine();
        let alpha = Project { id: "alpha".into(), name: "alpha".into() };
        let beta = Project { id: "beta".into(), name: "beta".into() };
        engine
            .ingest(
                Ingest {
                    kind: "fact".into(),
                    body: "project-only-value".into(),
                    title: None,
                    key: Some("project.token".into()),
                    concept: None,
                    scope: Some("project".into()),
                    evidence_id: None,
                    confidence: None,
                    expires_at: None,
                    applicability: None,
                    class_name: None,
                },
                Some(&alpha),
            )
            .unwrap();
        assert!(engine.exact("project.token", Some(&beta)).unwrap().is_none());
        assert_eq!(engine.exact("project.token", Some(&alpha)).unwrap().unwrap().body, "project-only-value");
        assert!(engine.lexical("project-only-value", Some(&beta), 10).unwrap().is_empty());
    }

    #[test]
    fn revision_keeps_history_and_evidence_is_idempotent() {
        let (_dir, engine) = temp_engine();
        let first = engine
            .ingest(
                Ingest {
                    kind: "evidence".into(),
                    body: "first observation".into(),
                    title: Some("note".into()),
                    key: None,
                    concept: None,
                    scope: Some("general".into()),
                    evidence_id: None,
                    confidence: None,
                    expires_at: None,
                    applicability: None,
                    class_name: None,
                },
                None,
            )
            .unwrap();
        let again = engine
            .ingest(
                Ingest {
                    kind: "evidence".into(),
                    body: "first observation".into(),
                    title: Some("note".into()),
                    key: None,
                    concept: None,
                    scope: Some("general".into()),
                    evidence_id: None,
                    confidence: None,
                    expires_at: None,
                    applicability: None,
                    class_name: None,
                },
                None,
            )
            .unwrap();
        assert_eq!(first.id, again.id);
        engine
            .ingest(
                Ingest {
                    kind: "claim".into(),
                    body: "Offsets are interchangeable.".into(),
                    title: None,
                    key: None,
                    concept: Some("algo.offset".into()),
                    scope: Some("general".into()),
                    evidence_id: Some(first.id.clone()),
                    confidence: None,
                    expires_at: None,
                    applicability: None,
                    class_name: None,
                },
                None,
            )
            .unwrap();
        let revised = engine
            .ingest(
                Ingest {
                    kind: "claim".into(),
                    body: "Offsets are not interchangeable.".into(),
                    title: None,
                    key: None,
                    concept: Some("algo.offset".into()),
                    scope: Some("general".into()),
                    evidence_id: Some(first.id.clone()),
                    confidence: None,
                    expires_at: None,
                    applicability: None,
                    class_name: None,
                },
                None,
            )
            .unwrap();
        let stored = engine.get(&revised.id, None, true).unwrap().unwrap();
        assert_eq!(stored.body, "Offsets are not interchangeable.");
        assert!(stored.revisions.iter().any(|rev| rev.body == "Offsets are interchangeable."));
        let issues = engine.lint().unwrap();
        assert!(issues.iter().any(|issue| issue.contains("superseded")));
        let evidence = engine.get(&first.id, None, false).unwrap().unwrap();
        assert_eq!(evidence.body, "first observation");
        assert_eq!(evidence.sha256, sha256("first observation"));
    }

    #[test]
    fn general_query_hides_project_records_and_export_restores_claim() {
        let (_dir, engine) = temp_engine();
        let alpha = Project { id: "alpha".into(), name: "alpha".into() };
        let evidence = engine
            .ingest(
                Ingest {
                    kind: "evidence".into(),
                    body: "Restricted source text.".into(),
                    title: None,
                    key: None,
                    concept: None,
                    scope: Some("project".into()),
                    evidence_id: None,
                    confidence: None,
                    expires_at: None,
                    applicability: None,
                    class_name: None,
                },
                Some(&alpha),
            )
            .unwrap();
        engine
            .ingest(
                Ingest {
                    kind: "claim".into(),
                    body: "Reusable conclusion without the source text.".into(),
                    title: None,
                    key: None,
                    concept: Some("algo.generalize".into()),
                    scope: Some("general".into()),
                    evidence_id: Some(evidence.id.clone()),
                    confidence: None,
                    expires_at: None,
                    applicability: Some("general".into()),
                    class_name: None,
                },
                Some(&alpha),
            )
            .unwrap();
        assert!(engine.lexical("Restricted source", None, 10).unwrap().is_empty());
        let general = engine.lexical("Reusable conclusion", None, 10).unwrap();
        assert_eq!(general.len(), 1);
        assert!(!general[0].record.body.contains("Restricted"));
        let claim = engine.exact("algo.generalize", None).unwrap().unwrap();
        assert_eq!(claim.body, "Reusable conclusion without the source text.");
        let dumped = engine.export().unwrap();
        let restored_dir = tempfile_dir::Dir::new();
        let restored = Engine::open(&restored_dir.path).unwrap();
        assert!(restored.import_records(&dumped).unwrap() >= 1);
        assert_eq!(
            restored.exact("algo.generalize", None).unwrap().unwrap().body,
            "Reusable conclusion without the source text."
        );
        let first = engine.compiled("Reusable conclusion", None, 5).unwrap();
        let second = engine.compiled("Reusable conclusion", None, 5).unwrap();
        assert_eq!(first[0].record.body, second[0].record.body);
        assert!(first[0].record.compiled);
        assert_eq!(engine.get(&evidence.id, Some(&alpha), false).unwrap().unwrap().body, "Restricted source text.");
    }

    #[test]
    fn lint_flags_general_claim_that_copies_restricted_evidence() {
        let (_dir, engine) = temp_engine();
        let alpha = Project { id: "alpha".into(), name: "alpha".into() };
        let evidence = engine
            .ingest(
                Ingest {
                    kind: "evidence".into(),
                    body: "Restricted source text.".into(),
                    title: None,
                    key: None,
                    concept: None,
                    scope: Some("project".into()),
                    evidence_id: None,
                    confidence: None,
                    expires_at: None,
                    applicability: None,
                    class_name: None,
                },
                Some(&alpha),
            )
            .unwrap();
        engine
            .ingest(
                Ingest {
                    kind: "claim".into(),
                    body: "Restricted source text.".into(),
                    title: None,
                    key: None,
                    concept: Some("algo.leak".into()),
                    scope: Some("general".into()),
                    evidence_id: Some(evidence.id),
                    confidence: None,
                    expires_at: None,
                    applicability: Some("general".into()),
                    class_name: None,
                },
                Some(&alpha),
            )
            .unwrap();
        let issues = engine.lint().unwrap();
        assert!(issues.iter().any(|issue| issue.contains("restricted evidence")));
        assert!(engine.exact("algo.leak", None).unwrap().unwrap().body.contains("Restricted"));
        assert!(engine.lexical("Restricted source", None, 10).unwrap().iter().all(|hit| hit.record.applicability == "general" || hit.record.authorization.scope != "project"));
    }

    #[test]
    fn chinese_and_english_lexical_and_revoke() {
        let (_dir, engine) = temp_engine();
        engine
            .ingest(
                Ingest {
                    kind: "evidence".into(),
                    body: "儲存重置後要停止大量讀寫。".into(),
                    title: None,
                    key: None,
                    concept: None,
                    scope: Some("general".into()),
                    evidence_id: None,
                    confidence: None,
                    expires_at: None,
                    applicability: None,
                    class_name: None,
                },
                None,
            )
            .unwrap();
        let english = engine
            .ingest(
                Ingest {
                    kind: "evidence".into(),
                    body: "Stop bulk reads after a storage reset.".into(),
                    title: None,
                    key: None,
                    concept: None,
                    scope: Some("general".into()),
                    evidence_id: None,
                    confidence: None,
                    expires_at: None,
                    applicability: None,
                    class_name: None,
                },
                None,
            )
            .unwrap();
        assert!(engine.lexical("停止大量讀寫", None, 5).unwrap()[0].record.body.contains("儲存"));
        assert!(engine.lexical("storage reset", None, 5).unwrap()[0].record.body.contains("storage"));
        assert!(engine.revoke(&english.id).unwrap());
        assert!(engine.get(&english.id, None, false).unwrap().is_none());
    }

    #[test]
    fn export_import_roundtrip() {
        let dir = tempfile_dir::Dir::new();
        let engine = Engine::open(&dir.path).unwrap();
        engine
            .ingest(
                Ingest {
                    kind: "fact".into(),
                    body: "DEVHOST".into(),
                    title: None,
                    key: Some("host.name".into()),
                    concept: None,
                    scope: Some("host".into()),
                    evidence_id: None,
                    confidence: None,
                    expires_at: None,
                    applicability: None,
                    class_name: None,
                },
                None,
            )
            .unwrap();
        let dumped = engine.export().unwrap();
        let other_dir = tempfile_dir::Dir::new();
        let other = Engine::open(&other_dir.path).unwrap();
        assert_eq!(other.import_records(&dumped).unwrap(), 1);
        assert_eq!(other.exact("host.name", None).unwrap().unwrap().body, "DEVHOST");
        assert_eq!(other.import_records(&dumped).unwrap(), 0);
    }

    #[test]
    fn two_threads_commit() {
        let dir = tempfile_dir::Dir::new();
        let engine = Arc::new(Engine::open(&dir.path).unwrap());
        let mut handles = Vec::new();
        for worker in 0..2 {
            let engine = Arc::clone(&engine);
            handles.push(thread::spawn(move || {
                for i in 0..20 {
                    engine
                        .ingest(
                            Ingest {
                                kind: "fact".into(),
                                body: format!("{worker}-{i}"),
                                title: None,
                                key: Some(format!("k.{worker}.{i}")),
                                concept: None,
                                scope: Some("general".into()),
                                evidence_id: None,
                                confidence: None,
                                expires_at: None,
                                applicability: None,
                                class_name: None,
                            },
                            None,
                        )
                        .unwrap();
                }
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(engine.export().unwrap().len(), 40);
    }
}

#[cfg(test)]
mod tempfile_dir {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static N: AtomicU64 = AtomicU64::new(0);

    pub struct Dir {
        pub path: PathBuf,
    }

    impl Dir {
        pub fn new() -> Self {
            let n = N.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            let path = std::env::temp_dir().join(format!("ake-{nanos}-{n}"));
            std::fs::create_dir_all(&path).unwrap();
            Self { path }
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    impl std::ops::Deref for Dir {
        type Target = Path;
        fn deref(&self) -> &Path {
            &self.path
        }
    }
}
