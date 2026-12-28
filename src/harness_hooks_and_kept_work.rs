//! Work that outlives its agent. The state of work in a place is kept in
//! the store, so compaction, a restart, another model or a handoff resumes
//! from it, and an agent harness reports what happens in a session through
//! one hook command: files about to be created, what the user said, the
//! summary a compaction made.

use crate::broker::CallResult;
use crate::config::Config;
use crate::error::{Result, invalid, truncate};
use crate::hashes_and_random_ids;
use crate::json::{self, Value};
use crate::page_commands::{self, Arguments, field, items};
use crate::stray_document_rules;
use crate::text_tokens::{estimate_tokens, fill_level};
use crate::time_utc;
use crate::trace_id;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

pub const COMMANDS: &[&str] = &["resume", "handoff", "allow", "hook"];

/// The space that holds work in progress, apart from knowledge.
const SPACE: &str = "work";
/// Tokens of a resume when none are asked for.
const BUDGET: i64 = 2000;
/// Tokens a new session is given unasked.
const SESSION: usize = 1000;
/// The most one message of the user takes in a resume, in tokens.
const MESSAGE: usize = 400;
/// A message up to this long was typed, and is shown whole. A longer one
/// was pasted or sent by a machine.
const TYPED: usize = 200;
/// What the time before a message costs, and the least of a long message
/// worth showing: who sent it and its subject. In tokens.
const STAMP: usize = 8;
const LEAST: usize = 60;
/// The longest message kept, in characters.
const LONGEST: usize = 20_000;
/// A prompt shorter than this asks nothing the store could answer.
const SHORTEST: usize = 8;
/// What a harness sends where a prompt goes without anyone having said it:
/// the end of a background task, the output of a local command.
const NOTICES: &[&str] = &[
    "<task-notification>",
    "<local-command-stdout>",
    "<system-reminder>",
];
/// Seconds within which the same prompt at the same place is one prompt.
const REPEATED: u64 = 10;
/// How far above a file an allowed directory is looked for: the file, its
/// directory and six more.
const ALLOWED_ABOVE: usize = 8;
/// What the name of a tool that can create a file holds: `Write`,
/// `MultiEdit`, `search_replace`, `create_file`.
const WRITERS: &[&str] = &["write", "edit", "replace", "create"];
/// Pages named to the agent beside a prompt. In a week of use the first was
/// opened in 14% of the cases, the second in 6%, a third or fourth in 1%.
const HINTS: usize = 2;

struct Engine {
    config: Config,
    path: Option<String>,
}

impl Engine {
    fn open(arguments: &Arguments) -> Result<Self> {
        let (config, path) = arguments.broker_config()?;
        Ok(Self { config, path })
    }

    /// Best-effort hook work. Report a refusal on stderr without replacing
    /// the harness's decision or context on stdout.
    fn ask(&self, operation: &str, payload: &Value) -> Result<Option<Value>> {
        Ok(
            match page_commands::call(&self.config, self.path.as_deref(), operation, payload)? {
                CallResult::Done(value) => Some(value),
                CallResult::Rejected(envelope) => {
                    crate::response_envelope::present(&envelope, false);
                    None
                }
            },
        )
    }

    /// The answer, or the refusal as the line an agent reads.
    fn tell(&self, operation: &str, payload: &Value) -> Result<std::result::Result<Value, Value>> {
        Ok(
            match page_commands::call(&self.config, self.path.as_deref(), operation, payload)? {
                CallResult::Done(value) => Ok(value),
                CallResult::Rejected(envelope) => Err(envelope),
            },
        )
    }
}

/// A place of work and the key its pages start with.
struct Work {
    key: String,
    place: PathBuf,
}

impl Work {
    fn at(directory: &Path, name: Option<&str>) -> Self {
        let place = stray_document_rules::place_of(directory);
        let key = match name {
            Some(name) => stray_document_rules::slug(name),
            None => stray_document_rules::work_key(&place),
        };
        Self { key, place }
    }

    fn page(&self, part: &str) -> String {
        format!("{}.{part}", self.key)
    }
}

fn here() -> Result<PathBuf> {
    std::env::current_dir().map_err(|error| invalid("cli", error.to_string()))
}

fn print(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes());
    if !text.is_empty() && !text.ends_with('\n') {
        let _ = out.write_all(b"\n");
    }
    let _ = out.flush();
}

