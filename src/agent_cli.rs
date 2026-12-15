//! The commands agents use: `recall`, `remember`, `get`, `index`, `forget`.
//! Arguments are plain words and flags, output is plain text sized for a
//! model's context, and the broker is started when it is not running.

use crate::cli;
use crate::config::Config;
use crate::crypto;
use crate::error::{self, Code, Error, Result, invalid};
use crate::json::Value;
use crate::service::{self, CallResult};
use std::io::{Read, Write};
use std::time::{Duration, Instant};

const COMMANDS: &[&str] = &[
    "recall", "remember", "get", "index", "forget", "resume", "handoff", "allow", "hook",
];
const READ_ONLY_COMMANDS: &[&str] = &["recall", "get", "index", "resume"];

pub const HELP: &str = "\
Agent commands (plain text out, --json for JSON):
  ake recall <task or question>... [--budget <tokens>] [--pages <n>] [--scope <key prefix>]
  ake remember <key> --title <text> [--kind <kind>] [--body <text> | --file <path>]
               [--alias <text>]... [--link <relation>:<key>]... [--source <uri>] [--reason <text>]
               [--checked <the command you ran and what it showed>] [--no-aliases] [--no-links]
               The body replaces the page's body. A revision keeps the title, kind, aliases,
               links and source it does not state. To change part of a page instead:
  ake remember <key> --replace <old text> --with <new text>    old text found exactly once
  ake remember <key> --append <text>                           added as a new paragraph (- reads stdin)
               With --replace or --append, --alias and --link add to the existing sets.
               With a whole body, stated sets replace the old sets. Use --no-aliases or --no-links to clear a set.
  ake get <key>...                     <key>@r<n> reads an earlier revision
  ake index [<key prefix>] [--budget <tokens>]
  ake forget <key> --reason <text>
  ake resume [--budget <tokens>]        the state of work in this directory's repository
  ake <recall|get|index|resume> --read-only ...   use the installed config and running broker
  ake handoff [--body <text> | --file <path>] [--done]     write that state, or close the work
  ake allow <path> --reason <text>      let a deliverable be created: one the owner named or the project ships
  ake hook                              answer an agent harness hook read from standard input
  Every command takes [--space <name>] (default: main), [--json] and [--trace-id <id>].
  TRACE_ID names the call when --trace-id is absent. A failure on stderr is
  `error code=ake.<domain>.<reason> trace_id=<id> op=<op>`.
  The body of `remember` is read from standard input when neither --body nor --file is given, or with --body -.
  Space work keeps every message an agent received, word for word:
  ake recall --space work \"<message id or subject>\"
  kinds: fact procedure decision experience failed_approach constraint research concept
  relations: depends_on contradicts supersedes related_to";

#[derive(Default)]
pub(crate) struct Arguments {
    pub command: String,
    pub operands: Vec<String>,
    pub config: Option<String>,
    pub read_only: bool,
    json: bool,
    pub done: bool,
    single: Vec<(String, String)>,
    aliases: Vec<String>,
    links: Vec<String>,
    no_aliases: bool,
    no_links: bool,
}

