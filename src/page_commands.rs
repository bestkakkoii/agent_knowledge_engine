//! The commands agents use: `recall`, `remember`, `get`, `index`, `forget`.
//! Arguments are plain words and flags, output is plain text sized for a
//! model's context, and the broker is started when it is not running.

use crate::broker::{self, CallResult, broker_io};
use crate::config::Config;
use crate::error::{self, Code, Error, Result, invalid};
use crate::hashes_and_random_ids;
use crate::json::Value;
use crate::record_and_admin_commands;
use crate::time_utc;
use crate::trace_id;
use std::io::{Read, Write};
use std::time::{Duration, Instant};

const COMMANDS: &[&str] = &[
    "recall", "remember", "get", "index", "forget", "status", "resume", "handoff", "allow", "hook",
];
/// Names agents reached for first, and the command they meant.
const OTHER_NAMES: &[(&str, &str)] = &[("show", "get"), ("search", "recall"), ("list", "index")];
const READ_ONLY_COMMANDS: &[&str] = &["recall", "get", "index", "resume"];

pub const HELP: &str = "\
Agent commands (plain text out, --json for JSON):
  ake recall <task or question>... [--budget <tokens>] [--pages <n>] [--scope <key prefix>]
               --scope keeps to one branch of keys, such as one project.
  ake remember <key> --title <text> [--kind <kind>] [--body <text> | --file <path>]
               [--alias <text>]... [--link <relation>:<key>]... [--source <uri>] [--reason <text>]
               [--checked <the command you ran and what it showed>] [--no-aliases] [--no-links]
               The body replaces the page's body. A revision keeps the title, kind, aliases,
               links and source it does not state. To change part of a page instead:
  ake remember <key> --replace <old text> --with <new text>    old text found exactly once; the pair repeats
  ake remember <key> --section <heading> [--body <text> | --file <path>]    new text under one heading
  ake remember <key> --append <text>                           added as a new paragraph (- reads stdin)
               With --replace, --section or --append, --alias and --link add to the existing sets.
               With a whole body, stated sets replace the old sets. Use --no-aliases or --no-links to clear a set.
  ake get <key>...                     <key>@r<n> reads an earlier revision
  ake get <key> --outline               the headings of a long page with their sizes
  ake get <key> --section <heading>     one section; a part of the heading is enough
  ake index [<key prefix>] [--budget <tokens>]
  ake status <key> <text>              one line shown beside the title: draft, settled, stale: see <key>; \"\" clears it
  ake forget <key> --reason <text>
  ake resume [--budget <tokens>]        the state of work in this directory's repository
  ake <recall|get|index|resume> --read-only ...   use the installed config and running broker
  ake handoff [--body <text> | --file <path>] [--done]     write that state, or close the work
               --section <heading>, --append and --replace change part of it, as for remember.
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

#[derive(Clone, Default)]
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
    outline: bool,
    help: bool,
    /// The texts of `--replace` and `--with`, in the order given.
    replaced: Vec<String>,
    replacing: Vec<String>,
}

impl Arguments {
    pub fn flag(&self, name: &str) -> Option<&str> {
        self.single
            .iter()
            .find(|(flag, _)| flag == name)
            .map(|(_, value)| value.as_str())
    }