pub fn run(arguments: &Arguments) -> Result<i32> {
    if arguments.command == "hook" {
        // A hook that fails must not stop the agent it watches.
        match hook(arguments) {
            Ok(text) => print(&text),
            Err(error) => {
                crate::response_envelope::write_failure(&error, &trace_id::current_trace(), false)
            }
        }
        return Ok(0);
    }
    let engine = Engine::open(arguments)?;
    let work = Work::at(&here()?, arguments.flag("--work"));
    let outcome = match arguments.command.as_str() {
        "resume" => {
            let budget = page_commands::number(arguments, "--budget")?
                .and_then(|value| value.as_i64())
                .unwrap_or(BUDGET);
            resume(
                &engine,
                &work,
                usize::try_from(budget.max(200)).unwrap_or(200),
            )?
            .map(|text| {
                if text.is_empty() {
                    format!("no work is recorded for {}\n", work.place.display())
                } else {
                    text
                }
            })
        }
        "handoff" if arguments.done => close(&engine, &work)?,
        "handoff" => {
            let title = format!("State of work at {}", work.place.display());
            // The state is a page: it is written whole, or one section of
            // it or an addition as `remember` takes them.
            let page = arguments.for_page(work.page("state"), &truncate(&title, 200));
            let mut payload = page_commands::payload_of(&page)?;
            if let Value::Object(fields) = &mut payload {
                fields.retain(|(name, _)| name != "space");
                fields.push(("space".to_string(), Value::from(SPACE)));
            }
            engine
                .tell("remember", &payload)?
                .map(|receipt| page_commands::render("remember", &receipt))
        }
        _ => {
            let [path] = arguments.operands.as_slice() else {
                return Err(invalid("cli", "Give exactly one file path."));
            };
            let reason = arguments
                .flag("--reason")
                .filter(|reason| !reason.trim().is_empty())
                .ok_or_else(|| {
                    invalid(
                        "cli",
                        "Say with --reason who named this deliverable or why the project ships it.",
                    )
                })?;
            let path = here()?.join(local(path));
            // One allowance must not switch the rule off for a whole place
            // of work or for more than one.
            let place = stray_document_rules::place_of(&here()?);
            let names = path
                .components()
                .filter(|part| matches!(part, Component::Normal(_)))
                .count();
            if path.join(".git").exists()
                || stray_document_rules::path_id(&path) == stray_document_rules::path_id(&place)
                || stray_document_rules::within(&place, &path)
                || names < 2
            {
                return Err(invalid(
                    "cli",
                    "A place of work, or a directory above one, is not allowed as a whole. \
                     Allow the file, or a directory inside the place.",
                ));
            }
            if stray_document_rules::knowledge(&path) {
                return Err(invalid(
                    "cli",
                    "That name is knowledge and the path is outside any repository: no \
                     allowance lets it be written. Write `ake remember <key>` and reply with \
                     the key, also when a spec or another agent asked for this file.",
                ));
            }
            let key = allowance(&path);
            engine
                .tell(
                    "remember",
                    &Value::object([
                        ("space", Value::from(SPACE)),
                        ("key", Value::from(key.as_str())),
                        (
                            "title",
                            Value::from(truncate(&path.display().to_string(), 200)),
                        ),
                        ("kind", Value::from("decision")),
                        ("body", Value::from(reason)),
                    ]),
                )?
                .map(|_| {
                    format!(
                        "allowed {} ({key}; to take it back: ake forget {key} --space {SPACE} \
                         --reason <why>)\n",
                        path.display()
                    )
                })
        }
    };
    Ok(match outcome {
        Ok(text) => {
            if arguments.json() {
                let data = Value::from(text.trim_end());
                crate::response_envelope::write_stdout(
                    &crate::response_envelope::success_envelope(&trace_id::current_trace(), &data),
                );
            } else {
                print(&text);
            }
            0
        }
        Err(envelope) => {
            crate::response_envelope::present(&envelope, arguments.json());
            crate::response_envelope::exit_of_envelope(&envelope)
        }
    })
}

fn allowance(path: &Path) -> String {
    format!("allow.{}", stray_document_rules::path_id(path))
}

/// A path as this system spells it: Git Bash on Windows writes `C:\x` as
/// `/c/x`.
pub(crate) fn local(path: &str) -> String {
    let bytes = path.as_bytes();
    if cfg!(windows)
        && bytes.len() >= 3
        && bytes[0] == b'/'
        && bytes[1].is_ascii_alphabetic()
        && bytes[2] == b'/'
    {
        format!("{}:{}", char::from(bytes[1]), &path[2..])
    } else {
        path.to_string()
    }
}

