//! The agent commands end to end: the CLI starts the broker by itself.

use ake::hashes_and_random_ids;
use ake::json::{self, Value};
use std::fs;

fn data_of(value: &Value) -> &Value {
    if value.get("ok").and_then(Value::as_bool) == Some(true) {
        value.get("data").unwrap_or(value)
    } else {
        value
    }
}

fn owned_data(value: Value) -> Value {
    if value.get("ok").and_then(Value::as_bool) == Some(true) {
        value.get("data").cloned().unwrap_or(value)
    } else {
        value
    }
}
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

struct Machine {
    root: PathBuf,
    config: PathBuf,
}

impl Machine {
    fn new() -> Self {
        Self::with_model(&[])
    }

    /// A machine whose embedding model knows the given subjects; see
    /// `ake::text_embedding_model::write_fixture`. No subjects, no model.
    fn with_model(subjects: &[&[&str]]) -> Self {
        let id = hashes_and_random_ids::random_id().expect("id");
        let root = std::env::temp_dir().join(format!("ake-agent-{id}"));
        fs::create_dir_all(&root).expect("scratch");
        let config = root.join("config.json");
        let endpoint = if cfg!(windows) {
            format!(r"\\.\pipe\ake-agent-{id}")
        } else {
            root.join("broker.sock").to_str().expect("utf8").to_string()
        };
        let model = root.join("model.bin");
        if !subjects.is_empty() {
            ake::text_embedding_model::write_fixture(&model, subjects).expect("model");
        }
        let document = Value::object([
            ("schema_version", Value::from(1)),
            (
                "data_root",
                Value::from(root.join("data").to_str().expect("utf8")),
            ),
            ("endpoint", Value::from(endpoint)),
            (
                "credential_file",
                Value::from(root.join("owner.token").to_str().expect("utf8")),
            ),
            ("semantic_enabled", Value::Bool(!subjects.is_empty())),
            (
                "embedding_model",
                if subjects.is_empty() {
                    Value::Null
                } else {
                    Value::from(model.to_str().expect("utf8"))
                },
            ),
            ("max_results", Value::from(20)),
            ("max_output_bytes", Value::from(32768)),
            ("deadline_ms", Value::from(15000)),
        ]);
        fs::write(&config, document.canonical()).expect("config");
        let machine = Self { root, config };
        let (code, out) = machine.run(&["store", "init"], None);
        assert_eq!(code, 0, "{out}");
        machine
    }

    fn run(&self, args: &[&str], input: Option<&str>) -> (i32, String) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ake"));
        command
            .env("AKE_CONFIG", &self.config)
            .env_remove("TRACE_ID")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().expect("run ake");
        let mut stdin = child.stdin.take().expect("stdin");
        if let Some(input) = input {
            stdin.write_all(input.as_bytes()).expect("write stdin");
        }
        drop(stdin);
        let output = child.wait_with_output().expect("wait");
        (
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stdout).into_owned()
                + &String::from_utf8_lossy(&output.stderr),
        )
    }

    fn ok(&self, args: &[&str]) -> String {
        let (code, out) = self.run(args, Some(""));
        assert_eq!(code, 0, "{args:?}: {out}");
        out
    }

    /// Keys of the pages a recall returned, in order.
    fn recalled(&self, args: &[&str]) -> Vec<String> {
        let mut full = vec!["recall", "--json"];
        full.extend_from_slice(args);
        let out = self.ok(&full);
        let value = json::parse(out.trim().as_bytes()).expect("json");
        let value = data_of(&value);
        value
            .get("hits")
            .and_then(Value::as_array)
            .expect("hits")
            .iter()
            .map(|hit| {
                hit.get("key")
                    .and_then(Value::as_str)
                    .expect("key")
                    .to_string()
            })
            .collect()
    }
}

/// A repository at a path no rule exempts, so the in-repository cases hold
/// wherever this checkout lives (a checkout under a scratch or temp folder
/// is exempt as a whole). Only empty directories are made and removed.
struct Repository(PathBuf);

impl Repository {
    fn new() -> Self {
        let base = if cfg!(windows) {
            PathBuf::from(r"C:\")
        } else {
            PathBuf::from(std::env::var_os("HOME").expect("HOME"))
        };
        let root = base.join(format!("ake-guard-{}", std::process::id()));
        fs::create_dir_all(root.join("repo").join(".git")).expect("repository");
        Self(root)
    }

    fn path(&self) -> PathBuf {
        self.0.join("repo")
    }
}

impl Drop for Repository {
    fn drop(&mut self) {
        let _ = fs::remove_dir(self.path().join(".git"));
        let _ = fs::remove_dir(self.path());
        let _ = fs::remove_dir(&self.0);
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = self.run(&["serve", "stop"], None);
        // The broker releases its files a moment after it answers.
        for _ in 0..50 {
            if fs::remove_dir_all(&self.root).is_ok() || !Path::new(&self.root).exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
}

#[test]
fn a_page_is_written_updated_linked_listed_and_forgotten() {
    let machine = Machine::new();
    let fsync = [
        "remember",
        "host.io.fsync",
        "--title",
        "Cost of a durable write on this host",
        "--body",
        "A 4 KiB append plus flush takes about 2.6 ms.",
    ];
    assert_eq!(machine.ok(&fsync), "created host.io.fsync r1\n");
    assert_eq!(machine.ok(&fsync), "unchanged host.io.fsync r1\n");
    // A body copied from a file keeps links relative to that file, which
    // lead nowhere from the store: the write is kept and the writer told.
    let out = machine.ok(&[
        "remember",
        "host.io.sources",
        "--title",
        "Where the fsync figures come from",
        "--body",
        "Measured twice [C3](../sources.md#c3), see [run](./run.json) and [docs](https://example.org/a).",
    ]);
    let note = "created host.io.sources r1\nnote 2 relative links, such as ../sources.md#c3, \
                lead nowhere";
    assert!(out.starts_with(note), "{out}");
    machine.ok(&[
        "forget",
        "host.io.sources",
        "--reason",
        "only shows the note",
    ]);

    // The body comes from standard input and its heading becomes the title.
    let (code, out) = machine.run(
        &[
            "remember",
            "storage.group-commit",
            "--kind",
            "decision",
            "--alias",
            "群組提交",
            "--link",
            "depends_on:host.io.fsync",
        ],
        Some("# One writer commits in groups\nEvery group is one journal batch and one flush.\n"),
    );
    assert_eq!(
        (code, out.as_str()),
        (0, "created storage.group-commit r1\n")
    );

    let (code, out) = machine.run(
        &[
            "remember",
            "x",
            "--title",
            "t",
            "--body",
            "b",
            "--link",
            "depends_on:absent",
        ],
        None,
    );
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("absent does not exist"), "{out}");

    // An alias in another language finds the page, and what it depends on
    // comes with it.
    let out = machine.ok(&["recall", "群組提交"]);
    assert!(
        out.starts_with("[storage.group-commit] One writer commits in groups (decision, r1, "),
        "{out}"
    );
    assert!(
        out.contains("Every group is one journal batch and one flush.\n"),
        "{out}"
    );
    assert!(!out.contains("# One writer"), "{out}");
    assert!(out.contains("links: depends_on host.io.fsync\n"), "{out}");
    assert!(
        out.contains("<- linked from storage.group-commit\nA 4 KiB append"),
        "{out}"
    );

    let out = machine.ok(&["get", "storage.group-commit", "nothing.here"]);
    assert!(out.contains("aliases: 群組提交\n"), "{out}");
    assert!(out.contains("no such page: nothing.here\n"), "{out}");

    assert_eq!(
        machine.ok(&["index"]),
        "2 pages\nhost.io.fsync — Cost of a durable write on this host\n\
         storage.group-commit — One writer commits in groups\n"
    );
    assert_eq!(
        machine.ok(&["forget", "host.io.fsync", "--reason", "measured again"]),
        "forgotten host.io.fsync r2\n"
    );
    assert_eq!(
        machine.ok(&["index"]),
        "1 pages\nstorage.group-commit — One writer commits in groups\n"
    );
    assert_eq!(
        machine.ok(&["recall", "durable write cost"]),
        "no pages match\n"
    );
    // A forgotten key can be written again.
    assert_eq!(machine.ok(&fsync), "updated host.io.fsync r3\n");
    // Another space sees none of it.
    assert_eq!(machine.ok(&["index", "--space", "other"]), "0 pages\n");
}

#[test]
fn each_part_of_a_task_gets_a_page() {
    let machine = Machine::new();
    let page = |key: &str, title: &str, body: &str| {
        machine.ok(&["remember", key, "--title", title, "--body", body]);
    };
    // Enough unrelated pages that the words of the task are rare ones.
    for number in 0..30 {
        page(
            &format!("misc.filler{number:02}"),
            &format!("Unrelated matter {number}"),
            "Garden furniture is stored in the shed over winter and oiled in spring.",
        );
    }
    // One subject has many pages that repeat its words.
    for number in 0..6 {
        page(
            &format!("build.cache.note{number}"),
            &format!("Compiler cache note {number}"),
            "The compiler cache stores compiler output. A cold compiler cache makes the \
             build slow. Clear the compiler cache when the compiler changes.",
        );
    }
    page(
        "release.signing",
        "Signing a release",
        "A release is signed with the offline key before upload.",
    );
    page(
        "net.proxy",
        "Proxy for outbound requests",
        "Outbound requests leave through the proxy on port 3128.",
    );
    // The task is stated as its three parts, the loud one at most length.
    let parts = [
        "the build is slow, the compiler cache is cold, the compiler changes",
        "sign the release",
        "upload through the proxy",
    ];
    let mut turns = vec!["--pages", "3"];
    turns.extend_from_slice(&parts);
    let chosen = machine.recalled(&turns);
    assert_eq!(chosen.len(), 3, "{chosen:?}");
    assert!(chosen[0].starts_with("build.cache."), "{chosen:?}");
    assert_eq!(chosen[1..], ["release.signing", "net.proxy"], "{chosen:?}");
    // Taken as one query, the loud part crowds a quieter one out.
    let mut merged = vec!["--pages", "3", "--strategy", "topk"];
    merged.extend_from_slice(&parts);
    let plain = machine.recalled(&merged);
    assert!(!plain.iter().any(|key| key == "net.proxy"), "{plain:?}");
    // One known word in a question about something else is not an answer.
    assert_eq!(
        machine.ok(&[
            "recall",
            "train a puppy to stop barking near the proxy at night"
        ]),
        "no pages match\n"
    );
}

#[test]
fn a_page_is_found_by_meaning_when_no_word_is_shared() {
    let machine = Machine::with_model(&[&["ship", "rollout", "部", "署"], &["garden", "shed"]]);
    machine.ok(&[
        "remember",
        "ops.release",
        "--title",
        "Ship a build",
        "--body",
        "Tag it.",
    ]);
    machine.ok(&[
        "remember",
        "home.shed",
        "--title",
        "Garden shed",
        "--body",
        "Oil it, as msg_5f3a9c21 asked.",
    ]);
    // An identifier is found by its words.
    assert_eq!(machine.recalled(&["msg_5f3a9c21"]), ["home.shed"]);
    // The question is in another language and shares no word with the page.
    assert_eq!(machine.recalled(&["部署"]), ["ops.release"]);
    assert_eq!(machine.recalled(&["--strategy", "topk", "部署"]), [""; 0]);
    // A question near no page gets none.
    assert_eq!(machine.ok(&["recall", "zeppelin"]), "no pages match\n");
}

#[test]
fn a_page_written_before_the_model_is_found_by_meaning_once_there_is_one() {
    let machine = Machine::with_model(&[&["ship", "rollout", "部", "署"], &["garden", "shed"]]);
    let configured = fs::read_to_string(&machine.config).expect("config");
    let Ok(Value::Object(fields)) = json::parse(configured.as_bytes()) else {
        panic!("config is an object")
    };
    let without = Value::Object(
        fields
            .into_iter()
            .map(|(name, value)| match name.as_str() {
                "semantic_enabled" => (name, Value::Bool(false)),
                "embedding_model" => (name, Value::Null),
                _ => (name, value),
            })
            .collect(),
    );
    fs::write(&machine.config, without.canonical()).expect("config");
    machine.ok(&[
        "remember",
        "ops.release",
        "--title",
        "Ship a build",
        "--body",
        "Tag it.",
    ]);
    machine.ok(&["serve", "stop"]);
    fs::write(&machine.config, configured).expect("config");
    // The broker gives the page its vector beside answering, a moment
    // after it starts.
    let mut found = machine.recalled(&["部署"]);
    for _ in 0..50 {
        if !found.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        found = machine.recalled(&["部署"]);
    }
    assert_eq!(found, ["ops.release"]);
}

#[test]
fn an_installed_copy_reads_the_configuration_beside_it() {
    let machine = Machine::new();
    let name = Path::new(env!("CARGO_BIN_EXE_ake"))
        .file_name()
        .expect("name");
    let installed = machine.root.join("bin").join(name);
    fs::create_dir_all(installed.parent().expect("bin")).expect("bin");
    fs::copy(env!("CARGO_BIN_EXE_ake"), &installed).expect("copy");
    let run = || {
        Command::new(&installed)
            .env_remove("AKE_CONFIG")
            .arg("index")
            .stdin(Stdio::null())
            .output()
            .expect("run")
    };
    let without = run();
    assert_eq!(without.status.code(), Some(2));
    fs::copy(&machine.config, installed.with_file_name("ake.config.json")).expect("config");
    let with = run();
    assert_eq!(String::from_utf8_lossy(&with.stdout), "0 pages\n");
}

#[test]
fn guarded_reads_use_only_the_installed_running_broker() {
    let machine = Machine::new();
    let name = Path::new(env!("CARGO_BIN_EXE_ake"))
        .file_name()
        .expect("name");
    let installed = machine.root.join(name);
    fs::copy(env!("CARGO_BIN_EXE_ake"), &installed).expect("copy");
    fs::copy(&machine.config, installed.with_file_name("ake.config.json")).expect("config");
    let invoke = |args: &[&str]| {
        let output = Command::new(&installed)
            .env("AKE_CONFIG", machine.root.join("missing.json"))
            .args(args)
            .current_dir(&machine.root)
            .stdin(Stdio::null())
            .output()
            .expect("run");
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stdout).into_owned()
                + &String::from_utf8_lossy(&output.stderr),
        )
    };
    let (code, out) = invoke(&["index", "--read-only"]);
    assert_eq!(code, Some(6), "{out}");
    assert!(!machine.root.join("data/broker.lock").exists());
    machine.ok(&[
        "remember",
        "test.guard",
        "--title",
        "Guarded page",
        "--body",
        "marker",
    ]);
    machine.run_in(&machine.root, &["handoff"], "Handoff marker.");
    for (args, marker) in [
        (vec!["recall", "--read-only", "test.guard"], "marker"),
        (vec!["get", "--read-only", "test.guard"], "marker"),
        (vec!["index", "--read-only"], "test.guard"),
        (vec!["resume", "--read-only"], "Handoff marker."),
    ] {
        let (code, out) = invoke(&args);
        assert_eq!(code, Some(0), "{args:?}: {out}");
        assert!(out.contains(marker), "{out}");
    }
    for (args, refusal) in [
        (
            vec!["get", "--read-only", "test.guard", "--config", "other.json"],
            "ake.cli.read_only_config_override",
        ),
        (
            vec!["remember", "--read-only", "test.guard"],
            "ake.cli.read_only_command_required",
        ),
    ] {
        let (code, out) = invoke(&args);
        assert_eq!(code, Some(2), "{out}");
        assert!(out.contains(refusal), "{out}");
    }
    assert!(machine.ok(&["get", "test.guard"]).contains("marker"));
}

