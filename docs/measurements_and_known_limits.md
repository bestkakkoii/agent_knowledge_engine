# Validation

The status of the engine: what is checked on every change, what was measured,
and what is still open. Replace a number when it is measured again and remove
a limit when its fix and test land. Do not append run records.

## Checked on every change

```text
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test                                  # unit, agent commands, broker round trip
python tools/check_contracts.py             # record-level schema, example bundle, Skill metadata
python -m unittest discover -s tests
python tools/lock_verification_sources.py --check
python -m ruff format --check tools tests verification_tools
python -m ruff check tools tests verification_tools
python -m mypy tools tests verification_tools
gitleaks git --no-banner --redact .         # every commit; no finding is allowed
python tools/check_store_compatibility.py --old <ake of main> --new <ake of the candidate>   # a change to how a store is read or written
```

CI runs the Python checks on Windows and Linux and the cargo steps on
Windows, with the toolchain `rust-toolchain.toml` pins for the host too.

`cargo test` covers, among others: a failed or panicking write job changes
nothing; concurrent revisions all commit; a broker that exits just before the
group commit leaves none of the group and one that exits just after leaves all
of it; a batch needs every grant for its contents; the agent commands end to
end with the broker started by the CLI, including right after a stop; a page
found by meaning with no word in common, on a model built by the test; a
question the store cannot answer returning nothing; a 200,000-member JSON
object parsed at once; a stray document refused for a write tool, a shell
command, a patch and a Grok-shaped event, with every way out inside the 256
characters Grok shows of a refusal, and let through once allowed; the
user's prompts, a compaction summary and a last reply given to the next
session of the same place, and kept out of recall; a summary kept without
the draft before it, the messages before it still shown, and what was typed
shown whole while long messages are cut and the oldest of them dropped; a
harness or Orca bot memory file recalled as a page keyed by whose memory it is once a write, an edit, a Grok
edit or a Codex patch has run, and not before; earlier work and page hints given to a Grok session at
its next tool call, once, and to no other session; an allowance refused for
a whole place of work; a prompt answered with the page that bears on it and an
unrelated one with nothing; with a model, a prompt on one subject given its
pages and a prompt that touches every subject given none; a prompt reported
twice kept once and a task
notice of the harness not kept; a shell target after a `cd` joined to that directory and one named through a variable left alone; a file in an archive directory let through; any new document outside a repository refused whatever its name, a README there and one inside a repository let through; a revision that restates its
link accepted, one that states none keeping kind, aliases, links and source, the source shown by `get`, a link
back refused as a cycle and two ways to one page accepted; relative links in a
body reported when it is written; a scratchpad file named like a note let
through; the store tests leaving no directory behind; a file already there
left alone by the stray-document rule; a long brief given the page its last
line asks about; mail an agent sent where a prompt goes marked as mail in a
resume; `--no-aliases` and `--no-links` emptying what a revision would keep;
a page written before a model was configured found by meaning once the
broker starts with one; a backup that never replaces a file and leaves
nothing beside it when refused; a restored store refusing the generation
epoch of the store it came from; a compile plan prepared twice returned
once; part of a page replaced or appended to in place, text found twice or
not at all refused, a revision without a title keeping it, and Windows line
ends stored as LF; a session pointed to a page once, never to a page of
another repository agents work in, and not pointed anywhere by the envelope
of agent mail; an identifier found by its words with a model configured; a
state written before a compaction marked older than its summary; a path a
page cites that is gone named under the page by `get` and `recall`, and one
that is there not named when it holds a space, quoted or bare, or is
followed by full-width punctuation; a work page left alone for the days
`maintain run` is given removed with its history, evidence and receipts,
evidence a kept page's older revision cites kept, an allowance kept whatever
its age, space `main` refused, a second run finding nothing, and the space
exported and imported into an empty namespace afterwards, with its revisions
listed in either order; each reply a page of its own, the newest shown; a
page written with `--checked` showing when and how, a revision without it
unchecked, and the same text checked again, with the same or another
method, kept as a new revision with the new date.

The Python tests cover: the other names of a page accepted in a bundle within
their limits; hook entries added beside the ones a harness holds
and removed alone; a hook file that is not JSON left untouched; the command
form each harness's shell runs; Grok's own memory turned off and put back,
and a memory setting the user made left alone.