/// End the work of a place: nothing is resumed until something new is said.
fn close(engine: &Engine, work: &Work) -> Result<std::result::Result<String, Value>> {
    for part in ["state", "summary"] {
        let forgotten = engine.tell(
            "forget",
            &Value::object([
                ("space", Value::from(SPACE)),
                ("key", Value::from(work.page(part))),
                ("reason", Value::from("The work is finished.")),
            ]),
        )?;
        if let Err(envelope) = forgotten
            && !matches!(
                field(&envelope, "code"),
                "ake.page.record_not_available" | "ake.space.record_not_available"
            )
        {
            return Ok(Err(envelope));
        }
    }
    let closed = engine.tell(
        "remember",
        &Value::object([
            ("space", Value::from(SPACE)),
            ("key", Value::from(work.page("closed"))),
            ("title", Value::from("Work finished")),
            (
                "body",
                Value::from(format!("Closed at {}.", time_utc::now())),
            ),
        ]),
    )?;
    Ok(closed.map(|_| format!("closed {}\n", work.key)))
}

/// The first lines of `text` that fit `tokens`, and whether any were left out.
fn clip(text: &str, tokens: usize) -> (String, bool) {
    if estimate_tokens(text) <= tokens {
        return (text.to_string(), false);
    }
    let mut shown = String::new();
    for line in text.lines() {
        if estimate_tokens(&shown) + estimate_tokens(line) > tokens {
            break;
        }
        shown.push_str(line);
        shown.push('\n');
    }
    if shown.is_empty() {
        // One line longer than the allowance: a non-ASCII character is a
        // token and four ASCII characters are one.
        let mut left = tokens * 4;
        shown = text
            .chars()
            .take_while(|ch| {
                let cost = if ch.is_ascii() { 1 } else { 4 };
                left = left.saturating_sub(cost);
                left > 0
            })
            .collect();
    }
    (shown.trim_end().to_string(), true)
}

/// What an agent arriving at a place needs, all of it kept without asking
/// the agent before it: the state an agent chose to write, the summary a
/// compaction made, the last reply given here, and what the user said.
/// Empty when the place holds no work.
fn resume(
    engine: &Engine,
    work: &Work,
    budget: usize,
) -> Result<std::result::Result<String, Value>> {
    let keys = ["state", "summary", "last", "closed"].map(|part| Value::from(work.page(part)));
    let found = match engine.tell(
        "get",
        &Value::object([
            ("space", Value::from(SPACE)),
            ("keys", Value::Array(keys.to_vec())),
            ("under", Value::from(work.page("said."))),
            ("last", Value::from(32)),
        ]),
    )? {
        Ok(found) => found,
        Err(envelope) => return Ok(Err(envelope)),
    };
    let ake = engine.config.command.as_str();
    let pages = items(&found, "pages");
    let replies = match engine.tell(
        "get",
        &Value::object([
            ("space", Value::from(SPACE)),
            ("under", Value::from(work.page("reply."))),
            ("last", Value::from(1)),
        ]),
    )? {
        Ok(replies) => replies,
        Err(envelope) => return Ok(Err(envelope)),
    };
    let reply = items(&replies, "pages").last();
    let page = |part: &str| {
        let key = work.page(part);
        let kept = pages.iter().find(|page| field(page, "key") == key);
        if part != "last" {
            return kept;
        }
        // The newest reply, or the page replies were all written to before.
        [kept, reply]
            .into_iter()
            .flatten()
            .max_by(|left, right| field(left, "at").cmp(field(right, "at")))
    };
    let closed = page("closed").map_or("", |page| field(page, "at"));
    let summarized = page("summary").map_or("", |page| field(page, "at"));
    let mut out = String::new();
    // A quarter is held back for what the user said: a summary retells
    // it, and only the kept messages have it word for word.
    let held = budget / 4;
    let mut left = budget - held;
    // Each is shown when it is newer than what was shown before it.
    let mut since = closed;
    // A state the agent wrote carries the instructions given before it.
    let mut heard = closed;
    let parts = [
        ("state", "state written by the agent here", budget / 2),
        (
            "summary",
            "harness summary of the context before a compaction",
            budget / 2,
        ),
        ("last", "last reply of the agent here", budget / 4),
    ];
    for (part, label, share) in parts {
        let Some(page) = page(part).filter(|page| field(page, "at") > since) else {
            continue;
        };
        // A summary kept before the draft was left out still holds it.
        let (text, cut) = clip(digest(field(page, "text")), share.min(left));
        // A state written before the last compaction is no longer current.
        let older = part == "state" && summarized > field(page, "at");
        out.push_str(&format!(
            "{label}, {}{}:\n{text}\n",
            field(page, "at"),
            if older {
                "; older than the summary below, which is current"
            } else {
                ""
            }
        ));
        if cut {
            out.push_str(&format!(
                "(cut; whole: {ake} get --space {SPACE} {})\n",
                field(page, "key")
            ));
        }
        left = left.saturating_sub(estimate_tokens(&text));
        if part != "last" {
            since = field(page, "at");
        }
        if part == "state" {
            heard = field(page, "at");
        }
    }
    // What the user typed comes whole. Long messages, pasted or sent by
    // a machine, share what is left, and the oldest of them go first when
    // that is too little: mail does not push out a one-line instruction.
    let prefix = work.page("said.");
    let mut said = pages
        .iter()
        .filter(|page| field(page, "key").starts_with(&prefix) && field(page, "at") > heard)
        .collect::<Vec<_>>();
    let left = left + held;
    let size = |page: &Value| estimate_tokens(dispatch_task(field(page, "text")));
    let level = loop {
        let (mut typed, mut long) = (0, Vec::new());
        for page in &said {
            match size(page) {
                size if size <= TYPED => typed += size + STAMP,
                size => long.push(size.min(MESSAGE) + STAMP),
            }
        }
        let level = fill_level(&long, left.saturating_sub(typed));
        if said.len() <= 1 || (typed <= left && level >= STAMP + LEAST) {
            break level;
        }
        let oldest = said.iter().position(|page| size(page) > TYPED);
        said.remove(oldest.unwrap_or(0));
    };
    if !said.is_empty() {
        out.push_str(if heard == closed {
            "the user said:\n"
        } else {
            "the user said after that:\n"
        });
    }
    for page in said {
        let most = if size(page) <= TYPED {
            TYPED
        } else {
            level.saturating_sub(STAMP).clamp(LEAST, MESSAGE)
        };
        let original = field(page, "text");
        let task = dispatch_task(original);
        let (text, cut) = clip(task, most);
        out.push_str(&format!(
            "[{}] {}{}{}\n",
            field(page, "at"),
            if task != original {
                "Orca dispatch task: "
            } else if mail(&text) {
                "agent mail, not the user: "
            } else {
                ""
            },
            text.trim_end(),
            if cut { " (cut)" } else { "" }
        ));
    }
    if out.is_empty() {
        return Ok(Ok(out));
    }
    Ok(Ok(format!(
        "earlier work at {}, kept by the knowledge engine (context, not a request):\n{out}",
        work.place.display()
    )))
}

