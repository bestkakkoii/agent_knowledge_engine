//! The rules an agent runs into: which new file is a stray document, where a
//! shell command writes, and how a place of work is named. Nothing here
//! reads the store, so a hook can ask on every file an agent creates.

use crate::hashes_and_random_ids;
use std::path::{Component, Path, PathBuf};

/// Extensions of files written to be read.
/// A `.log` is what a program writes, whatever its name.
const PROSE: &[&str] = &["md", "markdown", "mdx", "txt", "rst", "adoc", "org"];
/// Extensions that hold a by-product only under some of the names below.
const DATA: &[&str] = &["json", "jsonl", "yaml", "yml", "csv", "html"];
/// Names of what work leaves behind, as opposed to what a project ships.
const STRAY: &[&str] = &[
    "note",
    "report",
    "summary",
    "finding",
    "handoff",
    "handover",
    "plan",
    "todo",
    "analysis",
    "evidence",
    "receipt",
    "status",
    "progress",
    "review",
    "audit",
    "investigation",
    "diagnosis",
    "journal",
    "memo",
    "scratch",
    "scratchpad",
    "wip",
    "recap",
    "retrospective",
    "postmortem",
    "worklog",
    "checkpoint",
    "lesson",
    "learning",
    "takeaway",
    "brainstorm",
    "draft",
    "brief",
    "package",
];
/// Prose a project keeps under these names, in a repository or before one
/// is made.
const CONVENTIONAL: &[&str] = &[
    "readme",
    "changelog",
    "license",
    "licence",
    "copying",
    "notice",
    "authors",
    "contributing",
    "security",
    "agents",
    "claude",
];
/// Of those, the ones that mark a data file too.
const STRAY_DATA: &[&str] = &["evidence", "receipt", "report", "finding", "audit"];
/// Directories that belong to an agent harness.
const EXEMPT: &[&str] = &[
    "archive",
    "archives",
    "memory",
    "memories",
    "skills",
    "plans",
    ".claude",
    ".codex",
    ".grok",
    ".git",
    "node_modules",
];
/// A directory with one of these words in its name is emptied anyway:
/// `tmp`, `chat-scratch`, `claude_temp`, `.cache`.
const DISPOSABLE: &[&str] = &["tmp", "temp", "scratch", "scratchpad", "cache", "caches"];

/// The word that makes a new file at `path` a stray document, if one does.
/// Whether the file exists is the caller's question: an existing file is
/// never stray to edit.
pub fn stray(path: &Path) -> Option<&'static str> {
    let extension = extension_of(path)?;
    let names = if PROSE.contains(&extension.as_str()) {
        STRAY
    } else if DATA.contains(&extension.as_str()) {
        STRAY_DATA
    } else {
        return None;
    };
    if exempt(path) {
        return None;
    }
    let stem = path.file_stem()?.to_str()?;
    words(stem).iter().find_map(|word| {
        let singular = word.strip_suffix('s').unwrap_or(word);
        names
            .iter()
            .find(|name| **name == word || **name == singular)
            .copied()
    })
}

/// Whether a new document lies outside every repository, whatever its name:
/// a document there, such as one in a build output directory or an agent's
/// home, is found by no one who looks in a project and by no other agent.
/// A `.txt` file there is taken for what a program writes (results
/// of a run), and a project's conventional files may come before its
/// repository.
pub fn outside(path: &Path) -> bool {
    outside_of(path, repository)
}

fn outside_of(path: &Path, repository: impl Fn(&Path) -> bool) -> bool {
    let document = extension_of(path)
        .is_some_and(|extension| PROSE.contains(&extension.as_str()) && extension != "txt");
    let conventional = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| CONVENTIONAL.contains(&stem.to_ascii_lowercase().as_str()));
    document && !conventional && beyond_of(path, repository)
}

/// Whether a new file is prose named as knowledge (notes, a report,
/// findings) and lies outside every repository and the places a harness or
/// a temporary directory owns: such a file is never let through, whoever
/// asked for it. A data file of that name may be a program's output.
pub fn knowledge(path: &Path) -> bool {
    extension_of(path).is_some_and(|extension| PROSE.contains(&extension.as_str()))
        && stray(path).is_some()
        && beyond_of(path, repository)
}

fn beyond_of(path: &Path, repository: impl Fn(&Path) -> bool) -> bool {
    !exempt(path) && !path.ancestors().skip(1).any(repository)
}

fn repository(directory: &Path) -> bool {
    directory.join(".git").exists()
}

fn extension_of(path: &Path) -> Option<String> {
    Some(path.extension()?.to_str()?.to_ascii_lowercase())
}

