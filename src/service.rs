//! Authenticated local broker. Each accepted connection uses its own
//! current-thread runtime so Turso transactions are not required to be Send.

use crate::app::{self, Service};
use crate::config::Config;
use crate::crypto;
use crate::error::{self, conflict, invalid, unavailable, Result};
use crate::json::{self, Value};
use crate::platform::{self, pipe};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const MAX_IN_FLIGHT: usize = 32;
const DRAIN_WAIT: Duration = Duration::from_secs(5);

pub enum CallResult {
    Done(Value),
    Rejected(Value),
}

pub fn lock_path(root: &Path) -> PathBuf {
    root.join("broker.lock")
}

pub fn ensure_stopped(root: &Path) -> Result<()> {
    let path = lock_path(root);
    if !path.exists() {
        return Ok(());
    }
    platform::reject_reparse(&path)?;
    let text = std::fs::read_to_string(&path).map_err(|error| unavailable("broker", error.to_string()))?;
    let pid = text.trim().parse::<u32>().unwrap_or(0);
    if pid != 0 && platform::process_alive(pid) {
        return Err(conflict("broker", "The broker is running. Stop it before this operation."));
    }
    std::fs::remove_file(&path).map_err(|error| unavailable("broker", error.to_string()))?;
    Ok(())
}

pub fn call(config: &Config, operation: &str, payload: &Value) -> Result<CallResult> {
    let token = app::read_token(&config.credential_file)?;
    let mut client = pipe::connect(&config.endpoint).map_err(|error| {
        unavailable("broker", format!("The local broker is not accepting connections ({error})."))
    })?;
    let auth = Value::object([
        ("schema_version", Value::from(1)),
        ("operation", Value::from("authenticate")),
        ("token", Value::from(token.as_str())),
    ]);
    write_json(&mut client, &auth)?;
    let session = read_json(&mut client)?;
    if session.get("object_type").and_then(Value::as_str) != Some("session")
        || session.get("authenticated").and_then(Value::as_bool) != Some(true)
    {
        if session.get("object_type").and_then(Value::as_str) == Some("error") {
            return Ok(CallResult::Rejected(session));
        }
        return Err(unavailable("broker", "The broker did not accept the credential."));
    }
    let request_id = crypto::random_id()?;
    let request = Value::object([
        ("schema_version", Value::from(1)),
        ("request_id", Value::from(request_id.as_str())),
        ("operation", Value::from(operation)),
        ("payload", payload.clone()),
    ]);
    write_json(&mut client, &request)?;
    let response = read_json(&mut client)?;
    if response.get("object_type").and_then(Value::as_str) == Some("error") {
        return Ok(CallResult::Rejected(response));
    }
    Ok(CallResult::Done(response))
}

pub fn serve(config: &Config) -> Result<i32> {
    ensure_stopped(&config.data_root)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .map_err(|error| error::internal("broker", error.to_string()))?;
    let service = runtime.block_on(app::open_service(config))?;
    let listener = pipe::Listener::bind(&config.endpoint).map_err(|error| unavailable("broker", error.to_string()))?;
    let lock = acquire_lock(&config.data_root)?;
    let interrupted = Arc::new(AtomicBool::new(false));
    let stop = Arc::clone(&service.stop);
    let endpoint = config.endpoint.clone();
    let interrupt_flag = Arc::clone(&interrupted);
    std::thread::spawn(move || {
        let runtime = match tokio::runtime::Builder::new_current_thread().enable_time().build() {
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
                release_lock(&lock);
                return Err(unavailable("broker", error.to_string()));
            }
        };
        if inflight.load(Ordering::SeqCst) >= MAX_IN_FLIGHT {
            let _ = write_json(
                &mut pipe,
                &unavailable("broker", "Admission is full.").envelope("00000000000000000000000000000000"),
            );
            continue;
        }
        inflight.fetch_add(1, Ordering::SeqCst);
        let service = service.clone();
        let inflight = Arc::clone(&inflight);
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_time().build();
            if let Ok(runtime) = runtime {
                runtime.block_on(session_loop(&service, &mut pipe));
            }
            inflight.fetch_sub(1, Ordering::SeqCst);
        });
    }
    let drain_started = Instant::now();
    while inflight.load(Ordering::SeqCst) > 0 && drain_started.elapsed() < DRAIN_WAIT {
        std::thread::sleep(Duration::from_millis(10));
    }
    release_lock(&lock);
    if interrupted.load(Ordering::SeqCst) {
        Ok(130)
    } else {
        Ok(0)
    }
}

