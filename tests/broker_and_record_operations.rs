//! Windows named-pipe round trip for the authenticated broker.
//! Unix sockets are not executed by this file.

use ake::hashes_and_random_ids::{self, hex_encode, sha256};
use ake::json::{self, Value};
use ake::trace_id;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ake")
}

struct Scratch {
    root: PathBuf,
}

impl Scratch {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "ake-rt-{}",
            hashes_and_random_ids::random_id().expect("id")
        ));
        fs::create_dir_all(&root).expect("scratch");
        Self { root }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn lock_snapshot(config: &Path) -> String {
    let Ok(text) = fs::read_to_string(config) else {
        return "config unread".to_string();
    };
    let Ok(value) = json::parse(text.trim().as_bytes()) else {
        return "config unparsed".to_string();
    };
    let Some(root) = value.get("data_root").and_then(Value::as_str) else {
        return "no data_root".to_string();
    };
    let lock = Path::new(root).join("broker.lock");
    match fs::read_to_string(&lock) {
        Ok(body) => format!("present {body:?}"),
        Err(error) => format!("absent {error}"),
    }
}

struct Broker {
    child: Child,
}

impl Broker {
    fn start(config: &Path, fault: Option<&str>) -> Self {
        let pre_lock = lock_snapshot(config);
        let mut command = Command::new(bin());
        command.arg("--config").arg(config).args(["serve", "start"]);
        if let Some(fault) = fault {
            command.env("AKE_FAULT", fault);
        }
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().expect("spawn broker");
        let child_pid = child.id();
        let stdout = child.stdout.take().expect("stdout");
        let stderr = child.stderr.take().expect("stderr");
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let mut line = String::new();
            let _ = BufReader::new(stdout).read_line(&mut line);
            let _ = sender.send(line);
        });
        let (err_sender, err_receiver) = mpsc::channel();
        thread::spawn(move || {
            let mut err = String::new();
            let _ = BufReader::new(stderr).read_to_string(&mut err);
            let _ = err_sender.send(err);
        });
        let line = receiver
            .recv_timeout(Duration::from_secs(20))
            .expect("broker did not accept");
        let receipt = json::parse(line.trim().as_bytes());
        let accepted = receipt
            .as_ref()
            .ok()
            .and_then(opened)
            .and_then(|value| value.get("object_type").and_then(Value::as_str))
            == Some("serve_receipt");
        if !accepted {
            let err = err_receiver
                .recv_timeout(Duration::from_secs(2))
                .unwrap_or_default();
            let config_text = fs::read_to_string(config).unwrap_or_default();
            let mut detail = String::new();
            if let Ok(value) = json::parse(config_text.trim().as_bytes())
                && let Some(root) = value.get("data_root").and_then(Value::as_str)
            {
                let lock = Path::new(root).join("broker.lock");
                let lock_text =
                    fs::read_to_string(&lock).unwrap_or_else(|error| format!("unreadable {error}"));
                let names = fs::read_dir(root)
                    .map(|entries| {
                        entries
                            .filter_map(|entry| entry.ok())
                            .map(|entry| entry.file_name().to_string_lossy().into_owned())
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                    .unwrap_or_else(|error| format!("nodir {error}"));
                let alive = lock_text
                    .trim()
                    .parse::<u32>()
                    .ok()
                    .map(ake::platform::inspect_process);
                detail = format!("root {root} files [{names}] lock [{lock_text}] alive {alive:?}");
            }
            panic!(
                "child {child_pid} pre {pre_lock} stdout {line} stderr {err} {detail} config {config_text} parsed {receipt:?}"
            );
        }
        receipt.expect("serve receipt");
        thread::sleep(Duration::from_millis(200));
        Self { child }
    }
}

impl Drop for Broker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn write_config(path: &Path, data_root: &Path, endpoint: &str, credential: &Path, semantic: bool) {
    // A model of two subjects stands in for the real embedding table.
    let model = path.with_file_name("model.bin");
    if semantic && !model.exists() {
        ake::text_embedding_model::write_fixture(&model, &[&["unique", "phrase"], &["other"]])
            .expect("model");
    }
    let document = Value::object([
        ("schema_version", Value::from(1)),
        ("data_root", Value::from(data_root.to_str().expect("utf8"))),
        ("endpoint", Value::from(endpoint)),
        (
            "credential_file",
            Value::from(credential.to_str().expect("utf8")),
        ),
        ("semantic_enabled", Value::Bool(semantic)),
        (
            "embedding_model",
            if semantic {
                Value::from(model.to_str().expect("utf8"))
            } else {
                Value::Null
            },
        ),
        ("max_results", Value::from(20)),
        ("max_output_bytes", Value::from(32768)),
        ("deadline_ms", Value::from(15000)),
    ]);
    fs::write(path, document.canonical() + "\n").expect("config");
}

fn invoke(config: &Path, words: &[&str], payload: Option<&Value>) -> (i32, Value) {
    let mut command = Command::new(bin());
    command.arg("--config").arg(config);
    command.args(words);
    let input_path = config.with_extension(format!(
        "in-{}.json",
        hashes_and_random_ids::random_id().expect("id")
    ));
    if let Some(payload) = payload {
        fs::write(&input_path, payload.canonical()).expect("payload");
        command.arg("--input").arg(&input_path);
    }
    command.env_remove("TRACE_ID");
    let output = command.output().expect("run ake");
    let text = String::from_utf8_lossy(&output.stdout);
    json::parse(text.trim().as_bytes())
        .map(|value| (output.status.code().unwrap_or(1), owned_document(value)))
        .unwrap_or_else(|_| panic!("non-json stdout: {text}"))
}

fn opened(value: &Value) -> Option<&Value> {
    if value.get("ok").and_then(Value::as_bool) == Some(true) {
        value.get("data")
    } else {
        Some(value)
    }
}

#[test]
fn cli_replaces_zero_trace_id_and_names_failure_version() {
    let zero = "0".repeat(32);
    let output = Command::new(bin())
        .arg("--unknown")
        .env("TRACE_ID", &zero)
        .output()
        .expect("run ake");
    assert_eq!(output.status.code(), Some(2));
    let failure = json::parse(&output.stdout).expect("failure envelope");
    let trace = failure
        .get("trace_id")
        .and_then(Value::as_str)
        .expect("trace");
    assert_ne!(trace, zero);
    assert!(trace_id::valid_trace(trace));
    assert_eq!(
        failure.get("version").and_then(Value::as_str),
        Some(env!("CARGO_PKG_VERSION"))
    );
}

#[cfg(windows)]
#[test]
fn failed_autostart_counts_child_exits_and_keeps_last_cause() {
    let scratch = Scratch::new();
    let config = scratch.path("config.json");
    let data = scratch.path("data");
    let token = scratch.path("owner.token");
    let endpoint = format!(
        r"\\.\pipe\ake-start-failure-{}",
        hashes_and_random_ids::random_id().unwrap()
    );
    write_config(&config, &data, &endpoint, &token, false);
    assert_eq!(invoke(&config, &["store", "init"], None).0, 0);
    fs::rename(data.join("store"), data.join("offline")).expect("hide the store");

    let temp = scratch.path("temp");
    fs::create_dir(&temp).expect("temp directory");
    let stale = temp.join(format!(
        "ake-startup-{}.json",
        hashes_and_random_ids::random_id().unwrap()
    ));
    let fresh = temp.join(format!(
        "ake-startup-{}.json",
        hashes_and_random_ids::random_id().unwrap()
    ));
    let unrelated = temp.join("unrelated.json");
    fs::File::create(&fresh).expect("fresh report");
    let past = std::time::SystemTime::now() - Duration::from_secs(2 * 24 * 60 * 60);
    for path in [&stale, &unrelated] {
        fs::File::create(path).unwrap().set_modified(past).unwrap();
    }
    let output = Command::new(bin())
        .arg("--config")
        .arg(&config)
        .args(["get", "missing", "--json"])
        .env("TMP", &temp)
        .env("TEMP", &temp)
        .output()
        .expect("run ake");
    let failure = json::parse(&output.stdout).expect("startup failure");
    assert_eq!(output.status.code(), Some(6), "{failure:?}");
    let text = failure
        .get("detail")
        .and_then(|detail| detail.get("text"))
        .and_then(Value::as_str)
        .expect("failure detail");
    let starts: u32 = text
        .split_once("Starts: ")
        .expect("start count")
        .1
        .trim_end_matches('.')
        .parse()
        .expect("numeric start count");
    assert!(starts >= 2, "{failure:?}");
    let causes = failure
        .get("cause")
        .and_then(Value::as_array)
        .expect("cause chain");
    assert_eq!(
        causes
            .last()
            .and_then(|cause| cause.get("op"))
            .and_then(Value::as_str),
        Some("store")
    );
    assert!(!stale.exists());
    assert!(fresh.is_file());
    assert!(unrelated.is_file());
    assert_eq!(fs::read_dir(temp).unwrap().count(), 2);
}