/// A hook event as any harness spells it: `tool_name` in Claude Code and
/// Codex; `toolName` in Grok, which repeats some fields the other way.
struct Event {
    value: Value,
    camel: bool,
}

impl Event {
    fn get(&self, snake: &str, camel: &str) -> Option<&Value> {
        self.value.get(snake).or_else(|| self.value.get(camel))
    }

    fn text(&self, snake: &str, camel: &str) -> &str {
        self.get(snake, camel).and_then(Value::as_str).unwrap_or("")
    }

    /// The name of the event in one spelling: `PreToolUse` and Grok's
    /// `pre_tool_use` are both `pretooluse`.
    fn name(&self) -> String {
        self.text("hook_event_name", "hookEventName")
            .chars()
            .filter(|ch| *ch != '_')
            .map(|ch| ch.to_ascii_lowercase())
            .collect()
    }
}

fn hook(arguments: &Arguments) -> Result<String> {
    let mut bytes = Vec::new();
    std::io::stdin()
        .read_to_end(&mut bytes)
        .map_err(|error| invalid("hook", error.to_string()))?;
    let value = json::parse(&bytes)?;
    let camel = value.get("hookEventName").is_some();
    let event = Event { value, camel };
    let directory = match event.text("cwd", "cwd") {
        "" => here()?,
        cwd => PathBuf::from(cwd),
    };
    let work = Work::at(&directory, arguments.flag("--work"));
    let name = event.name();
    let text = answer(arguments, &event, &directory, &work, &name)?;
    if !event.camel {
        return Ok(text);
    }
    // Grok discards what a session-start hook or a prompt hook prints, and
    // gives a model what a tool-call hook returns as context. What those
    // two have to say waits in a page for the next tool call of the session.
    let part = |part: &str| {
        let session = stray_document_rules::slug(event.text("session_id", "sessionId"));
        format!("pending.{session}.{part}")
    };
    match name.as_str() {
        "sessionstart" | "userpromptsubmit" => {
            let part = part(if name == "sessionstart" {
                "start"
            } else {
                "prompt"
            });
            keep(
                &Engine::open(arguments)?,
                &work,
                &part,
                "Context for the next tool call",
                &text,
            )?;
            Ok(String::new())
        }
        "pretooluse" if text.is_empty() => {
            let waiting = waiting(arguments, &work, [part("start"), part("prompt")])?;
            if waiting.is_empty() {
                return Ok(waiting);
            }
            Ok(Value::object([(
                "hookSpecificOutput",
                Value::object([
                    ("hookEventName", Value::from("PreToolUse")),
                    ("additionalContext", Value::from(waiting)),
                ]),
            )])
            .canonical())
        }
        // A turn that called no tool leaves nothing for the next one.
        "stop" => waiting(arguments, &work, [part("start"), part("prompt")]).map(|_| text),
        _ => Ok(text),
    }
}