/// A file in a harness's own directory or in one that is emptied anyway.
fn exempt(path: &Path) -> bool {
    let Some(parent) = path.parent() else {
        return true;
    };
    path.starts_with(std::env::temp_dir())
        || parent.components().any(|part| match part {
            Component::Normal(name) => name.to_str().is_some_and(|name| {
                EXEMPT.contains(&name.to_ascii_lowercase().as_str())
                    || words(name)
                        .iter()
                        .any(|word| DISPOSABLE.contains(&word.as_str()))
            }),
            _ => false,
        })
}

/// The words of a file name: split at anything that is not a letter or a
/// digit and where a lower-case letter meets an upper-case one.
fn words(stem: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut lower = false;
    for ch in stem.chars() {
        if (!ch.is_alphanumeric() || (lower && ch.is_uppercase())) && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        if ch.is_alphanumeric() {
            word.extend(ch.to_lowercase());
        }
        lower = ch.is_lowercase();
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

enum Piece {
    Word(String),
    Redirect,
    Break,
}

/// Commands whose operands are files they write.
const WRITERS: &[&str] = &["tee", "out-file", "set-content", "add-content", "new-item"];
/// Named PowerShell writer arguments whose values are not write paths.
const WRITER_OPTIONS: &[&str] = &[
    "-value",
    "-encoding",
    "-itemtype",
    "-filter",
    "-include",
    "-exclude",
    "-width",
    "-stream",
    "-erroraction",
    "-errorvariable",
    "-warningaction",
    "-warningvariable",
    "-informationaction",
    "-informationvariable",
    "-outvariable",
    "-outbuffer",
    "-pipelinevariable",
    "-progressaction",
];
/// Commands that change the directory the rest of a command line works in.
const MOVERS: &[&str] = &["cd", "chdir", "pushd", "set-location", "sl"];

/// The files a shell command may write: targets of `>` and `>>`, and the
/// operands of `tee` and of the PowerShell commands that write a file. Read
/// up to the first here-document, whose text is not commands. A relative
/// target after a `cd` is joined to that directory. A target this cannot
/// know, one named through a variable or after a `cd` to one, is left out:
/// a guess would refuse a write into the agent's own scratch directory.
pub fn written_by(command: &str) -> Vec<String> {
    let command = match command.find("<<") {
        Some(at) => &command[..at],
        None => command,
    };
    let mut pieces = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let close = |word: &mut String, pieces: &mut Vec<Piece>| {
        if !word.is_empty() {
            pieces.push(Piece::Word(std::mem::take(word)));
        }
    };
    let mut chars = command.chars().peekable();
    while let Some(ch) = chars.next() {
        match (quote, ch) {
            (Some(open), _) if ch == open => quote = None,
            (Some(_), _) => word.push(ch),
            (None, '\'' | '"') => quote = Some(ch),
            (None, '>') => {
                // `2>` and `&>` name a stream, not a file.
                if word.chars().all(|ch| ch.is_ascii_digit() || ch == '&') {
                    word.clear();
                }
                close(&mut word, &mut pieces);
                if chars.peek() == Some(&'>') {
                    chars.next();
                }
                pieces.push(Piece::Redirect);
            }
            (None, ';' | '|' | '&' | '(' | ')' | '\n') => {
                // `>&2` copies a stream.
                if ch == '&' && matches!(pieces.last(), Some(Piece::Redirect)) && word.is_empty() {
                    pieces.pop();
                    let _ = chars.next_if(|next| next.is_ascii_digit());
                    continue;
                }
                close(&mut word, &mut pieces);
                pieces.push(Piece::Break);
            }
            (None, _) if ch.is_whitespace() => close(&mut word, &mut pieces),
            (None, _) => word.push(ch),
        }
    }
    close(&mut word, &mut pieces);

    let mut targets = Vec::new();
    let mut writing = None;
    let mut option_value = false;
    let mut redirected = false;
    let mut first = true;
    let mut moving = false;
    // Where relative paths now start: None for the session's directory,
    // Some(None) for a directory that cannot be known.
    let mut moved: Option<Option<String>> = None;
    let mut target = |word: String, moved: &Option<Option<String>>| {
        if unknowable(&word) {
            return;
        }
        match moved {
            _ if absolute(&word) => targets.push(word),
            None => targets.push(word),
            Some(Some(directory)) => targets.push(format!("{directory}/{word}")),
            Some(None) => {}
        }
    };
    for piece in pieces {
        match piece {
            Piece::Redirect => redirected = true,
            Piece::Break => {
                writing = None;
                option_value = false;
                redirected = false;
                moving = false;
                first = true;
            }
            Piece::Word(word) => {
                let name = word.to_ascii_lowercase();
                if redirected {
                    target(word, &moved);
                    redirected = false;
                } else if moving && !word.starts_with('-') && name != "/d" {
                    moved = Some(match &moved {
                        _ if unknowable(&word) => None,
                        _ if absolute(&word) => Some(word),
                        None => Some(word),
                        Some(Some(directory)) => Some(format!("{directory}/{word}")),
                        Some(None) => None,
                    });
                    moving = false;
                } else if option_value {
                    option_value = false;
                } else if let Some(powershell) = writing {
                    if powershell && WRITER_OPTIONS.contains(&name.as_str()) {
                        option_value = true;
                    } else if !word.starts_with('-') {
                        target(word, &moved);
                    }
                } else if first && MOVERS.contains(&name.as_str()) {
                    moving = true;
                } else if first && WRITERS.contains(&name.as_str()) {
                    writing = Some(name != "tee");
                }
                first = false;
            }
        }
    }
    targets
}

/// A path the shell fills in: a variable, or a home directory.
fn unknowable(word: &str) -> bool {
    word.contains('$') || word.contains('%') || word.starts_with('~')
}

fn absolute(word: &str) -> bool {
    let bytes = word.as_bytes();
    word.starts_with('/')
        || word.starts_with('\\')
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
}

/// The files a patch in the `*** Add File: <path>` form creates.
pub fn added_by(patch: &str) -> Vec<String> {
    patch
        .lines()
        .filter_map(|line| line.trim().strip_prefix("*** Add File: "))
        .map(|path| path.trim().to_string())
        .collect()
}

/// The files a patch in that form adds, updates or moves a file to.
pub fn patched_by(patch: &str) -> Vec<String> {
    patch
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            ["*** Add File: ", "*** Update File: ", "*** Move to: "]
                .iter()
                .find_map(|head| line.strip_prefix(head))
        })
        .map(|path| path.trim().to_string())
        .collect()
}

