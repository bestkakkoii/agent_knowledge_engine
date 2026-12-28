//! Authenticated local broker. Each accepted connection uses its own
//! current-thread runtime. A blocked session never delays another one.

use crate::config::Config;
use crate::error::{self, Code, Error, Result, conflict, invalid, unavailable};
use crate::json::{self, Value};
use crate::operations::{self, Service};
use crate::platform::{self, pipe};
use crate::trace_id;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const MAX_IN_FLIGHT: usize = 256;
const FRAME_READ_TIMEOUT: Duration = Duration::from_secs(10);
const FRAME_WRITE_TIMEOUT: Duration = Duration::from_secs(10);
const DRAIN_WAIT: Duration = Duration::from_secs(5);

pub enum CallResult {
    Done(Value),
    Rejected(Value),
}

pub fn lock_path(root: &Path) -> PathBuf {
    root.join("broker.lock")
}

pub fn ensure_stopped(config: &Config) -> Result<()> {
    if authenticated_broker(config)? {
        return Err(conflict(
            "broker",
            "The broker accepted the owner credential. Ownership was not cleared.",
        ));
    }
    let path = lock_path(&config.data_root);
    if !path.exists() {
        return Ok(());
    }
    platform::reject_reparse(&path)
        .map_err(|error| invalid("io", error.to_string()).with_io("inspect_lock", &error))?;
    let text = std::fs::read_to_string(&path).map_err(|error| broker_io("read_lock", &error))?;
    let Some(record) = parse_lock(&text) else {
        return Err(conflict(
            "broker",
            "Broker lock identity is unreadable. Ownership was not cleared.",
        ));
    };
    let modified_ms = lock_modified_ms(&path)?;
    match platform::inspect_process(record.pid) {
        platform::ProcessQuery::NotRunning => {
            std::fs::remove_file(&path).map_err(|error| broker_io("remove_lock", &error))?;
            Ok(())
        }
        platform::ProcessQuery::Inaccessible { error } => Err(conflict(
            "broker",
            format!(
                "Broker process {} is inaccessible. Ownership was not cleared.",
                record.pid
            ),
        )
        .with_io("inspect_process", &error)),
        platform::ProcessQuery::Running {
            image,
            owner_sid,
            created_ms,
        } => {
            let recorded_image = record.image.unwrap_or_default();
            let recorded_sid = record.sid.unwrap_or_default();
            let same_image = !recorded_image.is_empty() && paths_equal(&image, &recorded_image);
            let same_owner = !recorded_sid.is_empty() && owner_sid == recorded_sid;
            let reused = created_ms > modified_ms.saturating_add(1_000);
            if same_image && same_owner && !reused {
                return Err(conflict(
                    "broker",
                    "The broker is running. Stop it before this operation.",
                ));
            }
            if reused && !same_image {
                std::fs::remove_file(&path).map_err(|error| broker_io("remove_lock", &error))?;
                return Ok(());
            }
            Err(conflict(
                "broker",
                "Broker lock identity is not proven. Ownership was not cleared.",
            ))
        }
    }
}

fn authenticated_broker(config: &Config) -> Result<bool> {
    if !config.credential_file.is_file() {
        return Ok(false);
    }
    let Ok(token) = operations::read_token(&config.credential_file) else {
        return Ok(false);
    };
    let mut client = match pipe::connect(&config.endpoint) {
        Ok(client) => client,
        Err(error)
            if error.kind() == std::io::ErrorKind::NotFound
                || (cfg!(unix) && error.kind() == std::io::ErrorKind::ConnectionRefused) =>
        {
            return Ok(false);
        }
        Err(error) => {
            return Err(conflict(
                "broker",
                format!("Broker endpoint is inaccessible ({error}). Ownership was not cleared."),
            )
            .with_io("connect", &error));
        }
    };
    let trace = trace_id::current_or_new();
    let auth = Value::object([
        ("schema_version", Value::from(1)),
        ("operation", Value::from("authenticate")),
        ("token", Value::from(token.as_str())),
        ("trace_id", Value::from(trace.as_str())),
    ]);
    if let Err(error) = write_json(&mut client, &auth) {
        return Err(conflict(
            "broker",
            "Broker endpoint did not accept an authenticated probe. Ownership was not cleared.",
        )
        .with_error(&error));
    }
    let session = match read_json(&mut client) {
        Ok(session) => session,
        Err(error) => {
            return Err(conflict(
                "broker",
                "Broker endpoint did not accept an authenticated probe. Ownership was not cleared.",
            )
            .with_error(&error));
        }
    };
    if authenticated(&session) {
        return Ok(true);
    }
    let error = conflict(
        "broker",
        "Broker endpoint did not authenticate the owner. Ownership was not cleared.",
    );
    Err(
        if session.get("ok").and_then(Value::as_bool) == Some(false) {
            error.with_envelope(&session)
        } else {
            error
        },
    )
}