#[test]
fn a_command_right_after_a_stop_starts_the_broker_again() {
    let machine = Machine::new();
    machine.ok(&["remember", "a.b", "--title", "t", "--body", "b"]);
    for _ in 0..3 {
        machine.run(&["serve", "stop"], None);
        assert_eq!(machine.ok(&["index"]), "1 pages\na.b — t\n");
    }
}

#[test]
fn a_long_page_is_cut_to_its_relevant_part_and_the_listing_folds() {
    let machine = Machine::new();
    let mut body = String::new();
    for number in 0..120 {
        body.push_str(&format!(
            "Paragraph {number} talks about ordinary matters of no interest at all.\n\n"
        ));
    }
    body.push_str("The zeppelin hangar code is 4417.\n");
    machine.ok(&[
        "remember",
        "site.long",
        "--title",
        "Site notes",
        "--body",
        &body,
    ]);
    let out = machine.ok(&["recall", "zeppelin hangar code", "--budget", "300"]);
    assert!(out.contains("The zeppelin hangar code is 4417."), "{out}");
    assert!(out.contains("(excerpt; whole page is ~"), "{out}");
    assert!(out.len() < 2400, "{}", out.len());

    for group in ["alpha", "beta"] {
        for number in 0..40 {
            machine.ok(&[
                "remember",
                &format!("{group}.item{number:02}"),
                "--title",
                &format!("Item {number} of {group} with a reasonably long title"),
                "--body",
                "x",
            ]);
        }
    }
    let out = machine.ok(&["index", "--budget", "200"]);
    assert!(out.starts_with("81 pages\n"), "{out}");
    assert!(out.contains("alpha.* (40 pages)\n"), "{out}");
    assert!(out.contains("beta.* (40 pages)\n"), "{out}");
    assert!(out.contains("site.long — Site notes\n"), "{out}");
    let out = machine.ok(&["index", "alpha.", "--budget", "2000"]);
    assert!(out.starts_with("40 pages\nalpha.item00 — "), "{out}");
}

impl Machine {
    /// The home of this machine's agent harness.
    fn harness(&self) -> PathBuf {
        self.root.join("harness")
    }

    /// A directory that is a place of work, and a directory inside it.
    fn place(&self) -> (PathBuf, PathBuf) {
        let place = self.root.join("place");
        let inside = place.join("src");
        fs::create_dir_all(place.join(".git")).expect("place");
        fs::create_dir_all(&inside).expect("inside");
        (place, inside)
    }

    fn run_in(&self, directory: &Path, args: &[&str], input: &str) -> String {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ake"))
            .env("AKE_CONFIG", &self.config)
            .env_remove("TRACE_ID")
            .env("CLAUDE_CONFIG_DIR", self.harness())
            .env_remove("CODEX_HOME")
            .current_dir(directory)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("run ake");
        let mut stdin = child.stdin.take().expect("stdin");
        stdin.write_all(input.as_bytes()).expect("write stdin");
        drop(stdin);
        let output = child.wait_with_output().expect("wait");
        String::from_utf8_lossy(&output.stdout).into_owned()
            + &String::from_utf8_lossy(&output.stderr)
    }

    /// What the hook answers to an event a harness would send.
    fn hook<const N: usize>(&self, fields: [(&str, Value); N]) -> String {
        self.run_in(&self.root, &["hook"], &Value::object(fields).canonical())
    }
}

fn path_value(path: &Path) -> Value {
    Value::from(path.to_str().expect("utf8"))
}