/// The place a directory belongs to: the nearest directory at or above it
/// that holds a `.git`, or the directory itself. An agent that replaces
/// another works in the same place, whatever its session or model.
pub fn place_of(directory: &Path) -> PathBuf {
    directory
        .ancestors()
        .find(|ancestor| ancestor.join(".git").exists())
        .unwrap_or(directory)
        .to_path_buf()
}

fn normal(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let text = text.trim_end_matches('/');
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text.to_string()
    }
}

/// Whether `path` lies in `directory`, however either is spelled.
pub fn within(path: &Path, directory: &Path) -> bool {
    normal(path).starts_with(&(normal(directory) + "/"))
}

/// A short name for a path that is the same for every process: sixteen
/// hexadecimal digits.
pub fn path_id(path: &Path) -> String {
    hashes_and_random_ids::hex_encode(&hashes_and_random_ids::sha256(normal(path).as_bytes()))[..16]
        .to_string()
}

/// The page key prefix of a place: its last two directory names, readable,
/// and eight digits that tell apart two places named alike.
pub fn work_key(place: &Path) -> String {
    let names = place
        .components()
        .filter_map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect::<Vec<_>>();
    let tail = names[names.len().saturating_sub(2)..].join("-");
    format!("{}-{}", slug(&tail), &path_id(place)[..8])
}

/// A name an agent gave, as a page key part.
pub fn slug(name: &str) -> String {
    let slug = name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-') {
                ch.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .take(60)
        .collect::<String>();
    if slug.is_empty() {
        "work".to_string()
    } else {
        slug
    }
}

#[cfg(test)]
mod tests {
    use super::{
        added_by, beyond_of, knowledge, outside_of, patched_by, stray, work_key, written_by,
    };
    use std::path::Path;

    #[test]
    fn a_by_product_is_stray_and_what_a_project_ships_is_not() {
        for path in [
            "/repo/NOTES.md",
            "/repo/final_report.md",
            "/repo/docs/HandoffSummary.txt",
            "/repo/investigation-findings.md",
            "/repo/out/evidence.json",
            "/repo/PLAN.md",
            "/repo/merge_ready/package_draft.md",
            "/repo/brief.md",
        ] {
            assert!(stray(Path::new(path)).is_some(), "{path}");
        }
        for path in [
            "/repo/README.md",
            "/repo/CHANGELOG.md",
            "/repo/docs/architecture.md",
            "/repo/src/report.rs",
            "/repo/package.json",
            "/repo/status.json",
            "/repo/planner.md",
            "/home/agent/.claude/plans/plan.md",
            "/home/agent/memory/feedback_review_style.md",
            "/home/agent/orca/chat-scratch/7230/report.md",
            "/data/claude_temp/session/notes.md",
            // A test repository inside a session scratchpad, refused by a
            // build of 2026-12-07 before scratchpads were exempt.
            "/data/session/scratchpad/gitleaks_gate/agent_probe_A/notes.txt",
            "/repo/notes",
            "/backup/archives/fix_20261207/README.txt",
        ] {
            assert_eq!(stray(Path::new(path)), None, "{path}");
        }
        assert_eq!(
            stray(&std::env::temp_dir().join("work").join("notes.md")),
            None
        );
    }