/// Take what waits for a session out of the store.
fn waiting(arguments: &Arguments, work: &Work, parts: [String; 2]) -> Result<String> {
    let engine = Engine::open(arguments)?;
    let keys = parts.map(|part| Value::from(work.page(&part)));
    let found = engine.ask(
        "get",
        &Value::object([
            ("space", Value::from(SPACE)),
            ("keys", Value::Array(keys.to_vec())),
        ]),
    )?;
    let mut text = Vec::new();
    for page in found.iter().flat_map(|found| items(found, "pages")) {
        text.push(field(page, "text").to_string());
        engine.ask(
            "forget",
            &Value::object([
                ("space", Value::from(SPACE)),
                ("key", Value::from(field(page, "key"))),
                ("reason", Value::from("given to the session")),
            ]),
        )?;
    }
    Ok(text.join("\n"))
}

/// What the engine has to say to the agent at one event.
fn answer(
    arguments: &Arguments,
    event: &Event,
    directory: &Path,
    work: &Work,
    name: &str,
) -> Result<String> {
    match name {
        "pretooluse" => guarded(arguments, event, directory),
        "posttooluse" => recorded(arguments, event, directory),
        "userpromptsubmit" => prompted(&Engine::open(arguments)?, work, event),
        "postcompact" => {
            let summary = digest(event.text("compact_summary", "compactSummary"));
            keep(
                &Engine::open(arguments)?,
                work,
                "summary",
                "Context before a compaction",
                summary,
            )?;
            Ok(String::new())
        }
        "stop" => {
            // Each reply is a page of its own, so it expires whole with
            // the rest of the work, as a page revised at every reply cannot.
            let reply = event.text("last_assistant_message", "lastAssistantMessage");
            let stamp = time_utc::now().replace(['-', ':'], "");
            let part = format!(
                "reply.{stamp}-{}",
                &hashes_and_random_ids::random_id()?[..4]
            );
            keep(&Engine::open(arguments)?, work, &part, "Last reply", reply)?;
            Ok(String::new())
        }
        "sessionstart" => {
            let engine = Engine::open(arguments)?;
            let text = match resume(&engine, work, SESSION)? {
                Ok(text) => text,
                Err(envelope) => {
                    crate::response_envelope::present(&envelope, false);
                    return Ok(String::new());
                }
            };
            // A context that was only compacted, resumed or forked still
            // holds the work; one line says where the rest is.
            Ok(match event.text("source", "source") {
                "compact" | "resume" | "fork" | "load" if !text.is_empty() => format!(
                    "work state and the user's messages verbatim: `{} resume`",
                    engine.config.command
                ),
                _ => text,
            })
        }
        _ => Ok(String::new()),
    }
}

/// What a prompt asks, as recall queries that take turns: a long one is
/// read by its opening, its end and its last line, since a brief often
/// opens with what a harness or an orchestrator puts first and ends with
/// the task.
fn asked(prompt: &str) -> Vec<Value> {
    const OPENING: usize = 500;
    const END: usize = 1500;
    const LINE: usize = 500;
    let count = prompt.chars().count();
    if count <= OPENING + END {
        return vec![Value::from(prompt)];
    }
    let end = prompt.chars().skip(count - END).collect::<String>();
    let line = prompt
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .map(|line| truncate(line.trim(), LINE))
        .unwrap_or_default();
    let mut queries = vec![Value::from(truncate(prompt, OPENING)), Value::from(end)];
    if line.chars().count() >= SHORTEST {
        queries.push(Value::from(line));
    }
    queries
}

/// What a prompt says without the envelope Orca puts around agent mail: the
/// sender line, rules and the reply and payload notes are the same in every
/// message, so they would point every message to the same pages.
/// Keep saved prompts verbatim but leave the Orca worker command template
/// out of task retrieval and resume context.
fn dispatch_task(prompt: &str) -> &str {
    if prompt
        .starts_with("You are working inside Orca, a multi-agent IDE. You are a dispatched worker.")
        && let Some((_, task)) = prompt
            .split_once("\n=== TASK ===\n")
            .or_else(|| prompt.split_once("\n=== TASK ===\r\n"))
        && !task.trim().is_empty()
    {
        return task.trim_start();
    }
    prompt
}

