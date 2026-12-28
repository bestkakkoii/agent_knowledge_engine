"""Install or remove `ake` on one machine.

    python tools/install.py install
    python tools/install.py uninstall [--delete-data]

`install` with no argument builds the executable of this checkout (cargo
only rebuilds what changed), and places, recording each in
`<root>/install.json` with the commit the executable reports:

    <bin dir>/ake[.exe]          the executable (default <root>/bin)
    <bin dir>/ake.config.json    the configuration the executable reads
    <root>/model/                the embedding table and its tokenizer.json
    <root>/data/                 the store, created by `ake store init`
    <root>/owner.token           the owner credential
    <harness home>/skills/agent-knowledge-engine/SKILL.md
    hook entries in each agent harness found on the machine
    `rules/ake-read-only.rules` in Codex with `--codex-read-policy`
    `[memory_v2] enabled = false` in Grok's config.toml

`<root>` defaults to `%LOCALAPPDATA%/ake` on Windows and
`$XDG_DATA_HOME/ake` or `~/.local/share/ake` elsewhere. The harnesses are
Claude Code (`settings.json`), Codex (`hooks.json`) and Grok
(`hooks/ake.json`); each is wired when its home directory exists. The hooks
call `ake hook`, which refuses stray documents, keeps what the user said and
gives a new session the state of the work in its directory. Grok's own
memory is turned off, unless its configuration already sets it or
`--keep-harness-memory` is given: no other harness reads it, and it spends
a model call after each turn.

It never edits PATH or the environment. `--entry-dir <directory on PATH>`
places launchers there that run the installed executable, without a second
copy of it. When `ake` on PATH is not the installed one, the configuration
and the installed Skill name the executable by its path. Running it again
updates everything and keeps the store. `uninstall` removes what `install`
placed and its hook entries, and keeps the store, the model and the
credential unless `--delete-data` is given.
"""

from __future__ import annotations

import argparse
import contextlib
import hashlib
import json
import os
import shutil
import subprocess
import sys
import time
import tomllib
import urllib.request
from collections.abc import Callable
from pathlib import Path

REPOSITORY = Path(__file__).resolve().parent.parent
SKILL = "agent-knowledge-engine"
EXECUTABLE = "ake.exe" if sys.platform == "win32" else "ake"
# harness: (file under its home, {event: matcher}). PreToolUse sees the
# tools that create files, to refuse a stray document; PostToolUse sees the
# write and edit tools, to mirror a harness memory file as it then reads.
HOOKS: dict[str, tuple[str, dict[str, str | None]]] = {
    "claude": (
        "settings.json",
        {
            "PreToolUse": "Write|Bash|PowerShell",
            "PostToolUse": "Write|Edit|MultiEdit",
            "UserPromptSubmit": None,
            "SessionStart": None,
            "PostCompact": None,
            "Stop": None,
        },
    ),
    "codex": (
        "hooks.json",
        {
            "PreToolUse": "Bash|apply_patch|Edit|Write",
            "PostToolUse": "apply_patch|Edit|Write",
            "UserPromptSubmit": None,
            "SessionStart": None,
            "PostCompact": None,
            "Stop": None,
        },
    ),
    # Grok drops what a session-start hook or a prompt hook prints, so both
    # leave it for the next tool call, whichever tool that is.
    "grok": (
        "hooks/ake.json",
        {
            "PreToolUse": None,
            "PostToolUse": "Edit|Write|search_replace|hashline_edit|write",
            "UserPromptSubmit": None,
            "SessionStart": None,
            "PostCompact": None,
            "Stop": None,
        },
    ),
}
HOOK_SECONDS = 15
CODEX_READ_POLICY = "ake-read-only.rules"
# Appended to Grok's config.toml as it stands, and taken out as it stands.
GROK_MEMORY_OFF = (
    "\n# Added by ake install and taken out by its uninstall: Grok's own memory\n"
    "# is off, so what an agent learns goes to the shared store.\n"
    "[memory_v2]\nenabled = false\n"
)
PIPES = chr(92) * 2 + "." + chr(92) + "pipe" + chr(92)
MODEL = "https://huggingface.co/hotchpotch/bekko-static-embedding-v1/resolve/c18167b8f244c1bc6de21ce9b710bac8a29c4615/"
# name in the model directory: (path under MODEL, bytes, SHA-256)
# See docs/dependency_pinning_policy.md.
TOKENIZER = (
    "tokenizer.json",
    5_104_874,
    "308823060352e35bf9fff6b42ef343f31cc68fa800e284568cc44e9cc0f70a73",
)
TABLES = {
    "512": (
        "openvino/model_int8_dim512.bin",
        103_200_028,
        "5a524f8d2f1a157cc81c07b6ef26be55077f72f3a764dbe550bfaa6f3f76be48",
    ),
    "256": (
        "openvino/model_int8_dim256.bin",
        52_000_028,
        "b35dd420028216304b4415439df20813f894e822f359302fbffd950e6324be7e",
    ),
}