struct LockIdentity {
    pid: u32,
    sid: Option<String>,
    image: Option<String>,
}

fn parse_lock(text: &str) -> Option<LockIdentity> {
    let mut lines = text.lines();
    let first = lines.next()?.trim();
    if first == "v2" {
        let pid = lines.next()?.trim().parse::<u32>().ok()?;
        let sid = lines.next()?.trim().to_string();
        let image = lines.collect::<Vec<_>>().join("\n").trim().to_string();
        if pid == 0 || sid.is_empty() || image.is_empty() {
            return None;
        }
        return Some(LockIdentity {
            pid,
            sid: Some(sid),
            image: Some(image),
        });
    }
    let pid = first.parse::<u32>().ok()?;
    if pid == 0 {
        return None;
    }
    Some(LockIdentity {
        pid,
        sid: None,
        image: None,
    })
}

fn paths_equal(left: &str, right: &str) -> bool {
    fn norm(value: &str) -> String {
        value
            .trim()
            .trim_start_matches(r"\\?\")
            .replace('/', "\\")
            .to_ascii_lowercase()
    }
    norm(left) == norm(right)
}

fn lock_modified_ms(path: &Path) -> Result<u128> {
    let modified = path
        .metadata()
        .map_err(|error| broker_io("lock_metadata", &error))?
        .modified()
        .map_err(|error| broker_io("lock_modified", &error))?;
    Ok(modified
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| unavailable("broker", error.to_string()))?
        .as_millis())
}

pub fn call(config: &Config, operation: &str, payload: &Value) -> Result<CallResult> {
    let token = operations::read_token(&config.credential_file)?;
    let connected = pipe::connect(&config.endpoint);
    if connected.is_err() {
        crate::store::probe_volume(&config.data_root)?;
    }
    let mut client = connected.map_err(|error| {
        if error.kind() == std::io::ErrorKind::PermissionDenied {
            Error::new(
                Code::AccessDenied,
                "broker",
                "The broker connection was denied.",
            )
            .with_io("connect", &error)
        } else {
            unavailable(
                "broker",
                format!("The local broker is not accepting connections ({error})."),
            )
            .with_io("connect", &error)
        }
    })?;
    let trace = trace_id::current_or_new();
    let auth = Value::object([
        ("schema_version", Value::from(1)),
        ("operation", Value::from("authenticate")),
        ("token", Value::from(token.as_str())),
        ("trace_id", Value::from(trace.as_str())),
    ]);
    write_json(&mut client, &auth)?;
    let session = read_json(&mut client)?;
    if !authenticated(&session) {
        if session.get("ok").and_then(Value::as_bool) == Some(false) {
            return Ok(CallResult::Rejected(session));
        }
        return Err(unavailable(
            "broker",
            "The broker did not accept the credential.",
        ));
    }
    let request = Value::object([
        ("schema_version", Value::from(1)),
        ("trace_id", Value::from(trace.as_str())),
        ("operation", Value::from(operation)),
        ("payload", payload.clone()),
    ]);
    write_json(&mut client, &request)?;
    let response = read_json(&mut client)?;
    match response.get("ok").and_then(Value::as_bool) {
        Some(false) => Ok(CallResult::Rejected(response)),
        Some(true) => Ok(CallResult::Done(
            response.get("data").cloned().unwrap_or(Value::Null),
        )),
        None => Err(unavailable(
            "broker",
            "The broker response was not an envelope.",
        )),
    }
}