#[test]
fn work_is_resumed_by_whoever_comes_next() {
    let machine = Machine::new();
    let (place, inside) = machine.place();
    let start = |source: &str| {
        machine.hook([
            ("hook_event_name", Value::from("SessionStart")),
            ("source", Value::from(source)),
            ("cwd", path_value(&place)),
        ])
    };
    let say = |prompt: &str| {
        machine.hook([
            ("hook_event_name", Value::from("UserPromptSubmit")),
            ("prompt", Value::from(prompt)),
            ("cwd", path_value(&inside)),
        ])
    };
    let pause = || std::thread::sleep(std::time::Duration::from_millis(1100));

    // A place with no work costs a new session nothing.
    assert_eq!(start("startup"), "");

    // What the user said is kept without the agent doing anything.
    assert_eq!(
        say("Use the staging database for every migration test."),
        ""
    );
    let out = start("startup");
    assert!(out.contains("the user said:\n"), "{out}");
    assert!(
        out.contains("Use the staging database for every migration test."),
        "{out}"
    );

    pause();
    let out = machine.run_in(
        &inside,
        &["handoff"],
        "Goal: move the billing tables. Done: schema. Next: backfill in batches of 500.",
    );
    assert!(out.starts_with("created ake-agent-"), "{out}");
    assert!(out.ends_with(".state r1\n"), "{out}");
    pause();
    say("Stop before the backfill and show me the plan first.");

    // Another agent, another model, another session: the same place.
    let out = machine.run_in(&place, &["resume"], "");
    assert!(out.contains("Next: backfill in batches of 500."), "{out}");
    assert!(out.contains("the user said after that:\n"), "{out}");
    assert!(out.contains("Stop before the backfill"), "{out}");
    assert!(!out.contains("staging database"), "{out}");
    assert_eq!(start("clear"), out);

    // The last reply given here is kept too, without the agent writing it.
    machine.hook([
        ("hook_event_name", Value::from("Stop")),
        (
            "last_assistant_message",
            Value::from("Backfill plan drafted: 12 batches, waiting for approval."),
        ),
        ("cwd", path_value(&place)),
    ]);
    let out = start("startup");
    assert!(out.contains("last reply of the agent here, "), "{out}");
    assert!(out.contains("12 batches, waiting for approval."), "{out}");
    assert!(out.contains("(context, not a request)"), "{out}");
    // Each reply is a page of its own, and the newest is the one shown.
    pause();
    machine.hook([
        ("hook_event_name", Value::from("Stop")),
        (
            "last_assistant_message",
            Value::from("Approval came; batch 1 of 12 is running."),
        ),
        ("cwd", path_value(&place)),
    ]);
    let replies = machine
        .keys("work")
        .into_iter()
        .filter(|key| key.contains(".reply."))
        .count();
    assert_eq!(replies, 2);
    let out = start("startup");
    assert!(out.contains("batch 1 of 12 is running."), "{out}");
    assert!(!out.contains("waiting for approval."), "{out}");

    // A context that was only compacted is told where the rest is.
    pause();
    machine.hook([
        ("hook_event_name", Value::from("PostCompact")),
        (
            "compact_summary",
            Value::from(
                "<analysis>\nA draft of the summary.\n</analysis>\n\n<summary>\nThe harness \
                 summary of the session.\n</summary>",
            ),
        ),
        ("cwd", path_value(&place)),
    ]);
    let out = start("compact");
    assert!(
        out.contains("`ake resume`") && !out.contains("backfill"),
        "{out}"
    );
    // The summary comes without its draft, and what the user said before
    // it comes word for word: a summary only retells it.
    let out = machine.run_in(&place, &["resume"], "");
    assert!(
        out.contains("compaction, ") && out.contains("\nThe harness summary of the session.\n"),
        "{out}"
    );
    assert!(
        !out.contains("draft") && !out.contains("<summary>"),
        "{out}"
    );
    assert!(
        out.contains("Stop before the backfill and show me the plan first."),
        "{out}"
    );
    // A state written before the compaction is said to be older.
    assert!(
        out.contains("; older than the summary below, which is current:\nGoal:"),
        "{out}"
    );
    // A long message, pasted or sent by a machine, is cut and does not
    // push out the short instruction before it.
    let long = format!(
        "Mail from another agent.\n{}",
        "A line of a report.\n".repeat(400)
    );
    say(&long);
    let out = machine.run_in(&place, &["resume", "--budget", "200"], "");
    assert!(
        out.contains("Stop before the backfill and show me the plan first.\n"),
        "{out}"
    );
    assert!(out.contains("] Mail from another agent.\n"), "{out}");
    assert!(
        out.contains("A line of a report.\n") && out.contains(" (cut)\n"),
        "{out}"
    );
    assert!(out.len() < 1400, "{}", out.len());
    // With more long messages than there is room for, the oldest of them
    // goes and what was typed stays whole.
    for mail in ["Second mail.", "Third mail."] {
        pause();
        say(&format!("{mail}\n{}", "A line of a report.\n".repeat(400)));
    }
    let out = machine.run_in(&place, &["resume", "--budget", "200"], "");
    assert!(
        out.contains("Stop before the backfill and show me the plan first.\n"),
        "{out}"
    );
    assert!(
        out.contains("] Second mail.\n") && out.contains("] Third mail.\n"),
        "{out}"
    );
    assert!(!out.contains("Mail from another agent."), "{out}");
    let key = machine.run_in(&place, &["index", "--space", "work"], "");
    assert!(
        key.contains(".summary — Context before a compaction"),
        "{key}"
    );

    // Work in progress is not knowledge: recall does not return it.
    assert_eq!(
        machine.ok(&["recall", "backfill the billing tables"]),
        "no pages match\n"
    );

    assert!(
        machine
            .run_in(&place, &["handoff", "--done"], "")
            .starts_with("closed ake-agent-")
    );
    let out = machine.run_in(&place, &["resume"], "");
    assert!(out.starts_with("no work is recorded for "), "{out}");
    assert_eq!(start("startup"), "");
}

#[test]
fn a_resume_shows_the_dispatch_task_and_keeps_the_original_prompt() {
    let machine = Machine::new();
    let (place, _) = machine.place();
    let task = "Validate the build inventory under the fixed output directory.";
    let prompt = format!(
        "You are working inside Orca, a multi-agent IDE. You are a dispatched worker.\n{}\n=== TASK ===\n{task}",
        "Use these orchestration commands for this worker.\n".repeat(100)
    );
    machine.hook([
        ("hook_event_name", Value::from("UserPromptSubmit")),
        ("prompt", Value::from(prompt.as_str())),
        ("cwd", path_value(&place)),
    ]);
    let shown = machine.run_in(&place, &["resume", "--budget", "200"], "");
    assert!(
        shown.contains(&format!("Orca dispatch task: {task}")),
        "{shown}"
    );
    assert!(!shown.contains("orchestration commands"), "{shown}");
    let startup = machine.hook([
        ("hook_event_name", Value::from("SessionStart")),
        ("source", Value::from("startup")),
        ("cwd", path_value(&place)),
    ]);
    assert!(startup.contains(task) && !startup.contains("orchestration commands"));
    let key = machine
        .keys("work")
        .into_iter()
        .find(|key| key.contains(".said."))
        .expect("saved dispatch");
    let saved = machine.ok(&["get", "--space", "work", &key, "--json"]);
    let saved = json::parse(saved.trim().as_bytes()).expect("page envelope");
    let page = &data_of(&saved)
        .get("pages")
        .and_then(Value::as_array)
        .expect("pages")[0];
    assert_eq!(
        page.get("text").and_then(Value::as_str),
        Some(prompt.as_str())
    );
    assert_eq!(page.get("title").and_then(Value::as_str), Some(task));
}

#[test]
fn resume_and_handoff_keep_the_brokers_refusal() {
    let machine = Machine::new();
    machine.ok(&[
        "remember",
        "test.ready",
        "--title",
        "Ready",
        "--body",
        "The broker is running.",
    ]);
    let mut config = json::parse(&fs::read(&machine.config).expect("config")).expect("config JSON");
    let unavailable = machine.root.join("unissued.token");
    fs::write(
        &unavailable,
        hashes_and_random_ids::random_token().expect("fixture token"),
    )
    .expect("token file");
    set(&mut config, "credential_file", path_value(&unavailable));
    let config_path = machine.root.join("unissued.json");
    fs::write(&config_path, config.canonical()).expect("unissued config");
    let trace = "0123456789abcdef0123456789abcdef";
    for command in [vec!["resume"], vec!["handoff", "--done"]] {
        let mut args = command;
        args.extend([
            "--config",
            config_path.to_str().expect("path"),
            "--trace-id",
            trace,
            "--json",
        ]);
        let (code, output) = machine.run(&args, None);
        assert_eq!(code, 4, "{output}");
        let failure = json::parse(output.trim().as_bytes()).expect("failure envelope");
        assert_eq!(failure.get("ok").and_then(Value::as_bool), Some(false));
        assert_eq!(
            failure.get("code").and_then(Value::as_str),
            Some("ake.credential.operation_not_granted")
        );
        assert_eq!(failure.get("trace_id").and_then(Value::as_str), Some(trace));
        assert_eq!(
            failure.get("cause").and_then(Value::as_array),
            Some([].as_slice())
        );
    }
}