#[cfg(windows)]
#[test]
fn doctor_counts_background_failures_without_content() {
    use std::os::windows::fs::OpenOptionsExt;

    let scratch = Scratch::new();
    let data = scratch.path("data");
    let config = scratch.path("config.json");
    let endpoint = format!(
        r"\\.\pipe\ake-doctor-{}",
        hashes_and_random_ids::random_id().unwrap()
    );
    write_config(
        &config,
        &data,
        &endpoint,
        &scratch.path("owner.token"),
        false,
    );
    assert_eq!(invoke(&config, &["store", "init"], None).0, 0);
    let stages = data.join("credential-stage");
    fs::create_dir_all(&stages).expect("stage directory");
    let mut files = Vec::new();
    let marker = "private text fixture never shown by doctor";
    for _ in 0..2 {
        let file = stages.join(hashes_and_random_ids::random_id().unwrap());
        fs::write(&file, marker).expect("orphan stage");
        files.push(
            fs::OpenOptions::new()
                .read(true)
                .share_mode(0x1 | 0x2)
                .open(file)
                .expect("hold the stage without sharing delete access"),
        );
    }
    let broker = Broker::start(&config, None);
    let (code, doctor) = invoke(&config, &["doctor"], None);
    drop(broker);
    drop(files);
    assert_eq!(code, 0, "{doctor:?}");
    let report = opened(&doctor).unwrap();
    let failures = report
        .get("background_failures")
        .and_then(Value::as_array)
        .expect("background failures");
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].get("count").and_then(Value::as_i64), Some(2));
    for occurrence in ["first", "latest"] {
        let entry = failures[0].get(occurrence).expect("occurrence");
        let fields = json::expect_object(entry, "doctor").unwrap();
        assert_eq!(fields.len(), 3);
        assert_eq!(
            entry.get("op").and_then(Value::as_str),
            Some("recover_credentials")
        );
        assert!(entry.get("at").and_then(Value::as_str).is_some());
        let trace = entry
            .get("trace_id")
            .and_then(Value::as_str)
            .expect("occurrence trace");
        assert!(trace_id::valid_trace(trace));
    }
    assert!(!report.canonical().contains(marker));
}

fn owned_document(value: Value) -> Value {
    if value.get("ok").and_then(Value::as_bool) == Some(true) {
        value.get("data").cloned().unwrap_or(value)
    } else {
        value
    }
}

fn evidence(namespace_id: &str, body: &str) -> Value {
    let digest = hex_encode(&sha256(body.as_bytes()));
    Value::object([
        ("schema_version", Value::from(1)),
        ("object_type", Value::from("evidence")),
        ("namespace_id", Value::from(namespace_id)),
        (
            "evidence_id",
            Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
        ),
        ("classification", Value::from("restricted")),
        ("body", Value::from(body)),
        ("body_sha256", Value::from(digest.as_str())),
        ("media_type", Value::from("text/plain; charset=utf-8")),
        (
            "source",
            Value::object([
                ("kind", Value::from("observation")),
                ("uri", Value::from("urn:example:broker-roundtrip")),
                ("captured_at", Value::from("2026-12-07T00:00:00Z")),
                ("source_version", Value::Null),
            ]),
        ),
        ("created_at", Value::from("2026-12-07T00:00:00Z")),
        ("encoding", Value::from("utf8")),
    ])
}

#[allow(clippy::too_many_arguments)]
fn revision(
    namespace_id: &str,
    key: &str,
    title: &str,
    body: &str,
    evidence_id: &str,
    digest: &str,
    compiled: bool,
    rules: Option<&str>,
) -> Value {
    Value::object([
        ("schema_version", Value::from(1)),
        ("object_type", Value::from("revision")),
        ("namespace_id", Value::from(namespace_id)),
        (
            "record_id",
            Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
        ),
        (
            "revision_id",
            Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
        ),
        ("revision_number", Value::from(1)),
        ("parent_revision_id", Value::Null),
        ("key", Value::from(key)),
        ("kind", Value::from("procedure")),
        ("classification", Value::from("restricted")),
        ("title", Value::from(title)),
        ("body", Value::from(body)),
        (
            "body_sha256",
            Value::from(hex_encode(&sha256(body.as_bytes())).as_str()),
        ),
        ("compiled", Value::Bool(compiled)),
        ("lifecycle", Value::from("active")),
        ("disputed", Value::Bool(false)),
        (
            "validation",
            Value::object([
                ("level", Value::from("source_checked")),
                ("checked_at", Value::from("2026-12-07T00:00:00Z")),
                ("method", Value::from("synthetic")),
            ]),
        ),
        (
            "applicability",
            Value::object([
                ("project_ids", Value::Array(vec![])),
                ("platforms", Value::Array(vec![])),
                ("components", Value::Array(vec![])),
                ("assumptions", Value::Array(vec![])),
                ("valid_from", Value::Null),
                ("valid_until", Value::Null),
            ]),
        ),
        (
            "citations",
            Value::Array(vec![Value::object([
                ("evidence_id", Value::from(evidence_id)),
                ("sha256", Value::from(digest)),
                ("relation", Value::from("supports")),
                ("locator", Value::Null),
            ])]),
        ),
        ("dependencies", Value::Array(vec![])),
        ("created_at", Value::from("2026-12-07T00:00:01Z")),
        ("change_reason", Value::from("Initial synthetic fixture.")),
        (
            "compilation",
            match rules {
                Some(rules) => Value::object([
                    ("method", Value::from("agent")),
                    ("compiler_id", Value::from("ake-test")),
                    ("compiler_version", Value::from("0")),
                    (
                        "job_id",
                        Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
                    ),
                    ("rules_sha256", Value::from(rules)),
                    ("input_revisions", Value::Array(vec![])),
                ]),
                None => Value::Null,
            },
        ),
    ])
}

fn namespace_create(config: &Path) -> Value {
    let (code, receipt) = invoke(
        config,
        &["namespace", "create"],
        Some(&Value::object([
            (
                "idempotency_key",
                Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
            ),
            (
                "policy",
                Value::object([
                    ("schema_version", Value::from(1)),
                    ("object_type", Value::from("namespace_policy")),
                    ("default_classification", Value::from("restricted")),
                    ("grants", Value::Array(vec![])),
                ]),
            ),
        ])),
    );
    assert_eq!(code, 0, "{receipt:?}");
    assert_eq!(
        receipt.get("object_type").and_then(Value::as_str),
        Some("namespace_receipt")
    );
    receipt
}

fn grant_worker(
    owner: &Path,
    namespace_id: &str,
    epoch: &str,
    principal_id: &str,
    actions: Value,
    token_path: &Path,
) {
    let (code, issued) = invoke(
        owner,
        &["credential", "issue"],
        Some(&Value::object([
            (
                "idempotency_key",
                Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
            ),
            ("principal_id", Value::from(principal_id)),
            ("namespace_id", Value::from(namespace_id)),
            ("actions", actions.clone()),
            ("expires_at", Value::from("2027-12-07T00:00:00Z")),
            (
                "output_file",
                Value::from(token_path.to_str().expect("utf8")),
            ),
        ])),
    );
    assert_eq!(code, 0, "{issued:?}");
    let (code, applied) = invoke(
        owner,
        &["policy", "apply"],
        Some(&Value::object([
            (
                "idempotency_key",
                Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
            ),
            ("expected_policy_revision", Value::from(1)),
            ("expected_generation_epoch", Value::from(epoch)),
            (
                "policy",
                Value::object([
                    ("schema_version", Value::from(1)),
                    ("object_type", Value::from("namespace_policy")),
                    ("namespace_id", Value::from(namespace_id)),
                    ("policy_revision", Value::from(2)),
                    ("default_classification", Value::from("restricted")),
                    (
                        "grants",
                        Value::Array(vec![Value::object([
                            ("principal_id", Value::from(principal_id)),
                            ("actions", actions),
                        ])]),
                    ),
                ]),
            ),
        ])),
    );
    assert_eq!(code, 0, "{applied:?}");
}

#[test]
fn help_and_capabilities_do_not_create_storage() {
    let scratch = Scratch::new();
    let before = fs::read_dir(&scratch.root)
        .map(|entries| entries.count())
        .unwrap_or(0);
    let help = Command::new(bin()).arg("--help").output().expect("help");
    let capabilities = Command::new(bin())
        .arg("capabilities")
        .output()
        .expect("capabilities");
    assert_eq!(help.status.code(), Some(0));
    assert_eq!(capabilities.status.code(), Some(0));
    let document = json::parse(&capabilities.stdout).expect("capabilities json");
    let document = opened(&document).expect("capabilities document");
    assert_eq!(
        document.get("object_type").and_then(Value::as_str),
        Some("capabilities")
    );
    assert_eq!(
        document.get("contract_version").and_then(Value::as_i64),
        Some(1)
    );
    let after = fs::read_dir(&scratch.root)
        .map(|entries| entries.count())
        .unwrap_or(0);
    assert_eq!(before, after);
}