class failure(Exception):
    """An installation step that could not be completed."""


def digest(path: Path) -> str:
    sha = hashlib.sha256()
    with path.open("rb") as file:
        while block := file.read(1 << 20):
            sha.update(block)
    return sha.hexdigest()


def is_link(path: Path) -> bool:
    return path.is_symlink() or path.is_junction()


def checked_root(text: str) -> Path:
    root = Path(text)
    if not root.is_absolute():
        raise failure("--root must be an absolute path.")
    for part in (root, *root.parents):
        if part.exists() and is_link(part):
            raise failure(f"{part} is a link; give the directory it points to.")
    return root


def run(binary: Path, config: Path, *arguments: str) -> tuple[int, str]:
    environment = {name: value for name, value in os.environ.items() if name != "AKE_CONFIG"}
    done = subprocess.run(
        [str(binary), "--config", str(config), *arguments],
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=False,
        env=environment,
        stdin=subprocess.DEVNULL,
    )
    return done.returncode, (done.stdout + done.stderr).strip()


def fetch(name: str, source: tuple[str, int, str], directory: Path, local: Path | None) -> Path:
    """Put one model file in `directory`, verified against its recorded hash."""
    path, size, sha = source
    target = directory / name
    if target.is_file() and target.stat().st_size == size and digest(target) == sha:
        return target
    partial = target.with_name(target.name + ".partial")
    if local is not None:
        shutil.copyfile(local / name, partial)
    else:
        with (
            urllib.request.urlopen(MODEL + path, timeout=60) as response,
            partial.open("wb") as out,
        ):
            shutil.copyfileobj(response, out, 1 << 20)
    if partial.stat().st_size != size or digest(partial) != sha:
        partial.unlink()
        raise failure(f"{name} does not match its recorded size and SHA-256; nothing was kept.")
    partial.replace(target)
    return target


def patiently(action: Callable[[], object], path: Path) -> None:
    """Run `action` on a file a broker may still hold: one that was told to
    stop lets go of its executable a moment after it has answered."""
    for attempt in range(50):
        try:
            action()
            return
        except PermissionError:
            if attempt == 49:
                raise failure(f"{path} is in use and could not be changed.") from None
            time.sleep(0.1)


def put_executable(source: Path, binary: Path, stop: Callable[[Path], object]) -> None:
    """Put the new executable in place of one a broker runs.

    `stop` is called with the executable that speaks that broker's protocol.
    A hook may start the broker again after the first stop. Windows then
    refuses the copy and allows a rename, so the running executable is moved
    aside, the new one takes its path, and `stop` is called with the aside
    and then with the new executable. A broker that is still answering is
    put back to the old executable, and the install fails."""
    if binary.is_file():
        stop(binary)
    try:
        patiently(lambda: shutil.copyfile(source, binary), binary)
    except failure:
        if sys.platform == "win32":
            aside = binary.with_name(f"{binary.name}.{time.time_ns()}.old")
            binary.replace(aside)
            shutil.copyfile(source, binary)
            try:
                stop(aside)
                stop(binary)
            except failure:
                with contextlib.suppress(OSError):
                    shutil.copyfile(aside, binary)
                raise
        else:
            raise
    shutil.copymode(source, binary)
    # An executable moved aside earlier goes once nothing runs it.
    for aside in binary.parent.glob(f"{binary.name}.*.old"):
        with contextlib.suppress(PermissionError):
            aside.unlink()


