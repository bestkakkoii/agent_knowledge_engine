//! Authorization, transactions and retrieval. One code path serves the CLI and the broker.

mod pages;
mod records;

pub use records::{embed_missing, restore_backup};

use crate::config::Config;
use crate::credential_stage;
use crate::error::{Result, conflict, denied, invalid, missing, unavailable};
use crate::hashes_and_random_ids::{self, random_id};
use crate::json::{self, Value};
use crate::platform;
use crate::record_field_checks;
use crate::store::{self, CREDENTIALS, NAMESPACES, Reader, Row, Store};
use crate::text_embedding_model::Model;
use crate::time_utc;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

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
    /// The embedding model, when the configuration names one.
    pub model: Option<Arc<Model>>,
    pub max_results: i64,
    pub max_output_bytes: i64,
    pub deadline_ms: i64,
    pub endpoint: String,
    pub data_root: PathBuf,
    pub stop: Arc<AtomicBool>,
    background_failures: Arc<Mutex<VecDeque<BackgroundFailure>>>,
    /// The pages each agent session was already pointed to beside a
    /// prompt. Kept in memory: losing it on a restart costs a repeat.
    pub hinted: Arc<Mutex<Hinted>>,
}

struct BackgroundFailure {
    code: &'static str,
    count: i64,
    first: Value,
    latest: Value,
}

/// Pages named to agent sessions, by session.
#[derive(Default)]
pub struct Hinted {
    sessions: HashMap<String, (Instant, HashSet<String>)>,
    /// How often a page was named since an agent last read or wrote it, by
    /// (space, key).
    unread: HashMap<(String, String), u32>,
}

impl Hinted {
    /// Sessions remembered at once; the longest idle is let go first.
    const SESSIONS: usize = 1024;
    /// A page named this often with no agent reading it is not named again
    /// until one does. In a week of use a page named five times before was
    /// opened in 2% of the cases, a new one in 16%, and such pages were 61%
    /// of all pages named.
    const IGNORED: u32 = 5;

    /// Pages of a space that agents were pointed to and left unread.
    pub fn ignored(&self, space: &str) -> HashSet<String> {
        self.unread
            .iter()
            .filter(|((at, _), times)| at == space && **times >= Self::IGNORED)
            .map(|((_, key), _)| key.clone())
            .collect()
    }

    pub fn named(&mut self, space: &str, key: &str) {
        *self
            .unread
            .entry((space.to_string(), key.to_string()))
            .or_insert(0) += 1;
    }

    /// An agent read or wrote the page: it may be named again.
    pub fn used(&mut self, space: &str, key: &str) {
        self.unread.remove(&(space.to_string(), key.to_string()));
    }

    pub fn shown(&self, session: &str) -> HashSet<String> {
        self.sessions
            .get(session)
            .map(|(_, keys)| keys.clone())
            .unwrap_or_default()
    }