fn authenticated(value: &Value) -> bool {
    value.get("ok").and_then(Value::as_bool) == Some(true)
        && value
            .get("data")
            .and_then(|data| data.get("authenticated"))
            .and_then(Value::as_bool)
            == Some(true)
}

pub fn serve(config: &Config) -> Result<i32> {
    ensure_stopped(config)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .map_err(|error| {
            error::internal("broker", "The broker runtime could not start.")
                .with_io("build_runtime", &error)
        })?;
    let service = runtime.block_on(operations::open_service(config))?;
    let lock = acquire_lock(&config.data_root)?;
    let trace = trace_id::current_or_new();
    let recovery_trace = trace_id::trace_id();
    trace_id::set_trace(recovery_trace.clone());
    let recovered = runtime.block_on(service.recover_credentials());
    trace_id::set_trace(trace.clone());
    match recovered {
        Ok(report) => {
            for (_, error) in report.unresolved {
                service.record_background_failure(
                    "recover_credentials",
                    &recovery_trace,
                    error.stable,
                );
            }
        }
        Err(error) => {
            release_lock(&lock);
            return Err(error);
        }
    }
    let listener = match pipe::Listener::bind(&config.endpoint) {
        Ok(listener) => listener,
        Err(error) => {
            release_lock(&lock);
            return Err(broker_io("bind", &error));
        }
    };
    {
        let stop = Arc::clone(&service.stop);
        let endpoint = config.endpoint.clone();
        crate::store::on_lost(Box::new(move |lost_trace, error| {
            if !stop.swap(true, Ordering::SeqCst) {
                crate::response_envelope::write_failure(error, lost_trace, false);
                let endpoint = endpoint.clone();
                std::thread::spawn(move || {
                    let _ = pipe::connect(&endpoint);
                });
            }
        }));
    }
    {
        let service = service.clone();
        std::thread::spawn(move || {
            let trace = trace_id::current_or_new();
            if let Err(error) = operations::embed_missing(
                &service.store,
                service.model.clone(),
                service.deadline_ms,
            ) {
                service.record_background_failure("embed_missing", &trace, error.stable);
            }
        });
    }
    let interrupted = Arc::new(AtomicBool::new(false));
    let stop = Arc::clone(&service.stop);
    let endpoint = config.endpoint.clone();
    let interrupt_flag = Arc::clone(&interrupted);
    std::thread::spawn(move || {
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
        {
            Ok(runtime) => runtime,
            Err(_) => return,
        };
        let _ = runtime.block_on(tokio::signal::ctrl_c());
        interrupt_flag.store(true, Ordering::SeqCst);
        stop.store(true, Ordering::SeqCst);
        let _ = pipe::connect(&endpoint);
    });
    emit(&Value::object([
        ("schema_version", Value::from(1)),
        ("object_type", Value::from("serve_receipt")),
        ("accepting", Value::Bool(true)),
        ("endpoint", Value::from(config.endpoint.as_str())),
    ]));
    let inflight = Arc::new(AtomicUsize::new(0));
    let (admission_closed, admission) = tokio::sync::watch::channel(false);
    loop {
        if service.stop.load(Ordering::SeqCst) {
            break;
        }
        let accepted = listener.accept();
        if service.stop.load(Ordering::SeqCst) {
            break;
        }
        let mut pipe = match accepted {
            Ok(pipe) => pipe,
            Err(error) => {
                drop(listener);
                release_lock(&lock);
                return Err(broker_io("accept", &error));
            }
        };
        if inflight.load(Ordering::SeqCst) >= MAX_IN_FLIGHT {
            write_response(
                &pipe,
                &unavailable("broker", "Admission is full.").envelope(&trace),
                &trace,
            );
            continue;
        }
        inflight.fetch_add(1, Ordering::SeqCst);
        let service = service.clone();
        let inflight = Arc::clone(&inflight);
        let admission = admission.clone();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_time()
                .build();
            if let Ok(runtime) = runtime {
                runtime.block_on(session_loop(&service, &mut pipe, admission));
            }
            drop(pipe);
            inflight.fetch_sub(1, Ordering::SeqCst);
        });
    }
    drop(listener);
    let _ = admission_closed.send(true);
    let drain_started = Instant::now();
    while inflight.load(Ordering::SeqCst) > 0 && drain_started.elapsed() < DRAIN_WAIT {
        std::thread::sleep(Duration::from_millis(10));
    }
    release_lock(&lock);
    if crate::store::is_lost() {
        return Err(crate::store::store_lost());
    }
    if interrupted.load(Ordering::SeqCst) {
        Ok(130)
    } else {
        Ok(0)
    }
}