def default_root() -> Path:
    if sys.platform == "win32":
        base = os.environ.get("LOCALAPPDATA") or str(Path.home() / "AppData" / "Local")
    else:
        base = os.environ.get("XDG_DATA_HOME") or str(Path.home() / ".local" / "share")
    return Path(base) / "ake"


def built() -> Path:
    """The release executable of this checkout, brought up to date: one
    built before the last commit or edit would be installed as the newer
    one. Without cargo an executable already built is taken as it is."""
    binary = REPOSITORY / "target" / "release" / EXECUTABLE
    if shutil.which("cargo") is None and binary.is_file():
        return binary
    if shutil.which("cargo") is None:
        raise failure(
            "No built executable and no cargo. Install Rust from https://rustup.rs "
            "and run this again, or pass --binary <built ake>."
        )
    print("building: cargo build --release", flush=True)  # a no-op when up to date
    done = subprocess.run(["cargo", "build", "--release"], cwd=REPOSITORY, check=False)
    if done.returncode != 0 or not binary.is_file():
        raise failure("cargo build --release failed; its output is above.")
    return binary


def harness_homes(arguments: argparse.Namespace) -> dict[str, Path]:
    """The home directory of each agent harness to wire."""
    if arguments.harness == "none":
        return {}
    known = {
        "claude": arguments.claude_home
        or os.environ.get("CLAUDE_CONFIG_DIR")
        or Path.home() / ".claude",
        "codex": arguments.codex_home or os.environ.get("CODEX_HOME") or Path.home() / ".codex",
        "grok": arguments.grok_home or Path.home() / ".grok",
    }
    names = list(known) if arguments.harness == "auto" else arguments.harness.split(",")
    homes = {}
    for name in names:
        if name not in known:
            raise failure(f"--harness takes auto, none or a list of: {', '.join(known)}.")
        home = Path(known[name]).resolve()
        if home.is_dir():
            homes[name] = home
        elif arguments.harness != "auto":
            raise failure(f"{home} does not exist: {name} is not set up on this machine.")
    return homes


def handler_of(harness: str, binary: Path) -> dict[str, object]:
    """The hook entry of one harness, as that harness starts it: Claude Code
    through Git Bash and Codex through cmd. Grok starts a command that has
    `args` itself; without them it starts a PowerShell first on every
    event, which takes twenty times as long as the hook."""
    handler: dict[str, object] = {"type": "command"}
    if harness == "grok":
        handler |= {"command": binary.as_posix(), "args": ["hook"]}
    else:
        program = str(binary) if harness == "codex" else binary.as_posix()
        handler["command"] = f'"{program}" hook' if " " in program else f"{program} hook"
    return handler | {"timeout": HOOK_SECONDS}


def is_ours(handler: object) -> bool:
    if not isinstance(handler, dict):
        return False
    command = str(handler.get("command", ""))
    if handler.get("args") == ["hook"]:
        return Path(command).stem == "ake"
    program = command.removeprefix("& ").removesuffix(" hook").strip('"')
    return command.endswith(" hook") and Path(program).stem == "ake"


def without_ours(document: dict[str, object], keep: frozenset[str] = frozenset()) -> None:
    """Take this tool's hook entries out of a harness hook document, and
    with them only what they alone were holding open: a group or an event
    that is empty for another reason stays."""
    hooks = document.get("hooks")
    if not isinstance(hooks, dict):
        return
    for event in list(hooks):
        if event in keep:
            continue
        groups = hooks[event]
        if not isinstance(groups, list):
            continue
        kept = []
        for group in groups:
            handlers = group.get("hooks") if isinstance(group, dict) else None
            if not isinstance(handlers, list):
                kept.append(group)
                continue
            others = [handler for handler in handlers if not is_ours(handler)]
            if others or len(others) == len(handlers):
                kept.append({**group, "hooks": others})
        if kept or len(kept) == len(groups):
            hooks[event] = kept
        else:
            del hooks[event]


