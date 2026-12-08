//! `ake` command line. Help and capabilities do not touch a store.
//! Store init, serve, restore and schema migration run only while the broker is stopped.
//! Every other operation is sent to the authenticated local broker.

use crate::app;
use crate::config::Config;
use crate::crypto;
use crate::domain;
use crate::error::{Result, invalid};
use crate::json::{self, Value};
use crate::platform;
use crate::service::{self, CallResult};
use crate::{BUILD_COMMIT, CONTRACT_VERSION, SEMANTIC_MODEL};
use std::io::{Read, Write};
use std::path::Path;

const COMMANDS: &[&str] = &[
    "capabilities",
    "doctor",
    "credential issue",
    "credential revoke",
    "namespace create",
    "policy apply",
    "store init",
    "serve start",
    "serve status",
    "serve stop",
    "evidence put",
    "evidence withdraw",
    "record get",
    "query",
    "compile prepare",
    "compile commit",
    "record revise",
    "record revoke",
    "record generalize",
    "operation get",
    "lint",
    "maintain run",
    "bundle export",
    "bundle import",
    "backup create",
    "backup restore",
    "schema migrate",
    "rag context",
];

struct Invocation {
    config: Option<String>,
    input: Option<String>,
    namespace: Option<String>,
    command: String,
}

pub fn run() -> Result<i32> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if let Some(code) = crate::agent_cli::try_run(&args)? {
        return Ok(code);
    }
    let invocation = parse(args)?;
    if invocation.command.is_empty() {
        print_help();
        return Ok(0);
    }
    if invocation.command == "capabilities" {
        emit(&capabilities_document());
        return Ok(0);
    }
    let (config, _) = load_config(invocation.config.as_deref())?;
    let mut payload = load_payload(invocation.input.as_deref())?;
    if let Some(namespace) = &invocation.namespace {
        domain::id(namespace, "namespace")?;
        match payload.get("namespace_id") {
            None => {
                if let Value::Object(fields) = &mut payload {
                    fields.push(("namespace_id".to_string(), Value::from(namespace.as_str())));
                }
            }
            Some(value) if value.as_str() == Some(namespace) => {}
            Some(_) => {
                return Err(invalid(
                    "namespace",
                    "--namespace does not match the payload namespace_id.",
                ));
            }
        }
    }
    match invocation.command.as_str() {
        "store init" => {
            service::ensure_stopped(&config)?;
            let value = block_on(app::initialize(&config))?;
            emit(&value);
            Ok(0)
        }
        "serve start" => service::serve(&config),
        "backup restore" => {
            service::ensure_stopped(&config)?;
            let path = payload_path(&payload, "backup_path")?;
            let token = app::read_token(&config.credential_file)?;
            let value = block_on(app::restore_backup(&config, Path::new(&path), &token))?;
            emit(&value);
            Ok(0)
        }
        "schema migrate" => {
            service::ensure_stopped(&config)?;
            let value = block_on(local_owner(&config, "schema_migrate", &payload))?;
            emit(&value);
            Ok(0)
        }
        other => match service::call(&config, &other.replace(' ', "_"), &payload)? {
            CallResult::Done(value) => {
                emit(&value);
                Ok(0)
            }
            CallResult::Rejected(envelope) => {
                emit(&envelope);
                Ok(exit_code(&envelope))
            }
        },
    }
}

/// The configuration an installed executable reads when it is given none.
const INSTALLED_CONFIG: &str = "ake.config.json";

pub fn capabilities_document() -> Value {
    Value::object([
        ("schema_version", Value::from(1)),
        ("object_type", Value::from("capabilities")),
        ("build_commit", Value::from(BUILD_COMMIT)),
        (
            "contract_version",
            Value::from(i64::from(CONTRACT_VERSION as u16)),
        ),
        ("runtime_implemented", Value::Bool(true)),
        (
            "capabilities",
            Value::Array(vec![
                capability("exact_query", true, None),
                capability("lexical_query", true, None),
                capability("semantic_query", true, Some(SEMANTIC_MODEL)),
                capability("hybrid_query", true, Some("reciprocal_rank_fusion_k60")),
                capability(
                    "rag_context",
                    true,
                    Some("cited untrusted context, no generation"),
                ),
                capability("knowledge_bundle", true, None),
                capability("admin_backup", true, None),
                capability("local_broker", true, None),
                capability(
                    "windows_named_pipe",
                    cfg!(windows),
                    if cfg!(windows) {
                        None
                    } else {
                        Some("not compiled for this target")
                    },
                ),
                capability(
                    "unix_domain_socket",
                    cfg!(unix),
                    if cfg!(unix) {
                        None
                    } else {
                        Some("not compiled for this target")
                    },
                ),
            ]),
        ),
    ])
}

fn capability(name: &str, available: bool, reason: Option<&str>) -> Value {
    Value::object([
        ("name", Value::from(name)),
        ("available", Value::Bool(available)),
        (
            "reason",
            match reason {
                Some(reason) => Value::from(reason),
                None => Value::Null,
            },
        ),
    ])
}