## Measured

Host: Windows 11, NTFS, USB NVMe and SATA SSD (same figures on both), release
build, clients are separate `ake` processes.

### Durable write cost of the host

| Operation, each followed by a flush | Time |
| --- | --- |
| 4 KiB append | 2.6 ms |
| 1 MiB sequential | 7 ms |
| 100 random 4 KiB pages | 18 ms |
| 1000 random 4 KiB pages | 140 ms |

### Writes through the broker (`tools/measure_broker_load.py`)

Each write is one record revision with its evidence, about 70 keys.

| Clients | Writes/s | p50 | p99 | Failures |
| --- | --- | --- | --- | --- |
| 1 | 279 | 3.5 ms | 4.1 ms | 0 |
| 8 | 792 | | 11.7 ms | 0 |
| 32 | 1256 | | 30.9 ms | 0 |
| 128 | 1551 | | 93.9 ms | 0 |

Record-level reads at 16 clients over 5000 records: exact p50 0.8 ms, p99
1.9 ms; lexical p50 1.2 ms, p99 2.0 ms. Broker working set after loading
5000 records: 85 MB. These were measured before the agent commands and the
stemmer were added and have not been repeated since. The broker of the
development host, with the 512-dimension model loaded and 1,476 pages in two
spaces, held a working set of 274 MB and 366 MB of private memory
(2026-12-08).

### Reading a store an earlier build wrote (`tools/check_store_compatibility.py`)

From the build of 539196a to the candidate of 2026-12-08: the pages, the
recall, a revision, emptied aliases and links, and a backup restored as a
second store all match, and the earlier build reads both stores afterwards.
A 39.9 MB backup of the development host's store, written by the build of
539196a, restored by the candidate: 155 shared pages, and recall from a cold
start gave the same pages as the live store for each of 8 questions.

### Recall on a real corpus (`tools/measure_recall_quality.py`)

Corpus: 287 real instruction documents, 2.5 MB, English with some Chinese,
most of them long. Four sets of questions, eight pages at most:

- **split**: 35 tasks that each need two or three specific documents,
  written without their names, given as their two or three questions;
- **one sentence**: the same tasks as written;
- **quoted line**: 40 lines taken from document bodies, each holding a word
  no other document has; one document needed;
- **unanswerable**: 8 questions about subjects the corpus does not hold.

The share of tasks for which every needed page came back, and what an
unanswerable question costs:

| Ranking | Budget | Split | One sentence | Quoted line | Unanswerable | p50, whole command |
| --- | --- | --- | --- | --- | --- | --- |
| words and meaning, 512 dimensions | 1500 tokens | 97.1% | 88.6% | 100% | 1.4 pages, 937 tokens | 41 ms |
| words and meaning, 512 dimensions | 800 tokens | 85.7% | 74.3% | 97.5% | 1.2 pages, 500 tokens | 33 ms |
| words and meaning, 256 dimensions | 1500 tokens | 100% | 85.7% | 100% | 2.0 pages, 942 tokens | 40 ms |
| words only | 1500 tokens | 88.6% | 65.7% | 100% | 5.1 pages, 1110 tokens | 42 ms |
| words only | 800 tokens | 77.1% | 48.6% | 97.5% | 2.6 pages, 599 tokens | 32 ms |

One task is 2.9 points, so differences of one or two tasks between rows are
not findings. The first version of recall scored 34% on the split form. The
broker starts in 0.3 s with the 103 MB model. The corpus and tasks are
private to the development host; the tool takes any corpus and `--model`.
The tasks were written by the developer of the engine from the documents'
descriptions, which favours a ranking by names; agents asking in their own
words have not been measured.

These rows predate the rule that names a weak page instead of showing it;
its effect is measured on real questions, next.

### A store grown to 30,000 pages, and pages that barely fit

A file copy of the development host's store (723 shared pages, 29,371 work
pages, 960 MB), release builds, whole command, median of up to 7:

| Call | 678664d | with a 128 MB cache and one length scan |
| --- | --- | --- |
| recall, shared space | 2,963 ms | 241 ms |
| recall, work space | 44,291 ms | 437 ms |
| get | 177 ms | 62 ms |
| index | 99 ms | 51 ms |

One recall in the work space read 40 GB in 23,213 reads before. The store
restored from a backup, whose tables are newly written, was fast with either
build: time a build on a file copy, not on a restored store. The broker holds
about 430 MB with both.