def read_hooks(file: Path) -> dict[str, object]:
    if not file.is_file():
        return {}
    try:
        document = json.loads(file.read_text(encoding="utf-8"))
    except json.JSONDecodeError as error:
        raise failure(f"{file} is not valid JSON ({error}); it was left as it is.") from None
    if not isinstance(document, dict):
        raise failure(f"{file} does not hold a JSON object; it was left as it is.")
    return document


def replace_text(file: Path, text: str) -> None:
    """Replace the file in one step, so a harness never reads half of it."""
    file.parent.mkdir(parents=True, exist_ok=True)
    partial = file.with_name(file.name + ".partial")
    partial.write_bytes(text.encode("utf-8"))
    partial.replace(file)


def write_hooks(file: Path, document: dict[str, object]) -> None:
    replace_text(file, json.dumps(document, indent=2, ensure_ascii=False) + "\n")


def quiet_memory(home: Path) -> Path | None:
    """Turn Grok's own memory off in its config.toml. A memory setting the
    file already holds is the user's and stays. Returns the file when this
    run or an earlier one turned memory off there."""
    file = home / "config.toml"
    if is_link(file):
        return None
    text = file.read_bytes().decode("utf-8") if file.is_file() else ""
    if GROK_MEMORY_OFF in text:
        return file
    try:
        settings = tomllib.loads(text)
    except tomllib.TOMLDecodeError:
        return None
    memory = settings.get("memory")
    if "memory_v2" in settings or (isinstance(memory, dict) and "enabled" in memory):
        return None
    joined = text if not text or text.endswith("\n") else text + "\n"
    replace_text(file, joined + GROK_MEMORY_OFF)
    return file


def unquiet_memory(file: Path, before: str) -> bool:
    """Take out what `quiet_memory` added. False when it is no longer there
    as it was written, such as after Grok rewrote the file."""
    if not file.is_file() or is_link(file):
        return False
    text = file.read_bytes().decode("utf-8")
    if GROK_MEMORY_OFF not in text:
        return False
    rest = text.replace(GROK_MEMORY_OFF, "", 1)
    if before == "absent" and not rest.strip():
        file.unlink()
    else:
        replace_text(file, rest)
    return True


def wire(harness: str, home: Path, binary: Path) -> tuple[Path, str]:
    """Add the hook entries of one harness, replacing those of an earlier
    run. Also says what was there, for `unwire` to put back: `absent` (no
    file), `bare` (a file with no `hooks`) or `hooks`."""
    name, events = HOOKS[harness]
    file = home / name
    if is_link(file):
        raise failure(f"{file} is a link; its hooks were not changed.")
    document = read_hooks(file)
    before = "absent" if not file.is_file() else "hooks" if "hooks" in document else "bare"
    hooks = document.setdefault("hooks", {})
    if not isinstance(hooks, dict):
        raise failure(f"`hooks` in {file} is not an object; it was left as it is.")
    handler = handler_of(harness, binary)
    wanted: dict[str, list[dict[str, object]]] = {}
    for event, matcher in events.items():
        group: dict[str, object] = {"hooks": [handler]}
        if matcher is not None:
            group = {"matcher": matcher, **group}
        wanted[event] = [group]

    # Codex includes group and handler indexes in its hook trust keys.
    # Keep a complete, current registration where the harness found it.
    registered: dict[str, list[dict[str, object]]] = {}
    for event, groups in hooks.items():
        if not isinstance(groups, list):
            continue
        for group in groups:
            handlers = group.get("hooks") if isinstance(group, dict) else None
            if isinstance(handlers, list) and any(is_ours(entry) for entry in handlers):
                registered.setdefault(event, []).append(group)
    if registered == wanted:
        return file, before

    current = frozenset(
        event for event, groups in wanted.items() if registered.get(event) == groups
    )
    without_ours(document, current)
    for event, groups in wanted.items():
        if event not in current:
            hooks.setdefault(event, []).extend(groups)
    write_hooks(file, document)
    return file, before