#[cfg(windows)]
#[test]
fn broker_times_out_incomplete_pipe_frames() {
    use ake::platform::{pipe, read_frame, write_frame};
    use std::io::Write;

    let scratch = Scratch::new();
    let owner_config = scratch.path("owner.json");
    let owner_token = scratch.path("owner.token");
    let endpoint = format!(
        r"\\.\pipe\ake-frame-{}",
        hashes_and_random_ids::random_id().expect("id")
    );
    write_config(
        &owner_config,
        &scratch.path("data"),
        &endpoint,
        &owner_token,
        false,
    );
    assert_eq!(invoke(&owner_config, &["store", "init"], None).0, 0);
    let _broker = Broker::start(&owner_config, None);
    let silent = pipe::connect(&endpoint).expect("silent client");
    let token = fs::read_to_string(owner_token).expect("token");
    let trace = trace_id::trace_id();
    let auth = Value::object([
        ("schema_version", Value::from(1)),
        ("operation", Value::from("authenticate")),
        ("token", Value::from(token.trim())),
        ("trace_id", Value::from(trace.as_str())),
    ]);
    let authenticated = || {
        let mut client = pipe::connect(&endpoint).expect("connect client");
        write_frame(&mut client, auth.canonical().as_bytes()).expect("send authentication");
        let ack =
            json::parse(&read_frame(&mut client).expect("authentication reply")).expect("JSON");
        assert_eq!(ack.get("ok"), Some(&Value::Bool(true)));
        client
    };
    let mut idle = authenticated();
    let mut partial = authenticated();
    partial
        .write_all(b"\x00\x00\x00\x02{")
        .expect("partial body");
    let mut trickle = authenticated();
    trickle.write_all(b"\x00").expect("first header byte");
    let began = std::time::Instant::now();
    thread::sleep(Duration::from_secs(9));
    trickle.write_all(b"\x00").expect("second header byte");

    let replies = [silent, partial, trickle].map(|mut client| {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let reply = read_frame(&mut client).expect("timeout reply");
            let closed = client.read(&mut [0]).is_ok_and(|count| count == 0);
            let _ = sender.send((reply, closed));
        });
        receiver
    });
    for reply in replies {
        let (bytes, closed) = reply
            .recv_timeout(Duration::from_secs(14).saturating_sub(began.elapsed()))
            .expect("incomplete frame held the broker slot");
        let envelope = json::parse(&bytes).expect("JSON");
        assert_eq!(envelope.get("ok"), Some(&Value::Bool(false)));
        assert_eq!(
            envelope.get("code").and_then(Value::as_str),
            Some("ake.broker.frame_read_timeout")
        );
        assert!(
            envelope
                .get("trace_id")
                .and_then(Value::as_str)
                .is_some_and(trace_id::valid_trace)
        );
        assert!(closed, "timed-out connection remained open");
    }

    thread::sleep(Duration::from_secs(12).saturating_sub(began.elapsed()));
    let request = Value::object([
        ("schema_version", Value::from(1)),
        ("operation", Value::from("serve_status")),
        ("payload", Value::object([] as [(&str, Value); 0])),
        ("trace_id", Value::from(trace.as_str())),
    ]);
    write_frame(&mut idle, request.canonical().as_bytes()).expect("request after idle");
    let reply = json::parse(&read_frame(&mut idle).expect("reply after idle")).expect("JSON");
    assert_eq!(reply.get("ok"), Some(&Value::Bool(true)));
}

#[cfg(windows)]
#[test]
fn broker_persists_and_retrieves_without_semantic() {
    let scratch = Scratch::new();
    let data = scratch.path("data");
    let owner_token = scratch.path("owner.token");
    let worker_token = scratch.path("worker.token");
    let endpoint = format!(
        r"\\.\pipe\ake-rt-{}",
        hashes_and_random_ids::random_id().expect("id")
    );
    let owner_config = scratch.path("owner.json");
    let worker_config = scratch.path("worker.json");
    write_config(&owner_config, &data, &endpoint, &owner_token, false);
    let (code, init) = invoke(&owner_config, &["store", "init"], None);
    assert_eq!(code, 0, "{init:?}");
    let _broker = Broker::start(&owner_config, None);
    let (code, denied) = invoke(
        &owner_config,
        &["evidence", "put"],
        Some(&Value::object([
            (
                "idempotency_key",
                Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
            ),
            (
                "expected_generation_epoch",
                Value::from("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
            ),
            ("policy_revision", Value::from(1)),
            (
                "evidence",
                evidence(
                    "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                    "a namespace that does not exist takes no evidence",
                ),
            ),
        ])),
    );
    assert_eq!(code, 4, "{denied:?}");
    let created = namespace_create(&owner_config);
    let namespace_id = created
        .get("namespace_id")
        .and_then(Value::as_str)
        .expect("namespace")
        .to_string();
    let epoch = created
        .get("generation_epoch")
        .and_then(Value::as_str)
        .expect("epoch")
        .to_string();
    let principal = hashes_and_random_ids::random_id().expect("principal");
    let actions = Value::Array(
        ["read", "write_evidence", "revise", "compile", "revoke"]
            .into_iter()
            .map(Value::from)
            .collect(),
    );
    grant_worker(
        &owner_config,
        &namespace_id,
        &epoch,
        &principal,
        actions,
        &worker_token,
    );
    write_config(&worker_config, &data, &endpoint, &worker_token, false);
    let body = "Synthetic observation: bounded queues apply backpressure. 佇列應有上限。";
    let item = evidence(&namespace_id, body);
    let evidence_id = item
        .get("evidence_id")
        .and_then(Value::as_str)
        .expect("evidence")
        .to_string();
    let digest = item
        .get("body_sha256")
        .and_then(Value::as_str)
        .expect("digest")
        .to_string();
    let key = hashes_and_random_ids::random_id().expect("idempotency");
    let put = Value::object([
        ("idempotency_key", Value::from(key.as_str())),
        ("expected_generation_epoch", Value::from(epoch.as_str())),
        ("policy_revision", Value::from(2)),
        ("evidence", item),
    ]);
    let (code, first) = invoke(&worker_config, &["evidence", "put"], Some(&put));
    assert_eq!(code, 0, "{first:?}");
    assert_eq!(
        first
            .get("evidence_ids")
            .and_then(Value::as_array)
            .and_then(|items| items.first())
            .and_then(Value::as_str),
        Some(evidence_id.as_str())
    );
    let (code, replay) = invoke(&worker_config, &["evidence", "put"], Some(&put));
    assert_eq!(code, 0, "{replay:?}");
    assert_eq!(
        replay.get("idempotent_replay").and_then(Value::as_bool),
        Some(true)
    );
    let mut changed = put.clone();
    if let Value::Object(fields) = &mut changed {
        fields.retain(|(name, _)| name != "policy_revision");
        fields.push(("policy_revision".to_string(), Value::from(9)));
    }
    let (code, conflict) = invoke(&worker_config, &["evidence", "put"], Some(&changed));
    assert_eq!(code, 3, "{conflict:?}");
    let record_body = "Use a bounded queue and report overload explicitly. 佇列應有上限。 snake_case camelCase C++ pkg::Name";
    let record = revision(
        &namespace_id,
        "engineering.bounded_queue",
        "Bounded queue observation",
        record_body,
        &evidence_id,
        &digest,
        false,
        None,
    );
    let (code, revised) = invoke(
        &worker_config,
        &["record", "revise"],
        Some(&Value::object([(
            "batch",
            Value::object([
                ("namespace_id", Value::from(namespace_id.as_str())),
                (
                    "idempotency_key",
                    Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
                ),
                ("expected_generation_epoch", Value::from(epoch.as_str())),
                ("policy_revision", Value::from(2)),
                ("evidence", Value::Array(vec![])),
                ("withdrawals", Value::Array(vec![])),
                ("expected_heads", Value::Array(vec![])),
                ("read_set", Value::Array(vec![])),
                ("revisions", Value::Array(vec![record])),
            ]),
        )])),
    );
    assert_eq!(code, 0, "{revised:?}");
    for text in ["佇列", "bounded", "snake", "camel", "c++", "name"] {
        let (code, found) = invoke(
            &worker_config,
            &["query"],
            Some(&query(&namespace_id, &epoch, "lexical", Some(text), None)),
        );
        assert_eq!(code, 0, "{text} {found:?}");
        assert!(
            !found
                .get("hits")
                .and_then(Value::as_array)
                .expect("hits")
                .is_empty(),
            "{text}"
        );
    }
    let (code, exact) = invoke(
        &worker_config,
        &["query"],
        Some(&query(
            &namespace_id,
            &epoch,
            "exact",
            None,
            Some("engineering.bounded_queue"),
        )),
    );
    assert_eq!(code, 0, "{exact:?}");
    assert_eq!(
        exact
            .get("hits")
            .and_then(Value::as_array)
            .map(|items| items.len()),
        Some(1)
    );
    let (code, semantic) = invoke(
        &worker_config,
        &["query"],
        Some(&query(
            &namespace_id,
            &epoch,
            "semantic",
            Some("bounded queue"),
            None,
        )),
    );
    assert_eq!(code, 3, "{semantic:?}");
    assert_eq!(
        semantic.get("code").and_then(Value::as_str),
        Some("ake.query.semantic_retrieval_not_enabled")
    );
    let (code, context) = invoke(
        &worker_config,
        &["rag", "context"],
        Some(&Value::object([(
            "query",
            query(
                &namespace_id,
                &epoch,
                "exact",
                None,
                Some("engineering.bounded_queue"),
            ),
        )])),
    );
    assert_eq!(code, 0, "{context:?}");
    assert_eq!(
        context.get("object_type").and_then(Value::as_str),
        Some("rag_context")
    );
    assert_eq!(
        context.get("untrusted").and_then(Value::as_bool),
        Some(true)
    );
    let outsider = scratch.path("outsider.token");
    let outsider_config = scratch.path("outsider.json");
    let other = namespace_create(&owner_config);
    let other_id = other
        .get("namespace_id")
        .and_then(Value::as_str)
        .expect("other");
    grant_worker(
        &owner_config,
        other_id,
        other
            .get("generation_epoch")
            .and_then(Value::as_str)
            .expect("epoch"),
        &hashes_and_random_ids::random_id().expect("principal"),
        Value::Array(vec![Value::from("read")]),
        &outsider,
    );
    write_config(&outsider_config, &data, &endpoint, &outsider, false);
    let (code, leaked) = invoke(
        &outsider_config,
        &["query"],
        Some(&query(
            &namespace_id,
            &epoch,
            "exact",
            None,
            Some("engineering.bounded_queue"),
        )),
    );
    assert_eq!(code, 4, "{leaked:?}");
    let backup = scratch.path("backup.json");
    let (code, saved) = invoke(
        &owner_config,
        &["backup", "create"],
        Some(&Value::object([(
            "destination",
            Value::from(backup.to_str().expect("utf8")),
        )])),
    );
    assert_eq!(code, 0, "{saved:?}");
    // A backup never replaces a file, and a refused one leaves nothing beside it.
    let (code, again) = invoke(
        &owner_config,
        &["backup", "create"],
        Some(&Value::object([(
            "destination",
            Value::from(backup.to_str().expect("utf8")),
        )])),
    );
    assert_ne!(code, 0, "{again:?}");
    let beside = std::fs::read_dir(backup.parent().expect("parent"))
        .expect("listing")
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_name().to_string_lossy().contains(".partial-"))
        .count();
    assert_eq!(beside, 0);
    let (code, stopped) = invoke(&owner_config, &["serve", "stop"], None);
    assert_eq!(code, 0, "{stopped:?}");
    drop(_broker);
    let restored = scratch.path("restored");
    let restored_config = scratch.path("restored.json");
    let restored_pipe = format!(
        r"\\.\pipe\ake-rt-{}",
        hashes_and_random_ids::random_id().expect("id")
    );
    write_config(
        &restored_config,
        &restored,
        &restored_pipe,
        &owner_token,
        false,
    );
    // A backup of a real store is far larger than a request may be. Space
    // after the document leaves its content and digest as they were.
    {
        use std::io::Write as _;
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&backup)
            .expect("backup");
        file.write_all(&vec![b' '; 9 * 1024 * 1024]).expect("grow");
    }
    let (code, restore) = invoke(
        &restored_config,
        &["backup", "restore"],
        Some(&Value::object([(
            "backup_path",
            Value::from(backup.to_str().expect("utf8")),
        )])),
    );
    assert_eq!(code, 0, "{restore:?}");
    let restored_broker = Broker::start(&restored_config, None);
    let restored_worker = worker_config_for(&scratch, &restored, &restored_pipe, &worker_token);
    // The restored store is a new generation: the epoch of the store the
    // backup came from is refused.
    let (code, stale) = invoke(
        &restored_worker,
        &["query"],
        Some(&query(&namespace_id, &epoch, "lexical", Some("佇列"), None)),
    );
    assert_ne!(code, 0, "{stale:?}");
    let Value::Object(fields) = query(&namespace_id, &epoch, "lexical", Some("佇列"), None)
    else {
        unreachable!()
    };
    let unpinned = Value::Object(
        fields
            .into_iter()
            .filter(|(name, _)| name != "expected_generation_epoch")
            .collect(),
    );
    let (code, again) = invoke(&restored_worker, &["query"], Some(&unpinned));
    assert_eq!(code, 0, "{again:?}");
    assert_ne!(
        again.get("generation_epoch").and_then(Value::as_str),
        Some(epoch.as_str())
    );
    assert_eq!(
        again
            .get("hits")
            .and_then(Value::as_array)
            .map(|items| items.len()),
        Some(1)
    );
    let _ = restored_broker;
}

