//! Authorization, transactions and retrieval. One code path serves the CLI and the broker.

mod work;

pub use work::restore_backup;

use crate::config::Config;
use crate::crypto::{self, random_id};
use crate::domain;
use crate::error::{Result, conflict, denied, invalid, missing, unavailable};
use crate::json::{self, Value};
use crate::platform;
use crate::store::{self, Store};
use crate::time_utc;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use turso::Connection;

pub(crate) const INSTANCE_SCOPE: &str = "00000000000000000000000000000000";
pub(crate) const ACTIONS: &[&str] = &[
    "read",
    "write_evidence",
    "compile",
    "revise",
    "revoke",
    "export",
    "import",
    "declassify",
    "maintain",
];

#[derive(Clone)]
pub struct Service {
    pub store: Store,
    pub semantic_enabled: bool,
    pub max_results: i64,
    pub max_output_bytes: i64,
    pub deadline_ms: i64,
    pub endpoint: String,
    pub stop: Arc<AtomicBool>,
}

#[derive(Clone)]
pub struct Session {
    pub credential_id: String,
    pub principal_id: String,
    pub namespace_scope: Option<String>,
    pub actions: BTreeSet<String>,
    pub owner_admin: bool,
    pub expires_at: String,
}

pub async fn initialize(config: &Config) -> Result<Value> {
    if config.data_root.exists() {
        let mut entries = std::fs::read_dir(&config.data_root)
            .map_err(|error| invalid("store", error.to_string()))?;
        if entries.next().is_some() {
            return Err(conflict("store", "The data root is not empty."));
        }
    } else {
        std::fs::create_dir_all(&config.data_root)
            .map_err(|error| unavailable("store", error.to_string()))?;
    }
    platform::reject_reparse(&config.data_root)?;
    platform::reject_reparse(&config.credential_file)?;
    if config.credential_file.exists() {
        return Err(conflict(
            "credential",
            "The credential file already exists.",
        ));
    }
    let database = store::database_path(&config.data_root);
    let store = Store::create(&database).await?;
    let instance_id = random_id()?;
    let principal_id = random_id()?;
    let credential_id = random_id()?;
    let token = crypto::random_token()?;
    let token_hash = crypto::token_hash(&token)?;
    let secret = crypto::random_token()?;
    let created = time_utc::now();
    let expires = time_utc::plus_days(&created, 365)?;
    let receipt_instance = instance_id.clone();
    let receipt_credential = credential_id.clone();
    let receipt_principal = principal_id.clone();
    let receipt_expires = expires.clone();
    let deadline = store::request_deadline(config.deadline_ms);
    store::retry(&store.db, deadline, async move |conn: &Connection| {
        Ok(store::meta(conn, "instance_id").await?.map(|_| ()))
    }, async move |conn: &Connection| {
        store::put_meta(conn, "schema_version", "1").await?;
        store::put_meta(conn, "instance_id", &instance_id).await?;
        store::put_meta(conn, "cursor_secret", &secret).await?;
        store::put_meta(conn, "created_at", &created).await?;
        store::exec(
            conn,
            "INSERT INTO credentials (credential_id, principal_id, token_hash, namespace_id, actions_json, owner_admin, expires_at, revoked_at, created_at)
             VALUES (?1, ?2, ?3, NULL, '[]', 1, ?4, NULL, ?5)",
            vec![store::t(&credential_id), store::t(&principal_id), store::t(&token_hash), store::t(&expires), store::t(&created)],
        ).await?;
        store::audit(conn, None, &principal_id, "store_init", "{}").await?;
        Ok(())
    }).await?;
    let mut file = platform::create_exclusive(&config.credential_file)
        .map_err(|error| unavailable("credential", error.to_string()))?;
    use std::io::Write;
    file.write_all(format!("{token}\n").as_bytes())
        .map_err(|error| unavailable("credential", error.to_string()))?;
    platform::restrict_to_user(&config.credential_file)
        .map_err(|error| unavailable("credential", error.to_string()))?;
    drop(store);
    Ok(Value::object([
        ("schema_version", Value::from(1)),
        ("object_type", Value::from("store_receipt")),
        ("instance_id", Value::from(receipt_instance)),
        ("credential_id", Value::from(receipt_credential)),
        ("principal_id", Value::from(receipt_principal)),
        (
            "credential_file",
            Value::from(config.credential_file.to_string_lossy().as_ref()),
        ),
        ("expires_at", Value::from(receipt_expires)),
    ]))
}