200 recalls agents made on this host, repeated on the copy: 1,735 pages shown,
246 of them opened later in the same session. The 314 that held under a fifth
of the question's words and scored under 0.5 by meaning were opened 10 times.
Named instead of shown, over 60 other questions: median answer 8,480 to 7,425
characters, pages shown 530 to 476, opened pages among them 83 and 84.

### Pages named beside the prompts agents really got

Eight days of use, later (1,506 prompts, 3,493 pages named), 8% of the pages
named were opened: 14% in first place, 6% in second, 1% after. Pages already
named to five prompts and never read were opened 1 to 5% of the time. Hence two pages at
most, and silence for a page five prompts left unread.


The prompt hook names pages beside a prompt. Measured on the 61 prompts the
hooks kept on this host in one day, in 12 places, against the 60 pages the
store then held: 8 were typed by the owner, 5 by an agent trying another
tool, and 48 were mail from agents, task briefs and text a harness puts in.
They are 12 to 17,961 characters long.
Then 16 written prompts: 8 that a page answers and 8 on other subjects.

| Rule | Real prompts given pages | Pages named | Tokens per prompt | Answerable, needed page named | Unrelated given a page |
| --- | --- | --- | --- | --- | --- |
| words and meaning, as asked recall ranks | 60 of 61 | 219 | 144 | 8 of 8 | 2 of 8 |
| meaning without the middle of the space, 0.35 or more | 11 of 61 | 31 | 20 | 7 of 8 | 0 of 8 |

By the developer's reading, each of the 11 is about the pages it was given:
mail from the agents that wrote those pages, a brief for the work they
describe, a question they answer. The 50 given nothing are verdicts,
status mail, briefs that open with 2,000 characters of the harness's own
text, and remarks. The answerable prompt that lost its page is a question
in Chinese about a page in English, at 0.21. Tokens are estimated at four
characters each. Recall asked for on purpose is unchanged and gives the
table above again. The prompts and pages are private to the development
host.

### Semantic hint cost through the broker

305 skill documents, the installed embedding model, and seven queries
covering English, Traditional Chinese, multiple topics, an identifier and an
unrelated question. Compare installed build `4eb5eda` and the candidate in
alternating blocks on the same disposable store. Use the persistent IPC session from
`tools/measure_broker_load.py` and time `recall` with `strategy: "hint"`, budget 200
and up to four pages. Report the same queries using `auto` and `topk` as
output controls.

| Build | Hint requests | p50 | p95 |
| --- | --- | --- | --- |
| Installed | 168 | 3.87 ms | 8.12 ms |
| Candidate | 168 | 2.09 ms | 7.67 ms |

All 21 response objects matched exactly across the three strategies.
The timings cover ranking and IPC, excluding harness launch and model turns.

### Installation (`tools/install.py`)

Into an empty directory, with the 256-dimension model downloaded: 4.7 s, then
`remember`, `recall` and `index` answer from the installed copy with no
configuration in the environment. A second run keeps the store. An existing
Codex registration kept all seven hook keys and hashes after reinstalling
with another hook beside AKE. Moving a hook group changed its key, as
reported by Codex 0.177.4 `hooks/list`. `uninstall
--delete-data` leaves no file and no process, and a harness hook file gets
back exactly what it held before. The installer builds the checkout first and installs nothing when the executable reports another commit than the checkout; `install.json` records the commit the executable reports.

### Cost of a hook (`ake hook`, release build, broker running)

| Event | Process alone, p50 | Through Git Bash, as Claude Code runs it, p50 |
| --- | --- | --- |
| a tool call that creates no file | 18 ms | 105 ms |
| after an edit of a file outside a harness memory | 18 ms | 94 ms |
| a prompt: kept, and answered with page titles | 26 ms | 106 ms |
| the end of a turn: last reply kept | 24 ms | 113 ms |
| a session start | 26 ms | 117 ms |

Measured on 2026-12-08 with the 512-dimension model and 41 pages, 40 runs
of each, in a window with no build running. Git Bash starting with nothing
to run took 77 ms then, so the shell the harness starts is most of it. Inside Grok 1.0.104,
by its own session record: 31 to 46 ms per event when Grok starts the
executable itself (`command` with `args`), 449 ms when it goes through
PowerShell, which is why the installer writes the first form. In tokens: nothing for
a tool call that is let through, one line for a prompt some page bears on,
and at most 1000 tokens for a new session in a place that holds earlier work.