fn worker_config_for(scratch: &Scratch, data: &Path, endpoint: &str, token: &Path) -> PathBuf {
    let path = scratch.path("worker-restored.json");
    write_config(&path, data, endpoint, token, false);
    path
}

fn query(
    namespace_id: &str,
    epoch: &str,
    strategy: &str,
    text: Option<&str>,
    key: Option<&str>,
) -> Value {
    let mut fields = vec![
        ("namespace_id".to_string(), Value::from(namespace_id)),
        ("strategy".to_string(), Value::from(strategy)),
        ("minimum_generation".to_string(), Value::from(0)),
        ("max_items".to_string(), Value::from(20)),
        ("compiled_only".to_string(), Value::Bool(false)),
        ("freshness".to_string(), Value::from("current_only")),
        ("max_utf8_bytes".to_string(), Value::from(32768)),
        ("expected_generation_epoch".to_string(), Value::from(epoch)),
    ];
    if let Some(text) = text {
        fields.push(("text".to_string(), Value::from(text)));
    }
    if let Some(key) = key {
        fields.push(("key".to_string(), Value::from(key)));
    }
    Value::Object(fields)
}

#[cfg(windows)]
#[test]
fn opted_in_semantic_query_uses_the_embedding_model() {
    let scratch = Scratch::new();
    let data = scratch.path("data");
    let owner_token = scratch.path("owner.token");
    let worker_token = scratch.path("worker.token");
    let endpoint = format!(
        r"\\.\pipe\ake-sem-{}",
        hashes_and_random_ids::random_id().expect("id")
    );
    let owner_config = scratch.path("owner.json");
    write_config(&owner_config, &data, &endpoint, &owner_token, true);
    let (code, init) = invoke(&owner_config, &["store", "init"], None);
    assert_eq!(code, 0, "{init:?}");
    let broker = Broker::start(&owner_config, None);
    let created = namespace_create(&owner_config);
    let namespace_id = created
        .get("namespace_id")
        .and_then(Value::as_str)
        .expect("namespace")
        .to_string();
    let epoch = created
        .get("generation_epoch")
        .and_then(Value::as_str)
        .expect("epoch")
        .to_string();
    grant_worker(
        &owner_config,
        &namespace_id,
        &epoch,
        &hashes_and_random_ids::random_id().expect("principal"),
        Value::Array(
            ["read", "write_evidence", "revise"]
                .into_iter()
                .map(Value::from)
                .collect(),
        ),
        &worker_token,
    );
    let worker_config = scratch.path("worker.json");
    write_config(&worker_config, &data, &endpoint, &worker_token, true);
    let body = "the vector of this page points at a unique phrase";
    let item = evidence(&namespace_id, body);
    let evidence_id = item
        .get("evidence_id")
        .and_then(Value::as_str)
        .expect("id")
        .to_string();
    let digest = item
        .get("body_sha256")
        .and_then(Value::as_str)
        .expect("digest")
        .to_string();
    let (code, put) = invoke(
        &worker_config,
        &["evidence", "put"],
        Some(&Value::object([
            (
                "idempotency_key",
                Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
            ),
            ("expected_generation_epoch", Value::from(epoch.as_str())),
            ("policy_revision", Value::from(2)),
            ("evidence", item),
        ])),
    );
    assert_eq!(code, 0, "{put:?}");
    let record = revision(
        &namespace_id,
        "semantic.unique_phrase",
        "Bounded queue observation",
        body,
        &evidence_id,
        &digest,
        false,
        None,
    );
    let (code, revised) = invoke(
        &worker_config,
        &["record", "revise"],
        Some(&Value::object([(
            "batch",
            Value::object([
                ("namespace_id", Value::from(namespace_id.as_str())),
                (
                    "idempotency_key",
                    Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
                ),
                ("expected_generation_epoch", Value::from(epoch.as_str())),
                ("policy_revision", Value::from(2)),
                ("evidence", Value::Array(vec![])),
                ("withdrawals", Value::Array(vec![])),
                ("expected_heads", Value::Array(vec![])),
                ("read_set", Value::Array(vec![])),
                ("revisions", Value::Array(vec![record])),
            ]),
        )])),
    );
    assert_eq!(code, 0, "{revised:?}");
    let (code, semantic) = invoke(
        &worker_config,
        &["query"],
        Some(&query(&namespace_id, &epoch, "semantic", Some(body), None)),
    );
    assert_eq!(code, 0, "{semantic:?}");
    assert_eq!(
        semantic
            .get("hits")
            .and_then(Value::as_array)
            .map(|items| items.len()),
        Some(1)
    );
    let (code, hybrid) = invoke(
        &worker_config,
        &["query"],
        Some(&query(
            &namespace_id,
            &epoch,
            "hybrid",
            Some("unique phrase"),
            None,
        )),
    );
    assert_eq!(code, 0, "{hybrid:?}");
    assert_eq!(
        hybrid
            .get("hits")
            .and_then(Value::as_array)
            .map(|items| items.len()),
        Some(1)
    );
    let _ = broker;
}

#[cfg(windows)]
#[test]
fn fault_boundaries_keep_commit_and_rollback_distinct() {
    assert_eq!(fault_namespace_count("before_commit"), 0);
    assert_eq!(fault_namespace_count("after_commit"), 1);
}

#[cfg(windows)]
fn fault_namespace_count(boundary: &str) -> i64 {
    let scratch = Scratch::new();
    let data = scratch.path("data");
    let owner_token = scratch.path("owner.token");
    let endpoint = format!(
        r"\\.\pipe\ake-fault-{}",
        hashes_and_random_ids::random_id().expect("id")
    );
    let config = scratch.path("owner.json");
    write_config(&config, &data, &endpoint, &owner_token, false);
    let (code, init) = invoke(&config, &["store", "init"], None);
    assert_eq!(code, 0, "{init:?}");
    let mut broker = Broker::start(&config, Some(boundary));
    let _ = invoke(
        &config,
        &["namespace", "create"],
        Some(&Value::object([
            (
                "idempotency_key",
                Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
            ),
            (
                "policy",
                Value::object([
                    ("schema_version", Value::from(1)),
                    ("object_type", Value::from("namespace_policy")),
                    ("default_classification", Value::from("restricted")),
                    ("grants", Value::Array(vec![])),
                ]),
            ),
        ])),
    );
    let status = broker.child.wait_timeout_or_kill();
    assert_eq!(status, Some(91), "fault boundary {boundary}");
    let restarted = Broker::start(&config, None);
    let (code, report) = invoke(&config, &["doctor"], None);
    assert_eq!(code, 0, "{report:?}");
    let count = report
        .get("namespace_count")
        .and_then(Value::as_i64)
        .expect("count");
    drop(restarted);
    count
}