fn acquire_lock(root: &Path) -> Result<PathBuf> {
    let path = lock_path(root);
    let image = std::env::current_exe().map_err(|error| broker_io("current_exe", &error))?;
    let sid =
        platform::current_user_sid().map_err(|error| broker_io("current_user_sid", &error))?;
    let mut file = platform::create_exclusive(&path).map_err(|error| {
        conflict("broker", "The broker lock could not be created.").with_io("create_lock", &error)
    })?;
    let written = writeln!(
        file,
        "v2\n{}\n{sid}\n{}",
        std::process::id(),
        image.display()
    );
    drop(file);
    if let Err(error) = written
        .map_err(|error| broker_io("write_lock", &error))
        .and_then(|()| {
            platform::restrict_to_user(&path)
                .map_err(|error| broker_io("restrict_to_user.broker_lock", &error))
        })
    {
        release_lock(&path);
        return Err(error);
    }
    Ok(path)
}

pub(crate) fn broker_io(op: &str, error: &std::io::Error) -> Error {
    unavailable("broker", format!("Broker operation {op} failed.")).with_io(op, error)
}

fn release_lock(path: &Path) {
    let _ = std::fs::remove_file(path);
}

async fn session_loop(
    service: &Service,
    pipe: &mut pipe::ServerPipe,
    mut admission: tokio::sync::watch::Receiver<bool>,
) {
    let frame = match read_request(pipe, false) {
        Ok(frame) => frame,
        Err(error) => {
            let trace = fresh_trace();
            write_response(pipe, &error.envelope(&trace), &trace);
            return;
        }
    };
    let trace = frame_trace(&frame);
    let session = match authenticate_frame(service, &frame).await {
        Ok(session) => session,
        Err(error) => {
            write_response(pipe, &error.envelope(&trace), &trace);
            return;
        }
    };
    let ack = crate::response_envelope::success_envelope(
        &trace,
        &Value::object([
            ("authenticated", Value::Bool(true)),
            ("credential_id", Value::from(session.credential_id.as_str())),
            ("principal_id", Value::from(session.principal_id.as_str())),
        ]),
    );
    if !write_response(pipe, &ack, &trace) {
        return;
    }
    loop {
        if service.stop.load(Ordering::SeqCst) {
            break;
        }
        let frame = match read_request(pipe, true) {
            Ok(frame) => frame,
            Err(error) if error.stable == "ake.broker.frame_read_timeout" => {
                let trace = fresh_trace();
                write_response(pipe, &error.envelope(&trace), &trace);
                break;
            }
            Err(_) => break,
        };
        let trace = frame_trace(&frame);
        let response = match dispatch_frame(service, &session, &frame, &trace).await {
            Ok(value) => {
                if frame.get("operation").and_then(Value::as_str) == Some("serve_stop") {
                    let _ = admission.wait_for(|closed| *closed).await;
                }
                crate::response_envelope::success_envelope(&trace, &value)
            }
            Err(error) => error.envelope(&trace),
        };
        if !write_response(pipe, &response, &trace) {
            break;
        }
    }
}

/// A broker frame with no usable trace id gets a new one, and that replacement is logged.
fn frame_trace(frame: &Value) -> String {
    let trace = match frame.get("trace_id").and_then(Value::as_str) {
        Some(id) if trace_id::valid_trace(id) => id.to_string(),
        other => {
            let id = fresh_trace();
            crate::response_envelope::log_replaced(&id, other.unwrap_or(""));
            id
        }
    };
    trace_id::set_trace(trace.clone());
    trace
}