def unwire(file: Path, before: str = "absent") -> None:
    """Take this tool's entries out of a hook file and leave what `wire`
    found: no file, a file with no `hooks`, or the `hooks` it had."""
    if not file.is_file() or is_link(file):
        return
    document = read_hooks(file)
    without_ours(document)
    if before != "hooks" and document.get("hooks") == {}:
        del document["hooks"]
    if document or before != "absent":
        write_hooks(file, document)
    else:
        file.unlink()


def codex_read_policy(binary: Path) -> bytes:
    """Bind the permission to the native executable and its guarded mode."""
    pattern = [str(binary), ["recall", "get", "index", "resume"], "--read-only"]
    return f'prefix_rule(pattern = {json.dumps(pattern)}, decision = "allow")\n'.encode()


def check_policy(file: Path, managed: dict[str, str]) -> None:
    checked_root(str(file))
    if file.exists() and (not file.is_file() or digest(file) != managed.get(str(file))):
        raise failure(f"{file} differs from the installed AKE rule; it was left as it is.")


def place_policy(file: Path, content: bytes, managed: dict[str, str]) -> None:
    check_policy(file, managed)
    checksum = hashlib.sha256(content).hexdigest()
    if file.is_file():
        if digest(file) != checksum:
            replace_text(file, content.decode())
    else:
        file.parent.mkdir(parents=True, exist_ok=True)
        with file.open("xb") as output:
            output.write(content)
    managed[str(file)] = checksum


def unplace_policies(managed: dict[str, str]) -> None:
    for name in list(managed):
        file = Path(name)
        if file.name != CODEX_READ_POLICY or file.parent.name != "rules":
            raise failure(f"{file} is not an AKE Codex rule.")
        check_policy(file, managed)
        file.unlink(missing_ok=True)
        del managed[name]
        print(f"unruled  {file}")


def place_skill(directory: Path, binary: Path, on_path: bool) -> Path:
    skill = directory / SKILL
    if is_link(skill):
        raise failure(f"{skill} is a link; the Skill is installed as a real directory.")
    skill.mkdir(parents=True, exist_ok=True)
    text = (REPOSITORY / "skills" / SKILL / "SKILL.md").read_text(encoding="utf-8")
    if not on_path:
        text += f"\n`ake` is not on PATH on this machine: run `{binary.as_posix()}` in its place.\n"
    (skill / "SKILL.md").write_text(text, encoding="utf-8", newline="\n")
    return skill / "SKILL.md"


def launchers(directory: Path, binary: Path) -> dict[Path, str]:
    """The files that make `ake` run the installed executable from a
    directory on PATH: one for each shell on Windows, a link elsewhere."""
    powershell_binary = str(binary).replace("'", "''")
    scripts = {
        directory / "ake.cmd": f'@"{binary}" %*\r\n',
        directory / "ake.ps1": (
            "if ($MyInvocation.ExpectingInput) {\r\n"
            "    $OutputEncoding = [System.Text.UTF8Encoding]::new($false)\r\n"
            f"    $input | & '{powershell_binary}' @args\r\n"
            "} else {\r\n"
            f"    & '{powershell_binary}' @args\r\n"
            "}\r\nexit $LASTEXITCODE\r\n"
        ),
        directory / "ake": f'#!/bin/sh\nexec "{binary.as_posix()}" "$@"\n',
    }
    return scripts if sys.platform == "win32" else {directory / "ake": ""}


def place_launchers(directory: Path, binary: Path, ours: list[str]) -> list[Path]:
    directory.mkdir(parents=True, exist_ok=True)
    files = launchers(directory, binary)
    for file in files:
        if (file.exists() or is_link(file)) and str(file) not in ours:
            raise failure(f"{file} exists and was not placed by this tool; it was left as it is.")
    for file, text in files.items():
        if sys.platform != "win32":
            file.unlink(missing_ok=True)
            file.symlink_to(binary)
        else:
            encoding = "utf-8-sig" if file.suffix == ".ps1" else "utf-8"
            file.write_bytes(text.encode(encoding))
    return list(files)