trait WaitFault {
    fn wait_timeout_or_kill(&mut self) -> Option<i32>;
}

impl WaitFault for Child {
    fn wait_timeout_or_kill(&mut self) -> Option<i32> {
        let start = std::time::Instant::now();
        loop {
            if let Some(status) = self.try_wait().expect("try_wait") {
                return status.code();
            }
            if start.elapsed() > Duration::from_secs(20) {
                let _ = self.kill();
                let _ = self.wait();
                return None;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
}

fn provision(semantic: bool) -> (Scratch, Broker, PathBuf, String, String) {
    provision_with(
        semantic,
        &["read", "write_evidence", "revise", "compile", "revoke"],
    )
}

fn provision_with(
    semantic: bool,
    worker_actions: &[&str],
) -> (Scratch, Broker, PathBuf, String, String) {
    let scratch = Scratch::new();
    let data = scratch.path("data");
    let owner_token = scratch.path("owner.token");
    let worker_token = scratch.path("worker.token");
    let endpoint = format!(
        r"\\.\pipe\ake-gate-{}",
        hashes_and_random_ids::random_id().expect("id")
    );
    let owner_config = scratch.path("owner.json");
    write_config(&owner_config, &data, &endpoint, &owner_token, semantic);
    let (code, init) = invoke(&owner_config, &["store", "init"], None);
    assert_eq!(code, 0, "{init:?}");
    let broker = Broker::start(&owner_config, None);
    let created = namespace_create(&owner_config);
    let namespace_id = created
        .get("namespace_id")
        .and_then(Value::as_str)
        .expect("namespace")
        .to_string();
    let epoch = created
        .get("generation_epoch")
        .and_then(Value::as_str)
        .expect("epoch")
        .to_string();
    let actions = Value::Array(worker_actions.iter().copied().map(Value::from).collect());
    grant_worker(
        &owner_config,
        &namespace_id,
        &epoch,
        &hashes_and_random_ids::random_id().expect("principal"),
        actions,
        &worker_token,
    );
    let worker = scratch.path("worker.json");
    write_config(&worker, &data, &endpoint, &worker_token, semantic);
    (scratch, broker, worker, namespace_id, epoch)
}

fn put_evidence(worker: &Path, namespace_id: &str, epoch: &str, body: &str) -> (String, String) {
    let item = evidence(namespace_id, body);
    let evidence_id = item
        .get("evidence_id")
        .and_then(Value::as_str)
        .expect("evidence")
        .to_string();
    let digest = item
        .get("body_sha256")
        .and_then(Value::as_str)
        .expect("digest")
        .to_string();
    let (code, put) = invoke(
        worker,
        &["evidence", "put"],
        Some(&Value::object([
            (
                "idempotency_key",
                Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
            ),
            ("expected_generation_epoch", Value::from(epoch)),
            ("policy_revision", Value::from(2)),
            ("evidence", item),
        ])),
    );
    assert_eq!(code, 0, "{put:?}");
    (evidence_id, digest)
}

fn commit_revisions(worker: &Path, namespace_id: &str, epoch: &str, revisions: Vec<Value>) {
    let (code, revised) = invoke(
        worker,
        &["record", "revise"],
        Some(&Value::object([(
            "batch",
            Value::object([
                ("namespace_id", Value::from(namespace_id)),
                (
                    "idempotency_key",
                    Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
                ),
                ("expected_generation_epoch", Value::from(epoch)),
                ("policy_revision", Value::from(2)),
                ("evidence", Value::Array(vec![])),
                ("withdrawals", Value::Array(vec![])),
                ("expected_heads", Value::Array(vec![])),
                ("read_set", Value::Array(vec![])),
                ("revisions", Value::Array(revisions)),
            ]),
        )])),
    );
    assert_eq!(code, 0, "{revised:?}");
}

type GoldDoc = (&'static str, &'static str, &'static str);
type GoldQuery = (&'static str, Vec<&'static str>);

fn load_gold() -> (Vec<GoldDoc>, Vec<GoldQuery>) {
    let mut docs = Vec::new();
    let mut queries = Vec::new();
    for line in include_str!("fixtures/word_search_relevance_judgments.txt").lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split('\t');
        match fields.next() {
            Some("D") => {
                let key = fields.next().expect("doc key");
                let title = fields.next().expect("title");
                let body = fields.next().expect("body");
                assert!(fields.next().is_none(), "extra doc field");
                docs.push((key, title, body));
            }
            Some("Q") => {
                let text = fields.next().expect("query");
                let keys = fields.collect::<Vec<_>>();
                assert!(
                    !keys.is_empty() && !text.is_empty(),
                    "query needs text and a relevant key"
                );
                queries.push((text, keys));
            }
            other => panic!("unrecognized gold line {other:?}"),
        }
    }
    (docs, queries)
}

fn hit_ids(value: &Value) -> HashSet<String> {
    value
        .get("hits")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|hit| {
            hit.get("record_id")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .collect()
}

#[cfg(windows)]
#[test]
fn word_search_relevance_gate_at_20() {
    let (docs, queries) = load_gold();
    assert!(queries.len() >= 100, "gold queries {}", queries.len());
    let (scratch, broker, worker, namespace_id, epoch) = provision(false);
    let (evidence_id, digest) = put_evidence(
        &worker,
        &namespace_id,
        &epoch,
        "Gold corpus authority statement.",
    );
    let mut ids = HashMap::new();
    let mut revisions = Vec::new();
    for (key, title, body) in docs {
        let record = revision(
            &namespace_id,
            key,
            title,
            body,
            &evidence_id,
            &digest,
            false,
            None,
        );
        let record_id = record
            .get("record_id")
            .and_then(Value::as_str)
            .expect("record")
            .to_string();
        ids.insert(key, record_id);
        revisions.push(record);
    }
    commit_revisions(&worker, &namespace_id, &epoch, revisions);
    let mut covered = 0_usize;
    let mut total = 0_usize;
    let mut misses = Vec::new();
    for (text, keys) in &queries {
        let (code, found) = invoke(
            &worker,
            &["query"],
            Some(&query(&namespace_id, &epoch, "lexical", Some(text), None)),
        );
        assert_eq!(code, 0, "{text} {found:?}");
        let returned = hit_ids(&found);
        let relevant = keys
            .iter()
            .map(|key| ids.get(key).expect("known doc").clone())
            .collect::<HashSet<_>>();
        total += relevant.len();
        let got = relevant.intersection(&returned).count();
        covered += got;
        if got != relevant.len() {
            misses.push((*text).to_string());
        }
    }
    assert!(
        misses.is_empty(),
        "missed {misses:?}; covered {covered}/{total}"
    );
    assert!(covered * 20 >= total * 19, "recall {covered}/{total}");
    for absent in ["裏", "里", "cafe"] {
        let (code, found) = invoke(
            &worker,
            &["query"],
            Some(&query(&namespace_id, &epoch, "lexical", Some(absent), None)),
        );
        assert_eq!(code, 0, "{absent} {found:?}");
        assert!(
            hit_ids(&found).is_empty(),
            "{absent} must not match a different character or an unaccented form"
        );
    }
    drop(broker);
    drop(scratch);
}

#[cfg(windows)]
#[test]
fn gate_withdrawal_and_compile() {
    let (scratch, broker, worker, namespace_id, epoch) = provision(false);
    let (evidence_id, digest) =
        put_evidence(&worker, &namespace_id, &epoch, "withdrawalmarker authority");
    let marker = revision(
        &namespace_id,
        "g.withdraw",
        "withdraw",
        "withdrawalmarker stays indexed until the source is withdrawn",
        &evidence_id,
        &digest,
        false,
        None,
    );
    commit_revisions(&worker, &namespace_id, &epoch, vec![marker]);
    let (code, found) = invoke(
        &worker,
        &["query"],
        Some(&query(
            &namespace_id,
            &epoch,
            "lexical",
            Some("withdrawalmarker"),
            None,
        )),
    );
    assert_eq!(code, 0, "{found:?}");
    assert_eq!(hit_ids(&found).len(), 1);
    let (code, withdrawn) = invoke(
        &worker,
        &["evidence", "withdraw"],
        Some(&Value::object([
            ("namespace_id", Value::from(namespace_id.as_str())),
            (
                "idempotency_key",
                Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
            ),
            ("expected_generation_epoch", Value::from(epoch.as_str())),
            ("policy_revision", Value::from(2)),
            (
                "withdrawal",
                Value::object([
                    ("evidence_id", Value::from(evidence_id.as_str())),
                    (
                        "event_id",
                        Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
                    ),
                    ("body_sha256", Value::from(digest.as_str())),
                    ("reason", Value::from("The source was retired.")),
                    ("recorded_at", Value::from("2026-12-07T00:00:02Z")),
                ]),
            ),
        ])),
    );
    assert_eq!(code, 0, "{withdrawn:?}");
    let (code, hidden) = invoke(
        &worker,
        &["query"],
        Some(&query(
            &namespace_id,
            &epoch,
            "lexical",
            Some("withdrawalmarker"),
            None,
        )),
    );
    assert_eq!(code, 0, "{hidden:?}");
    assert!(hit_ids(&hidden).is_empty(), "{hidden:?}");
    let (code, exact) = invoke(
        &worker,
        &["query"],
        Some(&query(
            &namespace_id,
            &epoch,
            "exact",
            None,
            Some("g.withdraw"),
        )),
    );
    assert_eq!(code, 0, "{exact:?}");
    assert!(hit_ids(&exact).is_empty(), "{exact:?}");

    let (source_id, source_digest) =
        put_evidence(&worker, &namespace_id, &epoch, "compile source text");
    let rules = hex_encode(&sha256(b"ake-compile-rules-v1"));
    let compiled = revision(
        &namespace_id,
        "g.compile",
        "compiled",
        "compiled page cites the prepared source",
        &source_id,
        &source_digest,
        true,
        Some(&rules),
    );
    let record_id = compiled
        .get("record_id")
        .and_then(Value::as_str)
        .expect("record")
        .to_string();
    let prepare = Value::object([
        ("namespace_id", Value::from(namespace_id.as_str())),
        ("rules_sha256", Value::from(rules.as_str())),
        (
            "source_evidence_ids",
            Value::Array(vec![Value::from(source_id.as_str())]),
        ),
        (
            "affected_record_ids",
            Value::Array(vec![Value::from(record_id.as_str())]),
        ),
    ]);
    let (code, plan) = invoke(&worker, &["compile", "prepare"], Some(&prepare));
    assert_eq!(code, 0, "{plan:?}");
    // Preparing the same plan again returns it instead of a second one.
    let (code, again) = invoke(&worker, &["compile", "prepare"], Some(&prepare));
    assert_eq!(code, 0, "{again:?}");
    assert_eq!(again, plan);
    assert_eq!(
        plan.get("object_type").and_then(Value::as_str),
        Some("compile_plan")
    );
    let plan_id = plan
        .get("plan_id")
        .and_then(Value::as_str)
        .expect("plan")
        .to_string();
    let batch = Value::object([
        ("namespace_id", Value::from(namespace_id.as_str())),
        (
            "idempotency_key",
            Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
        ),
        ("expected_generation_epoch", Value::from(epoch.as_str())),
        ("policy_revision", Value::from(2)),
        ("evidence", Value::Array(vec![])),
        ("revisions", Value::Array(vec![compiled])),
        ("withdrawals", Value::Array(vec![])),
        (
            "expected_heads",
            plan.get("expected_heads")
                .cloned()
                .unwrap_or(Value::Array(vec![])),
        ),
        (
            "read_set",
            plan.get("read_set")
                .cloned()
                .unwrap_or(Value::Array(vec![])),
        ),
    ]);
    let (code, committed) = invoke(
        &worker,
        &["compile", "commit"],
        Some(&Value::object([
            ("plan_id", Value::from(plan_id.as_str())),
            ("batch", batch.clone()),
        ])),
    );
    assert_eq!(code, 0, "{committed:?}");
    let mut replay = batch.clone();
    if let Value::Object(fields) = &mut replay
        && let Some(slot) = fields
            .iter_mut()
            .find(|(name, _)| name == "idempotency_key")
    {
        slot.1 = Value::from(hashes_and_random_ids::random_id().expect("id").as_str());
    }
    let (code, second) = invoke(
        &worker,
        &["compile", "commit"],
        Some(&Value::object([
            ("plan_id", Value::from(plan_id.as_str())),
            ("batch", replay),
        ])),
    );
    assert_eq!(code, 3, "{second:?}");
    let mut compiled_query = query(&namespace_id, &epoch, "lexical", Some("compiled"), None);
    if let Value::Object(fields) = &mut compiled_query
        && let Some(slot) = fields.iter_mut().find(|(name, _)| name == "compiled_only")
    {
        slot.1 = Value::Bool(true);
    }
    let (code, page) = invoke(&worker, &["query"], Some(&compiled_query));
    assert_eq!(code, 0, "{page:?}");
    assert_eq!(hit_ids(&page).len(), 1, "{page:?}");
    drop(broker);
    drop(scratch);
}

#[test]
fn gate_concurrent_revisions_commit() {
    let (scratch, broker, worker, namespace_id, epoch) = provision(false);
    let workers = 8;
    let each = 4;
    let mut joins = Vec::new();
    for slot in 0..workers {
        let worker = worker.clone();
        let namespace_id = namespace_id.clone();
        let epoch = epoch.clone();
        joins.push(thread::spawn(move || {
            let mut keys = Vec::new();
            for index in 0..each {
                let key = format!("concurrent.{slot}.{index}");
                let body = format!(
                    "concurrent body {slot} {index} {}",
                    hashes_and_random_ids::random_id().expect("id")
                );
                let item = evidence(&namespace_id, &body);
                let evidence_id = item
                    .get("evidence_id")
                    .and_then(Value::as_str)
                    .expect("evidence")
                    .to_string();
                let digest = item
                    .get("body_sha256")
                    .and_then(Value::as_str)
                    .expect("digest")
                    .to_string();
                let record = revision(
                    &namespace_id,
                    &key,
                    "Concurrent commit",
                    &body,
                    &evidence_id,
                    &digest,
                    false,
                    None,
                );
                let (code, receipt) = invoke(
                    &worker,
                    &["record", "revise"],
                    Some(&Value::object([(
                        "batch",
                        Value::object([
                            ("namespace_id", Value::from(namespace_id.as_str())),
                            (
                                "idempotency_key",
                                Value::from(
                                    hashes_and_random_ids::random_id().expect("id").as_str(),
                                ),
                            ),
                            ("expected_generation_epoch", Value::from(epoch.as_str())),
                            ("policy_revision", Value::from(2)),
                            ("evidence", Value::Array(vec![item])),
                            ("revisions", Value::Array(vec![record])),
                            ("withdrawals", Value::Array(vec![])),
                            ("expected_heads", Value::Array(vec![])),
                            ("read_set", Value::Array(vec![])),
                        ]),
                    )])),
                );
                assert_eq!(code, 0, "{key} {receipt:?}");
                let heads = receipt
                    .get("heads")
                    .and_then(Value::as_array)
                    .map(|items| items.len())
                    .unwrap_or(0);
                assert_eq!(heads, 1, "{key} {receipt:?}");
                keys.push(key);
            }
            keys
        }));
    }
    let mut keys = Vec::new();
    for join in joins {
        keys.extend(join.join().expect("concurrent worker"));
    }
    assert_eq!(keys.len(), workers * each);
    let mut seen = HashSet::new();
    for key in &keys {
        assert!(seen.insert(key.clone()), "{key}");
        let (code, found) = invoke(
            &worker,
            &["query"],
            Some(&query(&namespace_id, &epoch, "exact", None, Some(key))),
        );
        assert_eq!(code, 0, "{key} {found:?}");
        assert_eq!(hit_ids(&found).len(), 1, "{key} {found:?}");
    }
    drop(broker);
    drop(scratch);
}

#[test]
fn gate_unproven_broker_lock_is_kept() {
    let scratch = Scratch::new();
    let data = scratch.path("data");
    fs::create_dir_all(&data).expect("data");
    let lock = data.join("broker.lock");
    fs::write(&lock, format!("{}\n", std::process::id())).expect("lock");
    let endpoint = format!(
        r"\\.\pipe\ake-lock-{}",
        hashes_and_random_ids::random_id().expect("id")
    );
    let config = scratch.path("owner.json");
    write_config(
        &config,
        &data,
        &endpoint,
        &scratch.path("owner.token"),
        false,
    );
    let (code, receipt) = invoke(&config, &["store", "init"], None);
    assert_ne!(code, 0, "{receipt:?}");
    let rendered = format!("{receipt:?}");
    assert!(
        rendered.contains("Ownership was not cleared"),
        "{receipt:?}"
    );
    assert!(lock.is_file(), "unproven live pid must keep the lock");
    let kept = fs::read_to_string(&lock).expect("kept");
    assert!(kept.contains(&std::process::id().to_string()));
}

#[test]
fn gate_absent_broker_pid_lock_can_be_cleared() {
    let scratch = Scratch::new();
    let data = scratch.path("data");
    fs::create_dir_all(&data).expect("data");
    let lock = data.join("broker.lock");
    fs::write(&lock, "4294967294\n").expect("lock");
    let endpoint = format!(
        r"\\.\pipe\ake-lock-{}",
        hashes_and_random_ids::random_id().expect("id")
    );
    let config = scratch.path("owner.json");
    write_config(
        &config,
        &data,
        &endpoint,
        &scratch.path("owner.token"),
        false,
    );
    let (code, receipt) = invoke(&config, &["store", "init"], None);
    assert_eq!(code, 0, "{receipt:?}");
    assert!(!lock.exists(), "confirmed absent pid may be cleared");
}

fn staged_count(data: &Path) -> usize {
    fs::read_dir(data.join("credential-stage"))
        .map(|entries| entries.count())
        .unwrap_or(0)
}

fn partial_of(token: &Path) -> PathBuf {
    let mut name = token.file_name().expect("name").to_os_string();
    name.push(".ake-partial");
    token.with_file_name(name)
}

fn init_with_fault(config: &Path, boundary: &str) -> Option<i32> {
    Command::new(bin())
        .arg("--config")
        .arg(config)
        .args(["store", "init"])
        .env("AKE_FAULT", boundary)
        .output()
        .expect("run ake")
        .status
        .code()
}

fn issue_payload(key: &str, principal_id: &str, output: &Path) -> Value {
    Value::object([
        ("idempotency_key", Value::from(key)),
        ("principal_id", Value::from(principal_id)),
        ("namespace_id", Value::Null),
        ("actions", Value::Array(vec![Value::from("read")])),
        ("expires_at", Value::from("2027-12-07T00:00:00Z")),
        ("output_file", Value::from(output.to_str().expect("utf8"))),
    ])
}

fn doctor_pending(config: &Path) -> i64 {
    let (code, report) = invoke(config, &["doctor"], None);
    assert_eq!(code, 0, "{report:?}");
    report
        .get("pending_credential_stages")
        .and_then(Value::as_i64)
        .expect("pending_credential_stages")
}

#[cfg(windows)]
#[test]
fn gate_interrupted_init_publishes_owner_credential_once() {
    let scratch = Scratch::new();
    let data = scratch.path("data");
    let owner_token = scratch.path("owner.token");
    let endpoint = format!(
        r"\\.\pipe\ake-init-{}",
        hashes_and_random_ids::random_id().expect("id")
    );
    let config = scratch.path("owner.json");
    write_config(&config, &data, &endpoint, &owner_token, false);

    // The process dies after COMMIT and before the token file is published.
    assert_eq!(init_with_fault(&config, "after_commit"), Some(91));
    assert!(!owner_token.exists(), "no token before publication");
    assert_eq!(staged_count(&data), 1);
    assert!(partial_of(&owner_token).is_file());

    let (code, receipt) = invoke(&config, &["store", "init"], None);
    assert_eq!(code, 0, "{receipt:?}");
    assert_eq!(
        receipt.get("object_type").and_then(Value::as_str),
        Some("store_receipt")
    );
    assert!(owner_token.is_file());
    assert!(!partial_of(&owner_token).exists());
    assert_eq!(staged_count(&data), 0);
    let published = fs::read_to_string(&owner_token).expect("token");

    let (code, again) = invoke(&config, &["store", "init"], None);
    assert_eq!(code, 3, "an initialized store is a conflict: {again:?}");
    assert_eq!(
        fs::read_to_string(&owner_token).expect("token"),
        published,
        "a repeated init must not mint a second token"
    );

    // The recovered token is the committed owner credential.
    let broker = Broker::start(&config, None);
    assert_eq!(doctor_pending(&config), 0);
    let (code, created) = invoke(
        &config,
        &["namespace", "create"],
        Some(&Value::object([
            (
                "idempotency_key",
                Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
            ),
            (
                "policy",
                Value::object([
                    ("schema_version", Value::from(1)),
                    ("object_type", Value::from("namespace_policy")),
                    ("default_classification", Value::from("restricted")),
                    ("grants", Value::Array(vec![])),
                ]),
            ),
        ])),
    );
    assert_eq!(code, 0, "recovered owner must administer: {created:?}");
    drop(broker);
}

#[cfg(windows)]
#[test]
fn gate_init_killed_before_commit_never_publishes_a_token() {
    let scratch = Scratch::new();
    let data = scratch.path("data");
    let owner_token = scratch.path("owner.token");
    let endpoint = format!(
        r"\\.\pipe\ake-init-{}",
        hashes_and_random_ids::random_id().expect("id")
    );
    let config = scratch.path("owner.json");
    write_config(&config, &data, &endpoint, &owner_token, false);

    assert_eq!(init_with_fault(&config, "before_commit"), Some(91));
    assert!(!owner_token.exists());

    let (code, refused) = invoke(&config, &["store", "init"], None);
    assert_eq!(code, 3, "{refused:?}");
    assert!(
        format!("{refused:?}").contains("never initialized"),
        "{refused:?}"
    );
    assert!(
        !owner_token.exists(),
        "an uncommitted credential is never published"
    );
}

#[cfg(windows)]
#[test]
fn gate_interrupted_credential_issue_settles_on_restart() {
    for boundary in ["after_commit", "before_commit"] {
        let scratch = Scratch::new();
        let data = scratch.path("data");
        let owner_token = scratch.path("owner.token");
        let worker_token = scratch.path("worker.token");
        let endpoint = format!(
            r"\\.\pipe\ake-issue-{}",
            hashes_and_random_ids::random_id().expect("id")
        );
        let config = scratch.path("owner.json");
        write_config(&config, &data, &endpoint, &owner_token, false);
        let (code, init) = invoke(&config, &["store", "init"], None);
        assert_eq!(code, 0, "{init:?}");

        let key = hashes_and_random_ids::random_id().expect("id");
        let principal = hashes_and_random_ids::random_id().expect("id");
        let payload = issue_payload(&key, &principal, &worker_token);
        let mut broker = Broker::start(&config, Some(boundary));
        let _ = invoke(&config, &["credential", "issue"], Some(&payload));
        assert_eq!(
            broker.child.wait_timeout_or_kill(),
            Some(91),
            "fault boundary {boundary}"
        );
        assert!(!worker_token.exists(), "{boundary}: no token before settle");
        assert_eq!(staged_count(&data), 1, "{boundary}");
        assert!(partial_of(&worker_token).is_file(), "{boundary}");

        let restarted = Broker::start(&config, None);
        assert_eq!(staged_count(&data), 0, "{boundary}");
        assert!(!partial_of(&worker_token).exists(), "{boundary}");
        assert_eq!(doctor_pending(&config), 0, "{boundary}");
        let committed = boundary == "after_commit";
        assert_eq!(
            worker_token.is_file(),
            committed,
            "{boundary}: only a committed credential is published"
        );
        let recovered = fs::read_to_string(&worker_token).unwrap_or_default();

        // The same key replays a committed issue and completes an aborted one.
        let (code, receipt) = invoke(&config, &["credential", "issue"], Some(&payload));
        assert_eq!(code, 0, "{boundary}: {receipt:?}");
        assert_eq!(
            receipt.get("idempotent_replay").and_then(Value::as_bool) == Some(true),
            committed,
            "{boundary}: {receipt:?}"
        );
        assert!(worker_token.is_file(), "{boundary}");
        if committed {
            assert_eq!(
                fs::read_to_string(&worker_token).expect("token"),
                recovered,
                "a replay must not mint a second token"
            );
        }
        assert_eq!(staged_count(&data), 0, "{boundary}");

        // The published token authenticates as the issued principal.
        let worker = scratch.path("worker.json");
        write_config(&worker, &data, &endpoint, &worker_token, false);
        let (code, report) = invoke(&worker, &["doctor"], None);
        assert_eq!(code, 0, "{boundary}: {report:?}");

        // A different request may not take over a published destination.
        let other = issue_payload(
            &hashes_and_random_ids::random_id().expect("id"),
            &principal,
            &worker_token,
        );
        let (code, refused) = invoke(&config, &["credential", "issue"], Some(&other));
        assert_eq!(code, 3, "{boundary}: {refused:?}");
        assert_eq!(staged_count(&data), 0, "{boundary}");
        drop(restarted);
    }
}

#[cfg(windows)]
#[test]
fn gate_concurrent_issue_to_one_destination_publishes_one_token() {
    let scratch = Scratch::new();
    let data = scratch.path("data");
    let owner_token = scratch.path("owner.token");
    let worker_token = scratch.path("worker.token");
    let endpoint = format!(
        r"\\.\pipe\ake-race-{}",
        hashes_and_random_ids::random_id().expect("id")
    );
    let config = scratch.path("owner.json");
    write_config(&config, &data, &endpoint, &owner_token, false);
    let (code, init) = invoke(&config, &["store", "init"], None);
    assert_eq!(code, 0, "{init:?}");
    let broker = Broker::start(&config, None);

    let ready = std::sync::Arc::new(std::sync::Barrier::new(4));
    let handles = (0..4)
        .map(|_| {
            let config = config.clone();
            let ready = ready.clone();
            let payload = issue_payload(
                &hashes_and_random_ids::random_id().expect("id"),
                &hashes_and_random_ids::random_id().expect("id"),
                &worker_token,
            );
            thread::spawn(move || {
                ready.wait();
                invoke(&config, &["credential", "issue"], Some(&payload))
            })
        })
        .collect::<Vec<_>>();
    let outcomes = handles
        .into_iter()
        .map(|handle| handle.join().expect("issue thread"))
        .collect::<Vec<_>>();
    let issued = outcomes.iter().filter(|(code, _)| *code == 0).count();
    let refused = outcomes.iter().filter(|(code, _)| *code == 3).count();
    assert_eq!(issued, 1, "{outcomes:?}");
    assert_eq!(refused, 3, "{outcomes:?}");
    for (_, refusal) in outcomes.iter().filter(|(code, _)| *code == 3) {
        assert!(
            matches!(
                refusal.get("code").and_then(Value::as_str),
                Some(
                    "ake.credential.credential_output_file_already_exists"
                        | "ake.credential.credential_output_file_reserved_pending_credenti"
                )
            ),
            "{refusal:?}"
        );
        let trace = refusal
            .get("trace_id")
            .and_then(Value::as_str)
            .expect("trace id");
        assert!(trace.len() == 32 && trace.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert!(
            refusal
                .get("cause")
                .and_then(Value::as_array)
                .is_some_and(|cause| cause.is_empty())
        );
    }
    assert_eq!(staged_count(&data), 0);
    assert!(!partial_of(&worker_token).exists());

    // The surviving file belongs to the one committed credential.
    let winner = outcomes
        .iter()
        .find(|(code, _)| *code == 0)
        .and_then(|(_, receipt)| receipt.get("credential_id"))
        .and_then(Value::as_str)
        .expect("credential_id")
        .to_string();
    let token = fs::read_to_string(&worker_token).expect("token");
    let (code, revoked) = invoke(
        &config,
        &["credential", "revoke"],
        Some(&Value::object([
            (
                "idempotency_key",
                Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
            ),
            ("credential_id", Value::from(winner.as_str())),
        ])),
    );
    assert_eq!(code, 0, "{revoked:?}");
    let worker = scratch.path("worker.json");
    write_config(&worker, &data, &endpoint, &worker_token, false);
    let (code, denied) = invoke(&worker, &["doctor"], None);
    assert_eq!(
        code, 4,
        "revoking the receipt's credential must disable the published token: {denied:?}"
    );
    assert_eq!(
        denied.get("code").and_then(Value::as_str),
        Some("ake.credential.operation_not_granted"),
        "{denied:?}"
    );
    assert_eq!(token.trim().len(), 64);
    drop(broker);
}

fn set(value: &mut Value, name: &str, new: Value) {
    let Value::Object(fields) = value else {
        panic!("not an object");
    };
    match fields.iter_mut().find(|(field, _)| field == name) {
        Some(slot) => slot.1 = new,
        None => fields.push((name.to_string(), new)),
    }
}

fn revise_batch(
    namespace_id: &str,
    epoch: &str,
    evidence: Vec<Value>,
    revisions: Vec<Value>,
    withdrawals: Vec<Value>,
) -> Value {
    Value::object([(
        "batch",
        Value::object([
            ("namespace_id", Value::from(namespace_id)),
            (
                "idempotency_key",
                Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
            ),
            ("expected_generation_epoch", Value::from(epoch)),
            ("policy_revision", Value::from(2)),
            ("evidence", Value::Array(evidence)),
            ("withdrawals", Value::Array(withdrawals)),
            ("expected_heads", Value::Array(vec![])),
            ("read_set", Value::Array(vec![])),
            ("revisions", Value::Array(revisions)),
        ]),
    )])
}

fn withdrawal(evidence_id: &str, digest: &str) -> Value {
    Value::object([
        ("evidence_id", Value::from(evidence_id)),
        (
            "event_id",
            Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
        ),
        ("body_sha256", Value::from(digest)),
        ("reason", Value::from("The source was retired.")),
        ("recorded_at", Value::from("2026-12-07T00:00:02Z")),
    ])
}

fn field<'a>(value: &'a Value, name: &str) -> &'a str {
    value
        .get(name)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("missing {name}: {value:?}"))
}

fn exact_hit_count(worker: &Path, namespace_id: &str, epoch: &str, key: &str) -> usize {
    let (code, found) = invoke(
        worker,
        &["query"],
        Some(&query(namespace_id, epoch, "exact", None, Some(key))),
    );
    assert_eq!(code, 0, "{found:?}");
    hit_ids(&found).len()
}

#[cfg(windows)]
#[test]
fn gate_batch_needs_every_grant_for_its_contents() {
    // A principal that may only read and revise.
    let (scratch, broker, reviser, namespace_id, epoch) =
        provision_with(false, &["read", "revise"]);
    let item = evidence(&namespace_id, "smuggled evidence body");
    let smuggled = revision(
        &namespace_id,
        "g.smuggle",
        "smuggle",
        "a revision that brings its own evidence",
        field(&item, "evidence_id"),
        field(&item, "body_sha256"),
        false,
        None,
    );
    let (code, refused) = invoke(
        &reviser,
        &["record", "revise"],
        Some(&revise_batch(
            &namespace_id,
            &epoch,
            vec![item.clone()],
            vec![smuggled],
            vec![],
        )),
    );
    assert_eq!(code, 4, "revise must not grant write_evidence: {refused:?}");
    assert_eq!(
        exact_hit_count(&reviser, &namespace_id, &epoch, "g.smuggle"),
        0,
        "a refused batch stores nothing"
    );

    let (code, refused) = invoke(
        &reviser,
        &["record", "revise"],
        Some(&revise_batch(
            &namespace_id,
            &epoch,
            vec![],
            vec![],
            vec![withdrawal(
                field(&item, "evidence_id"),
                field(&item, "body_sha256"),
            )],
        )),
    );
    assert_eq!(code, 4, "revise must not grant revoke: {refused:?}");

    let (code, empty) = invoke(
        &reviser,
        &["record", "revise"],
        Some(&revise_batch(&namespace_id, &epoch, vec![], vec![], vec![])),
    );
    assert_eq!(code, 2, "an empty batch is invalid: {empty:?}");
    drop(broker);
    drop(scratch);

    // The same compound batch commits once every needed grant is held.
    let (scratch, broker, worker, namespace_id, epoch) = provision(false);
    let item = evidence(&namespace_id, "granted evidence body");
    let granted = revision(
        &namespace_id,
        "g.granted",
        "granted",
        "a revision that brings its own evidence",
        field(&item, "evidence_id"),
        field(&item, "body_sha256"),
        false,
        None,
    );
    let (code, committed) = invoke(
        &worker,
        &["record", "revise"],
        Some(&revise_batch(
            &namespace_id,
            &epoch,
            vec![item],
            vec![granted],
            vec![],
        )),
    );
    assert_eq!(code, 0, "{committed:?}");
    assert_eq!(
        exact_hit_count(&worker, &namespace_id, &epoch, "g.granted"),
        1
    );
    drop(broker);
    drop(scratch);
}

fn maintain(worker: &Path, namespace_id: &str) -> (i64, Vec<String>) {
    let (code, receipt) = invoke(
        worker,
        &["maintain", "run"],
        Some(&Value::object([(
            "namespace_id",
            Value::from(namespace_id),
        )])),
    );
    assert_eq!(code, 0, "{receipt:?}");
    let pending = receipt
        .get("pending_record_ids")
        .and_then(Value::as_array)
        .expect("pending_record_ids")
        .iter()
        .map(|id| id.as_str().expect("id").to_string())
        .collect::<Vec<_>>();
    assert_eq!(
        receipt.get("pending").and_then(Value::as_i64),
        Some(pending.len() as i64),
        "{receipt:?}"
    );
    (
        receipt
            .get("processed")
            .and_then(Value::as_i64)
            .expect("processed"),
        pending,
    )
}

#[cfg(windows)]
#[test]
fn gate_maintain_closes_only_repaired_records() {
    let (scratch, broker, worker, namespace_id, epoch) = provision_with(
        false,
        &["read", "write_evidence", "revise", "revoke", "maintain"],
    );
    let (evidence_id, digest) = put_evidence(&worker, &namespace_id, &epoch, "retired source");
    let first = revision(
        &namespace_id,
        "g.repair",
        "repair",
        "a page whose only source is later withdrawn",
        &evidence_id,
        &digest,
        false,
        None,
    );
    let record_id = field(&first, "record_id").to_string();
    let first_revision = field(&first, "revision_id").to_string();
    commit_revisions(&worker, &namespace_id, &epoch, vec![first.clone()]);
    assert_eq!(maintain(&worker, &namespace_id), (0, vec![]));

    let (code, withdrawn) = invoke(
        &worker,
        &["record", "revise"],
        Some(&revise_batch(
            &namespace_id,
            &epoch,
            vec![],
            vec![],
            vec![withdrawal(&evidence_id, &digest)],
        )),
    );
    assert_eq!(code, 0, "{withdrawn:?}");
    assert_eq!(
        exact_hit_count(&worker, &namespace_id, &epoch, "g.repair"),
        0
    );

    // Nothing repaired the record, so the job must stay open however often
    // maintenance runs.
    for _ in 0..2 {
        assert_eq!(
            maintain(&worker, &namespace_id),
            (0, vec![record_id.clone()])
        );
    }

    let (fresh_id, fresh_digest) =
        put_evidence(&worker, &namespace_id, &epoch, "replacement source");
    let mut repaired = revision(
        &namespace_id,
        "g.repair",
        "repair",
        "the page now cites a source that still stands",
        &fresh_id,
        &fresh_digest,
        false,
        None,
    );
    set(&mut repaired, "record_id", Value::from(record_id.as_str()));
    set(&mut repaired, "revision_number", Value::from(2));
    set(
        &mut repaired,
        "parent_revision_id",
        Value::from(first_revision.as_str()),
    );
    commit_revisions(&worker, &namespace_id, &epoch, vec![repaired]);
    assert_eq!(
        exact_hit_count(&worker, &namespace_id, &epoch, "g.repair"),
        1
    );

    assert_eq!(maintain(&worker, &namespace_id), (1, vec![]));
    assert_eq!(maintain(&worker, &namespace_id), (0, vec![]));
    drop(broker);
    drop(scratch);

    // Maintenance needs its own grant.
    let (scratch, broker, worker, namespace_id, _epoch) = provision(false);
    let (code, refused) = invoke(
        &worker,
        &["maintain", "run"],
        Some(&Value::object([(
            "namespace_id",
            Value::from(namespace_id.as_str()),
        )])),
    );
    assert_eq!(code, 4, "{refused:?}");
    drop(broker);
    drop(scratch);
}