fn acquire_lock(root: &Path) -> Result<PathBuf> {
    let path = lock_path(root);
    let mut file = platform::create_exclusive(&path).map_err(|error| conflict("broker", error.to_string()))?;
    writeln!(file, "{}", std::process::id()).map_err(|error| unavailable("broker", error.to_string()))?;
    platform::restrict_to_user(&path).map_err(|error| unavailable("broker", error.to_string()))?;
    Ok(path)
}

fn release_lock(path: &Path) {
    let _ = std::fs::remove_file(path);
}

async fn session_loop(service: &Service, pipe: &mut pipe::ServerPipe) {
    let frame = match read_json(&mut *pipe) {
        Ok(frame) => frame,
        Err(error) => {
            let _ = write_json(&mut *pipe, &error.envelope("00000000000000000000000000000000"));
            return;
        }
    };
    let session = match authenticate_frame(service, &frame).await {
        Ok(session) => session,
        Err(error) => {
            let _ = write_json(&mut *pipe, &error.envelope("00000000000000000000000000000000"));
            return;
        }
    };
    let ack = Value::object([
        ("schema_version", Value::from(1)),
        ("object_type", Value::from("session")),
        ("authenticated", Value::Bool(true)),
        ("credential_id", Value::from(session.credential_id.as_str())),
        ("principal_id", Value::from(session.principal_id.as_str())),
    ]);
    if write_json(&mut *pipe, &ack).is_err() {
        return;
    }
    loop {
        if service.stop.load(Ordering::SeqCst) {
            break;
        }
        let frame = match read_json(&mut *pipe) {
            Ok(frame) => frame,
            Err(_) => break,
        };
        let request_id = frame.get("request_id").and_then(Value::as_str).unwrap_or("00000000000000000000000000000000").to_string();
        let response = match dispatch_frame(service, &session, &frame).await {
            Ok(value) => value,
            Err(error) => error.envelope(&request_id),
        };
        if write_json(&mut *pipe, &response).is_err() {
            break;
        }
    }
}

async fn authenticate_frame(service: &Service, frame: &Value) -> Result<app::Session> {
    json::reject_unknown(frame, &["schema_version", "operation", "token"], "broker")?;
    if frame.get("schema_version").and_then(Value::as_i64) != Some(1) {
        return Err(invalid("broker", "Unsupported protocol version."));
    }
    if json::string_field(frame, "operation", "broker")? != "authenticate" {
        return Err(invalid("broker", "The first frame must authenticate."));
    }
    let token = json::string_field(frame, "token", "broker")?;
    service.authenticate(token).await
}

async fn dispatch_frame(service: &Service, session: &app::Session, frame: &Value) -> Result<Value> {
    json::reject_unknown(frame, &["schema_version", "request_id", "operation", "payload"], "broker")?;
    if frame.get("schema_version").and_then(Value::as_i64) != Some(1) {
        return Err(invalid("broker", "Unsupported protocol version."));
    }
    let operation = json::string_field(frame, "operation", "broker")?;
    if operation == "authenticate" {
        return Err(invalid("broker", "Authentication is only valid as the first frame."));
    }
    let request_id = json::string_field(frame, "request_id", "broker")?;
    let payload = json::require(frame, "payload", "broker")?;
    if !matches!(payload, Value::Object(_)) {
        return Err(invalid("broker", "Payload must be an object."));
    }
    service.dispatch(session, operation, request_id, payload).await
}

fn read_json(reader: &mut impl Read) -> Result<Value> {
    let bytes = platform::read_frame(reader).map_err(|error| invalid("broker", error.to_string()))?;
    json::parse(&bytes).map_err(|error| {
        let code = error.code.as_str();
        let message = error.message.clone();
        invalid("broker", error.to_string()).with_cause(code, message)
    })
}

fn write_json(writer: &mut impl Write, value: &Value) -> Result<()> {
    let body = value.canonical();
    platform::write_frame(writer, body.as_bytes()).map_err(|error| unavailable("broker", error.to_string()))
}

fn emit(value: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(value.canonical().as_bytes());
    let _ = out.write_all(b"\n");
    let _ = out.flush();
}