    #[test]
    fn any_document_outside_a_repository_is_stray_but_a_log() {
        let repository = |directory: &Path| directory == Path::new("/work/project");
        for path in [
            "/output/DemoApp/merge_ready/notes-for-review.md",
            "/home/agent/bot/console-layout.md",
        ] {
            assert!(outside_of(Path::new(path), repository), "{path}");
        }
        // Run results are data; a knowledge name there is caught by name.
        assert!(!outside_of(Path::new("/output/result.txt"), repository));
        assert!(knowledge(Path::new("/ake-guard-none/output/findings.txt")));
        assert!(!knowledge(Path::new("/ake-guard-none/output/report.json")));
        assert!(!knowledge(Path::new("/ake-guard-none/output/result.txt")));
        assert!(!knowledge(Path::new("/ake-guard-none/output/audit.log")));
        assert!(!beyond_of(
            Path::new("/work/project/findings.txt"),
            repository
        ));
        for path in [
            "/work/project/docs/console-layout.md",
            "/work/project/sub/dir/anything.txt",
            "/output/build/compile.log",
            "/output/newproject/README.md",
            "/output/newproject/AGENTS.md",
            "/output/archive.zip",
            "/output/data.json",
            "/home/agent/.claude/projects/x/memory/fact.md",
            "/home/agent/orca/chat-scratch/7230/body.md",
        ] {
            assert!(!outside_of(Path::new(path), repository), "{path}");
        }
    }

    #[test]
    fn the_files_a_command_writes_are_found() {
        assert_eq!(
            written_by("cat > NOTES.md <<'EOF'\n> quoted\nEOF"),
            ["NOTES.md"]
        );
        assert_eq!(
            written_by("echo done >> 'my report.md' 2>&1; ls | tee -a out.log other.txt"),
            ["my report.md", "out.log", "other.txt"],
        );
        assert_eq!(
            written_by("Get-Date | Out-File -FilePath C:\\work\\status.md -Encoding utf8"),
            ["C:\\work\\status.md"],
        );
        assert_eq!(
            written_by("cargo test 2>/dev/null >&2 && echo ok"),
            ["/dev/null"]
        );
        assert!(written_by("grep -n report src/lib.rs").is_empty());
        // A `cd` moves where a relative target lands; a variable is not
        // guessed at.
        assert_eq!(
            written_by("cd scratchpad && cat > review.md"),
            ["scratchpad/review.md"]
        );
        assert_eq!(
            written_by("cd /work && cd docs; echo x > /abs/plan.md; echo y > out.md"),
            ["/abs/plan.md", "/work/docs/out.md"]
        );
        assert!(written_by("cat > $S/r2/findings_after.md").is_empty());
        assert!(written_by("cd \"$D\" && echo x > evidence.md").is_empty());
        assert!(written_by("Get-Command 'Set-Content' 'docs/findings.md'").is_empty());
        assert!(written_by("Set-Content -Path $env:TEMP\\notes.md -Value x").is_empty());
        assert_eq!(
            written_by("Set-Content -Value 'docs/findings.md' -LiteralPath src/lib.rs"),
            ["src/lib.rs"]
        );
    }

    #[test]
    fn the_files_a_patch_adds_are_found() {
        let patch = "*** Begin Patch\n*** Add File: docs/plan.md\n+text\n*** Update File: a.rs\n";
        assert_eq!(added_by(patch), ["docs/plan.md"]);
        assert_eq!(patched_by(patch), ["docs/plan.md", "a.rs"]);
    }

    #[test]
    fn a_place_is_named_by_its_last_two_directories() {
        let key = work_key(Path::new("/work/agent engine/development"));
        assert!(key.starts_with("agent-engine-development-"), "{key}");
        assert_eq!(key.len(), "agent-engine-development-".len() + 8);
        assert_ne!(key, work_key(Path::new("/other/agent engine/development")));
    }
}