    pub fn add(&mut self, session: &str, keys: impl IntoIterator<Item = String>) {
        if !self.sessions.contains_key(session) && self.sessions.len() >= Self::SESSIONS {
            let idle = self
                .sessions
                .iter()
                .min_by_key(|(_, (at, _))| *at)
                .map(|(name, _)| name.clone());
            if let Some(idle) = idle {
                self.sessions.remove(&idle);
            }
        }
        let entry = self
            .sessions
            .entry(session.to_string())
            .or_insert_with(|| (Instant::now(), HashSet::new()));
        entry.0 = Instant::now();
        entry.1.extend(keys);
    }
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
    let database = store::database_path(&config.data_root);
    if database.exists() {
        return resume_initialize(config);
    }
    platform::reject_reparse(&config.data_root)?;
    if config.data_root.exists() {
        // An init that stopped before creating the store leaves only the
        // stage directory. Without a store no staged credential committed.
        let entries = std::fs::read_dir(&config.data_root)
            .map_err(|error| invalid("store", error.to_string()))?;
        for entry in entries {
            let entry = entry.map_err(|error| invalid("store", error.to_string()))?;
            if credential_stage::stage_dir(&config.data_root).file_name()
                != Some(entry.file_name().as_os_str())
            {
                return Err(conflict("store", "The data root is not empty."));
            }
        }
        for id in credential_stage::list_ids(&config.data_root)? {
            credential_stage::discard_stage(&config.data_root, &id)?;
        }
    } else {
        std::fs::create_dir_all(&config.data_root)
            .map_err(|error| unavailable("store", error.to_string()))?;
    }
    platform::reject_reparse(&config.credential_file)?;
    if config.credential_file.exists() {
        return Err(conflict(
            "credential",
            "The credential file already exists.",
        ));
    }
    let instance_id = random_id()?;
    let principal_id = random_id()?;
    let credential_id = random_id()?;
    let token = hashes_and_random_ids::random_token()?;
    let token_hash = hashes_and_random_ids::token_hash(&token)?;
    let secret = hashes_and_random_ids::random_token()?;
    let created = time_utc::now();
    let expires = time_utc::plus_days(&created, 365)?;
    let receipt_instance = instance_id.clone();
    let receipt_credential = credential_id.clone();
    let receipt_principal = principal_id.clone();
    let receipt_expires = expires.clone();
    credential_stage::write_stage(
        &config.data_root,
        &receipt_credential,
        &config.credential_file,
        &token,
    )?;
    let store = match Store::create(&database) {
        Ok(store) => store,
        Err(error) => {
            let _ = credential_stage::discard_stage(&config.data_root, &receipt_credential);
            return Err(error);
        }
    };
    let deadline = store::request_deadline(config.deadline_ms);
    let committed = store.write(deadline, move |txn| {
        txn.put_meta("schema_version", "1")?;
        txn.put_meta("instance_id", &instance_id)?;
        txn.put_meta("cursor_secret", &secret)?;
        txn.put_meta("created_at", &created)?;
        txn.insert(&Row::new(
            &CREDENTIALS,
            vec![
                Value::from(credential_id),
                Value::from(principal_id.as_str()),
                Value::from(token_hash),
                Value::Null,
                Value::from("[]"),
                Value::from(1),
                Value::from(expires),
                Value::Null,
                Value::from(created.as_str()),
            ],
        ))?;
        txn.audit(None, &principal_id, "store_init", "{}")
    });
    if let Err(error) = committed {
        discard_uncommitted_stage(&config.data_root, &store, &receipt_credential);
        return Err(error);
    }
    credential_stage::publish_stage(&config.data_root, &receipt_credential)?;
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
    let store = Store::open(&store::database_path(&config.data_root))?;
    Ok(Service {
        store,
        model: Model::configured(config)?,
        max_results: config.max_results,
        max_output_bytes: config.max_output_bytes,
        deadline_ms: config.deadline_ms,
        endpoint: config.endpoint.clone(),
        data_root: config.data_root.clone(),
        stop: Arc::new(AtomicBool::new(false)),
        background_failures: Arc::default(),
        hinted: Arc::default(),
    })
}

/// Outcome of settling the credential stages left by an interrupted run.
#[derive(Default)]
pub struct StageReport {
    /// Credentials whose token file was published by this pass.
    pub published: Vec<(String, PathBuf)>,
    /// Stages that stay pending, with the reason. No token is included.
    pub unresolved: Vec<(String, crate::error::Error)>,
}