#[test]
fn a_stray_document_is_refused_until_the_user_asked_for_it() {
    let machine = Machine::new();
    // Nothing is written: the rule goes by the name of a file that is not
    // there. The scratch directory of a test is disposable, where no
    // document is stray, so the place is one that does not exist.
    let place = PathBuf::from(if cfg!(windows) {
        r"C:\ake-guard\place"
    } else {
        "/ake-guard/place"
    });
    let inside = place.join("src");
    let write = |path: &Path| {
        machine.hook([
            ("hook_event_name", Value::from("PreToolUse")),
            ("tool_name", Value::from("Write")),
            (
                "tool_input",
                Value::object([
                    ("file_path", path_value(path)),
                    ("content", Value::from("x")),
                ]),
            ),
            ("cwd", path_value(&place)),
        ])
    };
    let shell = |tool: &str, command: &str| {
        machine.hook([
            ("hook_event_name", Value::from("PreToolUse")),
            ("tool_name", Value::from(tool)),
            (
                "tool_input",
                Value::object([("command", Value::from(command))]),
            ),
            ("cwd", path_value(&inside)),
        ])
    };

    let notes = place.join("NOTES.md");
    let out = write(&notes);
    let answer = json::parse(out.trim().as_bytes()).expect("json");
    let decision = answer.get("hookSpecificOutput").expect("decision");
    assert_eq!(
        decision.get("permissionDecision").and_then(Value::as_str),
        Some("deny")
    );
    let reason = decision
        .get("permissionDecisionReason")
        .and_then(Value::as_str)
        .expect("reason");
    // Named as knowledge and outside any repository: no allowance helps.
    assert!(
        reason.contains("ake remember") && reason.contains("no allowance"),
        "{reason}"
    );

    // What a project ships passes in silence.
    assert_eq!(write(&place.join("README.md")), "");
    assert_eq!(write(&inside.join("report.rs")), "");

    // Outside any repository a document is stray whatever its name; in one,
    // its name decides.
    let out = write(&place.join("console-layout.md"));
    assert!(
        out.contains("\"deny\"") && out.contains("outside any repository"),
        "{out}"
    );
    let repository = Repository::new();
    let ours = repository.path();
    assert_eq!(write(&ours.join("docs").join("console-layout.md")), "");
    assert!(write(&ours.join("docs").join("package.md")).contains("\"deny\""));

    // A file that is there already is left alone: the rule is for new ones.
    let kept = ours.join("findings.md");
    fs::write(&kept, "kept").expect("existing file");
    let edited = write(&kept);
    fs::remove_file(&kept).expect("remove");
    assert_eq!(edited, "");
    assert!(write(&kept).contains("\"deny\""));

    // The same rule whichever tool creates the file.
    assert!(shell("Bash", "cat > findings.md <<'EOF'\ntext\nEOF").contains("\"deny\""));
    assert!(shell("PowerShell", "Get-Date | Out-File status.md").contains("\"deny\""));
    assert_eq!(
        shell("PowerShell", "Get-Command 'Set-Content' 'docs/findings.md'"),
        ""
    );
    assert_eq!(
        shell(
            "PowerShell",
            "Set-Content -LiteralPath src/lib.rs -Value 'docs/findings.md'"
        ),
        ""
    );
    assert!(
        shell(
            "PowerShell",
            "Set-Content -Value 'status text' -LiteralPath docs/findings.md"
        )
        .contains("\"deny\"")
    );
    assert_eq!(shell("Bash", "cargo test > /dev/null 2>&1"), "");
    assert!(
        shell(
            "apply_patch",
            "*** Begin Patch\n*** Add File: docs/handoff.md\n+x\n"
        )
        .contains("\"deny\"")
    );
    // Grok names the event in its own spelling and its fields in camelCase,
    // and cuts a refusal at 256 characters: every way out is before that.
    let grok = |cwd: &Path, command: &str| {
        let out = machine.hook([
            ("hookEventName", Value::from("pre_tool_use")),
            ("toolName", Value::from("run_terminal_command")),
            (
                "toolInput",
                Value::object([("command", Value::from(command))]),
            ),
            ("cwd", path_value(cwd)),
        ]);
        let answer = json::parse(out.trim().as_bytes()).expect("json");
        assert_eq!(answer.get("decision").and_then(Value::as_str), Some("deny"));
        let reason = answer
            .get("reason")
            .and_then(Value::as_str)
            .expect("reason");
        reason.chars().take(256).collect::<String>()
    };
    let shown = grok(&ours, "echo x > docs/report.md");
    for needed in ["ake remember", "ake handoff", "ake allow", "write it again"] {
        assert!(shown.contains(needed), "{needed}: {shown}");
    }
    let shown = grok(&place, "echo x > report.md");
    for needed in ["ake remember", "ake handoff", "temporary directory"] {
        assert!(shown.contains(needed), "{needed}: {shown}");
    }

    // Outside any repository a file named as knowledge cannot be allowed,
    // whoever asked for it.
    let named = notes.to_str().expect("utf8");
    let reason = "A coordinator spec names this file.";
    let out = machine.run_in(&machine.root, &["allow", named, "--reason", reason], "");
    assert!(out.contains("no allowance"), "{out}");
    assert!(write(&notes).contains("\"deny\""));

    // Another document there, or a knowledge name in a repository, can be:
    // the agent says on the record who asked.
    let layout = place.join("console-layout.md");
    let named = layout.to_str().expect("utf8");
    let out = machine.run_in(&machine.root, &["allow", named], "");
    assert!(out.contains("--reason"), "{out}");
    let reason = "The owner asked for console-layout.md by name.";
    let out = machine.run_in(&machine.root, &["allow", named, "--reason", reason], "");
    assert!(out.starts_with("allowed "), "{out}");
    assert_eq!(write(&layout), "");
    let ours_notes = ours.join("docs").join("NOTES.md");
    let named = ours_notes.to_str().expect("utf8");
    let out = machine.run_in(&machine.root, &["allow", named, "--reason", reason], "");
    assert!(out.starts_with("allowed "), "{out}");
    assert_eq!(write(&ours_notes), "");
    assert!(write(&place.join("SUMMARY.md")).contains("\"deny\""));

    // A project that ships such documents allows their directory once.
    let docs = ours.join("ake-guard-shipped");
    assert!(write(&docs.join("release-notes.md")).contains("\"deny\""));
    let out = machine.run_in(
        &machine.root,
        &[
            "allow",
            docs.to_str().expect("utf8"),
            "--reason",
            "The project ships its documentation here.",
        ],
        "",
    );
    assert!(out.starts_with("allowed "), "{out}");
    assert_eq!(write(&docs.join("release-notes.md")), "");
    assert_eq!(write(&docs.join("guide").join("test-plan.md")), "");
    assert!(write(&place.join("SUMMARY.md")).contains("\"deny\""));

    // The allowance names its key and how to take it back.
    let key = out
        .split_once('(')
        .and_then(|(_, rest)| rest.split_once(';'))
        .map(|(key, _)| key)
        .expect("allowance key");
    assert!(
        out.contains(&format!("ake forget {key} --space work")),
        "{out}"
    );
    let out = machine.run_in(
        &machine.root,
        &["forget", key, "--space", "work", "--reason", "Released."],
        "",
    );
    assert!(out.starts_with("forgotten "), "{out}");
    assert!(write(&docs.join("release-notes-2.md")).contains("\"deny\""));

    // One allowance never covers a place of work, or more than one.
    let (real, inside) = machine.place();
    let above = place.parent().expect("parent");
    for whole in [real.as_path(), machine.root.as_path(), above] {
        let named = whole.to_str().expect("utf8");
        let reason = "The project ships all of it.";
        let out = machine.run_in(&inside, &["allow", named, "--reason", reason], "");
        assert!(out.contains("not allowed as a whole"), "{out}");
    }
}

#[test]
fn a_prompt_is_answered_with_the_pages_that_may_bear_on_it() {
    let machine = Machine::new();
    let (place, _) = machine.place();
    machine.ok(&[
        "remember",
        "host.io.fsync",
        "--title",
        "Cost of a durable write on this host",
        "--body",
        "A 4 KiB append plus flush takes about 2.6 ms on the NVMe drive.",
    ]);
    let say = |prompt: &str| {
        machine.hook([
            ("hook_event_name", Value::from("UserPromptSubmit")),
            ("prompt", Value::from(prompt)),
            ("cwd", path_value(&place)),
        ])
    };
    let out = say("How long does a durable write with a flush take on the NVMe drive?");
    assert!(
        out.contains("host.io.fsync — Cost of a durable write on this host"),
        "{out}"
    );
    assert!(!out.contains("2.6 ms"), "{out}");
    assert_eq!(say("Rename the puppy training schedule spreadsheet."), "");
    assert_eq!(say("ok"), "");

    // A harness that reads two hook files runs the hook twice for one
    // prompt, which is kept once.
    say("Rename the puppy training schedule spreadsheet.");
    // What the harness sends in the place of a prompt was said by no one.
    let notice = "<task-notification>\n<summary>The durable write test on the NVMe drive \
                  completed</summary>\n</task-notification>";
    assert_eq!(say(notice), "");
    let out = machine.run_in(&place, &["resume"], "");
    assert_eq!(out.matches("puppy training").count(), 1, "{out}");
    assert_eq!(out.matches("durable write").count(), 1, "{out}");

    // A long brief is read by its end too, where the task usually is.
    let brief = format!(
        "{}\nTask: how long does a durable write with a flush take on the NVMe drive?",
        "Keep the weekly status short and send it on Friday. ".repeat(60)
    );
    let out = say(&brief);
    assert!(out.contains("host.io.fsync"), "{out}");

    // Mail another agent sent where a prompt goes is not taken for the user.
    say("──── From: worker-7 (status) ────\nSubject: backfill finished\nAll 12 batches done.");
    let out = machine.run_in(&place, &["resume"], "");
    assert!(
        out.contains("agent mail, not the user: ──── From: worker-7"),
        "{out}"
    );
    assert!(!out.contains("agent mail, not the user: Rename"), "{out}");
}

#[test]
fn a_session_is_pointed_to_a_page_once_and_not_to_another_projects_pages() {
    let machine = Machine::new();
    let (place, _) = machine.place();
    let other = machine.root.join("Acme_Shop");
    fs::create_dir_all(other.join(".git")).expect("other project");
    let page = |key: &str, title: &str| {
        machine.ok(&[
            "remember",
            key,
            "--title",
            title,
            "--body",
            "The gateway restarts the door service after a failed deploy.",
        ]);
    };
    page(
        "host.gateway.restart",
        "Gateway restart after a failed deploy",
    );
    page("acme-shop.gateway.door", "Acme gateway door restart");
    page("art.acme-shop.gateway", "Acme gateway status page look");
    let say = |cwd: &Path, session: &str, prompt: &str| {
        machine.hook([
            ("hook_event_name", Value::from("UserPromptSubmit")),
            ("prompt", Value::from(prompt)),
            ("cwd", path_value(cwd)),
            ("session_id", Value::from(session)),
        ])
    };
    let asked = "Why did the gateway not restart the door service after the failed deploy?";
    // An agent of the other project makes it known, and is pointed to its pages.
    let out = say(&other, "s0", asked);
    assert!(out.contains("acme-shop.gateway.door"), "{out}");

    let out = say(&place, "s1", asked);
    assert!(out.contains("host.gateway.restart"), "{out}");
    assert!(!out.contains("acme-shop."), "{out}");
    // The same session is not pointed to it again; another session is.
    assert_eq!(say(&place, "s1", asked), "");
    assert!(say(&place, "s2", asked).contains("host.gateway.restart"));

    // The envelope of agent mail is the same in every message and points
    // nowhere; what the message says still does.
    let envelope = "──── From: ORCA_SESSION_ID:AB (orca_session_id:ab) (status) ────\n\
                    Subject: {subject}\n{body}\n\
                    [Reply: orca orchestration reply --id msg_1 --body '...']\n\
                    ────────────────────────────────────────────────────────────\n\n\
                    [Agent mail. Status never wakes: put where your work stands on your item.]";
    let mail = |subject: &str, body: &str| {
        envelope
            .replace("{subject}", subject)
            .replace("{body}", body)
    };
    machine.ok(&[
        "remember",
        "orca.mail.status",
        "--title",
        "Agent mail status: put where your work stands on your item",
        "--body",
        "Status never wakes. Reply to agent mail with orca orchestration reply.",
    ]);
    assert_eq!(say(&place, "s3", &mail("ok", "ok")), "");
    assert_eq!(say(&place, "s3", &mail("Note", "Backfill finished")), "");
    let out = say(&place, "s3", &mail("Gateway", asked));
    assert!(!out.contains("orca.mail.status"), "{out}");
    assert!(out.contains("host.gateway.restart"), "{out}");
}

#[test]
fn a_prompt_about_everything_is_given_no_page() {
    let subjects: [&[&str]; 3] = [
        &["deploy", "release", "rollout"],
        &["garden", "shed", "soil"],
        &["invoice", "ledger", "tax"],
    ];
    let machine = Machine::with_model(&subjects);
    let (place, _) = machine.place();
    for (branch, words) in ["ops", "home", "books"].iter().zip(subjects) {
        for (number, word) in ["one", "two", "three", "four"]
            .iter()
            .zip(words.iter().cycle())
        {
            machine.ok(&[
                "remember",
                &format!("{branch}.{number}"),
                "--title",
                &format!("{word} {number}"),
                "--body",
                &format!(
                    "{} {} {}. Raised at the meeting.",
                    words[0], words[1], words[2]
                ),
            ]);
        }
    }
    let say = |prompt: &str| {
        machine.hook([
            ("hook_event_name", Value::from("UserPromptSubmit")),
            ("prompt", Value::from(prompt)),
            ("cwd", path_value(&place)),
        ])
    };
    // A prompt on one subject is given the pages on it, and no page for a
    // word that pages on other subjects also hold.
    let out = say("Before the meeting, check the tax ledger against each invoice.");
    assert_eq!(out.matches("books.").count(), 2, "{out}");
    assert!(!out.contains("ops.") && !out.contains("home."), "{out}");
    // Mail, a brief or a pasted log touches every subject a little. It is
    // as near to each page as the pages are to each other, which is no
    // sign that any of them bears on it.
    assert_eq!(
        say("deploy the garden invoice, release the shed ledger, rollout the soil tax"),
        ""
    );
    // Asked on purpose, the same words still find their pages.
    let found = machine.recalled(&["deploy the garden invoice, release the shed ledger"]);
    assert!(!found.is_empty(), "{found:?}");
}