def commit_of() -> str | None:
    done = subprocess.run(
        ["git", "-C", str(REPOSITORY), "rev-parse", "HEAD"],
        capture_output=True,
        text=True,
        check=False,
    )
    return done.stdout.strip() if done.returncode == 0 else None


def stamp_of(binary: Path) -> str | None:
    """The commit an executable says it was built from."""
    done = subprocess.run(
        [str(binary), "capabilities"],
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=False,
        stdin=subprocess.DEVNULL,
    )
    try:
        body = json.loads(done.stdout)
    except json.JSONDecodeError:
        return None
    if not isinstance(body, dict) or body.get("ok") is not True:
        return None
    data = body.get("data")
    if not isinstance(data, dict):
        return None
    stamp = data.get("build_commit")
    return stamp if isinstance(stamp, str) else None


def wired_of(manifest: dict[str, object]) -> dict[str, str]:
    """Hook files and what each held before: a manifest written before that
    was recorded lists the files only, and they are treated as created."""
    wired = manifest.get("wired", {})
    if isinstance(wired, dict):
        return {str(file): str(before) for file, before in wired.items()}
    return {str(file): "absent" for file in wired} if isinstance(wired, list) else {}


def endpoint_of(root: Path) -> str:
    pipe = "ake-" + hashlib.sha256(str(root).encode()).hexdigest()[:16]
    return PIPES + pipe if sys.platform == "win32" else str(root / "broker.sock")


