"""Install or remove `ake` on one machine.

    python tools/install.py install --root <dir> --binary <built ake>
    python tools/install.py uninstall --root <dir> [--delete-data]

`install` places, and records in `<root>/install.json`:

    <bin dir>/ake[.exe]          the executable (default <root>/bin)
    <bin dir>/ake.config.json    the configuration the executable reads
    <root>/model/                the embedding table and its tokenizer.json
    <root>/data/                 the store, created by `ake store init`
    <root>/owner.token           the owner credential
    <skill root>/agent-knowledge-engine/SKILL.md   when --skill-root is given

It never edits PATH or the environment: it reports whether `ake` on PATH is
the installed one. Running it again updates the executable, the Skill and
the model and keeps the store. `uninstall` removes what `install` placed and
keeps the store, the model and the credential unless `--delete-data` is given.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import time
import urllib.request
from collections.abc import Callable
from pathlib import Path

REPOSITORY = Path(__file__).resolve().parent.parent
SKILL = "agent-knowledge-engine"
PIPES = chr(92) * 2 + "." + chr(92) + "pipe" + chr(92)
MODEL = "https://huggingface.co/hotchpotch/bekko-static-embedding-v1/resolve/c18167b8f244c1bc6de21ce9b710bac8a29c4615/"
# name in the model directory: (path under MODEL, bytes, SHA-256); see docs/dependencies.md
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


def endpoint_of(root: Path) -> str:
    pipe = "ake-" + hashlib.sha256(str(root).encode()).hexdigest()[:16]
    return PIPES + pipe if sys.platform == "win32" else str(root / "broker.sock")


def install(arguments: argparse.Namespace) -> int:
    root = checked_root(arguments.root)
    source = Path(arguments.binary).resolve()
    if not source.is_file():
        raise failure(f"{source} is not a file. Build it with `cargo build --release`.")
    bin_dir = Path(arguments.bin_dir).resolve() if arguments.bin_dir else root / "bin"
    binary = bin_dir / source.name
    config = bin_dir / "ake.config.json"
    manifest_path = root / "install.json"
    placed: list[str] = []
    if manifest_path.is_file():
        placed = json.loads(manifest_path.read_text(encoding="utf-8"))["placed"]
    for directory in (root, bin_dir, root / "model"):
        directory.mkdir(parents=True, exist_ok=True)

    # A running broker holds the executable open, and lets go of it a moment
    # after it has answered the stop.
    if binary.is_file() and config.is_file():
        run(binary, config, "serve", "stop")
    patiently(lambda: shutil.copyfile(source, binary), binary)
    shutil.copymode(source, binary)

    document: dict[str, object] = {
        "schema_version": 1,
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

    if arguments.skill_root:
        skill = Path(arguments.skill_root).resolve() / SKILL
        if is_link(skill):
            raise failure(f"{skill} is a link; the Skill is installed as a real directory.")
        skill.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(REPOSITORY / "skills" / SKILL / "SKILL.md", skill / "SKILL.md")
        placed.append(str(skill / "SKILL.md"))

    manifest_path.write_text(
        json.dumps({"placed": sorted(set(placed))}, indent=2) + "\n", encoding="utf-8"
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
    print(f"installed {binary}")
    print(f"store     {root / 'data'}: {check.stdout.splitlines()[0]}")
    print(f"meaning   {document.get('embedding_model', 'off: ranking by words only')}")
    found = shutil.which("ake")
    if found is None or Path(found).resolve() != binary:
        print(f"path      `ake` on PATH is {found}; add {bin_dir} to PATH or call {binary}")
    else:
        print("path      `ake` on PATH is the installed one")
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
    root = checked_root(arguments.root)
    manifest_path = root / "install.json"
    if not manifest_path.is_file():
        raise failure(f"{manifest_path} is missing: nothing here was installed by this tool.")
    placed = [
        Path(item) for item in json.loads(manifest_path.read_text(encoding="utf-8"))["placed"]
    ]
    configs = [item for item in placed if item.name == "ake.config.json" and item.is_file()]
    for item in placed:
        if item.stem == "ake" and item.is_file() and configs:
            run(item, configs[0], "serve", "stop")
    for item in placed:
        if item.is_file() and not is_link(item):
            patiently(item.unlink, item)
            print(f"removed {item}")
        # The directory goes too when the installed files were all it held.
        if item.parent.is_dir() and not any(item.parent.iterdir()):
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
    add.add_argument("--root", required=True, help="absolute directory for the store and model")
    add.add_argument("--binary", required=True, help="the built ake executable")
    add.add_argument("--bin-dir", help="where the executable goes; default <root>/bin")
    add.add_argument("--skill-root", help="directory of agent Skills to place the Skill in")
    add.add_argument("--model", choices=[*TABLES, "none"], default="512")
    add.add_argument("--model-source", help="directory holding the model files; no download")
    remove = commands.add_parser("uninstall")
    remove.add_argument("--root", required=True)
    remove.add_argument("--delete-data", action="store_true")
    arguments = parser.parse_args()
    try:
        return install(arguments) if arguments.command == "install" else uninstall(arguments)
    except failure as error:
        print(f"error: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