    /// The same arguments as a `remember` of the page at `key`.
    /// Its title is given, so a heading that opens the text stays there.
    pub fn for_page(&self, key: String, title: &str) -> Self {
        let mut page = self.clone();
        page.command = "remember".to_string();
        page.operands = vec![key];
        for (flag, value) in [("--title", title), ("--kind", "experience")] {
            page.single.retain(|(name, _)| name != flag);
            page.single.push((flag.to_string(), value.to_string()));
        }
        page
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
                let arg = OTHER_NAMES
                    .iter()
                    .find(|(name, _)| *name == arg)
                    .map_or(arg, |(_, command)| command);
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
            "--outline" => parsed.outline = true,
            "--read-only" if !parsed.command.is_empty() => parsed.read_only = true,
            "--help" if parsed.command.is_empty() => return Ok(None),
            "--help" => parsed.help = true,
            "--config" | "--space" | "--budget" | "--pages" | "--scope" | "--strategy"
            | "--title" | "--kind" | "--body" | "--file" | "--source" | "--reason" | "--alias"
            | "--link" | "--work" | "--replace" | "--with" | "--append" | "--checked"
            | "--section" | "--body-file" | "--key" => {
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
                    "--replace" => parsed.replaced.push(value.clone()),
                    "--with" => parsed.replacing.push(value.clone()),
                    // The name other tools on an agent's path give this flag.
                    "--key" => parsed.operands.push(value.clone()),
                    "--body-file" => parsed.single.push(("--file".to_string(), value.clone())),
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
    let arguments = match parse(args).and_then(|parsed| guarded_read(args, parsed)) {
        Ok(Some(arguments)) => arguments,
        Ok(None) => return Ok(None),
        Err(error) => {
            crate::response_envelope::write_failure(&error, &trace_id::current_trace(), json);
            return Ok(Some(error.code.exit_code()));
        }
    };
    if arguments.help {
        println!("{}", usage(&arguments.command));
        return Ok(Some(0));
    }
    let ran = if crate::harness_hooks_and_kept_work::COMMANDS.contains(&arguments.command.as_str())
    {
        crate::harness_hooks_and_kept_work::run(&arguments)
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
            crate::response_envelope::write_failure(
                &error,
                &trace_id::current_trace(),
                arguments.json(),
            );
            Ok(Some(error.code.exit_code()))
        }
    }
}

/// `--read-only` holds for the commands that only read, and never with
/// another configuration than the installed one.
fn guarded_read(args: &[String], parsed: Option<Arguments>) -> Result<Option<Arguments>> {
    let asked = args.get(1).is_some_and(|arg| arg == "--read-only");
    let command_required = || invalid("cli", "--read-only requires recall, get, index or resume.");
    match parsed {
        Some(arguments) if arguments.read_only => {
            if !READ_ONLY_COMMANDS.contains(&arguments.command.as_str()) {
                return Err(command_required());
            }
            if arguments.config.is_some() {
                return Err(invalid(
                    "cli",
                    "--read-only uses the installed configuration.",
                ));
            }
            Ok(Some(arguments))
        }
        None if asked => Err(command_required()),
        parsed => Ok(parsed),
    }
}

/// The lines of the help that are about one command.
fn usage(command: &str) -> String {
    let start = format!("  ake {command}");
    let mut shown = Vec::new();
    let mut own = false;
    for line in HELP.lines() {
        if line.starts_with("  ake ") {
            own = line.starts_with(&start);
        } else if !line.starts_with("     ") {
            own = command == "remember"
                && ["  The body of", "  kinds:", "  relations:"]
                    .iter()
                    .any(|part| line.starts_with(part));
        }
        if own {
            shown.push(line);
        }
    }
    shown.push("  Also [--space <name>] (default: main), [--json], [--trace-id <id>].");
    shown.join("\n")
}

impl Arguments {
    pub fn broker_config(&self) -> Result<(Config, Option<String>)> {
        if self.read_only {
            Ok((record_and_admin_commands::load_installed_config()?, None))
        } else {
            let (config, path) = record_and_admin_commands::load_config(self.config.as_deref())?;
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
        // A status is one field of a page, written like the others.
        match arguments.command.as_str() {
            "status" => "remember",
            command => command,
        },
        &payload,
    )? {
        CallResult::Done(value) if arguments.json() => {
            crate::response_envelope::write_stdout(&crate::response_envelope::success_envelope(
                &trace_id::current_trace(),
                &value,
            ));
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
            crate::response_envelope::present(&envelope, arguments.json());
            Ok(crate::response_envelope::exit_of_envelope(&envelope))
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
    match broker::call(config, operation, payload) {
        Err(error) if matches!(error.code, Code::Unavailable) && error.stage == "broker" => {
            if let Some(config_path) = config_path {
                start_broker(config, config_path)?;
                broker::call(config, operation, payload)
            } else {
                Err(error)
            }
        }
        Ok(CallResult::Rejected(envelope)) => {
            again_after_loss(config, config_path, operation, payload, envelope)
        }
        other => other,
    }
}

/// The broker found its store volume lost and is leaving. It says
/// `store_volume_lost` only when nothing of the call reached the journal,
/// so the call is asked once more of the broker that replaces it, and the
/// first call after a remount already works. A write whose journal write
/// had begun says `store_volume_lost_write_uncertain` and is not repeated.
pub(crate) fn again_after_loss(
    config: &Config,
    config_path: Option<&str>,
    operation: &str,
    payload: &Value,
    envelope: Value,
) -> Result<CallResult> {
    match config_path {
        Some(config_path)
            if field(&envelope, "code") == "ake.storage.store_volume_lost"
                && crate::store::probe_volume(&config.data_root).is_ok() =>
        {
            start_broker(config, config_path)?;
            broker::call(config, operation, payload)
        }
        _ => Ok(CallResult::Rejected(envelope)),
    }
}

/// The text given with `--body`, in `--file`, or on standard input, which
/// `--body -` also names.
pub(crate) fn body_of(arguments: &Arguments) -> Result<String> {
    match (arguments.flag("--body"), arguments.flag("--file")) {
        (Some(_), Some(_)) => Err(invalid("cli", "Give --body or --file, not both.")),
        (Some(body), None) if body != "-" => Ok(body.to_string()),
        (None, Some(path)) => {
            std::fs::read_to_string(crate::harness_hooks_and_kept_work::local(path))
                .map_err(|error| invalid("cli", format!("--file could not be read: {error}")))
        }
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

pub(crate) fn payload_of(arguments: &Arguments) -> Result<Value> {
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
            put("section", text("--section"));
            put("outline", arguments.outline.then_some(Value::Bool(true)));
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
        "status" => {
            let [key, status] = arguments.operands.as_slice() else {
                return Err(invalid(
                    "cli",
                    "Give a page key and its status, in quotes when it has spaces.",
                ));
            };
            put("key", Some(Value::from(key.as_str())));
            put("status", Some(Value::from(status.as_str())));
            put("reason", text("--reason"));
        }
        "forget" => {
            put("key", Some(one_key()?));
            put("reason", text("--reason"));
        }
        _ => {
            put("key", Some(one_key()?));
            let whole = arguments.flag("--body").is_some() || arguments.flag("--file").is_some();
            let (old, new) = (&arguments.replaced, &arguments.replacing);
            let section = arguments.flag("--section");
            match (old.len(), new.len(), arguments.flag("--append")) {
                (0, 0, None) if section.is_some() => {
                    put("title", text("--title"));
                    put("section", text("--section"));
                    put("body", Some(Value::from(body_of(arguments)?)));
                }
                (0, 0, None) => {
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
                (olds, news, None) if olds == news && !whole && section.is_none() => {
                    put("title", text("--title"));
                    let texts = old.iter().zip(new).flat_map(|(old, new)| [old, new]);
                    put(
                        "replace",
                        Some(Value::Array(
                            texts.map(|text| Value::from(text.as_str())).collect(),
                        )),
                    );
                }
                (0, 0, Some(added)) if !whole && section.is_none() => {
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
                        "Give the body (--body, --file or standard input; with --section for one \
                         section), --replace <old> --with <new>, or --append <text>: one of them.",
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
    let trace = trace_id::current_or_new();
    remove_old_startup_reports(&std::env::temp_dir());
    let id = hashes_and_random_ids::random_id()?;
    let path = startup_report_path(&id);
    let report = crate::platform::create_exclusive(&path)
        .map_err(|error| broker_io("create_startup_report", &error))?;
    let cleanup = StartupReport(path);
    crate::platform::restrict_to_user(&cleanup.0)
        .map_err(|error| broker_io("restrict_to_user.startup_report", &error))?;
    let program = std::env::current_exe().map_err(|error| broker_io("current_exe", &error))?;
    let mut command = std::process::Command::new(program);
    command
        .env("TRACE_ID", &trace)
        .env("AKE_BROKER_STARTUP_REPORT", &id)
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
        report
            .set_len(0)
            .map_err(|error| broker_io("clear_startup_report", &error))?;
        command.spawn().map_err(|error| broker_io("spawn", &error))
    };
    let mut broker = spawn()?;
    let mut starts = 1;
    let mut last_exit = None;
    let deadline = Instant::now() + Duration::from_secs(15);
    let last_connect = loop {
        std::thread::sleep(Duration::from_millis(50));
        let connect_error = match crate::platform::pipe::connect(&config.endpoint) {
            Ok(_) => return Ok(()),
            Err(error) => error,
        };
        // A broker that was just stopped holds the store for a moment after
        // it stops answering, and one started meanwhile gives up. Start
        // another until one stays.
        if let Some(status) = broker
            .try_wait()
            .map_err(|error| broker_io("wait", &error))?
        {
            last_exit = Some(startup_exit(&cleanup.0, &trace, status));
            // Fail at once while the volume of the store is gone, instead of
            // starting brokers that cannot open it until the deadline.
            if let Err(mut error) = crate::store::probe_volume(&config.data_root) {
                error.message.push_str(&format!(" Starts: {starts}."));
                return Err(error);
            }
            std::thread::sleep(Duration::from_millis(200));
            if Instant::now() < deadline {
                broker = spawn()?;
                starts += 1;
                continue;
            }
        }
        if Instant::now() >= deadline {
            break connect_error;
        }
    };
    let mut failure = Error::new(
        Code::Unavailable,
        "broker",
        "The broker did not start. Run `ake doctor`, and `ake store init` on a new machine.",
    );
    failure.message.push_str(&format!(" Starts: {starts}."));
    Err(match last_exit {
        Some(Ok(envelope)) => failure.with_envelope(&envelope),
        Some(Err(error)) => failure.with_error(&error),
        None => failure.with_io("connect", &last_connect),
    })
}

fn startup_report_path(id: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("ake-startup-{id}.json"))
}

fn remove_old_startup_reports(directory: &std::path::Path) {
    const STALE_AGE: Duration = Duration::from_secs(24 * 60 * 60);
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name
            .to_str()
            .and_then(|name| name.strip_prefix("ake-startup-"))
            .and_then(|name| name.strip_suffix(".json"))
            .is_some_and(trace_id::valid_trace)
            && entry.file_type().is_ok_and(|kind| kind.is_file())
            && entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .is_ok_and(|mtime| mtime.elapsed().is_ok_and(|age| age >= STALE_AGE))
            && crate::platform::reject_reparse(&entry.path()).is_ok()
        {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

struct StartupReport(std::path::PathBuf);

impl Drop for StartupReport {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub(crate) fn report_startup_failure(error: &Error, trace: &str) {
    if let Ok(id) = std::env::var("AKE_BROKER_STARTUP_REPORT")
        && trace_id::valid_trace(&id)
        && let Ok(mut file) = std::fs::OpenOptions::new()
            .append(true)
            .open(startup_report_path(&id))
        && let Err(io) = file.write_all(error.envelope(trace).canonical().as_bytes())
    {
        let error = broker_io("write_startup_report", &io);
        crate::response_envelope::write_failure(&error, trace, false);
    }
}

fn startup_exit(
    path: &std::path::Path,
    trace: &str,
    status: std::process::ExitStatus,
) -> Result<Value> {
    let exited = || error::unavailable("broker", format!("Broker process exited with {status}."));
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(256 * 1024).read_to_end(&mut bytes))
        .map_err(|error| exited().with_io("read_startup_report", &error))?;
    if bytes.is_empty() {
        return Err(exited());
    }
    let envelope = crate::json::parse(&bytes).map_err(|error| exited().with_error(&error))?;
    if envelope.get("ok").and_then(Value::as_bool) != Some(false)
        || field(&envelope, "trace_id") != trace
        || field(&envelope, "code").is_empty()
    {
        return Err(exited());
    }
    Ok(envelope)
}

pub(crate) fn field<'a>(value: &'a Value, name: &str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or("")
}

pub(crate) fn items<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    value.get(name).and_then(Value::as_array).unwrap_or(&[])
}

/// The day a page changed, on the clock of the machine whose agents read it.
fn local_day(page: &Value) -> String {
    time_utc::parse(field(page, "at"))
        .ok()
        .and_then(|at| at.checked_add_signed(crate::platform::utc_offset_seconds()))
        .map(time_utc::format_seconds)
        .and_then(|at| at.get(..10).map(str::to_string))
        .unwrap_or_else(|| field(page, "updated").to_string())
}

/// A page in a list: its key, title and status.
pub(crate) fn named(page: &Value) -> String {
    let named = format!("{} — {}", field(page, "key"), field(page, "title"));
    match field(page, "status") {
        "" => named,
        status => format!("{named} ({status})"),
    }
}

/// A page this long, in tokens, says how to read a part of it.
const LONG: i64 = 2000;

fn render_card(out: &mut String, page: &Value, command: &str) {
    let key = field(page, "key");
    let replaced = items(page, "links")
        .iter()
        .filter(|link| field(link, "direction") == "in" && field(link, "relation") == "supersedes")
        .map(|link| field(link, "key"))
        .collect::<Vec<_>>();
    out.push_str(&format!(
        "[{key}] {} ({}, r{}, {}{}{})",
        field(page, "title"),
        field(page, "kind"),
        page.get("revision").and_then(Value::as_i64).unwrap_or(0),
        local_day(page),
        match field(page, "status") {
            "" => String::new(),
            status => format!("; {status}"),
        },
        if replaced.is_empty() {
            String::new()
        } else {
            format!("; superseded by {}", replaced.join(", "))
        },
    ));
    let via = field(page, "via");
    if !via.is_empty() {
        out.push_str(&format!(" <- linked from {via}"));
    }
    out.push('\n');
    let tokens = page.get("tokens").and_then(Value::as_i64).unwrap_or(0);
    let whole = page.get("truncated").and_then(Value::as_bool) == Some(false);
    if command == "get" && whole && tokens >= LONG {
        out.push_str(&format!(
            "(~{tokens} tokens; the headings: ake get {key} --outline; one part: ake get {key} \
             --section <heading>)\n"
        ));
    }
    out.push_str(field(page, "text"));
    out.push('\n');
    let aliases = items(page, "aliases")
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();
    if !aliases.is_empty() {
        out.push_str(&format!("aliases: {}\n", aliases.join(", ")));
    }
    // A recall leaves out who points here: `get` shows it.
    let links = items(page, "links")
        .iter()
        .filter(|link| command != "recall" || field(link, "direction") != "in")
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
            if value.get("loose").and_then(Value::as_bool) == Some(true) {
                out.push_str("no page fits this closely; the nearest:\n\n");
            }
            for page in hits {
                render_card(&mut out, page, command);
                out.push('\n');
            }
            let more = items(value, "more").iter().map(named).collect::<Vec<_>>();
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