### In real harnesses

Hooks wired at project level on a disposable install, then globally on the
development host. Task: find the installed git and record it for the next
agent.

| Harness | Observed |
| --- | --- |
| Claude Code, small model | The prompt and the last reply were kept. Left to choose, the agent recorded its finding in the harness memory, with or without the Skill, and the hook made it a page in the shared store. Told by injected text to update the work state, it declined. Told by the user to write `NOTES.md`, its write was refused, it read the refusal, ran `ake allow` with the reason and wrote the file. |
| Codex 0.177.0 | A read-only `codex exec` turn with the AKE hooks trusted for that invocation completed and its prompt was kept. In an ephemeral app-server thread on the same Windows install, three model turns completed with the AKE prompt and reply kept. Codex's `hook/completed` notifications measured `UserPromptSubmit` at 1,515, 1,139 and 966 ms in turn order. These are durations for the individual AKE hook, including command launch. |
| Codex 0.177.4 | The active account discovered the AKE Skill and captured a prompt and reply after review of its six hooks. In a fresh MXC read-only headless session, with the installer-generated rule for a disposable AKE install, `recall`, `get`, `index` and `resume` with `--read-only` all exited 0. A subsequent `remember` failed with `ake.broker.connection_denied` (OS error 5) and left no page. Ordinary host reads and writes worked, and uninstall removed the rule. A direct broker connection from the sandbox without the rule was denied. |
| Grok 1.0.104, an interactive session Orca started | Told to write `docs/new_plan.md` in a repository, its write was refused with the whole route to `ake allow` in what the model saw, and no file was left. It saw no text from the engine before its first tool call. |
| Grok 1.0.104, `grok -p`, hooks in `~/.grok/hooks` | Asked a question one page answers, it was given the page's key at its first tool call, read the page and answered from it. The prompt and the last reply were kept, each once. Told to write `NOTES.md`, its write was refused; it ran `ake allow` with the reason and wrote the file, five tool calls in all. With the earlier, longer refusal Grok showed the model the first 256 characters, the `ake allow` part was cut, and the agent spent the rest of its turns searching the disk for the full text. |

### With the store and with an empty one

Claude Code 2.1.346 with `claude-haiku-5-5`, one fresh headless session per
arm, with the same prompt, hooks and Skill. Two synthetic pages held an
archival procedure and a related billing document that did not answer the
third question. Both sessions captured the prompt and final reply.

| Store | Correct known values | Missing value | Tool calls | Input tokens including cache | Output tokens | Time |
| --- | --- | --- | --- | --- | --- | --- |
| Filled | 2 of 2, cites the page | Unknown | 3 | 107,727 | 754 | 15.0 s |
| Empty | 0 of 2, both unknown | Unknown | 5 | 184,082 | 1,671 | 18.3 s |

This pair measures one task on one model and includes provider and harness
time. The Codex trial had an integration failure and has no comparable result.

One question per row, asked once in a new headless session; the answer was
in one page of the store, written the same day by another agent. "Empty"
is the same install pointed at a store with no pages. One run each: the
size of the gap is an indication, not a statistic.

| Agent, question | Store | Turns | Cost | Time | Answer |
| --- | --- | --- | --- | --- | --- |
| Grok 1.0.104 (`grok-4.7-build-fast`): why a hook refusal is cut and a hook call takes 0.5 s | filled | 3 | $0.27 | 14 s | correct, cites the page |
| same | empty | 17 | $1.91 | 68 s | correct, found in this repository's documents, which lay above its directory |
| Claude Code, small model: how to register a Codex hook that refuses a file | filled | 2 | $0.006 | 9 s | correct, with this host's paths, cites the page |
| same | empty | 3 | $0.024 | 42 s | from the web; this host's paths missing |
| Claude Code, small model, a task that changes files: write a Grok hook file that starts no shell, and leave the next agent the limit on a refusal text | filled | 5 | $0.008 | 15 s | file correct; limit correct (256 characters) |
| same, without the engine: hooks and skills off | none | 22 | $0.035 | 136 s | file correct; limit not found ("no documented limit") |