/// `store init` on a root that already holds a store. An init that
/// committed and then stopped is completed from its stage and returns the
/// receipt it could not return before. An initialized store with nothing
/// pending is a conflict.
fn resume_initialize(config: &Config) -> Result<Value> {
    let never_initialized = || {
        conflict(
            "store",
            "The data root holds a database that was never initialized. Remove the data root and run store init again.",
        )
    };
    let store = Store::open_any(&store::database_path(&config.data_root))
        .map_err(|error| never_initialized().with_error(&error))?;
    let view = store.snapshot();
    let instance_id = match view.meta("instance_id") {
        Ok(Some(value)) => value,
        Ok(None) => return Err(never_initialized()),
        Err(error) => {
            return Err(never_initialized().with_error(&error));
        }
    };
    let mut report = settle_stages(&config.data_root, &view)?;
    let Some(position) = report
        .published
        .iter()
        .position(|(_, destination)| *destination == config.credential_file)
    else {
        if !report.unresolved.is_empty() {
            return Err(report.unresolved.swap_remove(0).1);
        }
        return Err(conflict("store", "The data root is not empty."));
    };
    let credential_id = report.published.swap_remove(position).0;
    let row = view
        .get(&CREDENTIALS, &[&credential_id])?
        .filter(|row| {
            row.integer("owner_admin").ok() == Some(1)
                && row.is_null("revoked_at").ok() == Some(true)
        })
        .ok_or_else(|| {
            conflict(
                "credential",
                "The recovered credential is not an owner credential.",
            )
        })?;
    Ok(Value::object([
        ("schema_version", Value::from(1)),
        ("object_type", Value::from("store_receipt")),
        ("instance_id", Value::from(instance_id)),
        ("credential_id", Value::from(credential_id.as_str())),
        ("principal_id", Value::from(row.text("principal_id")?)),
        (
            "credential_file",
            Value::from(config.credential_file.to_string_lossy().as_ref()),
        ),
        ("expires_at", Value::from(row.text("expires_at")?)),
    ]))
}

/// Finish or discard every staged credential. Call only while no credential
/// issue is in flight: `store init` with the broker stopped, or `serve start`
/// before the first connection is accepted.
fn settle_stages(root: &Path, view: &dyn Reader) -> Result<StageReport> {
    let mut report = StageReport::default();
    for id in credential_stage::list_ids(root)? {
        match settle_stage(root, view, &id) {
            Ok(Some(destination)) => report.published.push((id, destination)),
            Ok(None) => {}
            Err(error) => report.unresolved.push((id, error)),
        }
    }
    Ok(report)
}

fn settle_stage(root: &Path, view: &dyn Reader, id: &str) -> Result<Option<PathBuf>> {
    let Some(row) = view.get(&CREDENTIALS, &[id])? else {
        // The row never committed, so the token never became valid.
        credential_stage::discard_stage(root, id)?;
        return Ok(None);
    };
    if !row.is_null("revoked_at")? {
        // A revoked token is not worth publishing.
        credential_stage::discard_stage(root, id)?;
        return Ok(None);
    }
    let staged = credential_stage::read_stage(root, id)?;
    if row.str("token_hash")? != staged.token_hash {
        return Err(crate::error::corrupt(
            "credential",
            "Stored credential digest does not match the stage.",
        ));
    }
    Ok(Some(credential_stage::publish_stage(root, id)?))
}

/// After a failed commit, drop the stage only when the credential row is
/// provably absent. An unreadable outcome keeps the stage for the next settle.
pub(crate) fn discard_uncommitted_stage(root: &Path, store: &Store, id: &str) {
    if matches!(store.snapshot().exists(&CREDENTIALS, &[id]), Ok(false)) {
        let _ = credential_stage::discard_stage(root, id);
    }
}

pub fn read_token(path: &Path) -> Result<String> {
    platform::reject_reparse(path)?;
    let text =
        std::fs::read_to_string(path).map_err(|error| invalid("credential", error.to_string()))?;
    let token = text.trim();
    hashes_and_random_ids::token_hash(token)?;
    Ok(token.to_string())
}

/// The session a stored credential row grants, or denial when it is
/// revoked or expired.
fn session_of(row: &Row) -> Result<Session> {
    if !row.is_null("revoked_at")? {
        return Err(denied("credential"));
    }
    let expires_at = row.text("expires_at")?;
    if time_utc::parse(&expires_at)? < time_utc::parse(&time_utc::now())? {
        return Err(denied("credential"));
    }
    let actions_json = json::parse(row.str("actions_json")?.as_bytes())?;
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
    let namespace_scope = match row.cell("namespace_id")? {
        Value::Null => None,
        Value::String(value) => Some(value.clone()),
        _ => {
            return Err(crate::error::corrupt(
                "credential",
                "Credential scope is invalid.",
            ));
        }
    };
    Ok(Session {
        credential_id: row.text("credential_id")?,
        principal_id: row.text("principal_id")?,
        namespace_scope,
        actions,
        owner_admin: row.integer("owner_admin")? == 1,
        expires_at,
    })
}