async fn local_owner(config: &Config, operation: &str, payload: &Value) -> Result<Value> {
    let service = app::open_service(config).await?;
    let token = app::read_token(&config.credential_file)?;
    let session = service.authenticate(&token).await?;
    let request_id = crypto::random_id()?;
    service
        .dispatch(&session, operation, &request_id, payload)
        .await
}

/// The configuration and the path it was read from: `--config`, then
/// `AKE_CONFIG`, then `ake.config.json` beside the executable. The last is
/// how an installed copy finds its store from any process, whatever
/// environment that process was started with.
pub(crate) fn load_config(path: Option<&str>) -> Result<(Config, String)> {
    let beside = || {
        let path = std::env::current_exe()
            .ok()?
            .with_file_name(INSTALLED_CONFIG);
        path.is_file().then(|| path.to_str().map(str::to_string))?
    };
    let configured = path
        .map(str::to_string)
        .or_else(|| std::env::var("AKE_CONFIG").ok())
        .or_else(beside)
        .ok_or_else(|| {
            invalid(
                "config",
                "No configuration: pass --config, set AKE_CONFIG, or install with tools/install.py.",
            )
        })?;
    Ok((Config::load(Path::new(&configured))?, configured))
}

fn load_payload(path: Option<&str>) -> Result<Value> {
    let Some(path) = path else {
        return Ok(Value::Object(Vec::new()));
    };
    let bytes = if path == "-" {
        let mut bytes = Vec::new();
        std::io::stdin()
            .read_to_end(&mut bytes)
            .map_err(|error| invalid("input", error.to_string()))?;
        bytes
    } else {
        let file = Path::new(path);
        if !file.is_absolute() {
            return Err(invalid("input", "--input path must be absolute or '-'."));
        }
        platform::reject_reparse(file)?;
        std::fs::read(file).map_err(|error| invalid("input", error.to_string()))?
    };
    json::parse(&bytes)
}

fn payload_path(payload: &Value, key: &str) -> Result<String> {
    let path = json::string_field(payload, key, "restore")?.to_string();
    if !Path::new(&path).is_absolute() {
        return Err(invalid("restore", "backup_path must be absolute."));
    }
    Ok(path)
}

fn parse(args: impl IntoIterator<Item = String>) -> Result<Invocation> {
    let args = args.into_iter().collect::<Vec<_>>();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        return Ok(Invocation {
            config: None,
            input: None,
            namespace: None,
            command: String::new(),
        });
    }
    let mut config = None;
    let mut input = None;
    let mut namespace = None;
    let mut quiet = false;
    let mut words = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--config" => config = Some(take_value(&args, &mut index, "--config")?),
            "--input" => input = Some(take_value(&args, &mut index, "--input")?),
            "--namespace" => namespace = Some(take_value(&args, &mut index, "--namespace")?),
            "--quiet" => quiet = true,
            value if value.starts_with('-') => {
                return Err(invalid("cli", format!("Unknown flag {value}.")));
            }
            value => words.push(value.to_string()),
        }
        index += 1;
    }
    let _ = quiet;
    let command = words.join(" ");
    if command.is_empty() {
        return Ok(Invocation {
            config,
            input,
            namespace,
            command,
        });
    }
    if !COMMANDS.contains(&command.as_str()) {
        return Err(invalid("cli", "Command is not recognized."));
    }
    Ok(Invocation {
        config,
        input,
        namespace,
        command,
    })
}

fn take_value(args: &[String], index: &mut usize, flag: &str) -> Result<String> {
    let next = args
        .get(*index + 1)
        .ok_or_else(|| invalid("cli", format!("{flag} requires a value.")))?;
    if next.starts_with('-') && next != "-" {
        return Err(invalid("cli", format!("{flag} requires a value.")));
    }
    *index += 1;
    Ok(next.clone())
}

pub(crate) fn exit_code(envelope: &Value) -> i32 {
    match envelope.get("code").and_then(Value::as_str) {
        Some("invalid_input") => 2,
        Some("capability_unavailable") => 3,
        Some("not_found") => 4,
        Some("access_denied") => 5,
        Some("conflict") => 6,
        Some("unavailable") => 7,
        Some("corrupt_data") => 8,
        Some("budget_exceeded") => 9,
        Some(_) => 10,
        None => 10,
    }
}

fn emit(value: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(value.canonical().as_bytes());
    let _ = out.write_all(b"\n");
    let _ = out.flush();
}

fn print_help() {
    // Agents read the commands they use first; the engine's own follow.
    println!(
        "ake {CONTRACT_VERSION} ({BUILD_COMMIT})\n\n{}\n\n\
         Engine commands (JSON in and out):\n  \
         ake capabilities\n  \
         ake --config <absolute-path> <command> [--input <absolute-path|->] [--namespace <id>] [--quiet]\n  \
         commands: {}",
        crate::agent_cli::HELP,
        COMMANDS.join(", ")
    );
}

fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("current-thread runtime");
    runtime.block_on(future)
}