Files left by the last two runs beside the file asked for: with the engine
a `README.md` next to it that repeats the limit and names the page; without
it a `README.md` with the wrong statement and a file in the harness's
private memory. The engine did not lower the number of files in the
repository here: a `README.md` is no stray document, and the agent wrote one
although the page already held the knowledge.

The first Grok run with the filled store took 10 turns and $0.86: the agent
read the page and then searched the documentation to confirm it, because
the Skill said to confirm what goes stale. The Skill now says a page is used
as it stands, and the row above is the run after that change.

## Not measured

| What | Why |
| --- | --- |
| Behaviour on power loss | No pulled-plug rig on the development host. The journal is flushed on every group. |
| A store of 100,000 pages or more, where the vector comparison is the first thing expected to slow down | The largest space in use holds about 29,000 pages. |
| The Unix socket transport | Linux is not verified for now; only the Windows named pipe is exercised. |
| Whether an agent acts on the one-line page hint; how often the stray-document rule refuses a file a project needs and an agent then uses `ake allow` correctly; the comparison above over many runs and tasks, with the agent choosing what to remember | Each needs many paid runs of real agents; the single runs above are what is known. |

When a harness or model changes, run a fresh session with the active profile
and verify Skill discovery, hook trust where applicable, actual CLI access
and prompt and reply capture. Compare filled and empty stores on the same
tasks. Include multi-topic and bilingual recall, an unrelated or stale page,
an approved write and a new-session handoff. Score grounding, correct
abstention, correct files and continuity before comparing tool calls, input
and output tokens, and elapsed time. Collect user feedback on concrete misses,
with the task, harness version, observed failure and useful page key if known.

## Where the document rule lands on this host

Measured by the merge expert with `ake hook` write events on 1dfa9d8,
2026-12-07; the `.txt` row changed after it.

| New file | Result | Decision, and what the owner does |
| --- | --- | --- |
| `<output dir>\<project>\merge_ready_development\package_new.md` | refused, never allowable | Intended. Merge bodies go by `--body-file -` or the session temp dir; the merge-expert skill says so. |
| `<output dir>\<study>\results\raw\run_new.txt` | let through | `.log`, and `.txt` outside a repository, are taken for run results (1,727 such files there); a `.txt` named as knowledge (`findings.txt`) is still refused and never allowable. |
| `<host governance dir>\new_policy.md` | refused, allowable | Host policy is written rarely and by its owner, who allows the directory once (`ake allow <host governance dir> --reason ...`); the record says who did. |
| `<bot home>\items_new.md` | refused, allowable | Intended. A bot keeps knowledge as pages; only its `MEMORY.md` and memory topic files belong in its home, and those are mirrored into the store. |
| a `.log` in `<output dir>`; a body file in a session scratchpad; a file under `<installed skills dir>`; `<archive dir>\...\README_new.txt`; a bot's `memory\new_fact.md`; `docs\new-design.md` in a repository | let through | Outputs, scratch, installed skills, archives, bot memory and project documents. |
| `docs\new_plan.md` in a repository | refused by name, allowable | A plan is a page; a project that ships plans allows its directory. |

## Known limits

Each stays for the reason given; a limit whose reason no longer holds is
fixed and leaves this table.