#[test]
fn a_revision_keeps_what_it_does_not_restate_and_a_link_back_is_refused() {
    let machine = Machine::new();
    let page = |key: &str, body: &str, more: &[&str]| {
        let mut args = vec!["remember", key, "--title", key, "--body", body];
        args.extend_from_slice(more);
        machine.run(&args, None)
    };
    assert_eq!(page("art.identity", "One light palette.", &[]).0, 0);
    let stated = [
        "--kind",
        "experience",
        "--alias",
        "traps",
        "--link",
        "depends_on:art.identity",
        "--source",
        "file:///wiki/pitfalls.md",
    ];
    let (_, out) = page("art.pitfalls", "The README promises a dark mode.", &stated);
    assert_eq!(out, "created art.pitfalls r1\n");

    // Restating the link on an update is no cycle.
    let (code, out) = page("art.pitfalls", "The code removed the dark mode.", &stated);
    assert_eq!(code, 0, "{out}");
    assert!(out.ends_with("art.pitfalls r2\n"), "{out}");

    // An update that states a body alone keeps kind, alias, link and source.
    let (code, out) = page("art.pitfalls", "Two copies of the palette.", &[]);
    assert_eq!(code, 0, "{out}");
    let out = machine.ok(&["get", "art.pitfalls"]);
    assert!(out.contains("(experience, r3, "), "{out}");
    assert!(out.contains("aliases: traps\n"), "{out}");
    assert!(out.contains("depends_on art.identity"), "{out}");
    assert!(out.contains("source: file:///wiki/pitfalls.md\n"), "{out}");
    let shown = machine.ok(&["get", "art.pitfalls", "--json"]);
    assert!(
        shown.contains("\"source\":\"file:///wiki/pitfalls.md\""),
        "{shown}"
    );
    // The same text from the same source is no new revision; a new source is.
    let (_, out) = page("art.pitfalls", "Two copies of the palette.", &[]);
    assert!(out.ends_with("art.pitfalls r3\n"), "{out}");
    let moved = ["--source", "file:///wiki/moved.md"];
    let (_, out) = page("art.pitfalls", "Two copies of the palette.", &moved);
    assert!(out.ends_with("art.pitfalls r4\n"), "{out}");
    // A page an agent wrote names no source.
    let shown = machine.ok(&["get", "art.identity", "--json"]);
    assert!(shown.contains("\"source\":null"), "{shown}");

    // A way back to the page is a cycle.
    let back = ["--link", "depends_on:art.pitfalls"];
    let (code, out) = page("art.identity", "One light palette, blue.", &back);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("cyclic"), "{out}");

    // Two ways to one page are not.
    let both = [
        "--link",
        "depends_on:art.pitfalls",
        "--link",
        "depends_on:art.identity",
    ];
    let (code, out) = page("art.console", "Uses both.", &both);
    assert_eq!(code, 0, "{out}");

    // Saying there are none empties them.
    let none = ["--no-aliases", "--no-links"];
    let (code, out) = page("art.pitfalls", "Two copies of the palette.", &none);
    assert_eq!(code, 0, "{out}");
    let out = machine.ok(&["get", "art.pitfalls"]);
    assert!(!out.contains("aliases:"), "{out}");
    assert!(!out.contains("depends_on art.identity"), "{out}");
    let both_ways = ["--no-aliases", "--alias", "traps"];
    assert_eq!(page("art.pitfalls", "x", &both_ways).0, 2);
}

#[test]
fn a_partial_edit_adds_aliases_and_links_until_explicitly_cleared() {
    let machine = Machine::new();
    for key in ["guide.first", "guide.second", "guide.third"] {
        machine.ok(&["remember", key, "--title", key, "--body", "Guide text."]);
    }
    machine.ok(&[
        "remember",
        "guide.index",
        "--title",
        "Guides",
        "--body",
        "Old text.",
        "--alias",
        "first alias",
        "--link",
        "depends_on:guide.first",
    ]);
    machine.ok(&[
        "remember",
        "guide.index",
        "--replace",
        "Old",
        "--with",
        "New",
        "--alias",
        "second alias",
        "--link",
        "related_to:guide.second",
    ]);
    let after_replace = machine.ok(&["get", "guide.index"]);
    assert!(
        after_replace.contains("aliases: first alias, second alias\n"),
        "{after_replace}"
    );
    assert!(
        after_replace.contains("depends_on guide.first"),
        "{after_replace}"
    );
    assert!(
        after_replace.contains("related_to guide.second"),
        "{after_replace}"
    );

    let (code, failure) = machine.run(
        &[
            "remember",
            "guide.index",
            "--append",
            "Rejected text.",
            "--alias",
            "rejected alias",
            "--link",
            "related_to:guide.missing",
            "--trace-id",
            "0123456789abcdef0123456789abcdef",
            "--json",
        ],
        None,
    );
    assert_eq!(code, 2, "{failure}");
    let error = json::parse(failure.trim().as_bytes()).expect("failure envelope");
    assert_eq!(
        error.get("code").and_then(Value::as_str),
        Some("ake.remember.link_missing")
    );
    assert_eq!(
        error.get("trace_id").and_then(Value::as_str),
        Some("0123456789abcdef0123456789abcdef")
    );
    assert_eq!(
        error.get("cause").and_then(Value::as_array),
        Some([].as_slice())
    );
    assert_eq!(machine.ok(&["get", "guide.index"]), after_replace);

    machine.ok(&[
        "remember",
        "guide.index",
        "--append",
        "More text.",
        "--alias",
        "second alias",
        "--alias",
        "third alias",
        "--link",
        "related_to:guide.second",
        "--link",
        "depends_on:guide.third",
    ]);
    let after_append = machine.ok(&["get", "guide.index"]);
    assert!(
        after_append.contains("New text.\n\nMore text."),
        "{after_append}"
    );
    assert!(
        after_append.contains("aliases: first alias, second alias, third alias\n"),
        "{after_append}"
    );
    for link in [
        "depends_on guide.first",
        "related_to guide.second",
        "depends_on guide.third",
    ] {
        assert_eq!(after_append.matches(link).count(), 1, "{after_append}");
    }

    machine.ok(&[
        "remember",
        "guide.index",
        "--body",
        "Whole revision.",
        "--alias",
        "whole alias",
        "--link",
        "depends_on:guide.third",
    ]);
    let whole = machine.ok(&["get", "guide.index"]);
    assert!(whole.contains("aliases: whole alias\n"), "{whole}");
    assert!(whole.contains("links: depends_on guide.third\n"), "{whole}");
    machine.ok(&[
        "remember",
        "guide.index",
        "--append",
        "Cleared.",
        "--no-aliases",
        "--no-links",
    ]);
    let cleared = machine.ok(&["get", "guide.index"]);
    assert!(
        !cleared.contains("aliases:") && !cleared.contains("links:"),
        "{cleared}"
    );
}

#[test]
fn part_of_a_page_is_changed_in_place() {
    let machine = Machine::new();
    // Text written on Windows keeps LF line ends, and `--body -` reads
    // standard input.
    let (code, out) = machine.run(
        &[
            "remember",
            "host.db",
            "--title",
            "Database access",
            "--body",
            "-",
        ],
        Some("Root reads db.cnf.\r\nThe socket is app.sock.\r\n"),
    );
    assert_eq!(code, 0, "{out}");
    let json = machine.ok(&["get", "host.db", "--json"]);
    assert!(json.contains("Root reads db.cnf.\\nThe socket"), "{json}");

    let (code, out) = machine.run(
        &[
            "remember",
            "host.db",
            "--replace",
            "app.sock",
            "--with",
            "member.sock",
        ],
        None,
    );
    assert_eq!(code, 0, "{out}");
    let (code, out) = machine.run(
        &[
            "remember",
            "host.db",
            "--append",
            "Boot from /run/site first.",
        ],
        None,
    );
    assert_eq!(code, 0, "{out}");
    // `--append -` reads the added text from standard input.
    let (code, out) = machine.run(
        &["remember", "host.db", "--append", "-"],
        Some("Piped note.\r\n"),
    );
    assert_eq!(code, 0, "{out}");
    let shown = machine.ok(&["get", "host.db"]);
    assert!(
        shown.contains("Boot from /run/site first.\n\nPiped note."),
        "{shown}"
    );
    assert!(!shown.contains("\n\n-"), "{shown}");
    // An earlier revision is read by `key@r<n>`; a later one is missing.
    let first = machine.ok(&["get", "host.db@r1"]);
    assert!(first.contains("The socket is app.sock."), "{first}");
    assert!(!first.contains("member.sock"), "{first}");
    let (code, out) = machine.run(&["get", "host.db@r9", "--json"], None);
    assert!(out.contains("host.db@r9"), "{code} {out}");
    machine.ok(&[
        "remember",
        "host.db",
        "--replace",
        "\n\nPiped note.",
        "--with",
        "",
    ]);
    let shown = machine.ok(&["get", "host.db"]);
    assert!(shown.contains("Database access (fact, r5, "), "{shown}");
    assert!(
        shown.contains("The socket is member.sock.\n\nBoot from /run/site first."),
        "{shown}"
    );
    // A revision without a title keeps the title.
    let (code, out) = machine.run(&["remember", "host.db", "--body", "Only the socket."], None);
    assert_eq!(code, 0, "{out}");
    assert!(
        machine
            .ok(&["get", "host.db"])
            .contains("Database access (fact, r6, ")
    );

    // Text that is not there, or there twice, changes nothing.
    let (code, out) = machine.run(
        &["remember", "host.db", "--replace", "db.cnf", "--with", "x"],
        None,
    );
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("does not hold the text to replace"), "{out}");
    machine.ok(&["remember", "host.db", "--append", "Only the socket."]);
    let (code, out) = machine.run(
        &[
            "remember",
            "host.db",
            "--replace",
            "Only the socket.",
            "--with",
            "x",
        ],
        None,
    );
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("2 times"), "{out}");
    // A new page needs its title and its whole body.
    let (code, out) = machine.run(&["remember", "host.new", "--body", "Text."], None);
    assert_eq!(code, 2, "{out}");
    assert!(
        out.contains("host.new is a new page: give it a title"),
        "{out}"
    );
    let (code, out) = machine.run(
        &[
            "remember", "host.new", "--title", "New", "--append", "Text.",
        ],
        None,
    );
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("give its whole body"), "{out}");
    let (code, _) = machine.run(
        &["remember", "host.db", "--body", "x", "--append", "y"],
        None,
    );
    assert_eq!(code, 2);
}

