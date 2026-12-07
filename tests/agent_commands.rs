//! The agent commands end to end: the CLI starts the broker by itself.

use ake::crypto;
use ake::json::{self, Value};
use std::fs;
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
    /// `ake::embed::write_fixture`. No subjects, no model.
    fn with_model(subjects: &[&[&str]]) -> Self {
        let id = crypto::random_id().expect("id");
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
            ake::embed::write_fixture(&model, subjects).expect("model");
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
        "Oil it.",
    ]);
    // The question is in another language and shares no word with the page.
    assert_eq!(machine.recalled(&["部署"]), ["ops.release"]);
    assert_eq!(machine.recalled(&["--strategy", "topk", "部署"]), [""; 0]);
    // A question near no page gets none.
    assert_eq!(machine.ok(&["recall", "zeppelin"]), "no pages match\n");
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