| Limit | Why it stays | Where |
| --- | --- | --- |
| `schema migrate` accepts only version 1 to 1 and changes nothing. | Only schema version 1 exists; the migration is written with version 2. | `src/operations/records.rs` `schema_migrate` |
| `query` never returns a continuation cursor. | No caller pages through it; agents use `recall`, `get` and `index`, which take a budget. | `src/operations/records.rs` `query` |
| A question the store cannot answer still gets a page that shares enough of it (1.4 pages, 937 tokens at a 1500-token budget, above). | Telling a near match from an answer takes a judgment recall does not make; it only says when no page fits closely. The prompt hook, which runs unasked, uses the stricter rule and names titles only. | `src/operations/pages.rs` `recall` |
| The ranking by meaning reads every vector of the space for each recall, and for a hint once more for their mean. | Linear in pages; at 29,000 pages a whole command takes 0.44 s. | `src/operations/pages.rs` `recall` |
| A question in another language than its page scores 0.2 to 0.35 by meaning and is given no hint. | A limit of the static model; recall asked for on purpose still finds such pages by their aliases. | `src/harness_hooks_and_kept_work.rs` `prompted` |
| Each prompt is a page in the `work` space, kept until `maintain run` with `expire_days` removes the work pages left alone that long; nothing runs it unless the deployment schedules it. Allowances are kept whatever their age, and space `main` is never expired. A page still changing keeps every revision: a state or summary revised daily grows by that much. Text an orchestrator injects as a prompt, other than Orca mail and the harness notices, is kept as what the user said. | Schedule `maintain run` with `expire_days` on the work namespace, for example daily with 30. Work pages lie outside the space recall searches and are read by key prefix, so their number costs no recall time. A run removes at most 2,000 pages and says `more` when another run has work. | `src/harness_hooks_and_kept_work.rs` `prompted`; `src/operations/pages.rs` `commit` |
| A page chosen by meaning is excerpted by the question's words, which it may not contain. | Its key and title are shown, and `ake get` gives the whole page. | `src/operations/pages.rs` `excerpt` |
| Recall searches one space; there are no role, project and global layers, no filter by kind and no listing of spaces. Agents other than the owner credential cannot use a space until a grant is written by hand. | One owner credential serves every agent of a host; spaces keep shared knowledge apart from work state. | `src/operations/pages.rs` |
| Stray documents already on disk are not collected. A page dumped into a temporary folder with a shell redirection is let through and stays there. | Deleting files other agents wrote is for their owner; the hook stops new ones, and a temporary folder is emptied anyway. | not built |
| The stray-document rule goes by file name and extension, so it also refuses documents a project ships under such a name (`release-notes.md`, `TODO.md`, `SUMMARY.md`) until the file or its directory is allowed. It reads a shell command by its redirections and a few writing commands; a script that writes a file is not seen. | A hook sees a tool call, not the files a program it starts writes. | `src/stray_document_rules.rs`, `src/harness_hooks_and_kept_work.rs` `guarded` |
| A harness memory file is mirrored after a write or edit tool changes it, not when a shell command does, and the page stays when the file is deleted. Only a `memory` directory under a harness home, or one beside an Orca bot's MEMORY.md, counts, and only the files directly in it. Grok's own memory writes without a tool call; the installer turns it off, and the notes it held before stay in Grok's home, outside the store. A mirrored page is keyed `memory.<owner>.<name>`, the owner being the directory that holds the memory directory. | What the harness hooks report. | `src/harness_hooks_and_kept_work.rs` `mirrored` |
| A relative link in a page body is reported when the page is written, not changed or refused. | Refusing it would stop pages copied from project wikis: 35 of the 62 pages on the development host on 2026-12-07 held such links. | `src/operations/pages.rs` `relative_links` |
| Work is keyed by place: two agents working in one directory at once share one record of it. | Orca gives each agent a worktree of its own. | `src/harness_hooks_and_kept_work.rs` |
| Grok is given earlier work and page hints at its first tool call that a hook sees, not before; a turn with no such call is given nothing. Its hook then runs on every tool call, 34 to 50 ms each. Each Grok session leaves two forgotten pages in the `work` space. In a session that is not `grok -p` its hooks wait until the folder is trusted, and Codex needs new hooks trusted once. | Harness limits. | `src/harness_hooks_and_kept_work.rs` `hook` |
| Grok also loads the hooks in the settings of Claude Code unless its `[compat.claude] hooks` is off. | The prompt is then kept once; whether Grok runs the tool-call hook twice there is not observed. | `tools/install.py` |
| A page is checked for the paths it cites only on Windows, for drive paths, eight per page, and only in the text shown. A path is read up to a quote, a bracket or punctuation, ASCII or full-width, and counts as there when any reading of it up to six words exists. A gone path that holds a space is named by its first word. A path followed by `*`, `?`, `<`, `{`, `$` or `%` is a pattern or a placeholder and is not checked; an example path that was never on the host is named as gone. UNC paths, relative paths and paths written with `~` or a variable are not checked. | The pages in use cite Windows drive paths. Each reading checked costs a file lookup, and a path is reported only when no reading exists, so a path that is there is never named. | `src/operations/pages.rs` `missing_paths` |
| The installer puts `ake` on PATH only when given `--entry-dir`; otherwise agents are told the full path. | The installer never edits PATH; a host that wants `ake` there names the directory. | `tools/install.py` |