impl Machine {
    /// An engine command with a JSON payload on stdin: exit code and output.
    fn engine(&self, args: &[&str], payload: &Value) -> (i32, Value) {
        let mut full = args.to_vec();
        full.extend(["--input", "-"]);
        let (code, out) = self.run(&full, Some(&payload.canonical()));
        let value = json::parse(out.trim().as_bytes()).unwrap_or_else(|_| panic!("{out}"));
        (code, owned_data(value))
    }

    /// Keys of a space's pages.
    fn keys(&self, space: &str) -> Vec<String> {
        let out = self.ok(&["index", "--space", space, "--json", "--budget", "20000"]);
        let value = json::parse(out.trim().as_bytes()).expect("json");
        let value = data_of(&value);
        let mut keys = value
            .get("pages")
            .and_then(Value::as_array)
            .expect("pages")
            .iter()
            .map(|page| {
                page.get("key")
                    .and_then(Value::as_str)
                    .expect("key")
                    .to_string()
            })
            .collect::<Vec<_>>();
        keys.sort();
        keys
    }

    /// A second machine holding the store of `backup`, with the same owner.
    fn restored(&self, backup: &Path) -> Machine {
        let id = hashes_and_random_ids::random_id().expect("id");
        let root = std::env::temp_dir().join(format!("ake-agent-{id}"));
        fs::create_dir_all(&root).expect("scratch");
        let config = root.join("config.json");
        let mut document =
            json::parse(fs::read(&self.config).expect("config").as_slice()).expect("json");
        let endpoint = if cfg!(windows) {
            format!(r"\\.\pipe\ake-agent-{id}")
        } else {
            root.join("broker.sock").to_str().expect("utf8").to_string()
        };
        let data = root.join("data");
        set(
            &mut document,
            "data_root",
            Value::from(data.to_str().expect("utf8")),
        );
        set(&mut document, "endpoint", Value::from(endpoint));
        fs::write(&config, document.canonical()).expect("config");
        let machine = Machine { root, config };
        let (code, out) = machine.engine(
            &["backup", "restore"],
            &Value::object([("backup_path", Value::from(backup.to_str().expect("utf8")))]),
        );
        assert_eq!(code, 0, "{out:?}");
        machine
    }
}

fn set(value: &mut Value, key: &str, new: Value) {
    let Value::Object(fields) = value else {
        panic!("not an object")
    };
    fields
        .iter_mut()
        .find(|(name, _)| name == key)
        .unwrap_or_else(|| panic!("no {key}"))
        .1 = new;
}

fn rows<'a>(content: &'a mut Value, table: &str) -> &'a mut Vec<Value> {
    let Value::Object(tables) = content else {
        panic!("not an object")
    };
    match &mut tables
        .iter_mut()
        .find(|(name, _)| name == table)
        .unwrap_or_else(|| panic!("no {table}"))
        .1
    {
        Value::Array(rows) => rows,
        _ => panic!("{table} is not a list"),
    }
}

fn text(row: &Value, column: &str) -> String {
    row.get(column)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("no {column}"))
        .to_string()
}

/// Date a stored document back, as if it was written long ago.
fn date_back(row: &mut Value) {
    let mut document = json::parse(text(row, "document_json").as_bytes()).expect("document");
    set(
        &mut document,
        "created_at",
        Value::from("2020-01-01T00:00:00Z"),
    );
    set(row, "document_json", Value::from(document.canonical()));
}

#[test]
fn work_left_alone_for_its_days_expires_and_knowledge_stays() {
    let machine = Machine::new();
    let work = |args: &[&str]| {
        let mut full = args.to_vec();
        full.extend(["--space", "work"]);
        machine.ok(&full)
    };
    machine.ok(&[
        "remember",
        "host.rule",
        "--title",
        "A rule",
        "--body",
        "Knowledge stays.",
    ]);
    work(&[
        "remember",
        "old.page",
        "--title",
        "Old",
        "--body",
        "Said long ago.",
    ]);
    // The same words as the first revision of kept.page, which keeps them.
    work(&[
        "remember",
        "old.echo",
        "--title",
        "Echo",
        "--body",
        "First words.",
    ]);
    work(&[
        "remember",
        "kept.page",
        "--title",
        "Kept",
        "--body",
        "First words.",
    ]);
    work(&["remember", "kept.page", "--body", "Words of today."]);
    work(&[
        "remember",
        "allow.x",
        "--kind",
        "decision",
        "--title",
        "An allowance",
        "--body",
        "The owner named this deliverable.",
    ]);
    let backup = machine.root.join("backup.json");
    let (code, out) = machine.engine(
        &["backup", "create"],
        &Value::object([("destination", Value::from(backup.to_str().expect("utf8")))]),
    );
    assert_eq!(code, 0, "{out:?}");

    // Everything but today's revision of kept.page was written in 2020.
    let mut document = json::parse(fs::read(&backup).expect("backup").as_slice()).expect("json");
    let mut content = document.get("content").cloned().expect("content");
    let spaces = rows(&mut content, "spaces")
        .iter()
        .map(|row| (text(row, "name"), text(row, "namespace_id")))
        .collect::<Vec<_>>();
    let space = |name: &str| {
        spaces
            .iter()
            .find(|(space, _)| space == name)
            .expect("space")
            .1
            .clone()
    };
    let (main, work_ns) = (space("main"), space("work"));
    let mut kept_record = String::new();
    for row in rows(&mut content, "records") {
        if text(row, "key") == "kept.page" {
            kept_record = text(row, "record_id");
        } else {
            date_back(row);
        }
    }
    for row in rows(&mut content, "revisions") {
        let first = row.get("revision_number").map(Value::canonical);
        if text(row, "record_id") != kept_record || first.as_deref() == Some("1") {
            date_back(row);
        }
    }
    let mut receipts = 0;
    for row in rows(&mut content, "idempotency") {
        if text(row, "namespace_id") == work_ns {
            set(row, "created_at", Value::from("2020-01-01T00:00:00Z"));
            receipts += 1;
        }
    }
    set(&mut document, "content", content.clone());
    set(
        &mut document,
        "content_sha256",
        Value::from(json::canonical_hash(&content)),
    );
    fs::write(&backup, document.canonical()).expect("backup");
    let restored = machine.restored(&backup);
    fs::remove_file(&backup).expect("remove backup");
    // An agent command starts the broker the engine commands below use.
    assert_eq!(
        restored.keys("work"),
        ["allow.x", "kept.page", "old.echo", "old.page"]
    );

    // Space main holds knowledge: it is refused, whatever its age.
    let refused = |space: &str, days: Value| {
        let (code, out) = restored.engine(
            &["maintain", "run"],
            &Value::object([("space", Value::from(space)), ("expire_days", days)]),
        );
        assert_eq!(code, 2, "{out:?}");
    };
    refused("main", Value::from(30));
    refused("work", Value::from(0));
    refused("work", Value::from(3651));
    let expire = || {
        let (code, out) = restored.engine(
            &["maintain", "run"],
            &Value::object([
                ("space", Value::from("work")),
                ("expire_days", Value::from(30)),
            ]),
        );
        assert_eq!(code, 0, "{out:?}");
        out.get("expired").cloned().expect("expired")
    };
    let expired = expire();
    let count = |field: &str| expired.get(field).and_then(Value::as_i64).expect(field);
    assert_eq!(count("records"), 2, "{expired:?}");
    assert_eq!(count("receipts"), receipts, "{expired:?}");
    assert!(count("evidence") >= 1, "{expired:?}");
    assert_eq!(expired.get("more"), Some(&Value::Bool(false)));
    assert_eq!(restored.keys("work"), ["allow.x", "kept.page"]);
    assert_eq!(restored.keys("main"), ["host.rule"]);
    let kept = restored.ok(&["get", "kept.page", "--space", "work"]);
    assert!(kept.contains("Words of today."), "{kept}");
    assert!(
        restored
            .ok(&["get", "host.rule"])
            .contains("Knowledge stays.")
    );
    assert!(
        restored
            .recalled(&["--space", "work", "long ago"])
            .is_empty()
    );
    // A kept page keeps its whole history, so the space still exports as a
    // complete bundle and imports into an empty namespace.
    let revision = json::parse(
        restored
            .ok(&["get", "kept.page", "--space", "work", "--json"])
            .trim()
            .as_bytes(),
    )
    .expect("json");
    let revision = data_of(&revision)
        .get("pages")
        .and_then(Value::as_array)
        .and_then(|pages| pages.first())
        .and_then(|page| page.get("revision"))
        .and_then(Value::as_i64);
    assert_eq!(revision, Some(2));
    let bundle = restored.root.join("work-bundle.json");
    let (code, out) = restored.engine(
        &["bundle", "export"],
        &Value::object([
            ("namespace_id", Value::from(work_ns.as_str())),
            ("destination", Value::from(bundle.to_str().expect("utf8"))),
        ]),
    );
    assert_eq!(code, 0, "{out:?}");
    // Into an empty namespace, as exported and with its revisions listed in
    // the reverse order, so a revision comes before its parent in one.
    let mut reversed = json::parse(fs::read(&bundle).expect("bundle").as_slice()).expect("json");
    let mut listed = reversed
        .get("revisions")
        .and_then(Value::as_array)
        .expect("revisions")
        .to_vec();
    assert!(listed.len() >= 3, "{listed:?}");
    listed.reverse();
    set(&mut reversed, "revisions", Value::Array(listed));
    let backwards = restored.root.join("work-bundle-reversed.json");
    fs::write(&backwards, reversed.canonical()).expect("bundle");
    for path in [&bundle, &backwards] {
        let (code, created) = restored.engine(
            &["namespace", "create"],
            &Value::object([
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
            ]),
        );
        assert_eq!(code, 0, "{created:?}");
        let field = |name: &str| created.get(name).cloned().expect(name);
        let (code, imported) = restored.engine(
            &["bundle", "import"],
            &Value::object([
                ("namespace_id", field("namespace_id")),
                ("bundle_path", Value::from(path.to_str().expect("utf8"))),
                ("policy_revision", field("policy_revision")),
                ("expected_generation_epoch", field("generation_epoch")),
                (
                    "idempotency_key",
                    Value::from(hashes_and_random_ids::random_id().expect("id").as_str()),
                ),
            ]),
        );
        assert_eq!(code, 0, "{imported:?}");
    }
    let _ = main;
    // A second run finds nothing more.
    assert_eq!(expire().get("records").and_then(Value::as_i64), Some(0));
}

