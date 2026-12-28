//! `ake` command line. Help and capabilities do not touch a store.
//! Store init, broker start, restore and schema migration require a stopped broker.
//! Every other operation is sent to the authenticated local broker.

use crate::broker::{self, CallResult};
use crate::config::Config;
use crate::error::{Result, invalid};
use crate::json::{self, Value};
use crate::operations;
use crate::platform;
use crate::record_field_checks;
use crate::trace_id;
use crate::{BUILD_COMMIT, CONTRACT_VERSION, SEMANTIC_MODEL};
use std::io::Read;
use std::path::Path;

const COMMANDS: &[&str] = &[
    "capabilities",
    "broker diagnose",
    "credential issue",
    "credential revoke",
    "namespace create",
    "policy apply",
    "store init",
    "broker start",
    "broker status",
    "broker stop",
    "evidence put",
    "evidence withdraw",
    "record get",
    "record search",
    "batch prepare",
    "batch commit",
    "record revise",
    "record revoke",
    "record generalize",
    "write outcome",
    "record check",
    "jobs close",
    "space expire",
    "bundle export",
    "bundle import",
    "backup create",
    "backup restore",
    "store migrate",
    "record context",
];

struct Invocation {
    config: Option<String>,
    input: Option<String>,
    namespace: Option<String>,
    command: String,
}

pub fn run() -> Result<i32> {
    let args = std::env::args_os()
        .skip(1)
        .map(|arg| {
            arg.into_string()
                .map_err(|_| invalid("cli", "Arguments must be Unicode."))
        })
        .collect::<Result<Vec<_>>>()?;
    adopt_args(&args);
    match execute(&args) {
        Ok(code) => Ok(code),
        Err(error) => {
            let trace = trace_id::current_trace();
            if matches!(args.as_slice(), [.., broker, start] if broker == "broker" && start == "start")
            {
                crate::page_commands::report_startup_failure(&error, &trace);
            }
            crate::response_envelope::write_failure(&error, &trace, true);
            Ok(error.code.exit_code())
        }
    }
}

fn execute(args: &[String]) -> Result<i32> {
    const SETTINGS: &[&str] = &[
        "AKE_CONFIG_PATH",
        "AKE_BROKER_STARTUP_REPORT_ID",
        "AKE_TEST_INJECT_FAULT",
    ];
    for (key, _) in std::env::vars_os() {
        let name = key.to_string_lossy();
        let name = if cfg!(windows) {
            name.to_ascii_uppercase()
        } else {
            name.into_owned()
        };
        if name.starts_with("AKE_") && !SETTINGS.contains(&name.as_str()) {
            return Err(invalid(
                "cli",
                format!(
                    "Unknown environment variable {name:?}. Known names: {}.",
                    SETTINGS.join(", ")
                ),
            ));
        }
    }
    if let Some(code) = crate::page_commands::try_run(args)? {
        return Ok(code);
    }
    let invocation = parse(args.iter().cloned())?;
    if invocation.command.is_empty() {
        print_help();
        return Ok(0);
    }
    if invocation.command == "capabilities" {
        emit(&capabilities_document());
        return Ok(0);
    }
    let (config, config_path) = load_config(invocation.config.as_deref())?;
    let mut payload = load_payload(invocation.input.as_deref())?;
    if let Some(namespace) = &invocation.namespace {
        record_field_checks::id(namespace, "namespace")?;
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
                    "--namespace-id does not match the payload namespace_id.",
                ));
            }
        }
    }
    match invocation.command.as_str() {
        "store init" => {
            broker::ensure_stopped(&config)?;
            let value = block_on(operations::initialize(&config))?;
            emit(&value);
            Ok(0)
        }
        "broker start" => broker::serve(&config),
        "backup restore" => {
            broker::ensure_stopped(&config)?;
            let path = payload_path(&payload, "backup_path")?;
            let token = operations::read_token(&config.credential_file)?;
            let value = block_on(operations::restore_backup(
                &config,
                Path::new(&path),
                &token,
            ))?;
            emit(&value);
            Ok(0)
        }
        "store migrate" => {
            broker::ensure_stopped(&config)?;
            let value = block_on(local_owner(&config, "schema_migrate", &payload))?;
            emit(&value);
            Ok(0)
        }
        other => {
            let operation = match other {
                "broker diagnose" => "doctor".to_string(),
                "broker status" => "serve_status".to_string(),
                "broker stop" => "serve_stop".to_string(),
                "record search" => "query".to_string(),
                "batch prepare" => "compile_prepare".to_string(),
                "batch commit" => "compile_commit".to_string(),
                "write outcome" => "operation_get".to_string(),
                "record check" => "lint".to_string(),
                "record context" => "rag_context".to_string(),
                _ => other.replace(' ', "_"),
            };
            let result = match broker::call(&config, &operation, &payload)? {
                CallResult::Rejected(envelope) => crate::page_commands::again_after_loss(
                    &config,
                    Some(&config_path),
                    &operation,
                    &payload,
                    envelope,
                )?,
                done => done,
            };
            match result {
                CallResult::Done(value) => {
                    emit(&value);
                    Ok(0)
                }
                CallResult::Rejected(envelope) => {
                    crate::response_envelope::write_stdout(&envelope);
                    Ok(crate::response_envelope::exit_of_envelope(&envelope))
                }
            }
        }
    }
}