pub async fn open_service(config: &Config) -> Result<Service> {
    let store = Store::open(
        &store::database_path(&config.data_root),
        config.semantic_enabled,
    )
    .await?;
    Ok(Service {
        store: Store {
            db: store.db,
            semantic_enabled: config.semantic_enabled,
        },
        semantic_enabled: config.semantic_enabled,
        max_results: config.max_results,
        max_output_bytes: config.max_output_bytes,
        deadline_ms: config.deadline_ms,
        endpoint: config.endpoint.clone(),
        stop: Arc::new(AtomicBool::new(false)),
    })
}

pub fn read_token(path: &Path) -> Result<String> {
    platform::reject_reparse(path)?;
    let text =
        std::fs::read_to_string(path).map_err(|error| invalid("credential", error.to_string()))?;
    let token = text.trim();
    crypto::token_hash(token)?;
    Ok(token.to_string())
}

impl Service {
    pub async fn authenticate(&self, token: &str) -> Result<Session> {
        let hash = crypto::token_hash(token)?;
        let conn = store::connect(&self.store.db).await?;
        self.session_by_hash(&conn, &hash).await
    }

    async fn session_by_hash(&self, conn: &Connection, hash: &str) -> Result<Session> {
        let rows = store::query(
            conn,
            "SELECT credential_id, principal_id, namespace_id, actions_json, owner_admin, expires_at, revoked_at
             FROM credentials WHERE token_hash = ?1",
            vec![store::t(hash)],
        ).await?;
        let Some(row) = rows.first() else {
            return Err(denied("credential"));
        };
        if !matches!(row.get(6), Some(turso::Value::Null)) {
            return Err(denied("credential"));
        }
        let expires_at = store::text(row, 5)?;
        if time_utc::parse(&expires_at)? < time_utc::parse(&time_utc::now())? {
            return Err(denied("credential"));
        }
        let actions_json = json::parse(store::text(row, 3)?.as_bytes())?;
        let mut actions = BTreeSet::new();
        for action in actions_json
            .as_array()
            .ok_or_else(|| crate::error::corrupt("credential", "Stored actions are invalid."))?
        {
            let name = action
                .as_str()
                .ok_or_else(|| crate::error::corrupt("credential", "Stored action is invalid."))?;
            if !ACTIONS.contains(&name) {
                return Err(crate::error::corrupt(
                    "credential",
                    "Stored action is not in the contract.",
                ));
            }
            actions.insert(name.to_string());
        }
        let namespace_scope = match row.get(2) {
            Some(turso::Value::Null) => None,
            Some(turso::Value::Text(value)) => Some(value.clone()),
            _ => {
                return Err(crate::error::corrupt(
                    "credential",
                    "Credential scope is invalid.",
                ));
            }
        };
        Ok(Session {
            credential_id: store::text(row, 0)?,
            principal_id: store::text(row, 1)?,
            namespace_scope,
            actions,
            owner_admin: store::integer(row, 4)? == 1,
            expires_at,
        })
    }

    pub async fn dispatch(
        &self,
        session: &Session,
        operation: &str,
        request_id: &str,
        payload: &Value,
    ) -> Result<Value> {
        domain::id(request_id, "request")?;
        let conn = store::connect(&self.store.db).await?;
        let live = self.reload(&conn, &session.credential_id).await?;
        match operation {
            "doctor" => self.doctor(&conn).await,
            "serve_status" => Ok(self.status_document()),
            "serve_stop" => self.serve_stop(&live),
            "namespace_create" => work::namespace_create(self, &live, request_id, payload).await,
            "policy_apply" => work::policy_apply(self, &live, request_id, payload).await,
            "credential_issue" => work::credential_issue(self, &live, payload).await,
            "credential_revoke" => work::credential_revoke(self, &live, request_id, payload).await,
            "evidence_put" => work::evidence_put(self, &live, request_id, payload).await,
            "evidence_withdraw" => work::evidence_withdraw(self, &live, request_id, payload).await,
            "record_get" => work::record_get(self, &live, payload).await,
            "query" => work::query(self, &live, request_id, payload).await,
            "compile_prepare" => work::compile_prepare(self, &live, payload).await,
            "compile_commit" => work::compile_commit(self, &live, request_id, payload).await,
            "record_revise" => work::record_revise(self, &live, request_id, payload).await,
            "record_revoke" => work::record_revoke(self, &live, request_id, payload).await,
            "record_generalize" => work::record_generalize(self, &live, request_id, payload).await,
            "operation_get" => work::operation_get(self, &live, payload).await,
            "lint" => work::lint(self, &live, payload).await,
            "maintain_run" => work::maintain_run(self, &live, request_id, payload).await,
            "bundle_export" => work::bundle_export(self, &live, payload).await,
            "bundle_import" => work::bundle_import(self, &live, request_id, payload).await,
            "backup_create" => work::backup_create(self, &live, payload).await,
            "schema_migrate" => work::schema_migrate(self, &live, request_id, payload).await,
            "rag_context" => work::rag_context(self, &live, request_id, payload).await,
            _ => Err(invalid("request", "Operation is not recognized.")),
        }
    }