def install(arguments: argparse.Namespace) -> int:
    root = checked_root(arguments.root) if arguments.root else default_root()
    homes = harness_homes(arguments)
    source = Path(arguments.binary).resolve() if arguments.binary else built()
    if not source.is_file():
        raise failure(f"{source} is not a file. Build it with `cargo build --release`.")
    stamp = stamp_of(source)
    head = commit_of()
    if not arguments.binary and head is not None and stamp != head:
        raise failure(
            f"The built executable says it is from {stamp}, the checkout is at {head}; "
            "build it again with `cargo build --release`. Nothing was installed."
        )
    bin_dir = Path(arguments.bin_dir).resolve() if arguments.bin_dir else root / "bin"
    binary = bin_dir / EXECUTABLE
    config = bin_dir / "ake.config.json"
    manifest_path = root / "install.json"
    placed: list[str] = []
    wired: dict[str, str] = {}
    quieted: dict[str, str] = {}
    policies: dict[str, str] = {}
    if manifest_path.is_file():
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
        placed = manifest["placed"]
        wired = wired_of(manifest)
        quieted = dict(manifest.get("quieted", {}))
        policies = dict(manifest.get("codex_read_policies", {}))
    policy_file = None
    if arguments.codex_read_policy:
        if os.name != "nt" or "codex" not in homes:
            raise failure("--codex-read-policy needs the Windows Codex harness.")
        policy_file = homes["codex"] / "rules" / CODEX_READ_POLICY
        check_policy(policy_file, policies)
    elif arguments.codex_read_policy is False:
        for name in policies:
            check_policy(Path(name), policies)
        unplace_policies(policies)
    if any(
        checksum != hashlib.sha256(codex_read_policy(binary)).hexdigest()
        for name, checksum in policies.items()
        if name != str(policy_file)
    ):
        raise failure("An installed Codex rule names another binary; remove that rule first.")
    for directory in (root, bin_dir, root / "model"):
        directory.mkdir(parents=True, exist_ok=True)

    # A running broker holds the executable open, and lets go of it a moment
    # after a client that speaks its protocol has asked it to stop.
    def stop(client: Path) -> None:
        if not (client.is_file() and config.is_file()):
            return
        code, text = run(client, config, "serve", "stop")
        if code == 0 or "not accepting connections" in text:
            return
        raise failure(f"The broker is still running after {client} was asked to stop it: {text}")

    put_executable(source, binary, stop)

    entries: list[Path] = []
    if arguments.entry_dir:
        entries = place_launchers(Path(arguments.entry_dir).resolve(), binary, placed)
        placed += [str(entry) for entry in entries]
    found = shutil.which("ake")
    on_path = found is not None and Path(found).resolve() in (
        binary.resolve(),
        *(entry.resolve() for entry in entries),
    )
    document: dict[str, object] = {
        "schema_version": 1,
        "command": "ake" if on_path else binary.as_posix(),
        "data_root": str(root / "data"),
        "endpoint": endpoint_of(root),
        "credential_file": str(root / "owner.token"),
        "semantic_enabled": False,
        "max_results": 20,
        "max_output_bytes": 32768,
        "deadline_ms": 15000,
    }
    if arguments.model != "none":
        local = Path(arguments.model_source).resolve() if arguments.model_source else None
        fetch("tokenizer.json", TOKENIZER, root / "model", local)
        name = Path(TABLES[arguments.model][0]).name
        table = fetch(name, TABLES[arguments.model], root / "model", local)
        document["semantic_enabled"] = True
        document["embedding_model"] = str(table)
    config.write_text(json.dumps(document, indent=2) + "\n", encoding="utf-8")

    if not (root / "data").exists():
        code, text = run(binary, config, "store", "init")
        if code != 0:
            raise failure(f"store init failed: {text}")
    placed += [str(binary), str(config)]

    # One Skill directory when one is named, else one in each harness.
    skill_roots = (
        [Path(arguments.skill_root).resolve()]
        if arguments.skill_root
        else [home / "skills" for home in homes.values()]
    )
    for skill_root in skill_roots:
        placed.append(str(place_skill(skill_root, binary, on_path)))
    for harness, home in homes.items():
        file, before = wire(harness, home, binary)
        # What the first run found is what an uninstall puts back.
        wired.setdefault(str(file), before)
    if policy_file is not None:
        place_policy(policy_file, codex_read_policy(binary), policies)
    memory = "kept on: --keep-harness-memory"
    if "grok" in homes and not arguments.keep_harness_memory:
        config_toml = homes["grok"] / "config.toml"
        before = "present" if config_toml.is_file() else "absent"
        if quiet_memory(homes["grok"]) is None:
            memory = f"left as it is: {config_toml} sets it already or is not valid TOML"
        else:
            quieted.setdefault(str(config_toml), before)
            memory = f"off in {config_toml}"
    elif arguments.keep_harness_memory:
        for quiet, before in list(quieted.items()):
            unquiet_memory(Path(quiet), before)
            del quieted[quiet]

    manifest_path.write_text(
        json.dumps(
            {
                "placed": sorted(set(placed)),
                "wired": wired,
                "quieted": quieted,
                "codex_read_policies": policies,
                "source_commit": stamp,
                "model": MODEL if arguments.model != "none" else None,
            },
            indent=2,
        )
        + "\n",
        encoding="utf-8",
    )

    # The installed copy must answer with no configuration given to it.
    environment = {name: value for name, value in os.environ.items() if name != "AKE_CONFIG"}
    check = subprocess.run(
        [str(binary), "index", "--budget", "200"],
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=False,
        env=environment,
        stdin=subprocess.DEVNULL,
    )
    if check.returncode != 0:
        raise failure(f"The installed ake does not answer: {(check.stdout + check.stderr).strip()}")
    print(f"installed {binary} (built from {stamp})")
    print(f"store     {root / 'data'}: {check.stdout.splitlines()[0]}")
    print(f"meaning   {document.get('embedding_model', 'off: ranking by words only')}")
    for hooked in sorted(wired):
        print(f"hooks     {hooked}")
    for rule in sorted(policies):
        print(f"policy    {rule}")
    if "codex" in homes:
        print("          Check AKE hook trust in `/hooks` in the active Codex profile")
    if "grok" in homes:
        print("          Grok runs hooks in `grok -p`, and in a session once the folder is trusted")
        print(f"memory    Grok's own memory: {memory}")
    if on_path:
        print("path      `ake` on PATH is the installed one")
    else:
        print(f"path      `ake` on PATH is {found}; agents are told to run {binary.as_posix()}")
    return 0