impl Arguments {
    pub fn flag(&self, name: &str) -> Option<&str> {
        self.single
            .iter()
            .find(|(flag, _)| flag == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn json(&self) -> bool {
        self.json
    }
}

fn parse(args: &[String]) -> Result<Option<Arguments>> {
    let mut parsed = Arguments::default();
    let mut literal = false;
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        index += 1;
        if literal || !arg.starts_with("--") {
            if parsed.command.is_empty() {
                if !COMMANDS.contains(&arg) {
                    return Ok(None);
                }
                parsed.command = arg.to_string();
            } else {
                parsed.operands.push(arg.to_string());
            }
            continue;
        }
        match arg {
            "--" => literal = true,
            "--json" => parsed.json = true,
            "--trace-id" => {
                let Some(value) = args.get(index) else {
                    if parsed.command.is_empty() {
                        return Ok(None);
                    }
                    return Err(invalid("cli", format!("{arg} requires a value.")));
                };
                if value.starts_with('-') && value != "-" {
                    if parsed.command.is_empty() {
                        return Ok(None);
                    }
                    return Err(invalid("cli", format!("{arg} requires a value.")));
                }
                index += 1;
            }
            "--done" => parsed.done = true,
            "--no-aliases" => parsed.no_aliases = true,
            "--no-links" => parsed.no_links = true,
            "--help" => return Ok(None),
            "--config" | "--space" | "--budget" | "--pages" | "--scope" | "--strategy"
            | "--title" | "--kind" | "--body" | "--file" | "--source" | "--reason" | "--alias"
            | "--link" | "--work" | "--replace" | "--with" | "--append" | "--checked" => {
                let Some(value) = args.get(index) else {
                    // The general parser reports flags of the other commands.
                    if parsed.command.is_empty() {
                        return Ok(None);
                    }
                    return Err(invalid("cli", format!("{arg} requires a value.")));
                };
                index += 1;
                match arg {
                    "--config" => parsed.config = Some(value.clone()),
                    "--alias" => parsed.aliases.push(value.clone()),
                    "--link" => parsed.links.push(value.clone()),
                    _ => parsed.single.push((arg.to_string(), value.clone())),
                }
            }
            _ if parsed.command.is_empty() => return Ok(None),
            _ => return Err(invalid("cli", format!("Unknown flag {arg}."))),
        }
    }
    if parsed.command.is_empty() {
        return Ok(None);
    }
    Ok(Some(parsed))
}

/// Run an agent command. `None` means the arguments name another command.
pub fn try_run(args: &[String]) -> Result<Option<i32>> {
    let json = args.iter().any(|arg| arg == "--json");
    let parsed = if args.get(1).is_some_and(|arg| arg == "--read-only") {
        parse_read_only(args).map(Some)
    } else {
        parse(args)
    };
    let arguments = match parsed {
        Ok(Some(arguments)) => arguments,
        Ok(None) => return Ok(None),
        Err(error) => {
            error::write_failure(&error, &crypto::current_trace(), json);
            return Ok(Some(error.code.exit_code()));
        }
    };
    let ran = if crate::session::COMMANDS.contains(&arguments.command.as_str()) {
        crate::session::run(&arguments)
    } else {
        run_agent(&arguments)
    };
    match ran {
        Ok(code) => Ok(Some(code)),
        Err(mut error) => {
            if cfg!(windows)
                && !arguments.read_only
                && error.code == Code::AccessDenied
                && error.stage == "broker"
                && READ_ONLY_COMMANDS.contains(&arguments.command.as_str())
                && let Ok(executable) = std::env::current_exe()
            {
                error.message.push_str(&format!(
                    " In Codex with the AKE exec rule, run & '{}' {} --read-only with the same query.",
                    executable.to_string_lossy().replace('\'', "''"),
                    arguments.command,
                ));
            }
            error::write_failure(&error, &crypto::current_trace(), arguments.json());
            Ok(Some(error.code.exit_code()))
        }
    }
}

fn parse_read_only(args: &[String]) -> Result<Arguments> {
    let read_command_required =
        || invalid("cli", "--read-only requires recall, get, index or resume.");
    if !READ_ONLY_COMMANDS.contains(&args[0].as_str()) {
        return Err(read_command_required());
    }
    let rest = std::iter::once(&args[0])
        .chain(&args[2..])
        .cloned()
        .collect::<Vec<_>>();
    let mut arguments = parse(&rest)?.ok_or_else(read_command_required)?;
    if arguments.config.is_some() {
        return Err(invalid(
            "cli",
            "--read-only uses the installed configuration.",
        ));
    }
    arguments.read_only = true;
    Ok(arguments)
}

impl Arguments {
    pub fn broker_config(&self) -> Result<(Config, Option<String>)> {
        if self.read_only {
            Ok((cli::load_installed_config()?, None))
        } else {
            let (config, path) = cli::load_config(self.config.as_deref())?;
            Ok((config, Some(path)))
        }
    }
}

fn run_agent(arguments: &Arguments) -> Result<i32> {
    let payload = payload_of(arguments)?;
    let (config, config_path) = arguments.broker_config()?;
    match call(
        &config,
        config_path.as_deref(),
        &arguments.command,
        &payload,
    )? {
        CallResult::Done(value) if arguments.json() => {
            error::write_stdout(&error::success_envelope(&crypto::current_trace(), &value));
            Ok(0)
        }
        CallResult::Done(value) => {
            let text = render(&arguments.command, &value);
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(text.trim_end().as_bytes());
            let _ = out.write_all(b"\n");
            let _ = out.flush();
            Ok(0)
        }
        CallResult::Rejected(envelope) => {
            error::present(&envelope, arguments.json());
            Ok(error::exit_of_envelope(&envelope))
        }
    }
}

/// Ask the broker, starting it first when it is not running.
pub(crate) fn call(
    config: &Config,
    config_path: Option<&str>,
    operation: &str,
    payload: &Value,
) -> Result<CallResult> {
    match service::call(config, operation, payload) {
        Err(error) if matches!(error.code, Code::Unavailable) && error.stage == "broker" => {
            if let Some(config_path) = config_path {
                start_broker(config, config_path)?;
                service::call(config, operation, payload)
            } else {
                Err(error)
            }
        }
        other => other,
    }
}

/// The text given with `--body`, in `--file`, or on standard input, which
/// `--body -` also names.
pub(crate) fn body_of(arguments: &Arguments) -> Result<String> {
    match (arguments.flag("--body"), arguments.flag("--file")) {
        (Some(_), Some(_)) => Err(invalid("cli", "Give --body or --file, not both.")),
        (Some(body), None) if body != "-" => Ok(body.to_string()),
        (None, Some(path)) => std::fs::read_to_string(crate::session::local(path))
            .map_err(|error| invalid("cli", format!("--file could not be read: {error}"))),
        _ => {
            let mut body = String::new();
            std::io::stdin()
                .read_to_string(&mut body)
                .map_err(|error| invalid("cli", error.to_string()))?;
            Ok(body)
        }
    }
}

pub(crate) fn number(arguments: &Arguments, flag: &str) -> Result<Option<Value>> {
    arguments
        .flag(flag)
        .map(|text| {
            text.parse::<i64>()
                .map(Value::from)
                .map_err(|_| invalid("cli", format!("{flag} takes a whole number.")))
        })
        .transpose()
}

fn payload_of(arguments: &Arguments) -> Result<Value> {
    let mut fields: Vec<(String, Value)> = Vec::new();
    let mut put = |name: &str, value: Option<Value>| {
        if let Some(value) = value {
            fields.push((name.to_string(), value));
        }
    };
    let text = |flag: &str| arguments.flag(flag).map(Value::from);
    let operands = || {
        Value::Array(
            arguments
                .operands
                .iter()
                .map(|operand| Value::from(operand.as_str()))
                .collect(),
        )
    };
    let one_key = || match arguments.operands.as_slice() {
        [key] => Ok(Value::from(key.as_str())),
        _ => Err(invalid("cli", "Give exactly one page key.")),
    };
    put("space", text("--space"));
    match arguments.command.as_str() {
        "recall" => {
            if arguments.operands.is_empty() {
                return Err(invalid("cli", "Say what the task or question is."));
            }
            put("queries", Some(operands()));
            put("budget", number(arguments, "--budget")?);
            put("max_pages", number(arguments, "--pages")?);
            put("scope", text("--scope"));
            // For measuring retrieval: `topk` is plain ranking, `hint` what
            // a prompt hook names.
            put("strategy", text("--strategy"));
        }
        "get" => {
            if arguments.operands.is_empty() {
                return Err(invalid("cli", "Give at least one page key."));
            }
            put("keys", Some(operands()));
        }
        "index" => {
            if arguments.operands.len() > 1 {
                return Err(invalid("cli", "Give at most one key prefix."));
            }
            put(
                "prefix",
                arguments
                    .operands
                    .first()
                    .map(|prefix| Value::from(prefix.as_str())),
            );
            put("budget", number(arguments, "--budget")?);
        }
        "forget" => {
            put("key", Some(one_key()?));
            put("reason", text("--reason"));
        }
        _ => {
            put("key", Some(one_key()?));
            let whole = arguments.flag("--body").is_some() || arguments.flag("--file").is_some();
            match (
                arguments.flag("--replace"),
                arguments.flag("--with"),
                arguments.flag("--append"),
            ) {
                (None, None, None) => {
                    let body = body_of(arguments)?.replace("\r\n", "\n");
                    // A leading markdown heading is the title when none is
                    // given, and moves there so the page says it once.
                    let heading = body
                        .trim_start()
                        .lines()
                        .next()
                        .and_then(|line| line.strip_prefix("# "))
                        .map(|title| title.trim().to_string());
                    let (title, body) = match (arguments.flag("--title"), heading) {
                        (Some(title), _) => (Some(title.to_string()), body),
                        (None, Some(heading)) => {
                            let rest = body.trim_start();
                            let rest = rest.split_once('\n').map_or("", |(_, rest)| rest);
                            (Some(heading), rest.to_string())
                        }
                        // A revision keeps its title.
                        (None, None) => (None, body),
                    };
                    put("title", title.map(Value::from));
                    put("body", Some(Value::from(body)));
                }
                (Some(old), Some(new), None) if !whole => {
                    put("title", text("--title"));
                    put(
                        "replace",
                        Some(Value::Array(vec![Value::from(old), Value::from(new)])),
                    );
                }
                (None, None, Some(added)) if !whole => {
                    put("title", text("--title"));
                    // `--append -` reads the added text from standard input.
                    let added = if added == "-" {
                        let mut text = String::new();
                        std::io::stdin()
                            .read_to_string(&mut text)
                            .map_err(|error| invalid("cli", error.to_string()))?;
                        text.replace("\r\n", "\n")
                    } else {
                        added.to_string()
                    };
                    put("append", Some(Value::from(added)));
                }
                _ => {
                    return Err(invalid(
                        "cli",
                        "Give the body (--body, --file or standard input), --replace <old> \
                         --with <new>, or --append <text>: one of them.",
                    ));
                }
            }
            put("kind", text("--kind"));
            put("source", text("--source"));
            put("reason", text("--reason"));
            put("checked", text("--checked"));
            if arguments.no_aliases && !arguments.aliases.is_empty()
                || arguments.no_links && !arguments.links.is_empty()
            {
                return Err(invalid(
                    "cli",
                    "--no-aliases and --no-links take the place of --alias and --link.",
                ));
            }
            // A revision keeps the aliases and links it does not state;
            // these state that there are none.
            if arguments.no_aliases {
                put("aliases", Some(Value::Array(Vec::new())));
            }
            if arguments.no_links {
                put("links", Some(Value::Array(Vec::new())));
            }
            if !arguments.aliases.is_empty() {
                put(
                    "aliases",
                    Some(Value::Array(
                        arguments
                            .aliases
                            .iter()
                            .map(|alias| Value::from(alias.as_str()))
                            .collect(),
                    )),
                );
            }
            let mut links = Vec::new();
            for link in &arguments.links {
                let Some((relation, key)) = link.split_once(':') else {
                    return Err(invalid("cli", "--link takes <relation>:<key>."));
                };
                links.push(Value::object([
                    ("relation", Value::from(relation)),
                    ("key", Value::from(key)),
                ]));
            }
            if !links.is_empty() {
                put("links", Some(Value::Array(links)));
            }
        }
    }
    Ok(Value::Object(fields))
}

/// Start the broker as its own process and wait until it accepts.
fn start_broker(config: &Config, config_path: &str) -> Result<()> {
    let program = std::env::current_exe()
        .map_err(|error| crate::error::unavailable("broker", error.to_string()))?;
    let mut command = std::process::Command::new(program);
    let trace = crypto::current_or_new()?;
    command
        .env("TRACE_ID", &trace)
        .args(["--config", config_path, "serve", "start"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW: the broker outlives
        // this command and does not receive its console signals.
        command.creation_flags(0x0000_0200 | 0x0800_0000);
        // Whoever captures this command's output waits for every holder of
        // the pipe to close it. The broker must not be one of them.
        command.inherit_handles(false);
    }
    let mut spawn = || {
        command
            .spawn()
            .map_err(|error| crate::error::unavailable("broker", error.to_string()))
    };
    let mut broker = spawn()?;
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
        if crate::platform::pipe::connect(&config.endpoint).is_ok() {
            return Ok(());
        }
        // A broker that was just stopped holds the store for a moment after
        // it stops answering, and one started meanwhile gives up. Start
        // another until one stays.
        if matches!(broker.try_wait(), Ok(Some(_))) {
            std::thread::sleep(Duration::from_millis(200));
            broker = spawn()?;
        }
    }
    Err(Error::new(
        Code::Unavailable,
        "broker",
        "The broker did not start. Run `ake doctor`, and `ake store init` on a new machine.",
    ))
}

pub(crate) fn field<'a>(value: &'a Value, name: &str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or("")
}