    async fn reload(&self, conn: &Connection, credential_id: &str) -> Result<Session> {
        let rows = store::query(
            conn,
            "SELECT token_hash FROM credentials WHERE credential_id = ?1 AND revoked_at IS NULL",
            vec![store::t(credential_id)],
        )
        .await?;
        let Some(row) = rows.first() else {
            return Err(denied("credential"));
        };
        self.session_by_hash(conn, &store::text(row, 0)?).await
    }

    fn status_document(&self) -> Value {
        Value::object([
            ("schema_version", Value::from(1)),
            ("object_type", Value::from("serve_status")),
            ("running", Value::Bool(true)),
            ("accepting", Value::Bool(!self.stop.load(Ordering::SeqCst))),
        ])
    }

    fn serve_stop(&self, session: &Session) -> Result<Value> {
        if !session.owner_admin {
            return Err(denied("serve"));
        }
        self.stop.store(true, Ordering::SeqCst);
        let endpoint = self.endpoint.clone();
        std::thread::spawn(move || {
            let _ = crate::platform::pipe::connect(&endpoint);
        });
        Ok(Value::object([
            ("schema_version", Value::from(1)),
            ("object_type", Value::from("serve_receipt")),
            ("stopped", Value::Bool(true)),
        ]))
    }

    async fn doctor(&self, conn: &Connection) -> Result<Value> {
        let version = store::meta(conn, "schema_version").await?;
        let instance = store::meta(conn, "instance_id").await?;
        let count = store::query(conn, "SELECT count(*) FROM namespaces", vec![]).await?;
        Ok(Value::object([
            ("schema_version", Value::from(1)),
            ("object_type", Value::from("doctor_report")),
            (
                "ready",
                Value::Bool(version.as_deref() == Some("1") && instance.is_some()),
            ),
            (
                "instance_id",
                match instance {
                    Some(value) => Value::from(value),
                    None => Value::Null,
                },
            ),
            (
                "stored_schema_version",
                Value::from(version.unwrap_or_default()),
            ),
            ("semantic_enabled", Value::Bool(self.semantic_enabled)),
            (
                "namespace_count",
                Value::from(store::integer(
                    count
                        .first()
                        .ok_or_else(|| crate::error::corrupt("store", "Count failed."))?,
                    0,
                )?),
            ),
            ("repairs", Value::from(0)),
        ]))
    }

    fn require_admin(&self, session: &Session) -> Result<()> {
        if session.owner_admin {
            Ok(())
        } else {
            Err(denied("admin"))
        }
    }

    async fn effective(
        &self,
        conn: &Connection,
        session: &Session,
        namespace_id: &str,
        action: &str,
    ) -> Result<()> {
        domain::id(namespace_id, "namespace")?;
        if let Some(scope) = &session.namespace_scope
            && scope != namespace_id
        {
            return Err(denied("namespace"));
        }
        if !session.actions.contains(action) {
            return Err(denied("namespace"));
        }
        let rows = store::query(
            conn,
            "SELECT policy_json FROM namespaces WHERE namespace_id = ?1",
            vec![store::t(namespace_id)],
        )
        .await?;
        let Some(row) = rows.first() else {
            return Err(missing("namespace"));
        };
        let policy = json::parse(store::text(row, 0)?.as_bytes())?;
        let grants = json::require(&policy, "grants", "policy")?
            .as_array()
            .ok_or_else(|| invalid("policy", "Grants must be an array."))?;
        let allowed = grants.iter().any(|grant| {
            grant.get("principal_id").and_then(Value::as_str) == Some(session.principal_id.as_str())
                && grant
                    .get("actions")
                    .and_then(Value::as_array)
                    .is_some_and(|actions| actions.iter().any(|item| item.as_str() == Some(action)))
        });
        if allowed {
            Ok(())
        } else {
            Err(denied("namespace"))
        }
    }
}