fn fresh_trace() -> String {
    trace_id::trace_id()
}

async fn authenticate_frame(service: &Service, frame: &Value) -> Result<operations::Session> {
    json::reject_unknown(
        frame,
        &["schema_version", "operation", "token", "trace_id"],
        "broker",
    )?;
    if frame.get("schema_version").and_then(Value::as_i64) != Some(1) {
        return Err(invalid("broker", "Unsupported protocol version."));
    }
    if json::string_field(frame, "operation", "broker")? != "authenticate" {
        return Err(invalid("broker", "The first frame must authenticate."));
    }
    let token = json::string_field(frame, "token", "broker")?;
    service.authenticate(token).await
}

async fn dispatch_frame(
    service: &Service,
    session: &operations::Session,
    frame: &Value,
    trace_id: &str,
) -> Result<Value> {
    json::reject_unknown(
        frame,
        &["schema_version", "trace_id", "operation", "payload"],
        "broker",
    )?;
    if frame.get("schema_version").and_then(Value::as_i64) != Some(1) {
        return Err(invalid("broker", "Unsupported protocol version."));
    }
    let operation = json::string_field(frame, "operation", "broker")?;
    if operation == "authenticate" {
        return Err(invalid(
            "broker",
            "Authentication is only valid as the first frame.",
        ));
    }
    let payload = json::require(frame, "payload", "broker")?;
    if !matches!(payload, Value::Object(_)) {
        return Err(invalid("broker", "Payload must be an object."));
    }
    service
        .dispatch(session, operation, trace_id, payload)
        .await
}

fn read_json(reader: &mut impl Read) -> Result<Value> {
    decode_frame(platform::read_frame(reader))
}

fn read_request(pipe: &mut pipe::ServerPipe, authenticated: bool) -> Result<Value> {
    decode_frame(pipe.read_frame(FRAME_READ_TIMEOUT, authenticated))
}

fn decode_frame(frame: std::io::Result<Vec<u8>>) -> Result<Value> {
    let bytes = frame.map_err(|error| {
        if error.kind() == std::io::ErrorKind::TimedOut {
            return unavailable("broker", "The frame read deadline expired.");
        }
        invalid("broker", error.to_string())
    })?;
    json::parse(&bytes).map_err(|error| invalid("broker", error.message.clone()).with_error(&error))
}

fn write_json(writer: &mut impl Write, value: &Value) -> Result<()> {
    let body = value.canonical();
    platform::write_frame(writer, body.as_bytes())
        .map_err(|error| unavailable("broker", error.to_string()))
}

fn write_response(pipe: &pipe::ServerPipe, value: &Value, trace: &str) -> bool {
    let body = value.canonical();
    if let Err(error) = pipe.write_frame(body.as_bytes(), FRAME_WRITE_TIMEOUT) {
        let failure = if error.kind() == std::io::ErrorKind::TimedOut {
            unavailable("broker", "The frame write deadline expired.")
                .with_io("write_frame", &error)
        } else {
            broker_io("write_frame", &error)
        };
        crate::response_envelope::write_failure(&failure, trace, false);
        return false;
    }
    true
}

fn emit(value: &Value) {
    let trace = trace_id::current_or_new();
    crate::response_envelope::write_stdout(&crate::response_envelope::success_envelope(
        &trace, value,
    ));
}

#[cfg(test)]
mod tests {
    use super::read_json;
    use crate::error::Code;
    use std::io::Cursor;

    #[test]
    fn a_malformed_frame_keeps_the_parser_as_the_root_cause() {
        let body = b"{";
        let mut frame = (body.len() as u32).to_be_bytes().to_vec();
        frame.extend_from_slice(body);
        let error = read_json(&mut Cursor::new(frame)).expect_err("parse");
        assert_eq!(error.code, Code::InvalidInput);
        assert!(error.stable.starts_with("ake."));
        assert!(!error.cause.is_empty());
        assert_eq!(error.cause[0].layer, "ake");
        assert!(error.cause[0].code.starts_with("ake."));
        assert_eq!(error.code.exit_code(), 2);
    }
}