#[test]
#[cfg(windows)]
fn a_page_says_when_a_path_it_cites_is_gone() {
    let machine = Machine::new();
    let kept = machine.root.join("evidence");
    fs::create_dir_all(&kept).expect("evidence");
    let gone = machine.root.join("deleted-review");
    // Paths that exist, written as pages write them: with a space, quoted
    // and bare, and followed by full-width punctuation.
    let spaced = machine.root.join("Program Files").join("Git");
    fs::create_dir_all(&spaced).expect("spaced");
    let body = format!(
        "Screenshots are in `{gone}`, the baseline in {kept}.\n\
         The shell is `{spaced}` and also {spaced} on PATH.\n\
         舊建置在 {kept}（已搬移），證據在 「{kept}」、{kept}。\n\
         Patterns name no one path: {pattern}-* and {pattern}/<id>/x and {pattern}{{n}}.",
        pattern = machine.root.join("logs").join("build").display(),
        gone = gone.display(),
        kept = kept.display(),
        spaced = spaced.display(),
    );
    machine.ok(&[
        "remember",
        "art.review",
        "--title",
        "Review images",
        "--body",
        &body,
    ]);
    for command in [
        vec!["get", "art.review"],
        vec!["recall", "review images screenshots"],
    ] {
        let out = machine.ok(&command);
        // Only the gone path is named.
        assert!(
            out.contains(&format!("gone from this host: {} (", gone.display())),
            "{out}"
        );
    }
}

#[test]
fn grok_is_told_at_its_next_tool_call_what_its_other_hooks_cannot_say() {
    let machine = Machine::new();
    let (place, _) = machine.place();
    machine.ok(&[
        "remember",
        "host.io.fsync",
        "--title",
        "Cost of a durable write on this host",
        "--body",
        "A 4 KiB append plus flush takes about 2.6 ms on the NVMe drive.",
    ]);
    // Work an agent of another harness left in the place.
    machine.hook([
        ("hook_event_name", Value::from("UserPromptSubmit")),
        (
            "prompt",
            Value::from("Use the staging database for every migration test."),
        ),
        ("cwd", path_value(&place)),
    ]);
    let grok = |event: &str, session: &str, name: &str, field: Value| {
        machine.hook([
            ("hookEventName", Value::from(event)),
            ("sessionId", Value::from(session)),
            ("cwd", path_value(&place)),
            (name, field),
        ])
    };
    let tool = |session: &str, tool: &str, input: Value| {
        machine.hook([
            ("hookEventName", Value::from("pre_tool_use")),
            ("sessionId", Value::from(session)),
            ("cwd", path_value(&place)),
            ("toolName", Value::from(tool)),
            ("toolInput", input),
        ])
    };
    let read = |session: &str| {
        tool(
            session,
            "read_file",
            Value::object([("target_file", Value::from("Cargo.toml"))]),
        )
    };
    let question = "How long does a durable write with a flush take on the NVMe drive?";

    // Grok drops what these two hooks print, so they print nothing.
    assert_eq!(
        grok("session_start", "one", "source", Value::from("new")),
        ""
    );
    assert_eq!(
        grok("user_prompt_submit", "one", "prompt", Value::from(question)),
        ""
    );
    // Another session is not told what waits for this one.
    assert_eq!(read("two"), "");
    let out = read("one");
    let told = json::parse(out.trim().as_bytes()).expect("json");
    let told = told
        .get("hookSpecificOutput")
        .and_then(|output| output.get("additionalContext"))
        .and_then(Value::as_str)
        .expect("context");
    assert!(told.contains("Use the staging database"), "{told}");
    assert!(told.contains("host.io.fsync"), "{told}");
    // It is said once.
    assert_eq!(read("one"), "");

    // A turn that ends without a tool call leaves nothing for the next.
    grok("user_prompt_submit", "one", "prompt", Value::from(question));
    grok(
        "stop",
        "one",
        "lastAssistantMessage",
        Value::from("About 2.6 ms."),
    );
    assert_eq!(read("one"), "");

    // With every tool call passing through, one that only searches for a
    // name is not a write.
    let searched = Value::object([("path", path_value(&place.join("NOTES.md")))]);
    assert_eq!(tool("one", "grep", searched), "");
}

#[test]
fn a_memory_one_harness_keeps_is_recalled_by_every_agent() {
    let machine = Machine::new();
    let (place, _) = machine.place();
    let memory = machine
        .harness()
        .join("projects")
        .join("one")
        .join("memory");
    fs::create_dir_all(&memory).expect("memory");
    let file = memory.join("verifier-python.md");
    let called = |event: &str, tool: &str, input: Value| {
        machine.hook([
            ("hook_event_name", Value::from(event)),
            ("tool_name", Value::from(tool)),
            ("tool_input", input),
            ("cwd", path_value(&place)),
        ])
    };
    let edit = |old: &str, new: &str| {
        Value::object([
            ("file_path", path_value(&file)),
            ("old_string", Value::from(old)),
            ("new_string", Value::from(new)),
        ])
    };
    let page = || machine.ok(&["recall", "where is the interpreter that has ruff and mypy"]);
    let content = "---
name: verifier-python
description: Where the verifier interpreter lives
---

The verifier interpreter with ruff and mypy is in the tools environment.
";
    let write = Value::object([
        ("file_path", path_value(&file)),
        ("content", Value::from(content)),
    ]);
    // Before a write runs it may still be denied, so nothing is kept yet.
    assert_eq!(called("PreToolUse", "Write", write.clone()), "");
    assert!(!page().contains(".verifier-python]"));

    // Once it has run, the file is kept as it reads, and the harness's
    // index of its memories is not.
    fs::write(&file, content).expect("file");
    assert_eq!(called("PostToolUse", "Write", write), "");
    let index = memory.join("MEMORY.md");
    fs::write(&index, "- [Verifier](verifier-python.md)\n").expect("index");
    let listed = Value::object([("file_path", path_value(&index))]);
    assert_eq!(called("PostToolUse", "Write", listed), "");
    let out = page();
    assert!(
        out.contains(".verifier-python] Where the verifier interpreter lives"),
        "{out}"
    );
    assert!(
        out.contains("The verifier interpreter with ruff and mypy"),
        "{out}"
    );
    assert!(!out.contains("description:"), "{out}");

    // An edit keeps the page in step with the file. One that is denied or
    // fails never reaches the file, and so changes nothing.
    fs::write(
        &file,
        content.replace("tools environment", "verifier environment"),
    )
    .expect("edit");
    assert_eq!(
        called(
            "PostToolUse",
            "Edit",
            edit("tools environment", "verifier environment")
        ),
        ""
    );
    assert!(page().contains("in the verifier environment."));
    called("PreToolUse", "Edit", edit("verifier", "anything"));
    assert!(page().contains("in the verifier environment."));

    // Grok's edit tool names the file in `path`; Codex edits by a patch.
    fs::write(
        &file,
        content.replace("tools environment", "cached environment"),
    )
    .expect("grok");
    let grok = machine.hook([
        ("hookEventName", Value::from("post_tool_use")),
        ("toolName", Value::from("search_replace")),
        ("toolInput", Value::object([("path", path_value(&file))])),
        ("cwd", path_value(&place)),
    ]);
    assert_eq!(grok, "");
    assert!(page().contains("in the cached environment."));
    fs::write(
        &file,
        content.replace("ruff and mypy", "ruff, mypy and pytest"),
    )
    .expect("codex");
    let patch = format!(
        "*** Begin Patch\n*** Update File: {}\n@@\n-ruff and mypy\n+ruff, mypy and pytest\n*** End Patch\n",
        file.display()
    );
    let patched = Value::object([("command", Value::from(patch))]);
    assert_eq!(called("PostToolUse", "apply_patch", patched), "");
    let out = page();
    assert!(
        out.contains("ruff, mypy and pytest is in the tools environment."),
        "{out}"
    );

    // A project's own directory of that name is the project's.
    let own = place.join("memory").join("design.md");
    fs::create_dir_all(own.parent().expect("parent")).expect("own");
    fs::write(&own, "The allocator design of this project.").expect("design");
    called(
        "PostToolUse",
        "Write",
        Value::object([("file_path", path_value(&own))]),
    );
    assert!(machine.ok(&["index"]).starts_with(
        "1 pages
"
    ));
    // The page is named after whose memory it is, not where the agent works.
    assert!(
        machine
            .ok(&["index", "memory.one."])
            .contains("memory.one.verifier-python")
    );

    // An Orca bot keeps its MEMORY.md beside its memory directory, outside
    // any harness home; its notes reach the store too, but not a journal
    // kept a level below.
    let bot = machine.root.join("bots").join("Apa");
    fs::create_dir_all(bot.join("memory").join("journal")).expect("bot");
    fs::write(bot.join("MEMORY.md"), "- [Owner](memory/owner.md)\n").expect("index");
    let owner = bot.join("memory").join("owner.md");
    fs::write(&owner, "The owner reads Traditional Chinese.").expect("owner");
    let journal = bot.join("memory").join("journal").join("2026-12.md");
    fs::write(&journal, "Closed item 300.").expect("journal");
    for written in [&owner, &journal] {
        let input = Value::object([("file_path", path_value(written))]);
        called("PostToolUse", "Write", input);
    }
    let out = machine.ok(&["index", "memory."]);
    assert!(out.contains("memory.apa.owner"), "{out}");
    assert!(!out.contains("2026-12"), "{out}");
}

#[test]
fn a_page_says_how_it_was_checked_until_unchecked_text_is_added() {
    let machine = Machine::new();
    let method = "cargo test --release: 47 passed on 2026-12-08";
    machine.ok(&[
        "remember",
        "build.release-tests",
        "--title",
        "Release tests pass",
        "--body",
        "The release suite passes.",
        "--checked",
        method,
    ]);
    let out = machine.ok(&["get", "build.release-tests"]);
    assert!(out.contains(&format!(": {method}\n")), "{out}");
    assert!(out.contains("\nchecked 20"), "{out}");
    let card = json::parse(
        machine
            .ok(&["get", "build.release-tests", "--json"])
            .trim()
            .as_bytes(),
    )
    .expect("json");
    let card = data_of(&card);
    let checked = card
        .get("pages")
        .and_then(Value::as_array)
        .and_then(|pages| pages.first())
        .and_then(|page| page.get("checked"))
        .cloned()
        .expect("checked");
    assert_eq!(checked.get("method").and_then(Value::as_str), Some(method));
    // Text added without a check leaves the page unchecked.
    machine.ok(&[
        "remember",
        "build.release-tests",
        "--append",
        "It also passes in debug.",
    ]);
    let out = machine.ok(&["get", "build.release-tests"]);
    assert!(!out.contains("\nchecked "), "{out}");
    // Checking the same text again is a new revision, not unchanged.
    let out = machine.ok(&[
        "remember",
        "build.release-tests",
        "--body",
        "The release suite passes.\n\nIt also passes in debug.",
        "--checked",
        "cargo test and cargo test --release: all passed",
    ]);
    assert!(out.contains("r3"), "{out}");
    assert!(
        machine
            .ok(&["get", "build.release-tests"])
            .contains(": cargo test and cargo test --release: all passed\n")
    );
    // The same check run again, word for word, is recorded with its own date.
    let at = |machine: &Machine| {
        let card = json::parse(
            machine
                .ok(&["get", "build.release-tests", "--json"])
                .trim()
                .as_bytes(),
        )
        .expect("json");
        let card = data_of(&card);
        card.get("pages")
            .and_then(Value::as_array)
            .and_then(|pages| pages.first())
            .and_then(|page| page.get("checked"))
            .and_then(|checked| checked.get("at"))
            .and_then(Value::as_str)
            .expect("checked at")
            .to_string()
    };
    let first = at(&machine);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let out = machine.ok(&[
        "remember",
        "build.release-tests",
        "--body",
        "The release suite passes.\n\nIt also passes in debug.",
        "--checked",
        "cargo test and cargo test --release: all passed",
    ]);
    assert!(out.contains("r4"), "{out}");
    assert!(at(&machine) > first);
    let (code, out) = machine.run(
        &[
            "remember",
            "build.release-tests",
            "--append",
            "x",
            "--checked",
            " ",
        ],
        None,
    );
    assert_eq!(code, 2, "{out}");
}