impl Service {
    pub(crate) fn record_background_failure(&self, op: &str, trace: &str, code: &'static str) {
        const LIMIT: usize = 32;
        let occurrence = Value::object([
            ("at", Value::from(time_utc::now())),
            ("op", Value::from(op)),
            ("trace_id", Value::from(trace)),
        ]);
        let mut failures = self
            .background_failures
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let summary = if let Some(index) = failures.iter().position(|entry| entry.code == code) {
            let mut summary = failures.remove(index).expect("index from failures");
            summary.count = summary.count.saturating_add(1);
            summary.latest = occurrence;
            summary
        } else {
            if failures.len() == LIMIT {
                failures.pop_front();
            }
            BackgroundFailure {
                code,
                count: 1,
                first: occurrence.clone(),
                latest: occurrence,
            }
        };
        failures.push_back(summary);
        drop(failures);
        eprintln!("trace_id={trace} code={code} op={op}");
    }

    /// Settle stages left by an interrupted run. See `settle_stages` for when
    /// this is safe to call.
    pub async fn recover_credentials(&self) -> Result<StageReport> {
        settle_stages(&self.data_root, &self.store.snapshot())
    }

    pub async fn authenticate(&self, token: &str) -> Result<Session> {
        let hash = hashes_and_random_ids::token_hash(token)?;
        let view = self.store.snapshot();
        let row = view
            .find(&CREDENTIALS, "token_hash", &[&hash])?
            .into_iter()
            .next()
            .ok_or_else(|| denied("credential"))?;
        session_of(&row)
    }

    pub async fn dispatch(
        &self,
        session: &Session,
        operation: &str,
        request_id: &str,
        payload: &Value,
    ) -> Result<Value> {
        record_field_checks::id(request_id, "request")?;
        let view = self.store.snapshot();
        let live = session_of(
            &view
                .get(&CREDENTIALS, &[&session.credential_id])?
                .ok_or_else(|| denied("credential"))?,
        )?;
        match operation {
            "doctor" => self.doctor(&view),
            "serve_status" => Ok(self.status_document()),
            "serve_stop" => self.serve_stop(&live),
            "namespace_create" => records::namespace_create(self, &live, payload),
            "policy_apply" => records::policy_apply(self, &live, payload),
            "credential_issue" => records::credential_issue(self, &live, payload),
            "credential_revoke" => records::credential_revoke(self, &live, payload),
            "evidence_put" => records::evidence_put(self, &live, request_id, payload),
            "evidence_withdraw" => records::evidence_withdraw(self, &live, request_id, payload),
            "record_get" => records::record_get(self, &live, payload),
            "query" => records::query(self, &live, request_id, payload),
            "compile_prepare" => records::compile_prepare(self, &live, payload),
            "compile_commit" => records::compile_commit(self, &live, request_id, payload),
            "record_revise" => records::record_revise(self, &live, request_id, payload),
            "record_revoke" => records::record_revoke(self, &live, request_id, payload),
            "record_generalize" => records::record_generalize(self, &live, request_id, payload),
            "operation_get" => records::operation_get(self, &live, payload),
            "lint" => records::lint(self, &live, payload),
            "maintain_run" => records::maintain_run(self, &live, payload),
            "bundle_export" => records::bundle_export(self, &live, payload),
            "bundle_import" => records::bundle_import(self, &live, request_id, payload),
            "backup_create" => records::backup_create(self, &live, payload),
            "schema_migrate" => records::schema_migrate(self, &live, payload),
            "rag_context" => records::rag_context(self, &live, request_id, payload),
            "remember" => pages::remember(self, &live, request_id, payload),
            "forget" => pages::forget(self, &live, request_id, payload),
            "recall" => pages::recall(self, &live, payload),
            "get" => pages::page_get(self, &live, payload),
            "index" => pages::index(self, &live, payload),
            _ => Err(invalid("request", "Operation is not recognized.")),
        }
    }