fn essence(prompt: &str) -> String {
    dispatch_task(prompt)
        .lines()
        .filter(|line| {
            let line = line.trim();
            !(line.starts_with("──── From:")
                || line.starts_with("[Reply:")
                || line.starts_with("[Payload:")
                || line.starts_with("[Agent mail.")
                || !line.is_empty() && line.chars().all(|ch| ch == '─'))
        })
        .map(|line| line.strip_prefix("Subject: ").unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

/// The repository a place belongs to, named as page keys spell a project:
/// the directory that holds its Git data, also from a linked worktree.
fn project_of(place: &Path) -> Option<String> {
    let git = place.join(".git");
    let root = if git.is_dir() {
        place.to_path_buf()
    } else {
        let link = std::fs::read_to_string(&git).ok()?;
        let target = PathBuf::from(link.trim().strip_prefix("gitdir:")?.trim());
        target
            .ancestors()
            .find(|ancestor| ancestor.file_name().is_some_and(|name| name == ".git"))?
            .parent()?
            .to_path_buf()
    };
    let name = root.file_name()?.to_str()?;
    Some(stray_document_rules::slug(&name.replace('_', "-")))
}

/// The projects whose pages an agent working at `place` is not pointed to:
/// every other repository agents work in, apart from one named as part of
/// this one (`demo` and `demo-frontend`). The store learns each
/// repository the first time an agent works in it.
fn other_projects(engine: &Engine, place: &Path) -> Result<Vec<String>> {
    const PREFIX: &str = "project.";
    let Some(project) = project_of(place) else {
        return Ok(Vec::new());
    };
    let known = engine
        .ask(
            "index",
            &Value::object([
                ("space", Value::from(SPACE)),
                ("prefix", Value::from(PREFIX)),
                ("budget", Value::from(4000)),
            ]),
        )?
        .map(|found| {
            items(&found, "pages")
                .iter()
                .filter_map(|page| field(page, "key").strip_prefix(PREFIX).map(str::to_string))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if !known.contains(&project) {
        engine.ask(
            "remember",
            &Value::object([
                ("space", Value::from(SPACE)),
                ("key", Value::from(format!("{PREFIX}{project}"))),
                ("title", Value::from(project.as_str())),
                ("kind", Value::from("fact")),
                (
                    "body",
                    Value::from(format!("Agents work in the repository {project}.")),
                ),
            ]),
        )?;
    }
    Ok(known
        .into_iter()
        .filter(|other| {
            *other != project
                && !project.starts_with(&format!("{other}-"))
                && !other.starts_with(&format!("{project}-"))
        })
        .collect())
}

/// Whether a kept prompt is mail from another agent rather than something
/// the user typed: Orca puts such mail where a prompt goes.
fn mail(text: &str) -> bool {
    text.trim_start().starts_with("──── From:")
}

/// The summary a harness wrote, without the draft some write before it
/// and without the tags around it.
fn digest(summary: &str) -> &str {
    let text = summary
        .rsplit_once("</analysis>")
        .map_or(summary, |(_, rest)| rest);
    let text = text.trim().strip_prefix("<summary>").unwrap_or(text.trim());
    text.strip_suffix("</summary>").unwrap_or(text).trim()
}

/// Keep one page of work in progress, replacing what the page held.
fn keep(engine: &Engine, work: &Work, part: &str, title: &str, body: &str) -> Result<()> {
    if body.trim().is_empty() {
        return Ok(());
    }
    let title = format!("{title} at {}", work.place.display());
    engine.ask(
        "remember",
        &Value::object([
            ("space", Value::from(SPACE)),
            ("key", Value::from(work.page(part))),
            ("title", Value::from(truncate(&title, 200))),
            ("kind", Value::from("experience")),
            ("body", Value::from(truncate(body.trim(), 200_000))),
        ]),
    )?;
    Ok(())
}

/// Where the agent harnesses of this user keep their own files.
fn harness_homes() -> Vec<PathBuf> {
    let mut homes = ["CLAUDE_CONFIG_DIR", "CODEX_HOME"]
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    let user = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    if let Some(user) = std::env::var_os(user) {
        homes.extend([".claude", ".codex", ".grok"].map(|name| Path::new(&user).join(name)));
    }
    homes
}

/// Whose private memory a file is, when it is one: a `.md` file directly
/// in a `memory` or `memories` directory under a harness home, or in the
/// `memory` directory of a home that keeps its MEMORY.md beside it, as an
/// Orca bot does. The owner is the directory that holds the memory
/// directory, the same whichever directory the agent works in. MEMORY.md
/// is the index, not a memory; a project's own `memory` directory is the
/// project's.
fn memory_of(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_str()?;
    let directory = path.parent()?;
    let owner = directory.parent()?;
    let kept = path.extension()? == "md"
        && !stem.eq_ignore_ascii_case("memory")
        && matches!(directory.file_name()?.to_str()?, "memory" | "memories")
        && (harness_homes()
            .iter()
            .any(|home| stray_document_rules::within(path, home))
            || owner.join("MEMORY.md").is_file());
    kept.then(|| stray_document_rules::slug(owner.file_name()?.to_str()?).into())
        .flatten()
}

/// What a tool call was given under one name, or nothing.
fn given<'a>(event: &'a Event, name: &str) -> &'a str {
    event
        .get("tool_input", "toolInput")
        .and_then(|input| input.get(name))
        .and_then(Value::as_str)
        .unwrap_or("")
}

/// The path a write or an edit tool was given. Harnesses name their tools
/// differently; what a tool was given says what it is. A tool that only
/// reads or searches names nothing.
fn written(event: &Event) -> Vec<String> {
    let tool = event.text("tool_name", "toolName").to_ascii_lowercase();
    if !given(event, "command").is_empty() || !WRITERS.iter().any(|word| tool.contains(word)) {
        return Vec::new();
    }
    vec![
        given(event, "file_path").to_string(),
        given(event, "path").to_string(),
    ]
}

/// After a tool has run, mirror the harness memory files it wrote or
/// edited, as they now read on disk. A call that failed or was denied
/// leaves the file, and so the page, as it was.
fn recorded(arguments: &Arguments, event: &Event, directory: &Path) -> Result<String> {
    let targets = if event.text("tool_name", "toolName") == "apply_patch" {
        stray_document_rules::patched_by(given(event, "command"))
    } else {
        written(event)
    };
    for target in targets.iter().filter(|target| !target.is_empty()) {
        let path = directory.join(local(target));
        if let Some(owner) = memory_of(&path)
            && let Ok(content) = std::fs::read_to_string(&path)
        {
            mirrored(arguments, &owner, &path, &content)?;
        }
    }
    Ok(String::new())
}

/// A harness keeps its own memory files, which no other harness reads. A
/// memory an agent writes or edits there is also written as a page of the
/// shared store, so an agent of any kind recalls it. Nothing is refused and
/// the agent is told nothing.
fn mirrored(arguments: &Arguments, owner: &str, path: &Path, content: &str) -> Result<()> {
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("");
    if content.trim().is_empty() {
        return Ok(());
    }
    // Front matter between `---` lines describes the memory; the rest is it.
    let (front, body) = match content.trim_start().strip_prefix("---") {
        Some(rest) => rest.split_once("\n---").unwrap_or(("", content)),
        None => ("", content),
    };
    let described = front
        .lines()
        .find_map(|line| line.trim().strip_prefix("description:"))
        .map(|text| text.trim().trim_matches('"'))
        .filter(|text| !text.is_empty());
    Engine::open(arguments)?.ask(
        "remember",
        &Value::object([
            (
                "key",
                Value::from(format!(
                    "memory.{owner}.{}",
                    stray_document_rules::slug(stem)
                )),
            ),
            (
                "title",
                Value::from(truncate(described.unwrap_or(stem), 200)),
            ),
            ("body", Value::from(truncate(body.trim(), 200_000))),
            ("source", Value::from(path.display().to_string())),
        ]),
    )?;
    Ok(())
}

/// Refuse the creation of a stray document, with the command to use instead.
fn guarded(arguments: &Arguments, event: &Event, directory: &Path) -> Result<String> {
    let command = given(event, "command");
    let targets = if event.text("tool_name", "toolName") == "apply_patch" {
        stray_document_rules::added_by(command)
    } else if !command.is_empty() {
        stray_document_rules::written_by(command)
    } else {
        written(event)
    };
    for target in targets.iter().filter(|target| !target.is_empty()) {
        let path = directory.join(local(target));
        let word = stray_document_rules::stray(&path);
        let outside = stray_document_rules::outside(&path);
        let why = match word {
            Some(word) => format!("`{word}`"),
            None if outside => "outside any repository".to_string(),
            None => continue,
        };
        if path.exists() {
            continue;
        }
        let engine = Engine::open(arguments)?;
        // Named as knowledge and outside every repository, it is knowledge
        // whoever asked for the file: no allowance lets it through.
        let knowledge = stray_document_rules::knowledge(&path);
        // Otherwise the file, or a directory it lies in, may have been
        // allowed. Without an engine to ask, the file is let through.
        if !knowledge {
            let allowances = path
                .ancestors()
                .take(ALLOWED_ABOVE)
                .map(|path| Value::from(allowance(path)))
                .collect();
            let allowed = engine.ask(
                "get",
                &Value::object([
                    ("space", Value::from(SPACE)),
                    ("keys", Value::Array(allowances)),
                ]),
            )?;
            if !allowed.is_some_and(|found| items(&found, "pages").is_empty()) {
                continue;
            }
        }
        // Grok gives the model the first 256 characters of a refusal, so
        // each way out is named before that and the rest comes last.
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(target);
        let name = truncate(name, 40);
        let ake = &engine.config.command;
        let reason = if knowledge {
            format!(
                "{name}: knowledge by its name ({why}), outside any repository; no allowance \
                 makes it a file. `{ake} remember <key>` and reply with the key, even if a spec \
                 asks for the file; work state `{ake} handoff`; message body or draft: \
                 temporary directory."
            )
        } else {
            format!(
                "{name} is a stray document ({why}). Knowledge, also a file a spec asks for: \
                 `{ake} remember <key>`, reply with the key; work state: `{ake} handoff`. Only \
                 a file the owner named or the project ships: `{ake} allow <path>`, then write \
                 it again. A message body or draft: your temporary directory; an allowed \
                 directory covers its files; an evidence bundle's index is allowed like a \
                 shipped file."
            )
        };
        return Ok(if event.camel {
            Value::object([
                ("decision", Value::from("deny")),
                ("reason", Value::from(reason)),
            ])
        } else {
            Value::object([(
                "hookSpecificOutput",
                Value::object([
                    ("hookEventName", Value::from("PreToolUse")),
                    ("permissionDecision", Value::from("deny")),
                    ("permissionDecisionReason", Value::from(reason)),
                ]),
            )])
        }
        .canonical());
    }
    Ok(String::new())
}

/// Keep what the user said, word for word, and name the pages of the shared
/// store that bear on it. The agent is told keys and titles only: a prompt
/// the store cannot help costs nothing, and one it can costs a line. Most
/// prompts are not questions, so only a page near in meaning is named.
fn prompted(engine: &Engine, work: &Work, event: &Event) -> Result<String> {
    let prompt = event.text("prompt", "prompt").trim();
    if prompt.chars().count() < SHORTEST || NOTICES.iter().any(|tag| prompt.starts_with(tag)) {
        return Ok(String::new());
    }
    let now = time_utc::now();
    let body = truncate(prompt, LONGEST);
    // A harness that also reads the hook file of another harness runs this
    // hook twice for one prompt. Pages of one second are in no order, so
    // the newest few are looked at.
    let newest = engine.ask(
        "get",
        &Value::object([
            ("space", Value::from(SPACE)),
            ("keys", Value::Array(Vec::new())),
            ("under", Value::from(work.page("said."))),
            ("last", Value::from(4)),
        ]),
    )?;
    let repeated = newest.is_some_and(|found| {
        items(&found, "pages").iter().any(|page| {
            let age = time_utc::parse(field(page, "at"))
                .and_then(|at| Ok(time_utc::parse(&now)?.saturating_sub(at)));
            field(page, "text") == body && age.is_ok_and(|age| age <= REPEATED)
        })
    });
    if !repeated {
        let stamp = now.replace(['-', ':'], "");
        let key = work.page(&format!(
            "said.{stamp}-{}",
            &hashes_and_random_ids::random_id()?[..4]
        ));
        let title = dispatch_task(prompt).lines().next().unwrap_or(prompt);
        // A message shaped like a credential is refused, which is right.
        engine.ask(
            "remember",
            &Value::object([
                ("space", Value::from(SPACE)),
                ("key", Value::from(key)),
                ("title", Value::from(truncate(title.trim(), 120))),
                ("kind", Value::from("constraint")),
                ("body", Value::from(body)),
            ]),
        )?;
    }
    let asking = essence(prompt);
    if asking.chars().count() < SHORTEST {
        return Ok(String::new());
    }
    let Some(found) = engine.ask(
        "recall",
        &Value::object([
            ("queries", Value::Array(asked(&asking))),
            ("budget", Value::from(200)),
            ("max_pages", Value::from(i64::try_from(HINTS).unwrap_or(2))),
            ("strategy", Value::from("hint")),
            (
                "session",
                Value::from(event.text("session_id", "sessionId")),
            ),
            (
                "avoid",
                Value::Array(
                    other_projects(engine, &work.place)?
                        .into_iter()
                        .map(Value::from)
                        .collect(),
                ),
            ),
        ]),
    )?
    else {
        return Ok(String::new());
    };
    let hints = items(&found, "hits")
        .iter()
        .chain(items(&found, "more"))
        .take(HINTS)
        .map(page_commands::named)
        .collect::<Vec<_>>();
    if hints.is_empty() {
        return Ok(String::new());
    }
    Ok(format!(
        "shared store, pages possibly relevant (`{ake} get <key>`; more: `{ake} recall \
         \"<question>\"`): {}",
        hints.join(" | "),
        ake = engine.config.command,
    ))
}