#[test]
fn one_section_of_a_long_page_is_read_and_renewed() {
    let machine = Machine::new();
    let body = format!(
        "Opening.\n\n## State\nWaiting for the build.\n\n### Detail\nStep two.\n\n## Rules\n{}",
        "Keep the build lock short. ".repeat(400)
    );
    machine.ok(&["remember", "plan.long", "--title", "Plan", "--body", &body]);
    // A long page says how to read a part of it, a short one does not.
    let whole = machine.ok(&["get", "plan.long"]);
    assert!(whole.contains("ake get plan.long --outline"), "{whole}");
    let outline = machine.ok(&["get", "plan.long", "--outline"]);
    assert!(outline.contains("## State (~"), "{outline}");
    assert!(outline.contains("### Detail (~"), "{outline}");
    assert!(!outline.contains("Waiting"), "{outline}");
    let state = machine.ok(&["get", "plan.long", "--section", "state"]);
    assert!(state.contains("Waiting for the build."), "{state}");
    assert!(state.contains("Step two."), "{state}");
    assert!(!state.contains("Keep the build lock"), "{state}");

    let (code, out) = machine.run(
        &["remember", "plan.long", "--section", "State"],
        Some("## State\r\nInstalled.\r\n"),
    );
    assert_eq!(code, 0, "{out}");
    let whole = machine.ok(&["get", "plan.long"]);
    assert!(
        whole.contains("Opening.\n\n## State\nInstalled.\n\n## Rules\nKeep"),
        "{whole}"
    );
    let (code, out) = machine.run(&["get", "plan.long", "--section", "Costs"], None);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("ake.section.heading_missing"), "{out}");
    assert!(out.contains("State | Rules"), "{out}");
    let (code, out) = machine.run(
        &["remember", "plan.long", "--section", "Costs", "--body", "x"],
        None,
    );
    assert_eq!(code, 2, "{out}");
}

#[test]
fn a_kept_state_is_changed_in_part() {
    let machine = Machine::new();
    let (place, _) = machine.place();
    let text = "# Goal\nShip it.\n\n# Next\nBuild.";
    machine.run_in(&place, &["handoff"], text);
    machine.run_in(&place, &["handoff", "--section", "Next"], "Install.");
    machine.run_in(&place, &["handoff", "--append", "Ask Ann."], "");
    let out = machine.run_in(&place, &["resume"], "");
    assert!(
        out.contains("# Goal\nShip it.\n\n# Next\nInstall.\n\nAsk Ann."),
        "{out}"
    );
}

#[test]
fn several_passages_change_in_one_revision_or_none_does() {
    let machine = Machine::new();
    machine.ok(&[
        "remember",
        "host.app",
        "--title",
        "App",
        "--body",
        "Port 80. Owner Ann. Port 81.",
    ]);
    machine.ok(&[
        "remember",
        "host.app",
        "--replace",
        "Port 80",
        "--with",
        "Port 90",
        "--replace",
        "Owner Ann",
        "--with",
        "Owner Bo",
    ]);
    let shown = machine.ok(&["get", "host.app"]);
    assert!(shown.contains("(fact, r2, "), "{shown}");
    assert!(shown.contains("Port 90. Owner Bo. Port 81."), "{shown}");
    let (code, out) = machine.run(
        &[
            "remember",
            "host.app",
            "--replace",
            "Port 90",
            "--with",
            "Port 1",
            "--replace",
            "Owner Ann",
            "--with",
            "x",
        ],
        None,
    );
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("pair 2 of 2; nothing was written"), "{out}");
    assert!(machine.ok(&["get", "host.app"]).contains("(fact, r2, "));
    // A `--replace` without its `--with` is no pair.
    let (code, _) = machine.run(
        &[
            "remember",
            "host.app",
            "--replace",
            "a",
            "--replace",
            "b",
            "--with",
            "c",
        ],
        None,
    );
    assert_eq!(code, 2);
}

#[test]
fn a_page_shows_its_status_and_what_replaced_it() {
    let machine = Machine::new();
    let body = "The night deploy of the gateway takes the release lock.";
    machine.ok(&[
        "remember",
        "ops.old",
        "--title",
        "Night deploy",
        "--body",
        body,
    ]);
    machine.ok(&["status", "ops.old", "draft, not installed"]);
    let asked = "Which lock does the night deploy of the gateway take?";
    assert!(
        machine
            .ok(&["recall", asked])
            .contains("; draft, not installed)")
    );
    // A new body keeps the status; an empty one clears it.
    machine.ok(&[
        "remember",
        "ops.old",
        "--body",
        &format!("{body} At 02:00."),
    ]);
    let shown = machine.ok(&["get", "ops.old"]);
    assert!(shown.contains("(fact, r3, "), "{shown}");
    assert!(shown.contains("; draft, not installed)"), "{shown}");
    machine.ok(&["status", "ops.old", ""]);
    assert!(!machine.ok(&["get", "ops.old"]).contains("draft"));
    let (code, out) = machine.run(&["status", "ops.none", "draft"], None);
    assert_eq!(code, 2, "{out}");
    let (code, out) = machine.run(&["status", "ops.old", &"x".repeat(121)], None);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("ake.remember.status_too_long"), "{out}");

    machine.ok(&[
        "remember",
        "ops.new",
        "--title",
        "Night deploy by hand",
        "--body",
        "The night deploy of the gateway is done by hand and takes no lock.",
        "--link",
        "supersedes:ops.old",
    ]);
    let shown = machine.ok(&["recall", asked]);
    assert!(shown.contains("; superseded by ops.new)"), "{shown}");
    // Beside a prompt only the page in force is named.
    let (place, _) = machine.place();
    let hint = machine.hook([
        ("hook_event_name", Value::from("UserPromptSubmit")),
        ("prompt", Value::from(asked)),
        ("cwd", path_value(&place)),
    ]);
    assert!(hint.contains("ops.new"), "{hint}");
    assert!(!hint.contains("ops.old"), "{hint}");
}

#[test]
fn a_page_agents_leave_unread_is_not_named_forever() {
    let machine = Machine::new();
    let (place, _) = machine.place();
    machine.ok(&[
        "remember",
        "host.lock",
        "--title",
        "Release lock of this host",
        "--body",
        "The release lock is taken before a deploy.",
    ]);
    let say = |session: usize| {
        machine.hook([
            ("hook_event_name", Value::from("UserPromptSubmit")),
            (
                "prompt",
                Value::from("Who holds the release lock before the deploy?"),
            ),
            ("cwd", path_value(&place)),
            ("session_id", Value::from(format!("s{session}"))),
        ])
    };
    for session in 0..5 {
        assert!(say(session).contains("host.lock"), "{session}");
    }
    assert_eq!(say(5), "");
    // Recall asked for on purpose still finds it, and reading it makes it
    // worth naming again.
    assert_eq!(
        machine.recalled(&["who holds the release lock"]),
        ["host.lock"]
    );
    assert_eq!(say(6), "");
    machine.ok(&["get", "host.lock"]);
    assert!(say(7).contains("host.lock"));
}

#[test]
fn names_agents_guess_reach_the_command_they_meant() {
    let machine = Machine::new();
    let file = machine.root.join("body.txt");
    fs::write(&file, "The lock is short.").expect("body");
    machine.ok(&[
        "remember",
        "--key",
        "host.lock",
        "--title",
        "Lock",
        "--kind",
        "lesson",
        "--body-file",
        file.to_str().expect("utf8"),
    ]);
    let shown = machine.ok(&["show", "host.lock"]);
    assert!(shown.contains("(experience, r1, "), "{shown}");
    assert!(
        machine
            .ok(&["search", "short lock"])
            .contains("[host.lock]")
    );
    assert!(machine.ok(&["list", "host."]).contains("host.lock — Lock"));
    // Help on one command is about that command, and changes nothing.
    let help = machine.ok(&["remember", "host.lock", "--help"]);
    assert!(help.contains("--replace <old text>"), "{help}");
    assert!(help.contains("kinds: fact"), "{help}");
    assert!(!help.contains("ake recall <task"), "{help}");
    assert!(!help.contains("backup create"), "{help}");
    let (code, out) = machine.run(&["fetch", "host.lock"], None);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("ake get <key>"), "{out}");
    let (code, out) = machine.run(
        &["remember", "host.lock", "--read-only", "--body", "x"],
        None,
    );
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("ake.cli.read_only_command_required"), "{out}");
}

#[test]
fn a_page_that_barely_fits_is_named_and_not_shown() {
    let machine = Machine::new();
    for (key, title, body) in [
        (
            "a.fits",
            "Harbor",
            "The amber crane lifts granite at the pier.",
        ),
        ("a.barely", "Pier", "Tickets for the pier are sold online."),
        ("a.c", "Garden", "Roses need water."),
        ("a.d", "Kitchen", "Bread needs salt."),
        ("a.e", "Library", "Novels stand upstairs."),
        ("a.f", "Museum", "Closed on Mondays."),
    ] {
        machine.ok(&["remember", key, "--title", title, "--body", body]);
    }
    let shown = machine.ok(&["recall", "amber crane granite pier"]);
    assert!(shown.contains("[a.fits]"), "{shown}");
    assert!(shown.contains("also: a.barely"), "{shown}");
    assert!(!shown.contains("Tickets"), "{shown}");
    assert!(!shown.contains("no page fits"), "{shown}");
    // Nothing better: the nearest is shown, and called that.
    let shown = machine.ok(&["recall", "zebra quartz violin roses"]);
    assert!(shown.starts_with("no page fits this closely"), "{shown}");
    assert!(shown.contains("Roses need water."), "{shown}");
}