    fn status_document(&self) -> Value {
        // One small read, so a broker whose handles died with a lost volume
        // finds out here and says so instead of `accepting: true`.
        let _ = self.store.snapshot().meta("schema_version");
        Value::object([
            ("schema_version", Value::from(1)),
            ("object_type", Value::from("serve_status")),
            ("running", Value::Bool(true)),
            (
                "accepting",
                Value::Bool(!self.stop.load(Ordering::SeqCst) && !crate::store::is_lost()),
            ),
            ("store_lost", Value::Bool(crate::store::is_lost())),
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

    fn doctor(&self, view: &dyn Reader) -> Result<Value> {
        if crate::store::is_lost() {
            return Err(crate::store::store_lost());
        }
        let version = view.meta("schema_version")?;
        let instance = view.meta("instance_id")?;
        let namespaces = view.scan(&NAMESPACES, &[])?.len();
        Ok(Value::object([
            ("schema_version", Value::from(1)),
            ("object_type", Value::from("doctor_report")),
            (
                "ready",
                Value::Bool(version.as_deref() == Some("1") && instance.is_some()),
            ),
            ("instance_id", instance.map_or(Value::Null, Value::from)),
            (
                "stored_schema_version",
                Value::from(version.unwrap_or_default()),
            ),
            ("semantic_enabled", Value::Bool(self.model.is_some())),
            (
                "namespace_count",
                Value::from(i64::try_from(namespaces).unwrap_or(i64::MAX)),
            ),
            ("repairs", Value::from(0)),
            (
                "background_failures",
                Value::Array(
                    self.background_failures
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .iter()
                        .map(|entry| {
                            Value::object([
                                ("code", Value::from(entry.code)),
                                ("count", Value::from(entry.count)),
                                ("first", entry.first.clone()),
                                ("latest", entry.latest.clone()),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "pending_credential_stages",
                Value::from(
                    i64::try_from(credential_stage::list_ids(&self.data_root)?.len())
                        .unwrap_or(i64::MAX),
                ),
            ),
        ]))
    }

    fn require_admin(&self, session: &Session) -> Result<()> {
        if session.owner_admin {
            Ok(())
        } else {
            Err(denied("admin"))
        }
    }
}

/// Fail when the session's credential is revoked, expired or gone in the
/// state `view` shows.
pub(crate) fn credential_live(view: &dyn Reader, session: &Session) -> Result<()> {
    let row = view
        .get(&CREDENTIALS, &[&session.credential_id])?
        .ok_or_else(|| denied("credential"))?;
    session_of(&row).map(|_| ())
}

/// Check one action for a session against the namespace policy `view`
/// shows. Inside a write job this is the commit-time check: it reads the
/// state the job's own changes are applied to.
pub(crate) fn authorize(
    view: &dyn Reader,
    session: &Session,
    namespace_id: &str,
    action: &str,
) -> Result<()> {
    record_field_checks::id(namespace_id, "namespace")?;
    // The owner can issue itself any grant, so asking it to do so first
    // would add a step and no protection.
    if session.owner_admin {
        return if view.exists(&NAMESPACES, &[namespace_id])? {
            Ok(())
        } else {
            Err(missing("namespace"))
        };
    }
    if let Some(scope) = &session.namespace_scope
        && scope != namespace_id
    {
        return Err(denied("namespace"));
    }
    if !session.actions.contains(action) {
        return Err(denied("namespace"));
    }
    let row = view
        .get(&NAMESPACES, &[namespace_id])?
        .ok_or_else(|| missing("namespace"))?;
    let policy = json::parse(row.str("policy_json")?.as_bytes())?;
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