pub(crate) fn items<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    value.get(name).and_then(Value::as_array).unwrap_or(&[])
}

fn render_card(out: &mut String, page: &Value, command: &str) {
    let key = field(page, "key");
    out.push_str(&format!(
        "[{key}] {} ({}, r{}, {})",
        field(page, "title"),
        field(page, "kind"),
        page.get("revision").and_then(Value::as_i64).unwrap_or(0),
        field(page, "updated"),
    ));
    let via = field(page, "via");
    if !via.is_empty() {
        out.push_str(&format!(" <- linked from {via}"));
    }
    out.push('\n');
    out.push_str(field(page, "text"));
    out.push('\n');
    let aliases = items(page, "aliases")
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();
    if !aliases.is_empty() {
        out.push_str(&format!("aliases: {}\n", aliases.join(", ")));
    }
    let links = items(page, "links")
        .iter()
        .map(|link| {
            let arrow = if field(link, "direction") == "in" {
                "<- "
            } else {
                ""
            };
            format!("{arrow}{} {}", field(link, "relation"), field(link, "key"))
        })
        .collect::<Vec<_>>();
    if !links.is_empty() {
        out.push_str(&format!("links: {}\n", links.join("; ")));
    }
    if let Some(source) = page.get("source").and_then(Value::as_str) {
        out.push_str(&format!("source: {source}\n"));
    }
    if let Some(checked) = page.get("checked") {
        out.push_str(&format!(
            "checked {}: {}\n",
            field(checked, "at").get(..10).unwrap_or(""),
            field(checked, "method")
        ));
    }
    let missing = items(page, "missing_paths")
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        out.push_str(&format!(
            "gone from this host: {} (fix the page when you know where it went)\n",
            missing.join(", ")
        ));
    }
    if command == "recall" && page.get("truncated").and_then(Value::as_bool) == Some(true) {
        out.push_str(&format!(
            "(excerpt; whole page is ~{} tokens: ake get {key})\n",
            page.get("tokens").and_then(Value::as_i64).unwrap_or(0),
        ));
    }
}