/// The configuration an installed executable reads when it is given none.
const INSTALLED_CONFIG: &str = "ake.config.json";

fn installed_config() -> Option<std::path::PathBuf> {
    let path = std::env::current_exe()
        .ok()?
        .with_file_name(INSTALLED_CONFIG);
    path.is_file().then_some(path)
}

pub(crate) fn load_installed_config() -> Result<Config> {
    let path = installed_config()
        .ok_or_else(|| invalid("config", "--read-only needs the configuration beside ake."))?;
    Config::load(&path)
}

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
    let service = operations::open_service(config).await?;
    let token = operations::read_token(&config.credential_file)?;
    let session = service.authenticate(&token).await?;
    let request_id = trace_id::current_or_new();
    service
        .dispatch(&session, operation, &request_id, payload)
        .await
}

/// The configuration and the path it was read from: `--config`, then
/// `AKE_CONFIG_PATH`, then `ake.config.json` beside the executable. The last is
/// how an installed copy finds its store from any process, whatever
/// environment that process was started with.
pub(crate) fn load_config(path: Option<&str>) -> Result<(Config, String)> {
    let configured = path
        .map(str::to_string)
        .or_else(|| std::env::var("AKE_CONFIG_PATH").ok())
        .or_else(|| installed_config()?.to_str().map(str::to_string))
        .ok_or_else(|| {
            invalid(
                "config",
                "No configuration: pass --config, set AKE_CONFIG_PATH, or install with tools/install.py.",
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
            return Err(invalid(
                "input",
                "--payload-file path must be absolute or '-'.",
            ));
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
    let mut help = false;
    let mut config = None;
    let mut input = None;
    let mut namespace = None;
    let mut words = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--config" => config = Some(take_value(&args, &mut index, "--config")?),
            "--payload-file" => input = Some(take_value(&args, &mut index, "--payload-file")?),
            "--namespace-id" => namespace = Some(take_value(&args, &mut index, "--namespace-id")?),
            "--help" => help = true,
            "--json" => {}
            "--trace-id" => {
                let _ = take_value(&args, &mut index, "--trace-id")?;
            }
            value if value.starts_with('-') => {
                return Err(invalid("cli", format!("Unknown flag {value}.")));
            }
            value => words.push(value.to_string()),
        }
        index += 1;
    }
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
        return Err(invalid(
            "cli",
            "Command is not recognized. Agents use: ake recall <question>, ake get <key>, ake index <prefix>, ake remember <key>.",
        ));
    }
    let command = if help { String::new() } else { command };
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

fn emit(value: &Value) {
    crate::response_envelope::write_stdout(&crate::response_envelope::success_envelope(
        &trace_id::current_trace(),
        value,
    ));
}

fn adopt_args(args: &[String]) {
    let from_env = std::env::var("TRACE_ID").ok();
    match trace_id::adopt_trace(explicit_trace(args), from_env.as_deref()) {
        trace_id::TraceChoice::Ready(id) => trace_id::set_trace(id),
        trace_id::TraceChoice::Replaced { id, provided } => {
            trace_id::set_trace(id.clone());
            crate::response_envelope::log_replaced(&id, &provided);
        }
    }
}

fn explicit_trace(args: &[String]) -> Option<&str> {
    let position = args.iter().position(|arg| arg == "--trace-id")?;
    let value = args.get(position + 1)?;
    if value.starts_with('-') && value != "-" {
        return None;
    }
    Some(value.as_str())
}

fn print_help() {
    println!(
        "ake {CONTRACT_VERSION} ({BUILD_COMMIT})\n\n{}\n\n\
         Engine commands (JSON in and out):\n  \
         ake capabilities\n  \
         ake --config <absolute-path> <command> [--payload-file <absolute-path|->] [--namespace-id <id>] [--trace-id <id>]\n  \
         commands (use --help for this list):\n  {}\n\n\
         Engine commands always print one JSON envelope on stdout. \
         `--trace-id` or TRACE_ID names the call.",
        crate::page_commands::HELP,
        COMMANDS.join("\n  ")
    );
}

fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("current-thread runtime");
    runtime.block_on(future)
}