def remove_tree(path: Path) -> None:
    """Delete a directory this tool created, never following a link out of it."""
    for entry in path.iterdir():
        if is_link(entry):
            raise failure(f"{entry} is a link; remove it by hand. Nothing below it was touched.")
        if entry.is_dir():
            remove_tree(entry)
        else:
            entry.unlink()
    path.rmdir()


def uninstall(arguments: argparse.Namespace) -> int:
    root = checked_root(arguments.root) if arguments.root else default_root()
    manifest_path = root / "install.json"
    if not manifest_path.is_file():
        raise failure(f"{manifest_path} is missing: nothing here was installed by this tool.")
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    unplace_policies(dict(manifest.get("codex_read_policies", {})))
    placed = [Path(item) for item in manifest["placed"]]
    for file, before in wired_of(manifest).items():
        unwire(Path(file), before)
        print(f"unhooked {file}")
    for file, before in manifest.get("quieted", {}).items():
        if unquiet_memory(Path(file), before):
            print(f"restored {file}: Grok's own memory follows its other settings again")
        else:
            print(f"left     {file}: the memory setting added there is no longer as written")
    for item in placed:
        # The executable is the one with its configuration beside it; the
        # launchers on PATH share its name.
        config = item.with_name("ake.config.json")
        if item.name == EXECUTABLE and item.is_file() and config.is_file():
            run(item, config, "serve", "stop")
            for aside in item.parent.glob(f"{item.name}.*.old"):
                patiently(aside.unlink, aside)
    for item in placed:
        if is_link(item) or item.is_file():
            patiently(item.unlink, item)
            print(f"removed {item}")
        # The directory goes too when the installed files were all it held.
        # Never a directory this tool was only given, such as one on PATH.
        made = item.parent.name == SKILL or root in item.parent.parents
        if made and item.parent.is_dir() and not any(item.parent.iterdir()):
            item.parent.rmdir()
    manifest_path.unlink()
    kept = [root / name for name in ("data", "model", "owner.token") if (root / name).exists()]
    if arguments.delete_data:
        for item in kept:
            if item.is_dir():
                remove_tree(item)
            else:
                item.unlink()
            print(f"removed {item}")
        if not any(root.iterdir()):
            root.rmdir()
    elif kept:
        print("kept    " + ", ".join(str(item) for item in kept) + " (--delete-data removes them)")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    add = commands.add_parser("install")
    add.add_argument("--root", help="absolute directory for the store and model")
    add.add_argument("--binary", help="the built ake executable; default: build this checkout")
    add.add_argument("--harness", default="auto", help="auto, none, or of claude,codex,grok")
    add.add_argument("--claude-home", help="default: CLAUDE_CONFIG_DIR, else ~/.claude")
    add.add_argument("--codex-home", help="default: CODEX_HOME, else ~/.codex")
    add.add_argument("--grok-home", help="default: ~/.grok")
    add.add_argument("--bin-dir", help="where the executable goes; default <root>/bin")
    add.add_argument("--entry-dir", help="a directory on PATH to place `ake` launchers in")
    add.add_argument("--skill-root", help="one Skill directory in place of each harness's own")
    add.add_argument("--model", choices=[*TABLES, "none"], default="512")
    add.add_argument("--model-source", help="directory holding the model files; no download")
    add.add_argument(
        "--codex-read-policy",
        action=argparse.BooleanOptionalAction,
        default=None,
        help="allow four guarded Windows Codex reads outside the sandbox",
    )
    add.add_argument(
        "--keep-harness-memory",
        action="store_true",
        help="leave Grok's own memory on; default: turned off in its config.toml",
    )
    remove = commands.add_parser("uninstall")
    remove.add_argument("--root")
    remove.add_argument("--delete-data", action="store_true")
    arguments = parser.parse_args()
    try:
        return install(arguments) if arguments.command == "install" else uninstall(arguments)
    except failure as error:
        print(f"error: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