pub(crate) fn render(command: &str, value: &Value) -> String {
    let mut out = String::new();
    match command {
        "recall" => {
            let hits = items(value, "hits");
            if hits.is_empty() {
                out.push_str("no pages match\n");
            }
            for page in hits {
                render_card(&mut out, page, command);
                out.push('\n');
            }
            let more = items(value, "more")
                .iter()
                .map(|page| format!("{} — {}", field(page, "key"), field(page, "title")))
                .collect::<Vec<_>>();
            if !more.is_empty() {
                out.push_str(&format!("also: {}\n", more.join(" | ")));
            }
        }
        "get" => {
            for page in items(value, "pages") {
                render_card(&mut out, page, command);
                out.push('\n');
            }
            let absent = items(value, "missing")
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>();
            if !absent.is_empty() {
                out.push_str(&format!("no such page: {}\n", absent.join(", ")));
            }
        }
        "index" => {
            out.push_str(&format!(
                "{} pages{}\n",
                value.get("total").and_then(Value::as_i64).unwrap_or(0),
                if value.get("complete").and_then(Value::as_bool) == Some(false) {
                    " (listing cut at the budget; give a longer prefix)"
                } else {
                    ""
                },
            ));
            for page in items(value, "pages") {
                out.push_str(&format!(
                    "{} — {}\n",
                    field(page, "key"),
                    field(page, "title")
                ));
            }
            for group in items(value, "groups") {
                out.push_str(&format!(
                    "{}* ({} pages)\n",
                    field(group, "prefix"),
                    group.get("pages").and_then(Value::as_i64).unwrap_or(0),
                ));
            }
        }
        _ => {
            out.push_str(&format!(
                "{} {} r{}\n",
                field(value, "status"),
                field(value, "key"),
                value.get("revision").and_then(Value::as_i64).unwrap_or(0),
            ));
            let unresolved = items(value, "unresolved_links");
            if let Some(first) = unresolved.first().and_then(Value::as_str) {
                out.push_str(&format!(
                    "note {} relative links, such as {first}, lead nowhere from the store. Write \
                     the path in full or the key of a page, and write the page again.\n",
                    unresolved.len(),
                ));
            }
        }
    }
    out
}
