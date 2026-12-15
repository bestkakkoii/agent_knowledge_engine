"""The parts of the installer that decide what is kept and what is removed."""

from __future__ import annotations

import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path
from unittest import mock

from tools import install


class installer(unittest.TestCase):
    def setUp(self) -> None:
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name).resolve()

    def test_a_model_file_is_kept_only_when_it_matches_its_recorded_hash(self) -> None:
        source, target = self.root / "source", self.root / "model"
        source.mkdir()
        target.mkdir()
        (source / "table.bin").write_bytes(b"table")
        good = ("table.bin", 5, hashlib.sha256(b"table").hexdigest())
        self.assertEqual(install.fetch("table.bin", good, target, source), target / "table.bin")
        (target / "table.bin").unlink()
        with self.assertRaises(install.failure):
            install.fetch("table.bin", ("table.bin", 5, "0" * 64), target, source)
        self.assertEqual(list(target.iterdir()), [])

    def test_removal_stops_at_a_link_and_leaves_what_it_points_to(self) -> None:
        outside = self.root / "outside"
        outside.mkdir()
        (outside / "kept.txt").write_text("kept", encoding="utf-8")
        data = self.root / "data"
        (data / "inner").mkdir(parents=True)
        (data / "inner" / "file").write_text("x", encoding="utf-8")
        try:
            (data / "link").symlink_to(outside, target_is_directory=True)
        except OSError:
            self.skipTest("this account cannot create symbolic links")
        with self.assertRaises(install.failure):
            install.remove_tree(data)
        self.assertEqual((outside / "kept.txt").read_text(encoding="utf-8"), "kept")
        (data / "link").unlink()
        install.remove_tree(data)
        self.assertFalse(data.exists())

    def test_hooks_are_added_beside_what_a_harness_holds_and_taken_out_alone(self) -> None:
        home = self.root / "claude"
        home.mkdir()
        settings = home / "settings.json"
        theirs = {"type": "command", "command": "orca hook session-start"}
        before = {"model": "any", "hooks": {"SessionStart": [{"hooks": [theirs]}]}}
        settings.write_text(json.dumps(before), encoding="utf-8")
        binary = self.root / "bin" / "ake.exe"

        self.assertEqual(install.wire("claude", home, binary), (settings, "hooks"))
        install.wire("claude", home, binary)
        after = json.loads(settings.read_text(encoding="utf-8"))
        command = f"{binary.as_posix()} hook"
        self.assertEqual(after["model"], "any")
        self.assertEqual(
            [group["hooks"][0]["command"] for group in after["hooks"]["SessionStart"]],
            ["orca hook session-start", command],
        )
        self.assertEqual(after["hooks"]["PreToolUse"][0]["matcher"], "Write|Bash|PowerShell")
        self.assertEqual(after["hooks"]["PostToolUse"][0]["matcher"], "Write|Edit|MultiEdit")
        self.assertEqual(sorted(after["hooks"]), sorted(install.HOOKS["claude"][1]))

        install.unwire(settings, "hooks")
        self.assertEqual(json.loads(settings.read_text(encoding="utf-8")), before)

        # A file this tool created alone goes away with its entries.
        created, found = install.wire("grok", home, binary)
        self.assertEqual((created, found), (home / "hooks" / "ake.json", "absent"))
        install.unwire(created, found)
        self.assertFalse(created.exists())

    def test_reinstall_keeps_existing_codex_hook_indexes(self) -> None:
        binary = self.root / "ake.exe"
        file, _ = install.wire("codex", self.root, binary)
        document = json.loads(file.read_text(encoding="utf-8"))
        theirs = {"hooks": [{"type": "command", "command": "another hook"}]}
        document["hooks"]["SessionStart"].append(theirs)
        original = json.dumps(document)
        file.write_text(original, encoding="utf-8")

        install.wire("codex", self.root, binary)
        self.assertEqual(file.read_text(encoding="utf-8"), original)

        # Repairing one event leaves the position of another alone.
        del document["hooks"]["PostCompact"]
        file.write_text(json.dumps(document), encoding="utf-8")
        install.wire("codex", self.root, binary)
        self.assertEqual(json.loads(file.read_text(encoding="utf-8")), json.loads(original))

        # A changed registration is still reconciled.
        replacement = binary.with_name("other") / "ake.exe"
        install.wire("codex", self.root, replacement)
        groups = json.loads(file.read_text(encoding="utf-8"))["hooks"]["SessionStart"]
        self.assertEqual(groups, [theirs, {"hooks": [install.handler_of("codex", replacement)]}])

    def test_codex_read_rule_is_scoped_and_removes_only_the_installed_rule(self) -> None:
        binary = self.root / "bin" / "ake.exe"
        file = self.root / "rules" / install.CODEX_READ_POLICY
        content = install.codex_read_policy(binary)
        pattern, _ = json.JSONDecoder().raw_decode(
            content.decode().removeprefix("prefix_rule(pattern = ")
        )
        self.assertEqual(
            pattern, [str(binary), ["recall", "get", "index", "resume"], "--read-only"]
        )
        state: dict[str, str] = {}
        install.place_policy(file, content, state)
        install.place_policy(file, content, state)
        other = file.with_name("default.rules")
        other.write_text("# owner rules\n", encoding="utf-8")
        file.write_bytes(content + b"# owner edit")
        with self.assertRaises(install.failure):
            install.unplace_policies(state)
        self.assertEqual(file.read_bytes(), content + b"# owner edit")
        file.write_bytes(content)
        install.unplace_policies(state)
        self.assertEqual(state, {})
        self.assertFalse(file.exists())
        self.assertEqual(other.read_text(encoding="utf-8"), "# owner rules\n")

    def test_the_new_executable_takes_the_place_of_the_old_and_nothing_is_left_aside(
        self,
    ) -> None:
        source, binary = self.root / "new.exe", self.root / "bin" / "ake.exe"
        binary.parent.mkdir()
        source.write_bytes(b"new")
        binary.write_bytes(b"old")
        aside = binary.with_name("ake.exe.1.old")
        aside.write_bytes(b"older")
        stops: list[Path] = []
        install.put_executable(source, binary, stops.append)
        self.assertEqual(binary.read_bytes(), b"new")
        self.assertEqual(stops, [binary])
        self.assertEqual(sorted(path.name for path in binary.parent.iterdir()), ["ake.exe"])

    def test_a_locked_executable_is_stopped_by_the_one_moved_aside(self) -> None:
        source, binary = self.root / "new.exe", self.root / "bin" / "ake.exe"
        binary.parent.mkdir()
        source.write_bytes(b"new")
        binary.write_bytes(b"old")
        stops: list[Path] = []
        copies = 0
        real_copy = shutil.copyfile

        def copyfile(src: Path, dst: Path) -> object:
            nonlocal copies
            copies += 1
            if copies <= 50:
                raise PermissionError("in use")
            return real_copy(src, dst)

        with (
            mock.patch("tools.install.shutil.copyfile", copyfile),
            mock.patch("tools.install.time.sleep"),
            mock.patch("tools.install.sys.platform", "win32"),
        ):
            install.put_executable(source, binary, stops.append)
        self.assertEqual(binary.read_bytes(), b"new")
        self.assertEqual(stops[0], binary)
        self.assertEqual(stops[2], binary)
        self.assertTrue(stops[1].name.startswith("ake.exe.") and stops[1].name.endswith(".old"))
        self.assertEqual([path.name for path in binary.parent.iterdir()], ["ake.exe"])

    def test_a_broker_that_still_answers_puts_the_old_executable_back(self) -> None:
        source, binary = self.root / "new.exe", self.root / "bin" / "ake.exe"
        binary.parent.mkdir()
        source.write_bytes(b"new")
        binary.write_bytes(b"old")
        stops: list[Path] = []
        copies = 0
        real_copy = shutil.copyfile

        def copyfile(src: Path, dst: Path) -> object:
            nonlocal copies
            copies += 1
            if copies <= 50:
                raise PermissionError("in use")
            return real_copy(src, dst)

        def stop(client: Path) -> None:
            stops.append(client)
            if len(stops) == 3:
                raise install.failure("still answering")

        with (
            mock.patch("tools.install.shutil.copyfile", copyfile),
            mock.patch("tools.install.time.sleep"),
            mock.patch("tools.install.sys.platform", "win32"),
            self.assertRaises(install.failure),
        ):
            install.put_executable(source, binary, stop)
        self.assertEqual(binary.read_bytes(), b"old")
        left = list(binary.parent.glob("ake.exe.*.old"))
        self.assertEqual([path.read_bytes() for path in left], [b"old"])

    def test_the_commit_stamp_comes_from_a_success_envelope(self) -> None:
        binary = self.root / "ake.exe"
        binary.write_bytes(b"x")
        answers = [
            json.dumps({"ok": True, "trace_id": "ab" * 16, "data": {"build_commit": "abc123"}}),
            json.dumps(
                {"ok": False, "trace_id": "ab" * 16, "code": "ake.cli.command_not_recognized"}
            ),
            json.dumps({"build_commit": "abc123"}),
            "not json",
        ]

        def run(*_args: object, **_kwargs: object) -> object:
            class done:
                stdout = answers.pop(0)

            return done()

        with mock.patch("tools.install.subprocess.run", run):
            self.assertEqual(install.stamp_of(binary), "abc123")
            self.assertIsNone(install.stamp_of(binary))
            self.assertIsNone(install.stamp_of(binary))
            self.assertIsNone(install.stamp_of(binary))

    def test_grok_memory_is_turned_off_and_put_back_unless_the_user_set_it(self) -> None:
        home = self.root / "grok"
        home.mkdir()
        config = home / "config.toml"
        held = '[models]\ndefault = "any"'
        config.write_bytes(held.encode("utf-8"))

        self.assertEqual(install.quiet_memory(home), config)
        self.assertEqual(install.quiet_memory(home), config)
        text = config.read_bytes().decode("utf-8")
        self.assertEqual(text.count("[memory_v2]"), 1)
        self.assertIs(tomllib.loads(text)["memory_v2"]["enabled"], False)
        self.assertTrue(install.unquiet_memory(config, "present"))
        self.assertEqual(config.read_bytes().decode("utf-8"), held + "\n")

        # A file this tool created goes away with the setting.
        config.unlink()
        self.assertEqual(install.quiet_memory(home), config)
        self.assertTrue(install.unquiet_memory(config, "absent"))
        self.assertFalse(config.exists())

        # A setting the user made, or a file Grok rewrote, is left as it is.
        for theirs in ("[memory_v2]\nenabled = true\n", "[memory]\nenabled = true\n"):
            config.write_text(theirs, encoding="utf-8")
            self.assertIsNone(install.quiet_memory(home))
            self.assertEqual(config.read_text(encoding="utf-8"), theirs)
            self.assertFalse(install.unquiet_memory(config, "present"))
            self.assertEqual(config.read_text(encoding="utf-8"), theirs)

    def test_what_a_hook_file_held_is_put_back_as_it_was(self) -> None:
        binary = self.root / "ake.exe"
        for held in ('{"hooks": {}}', '{"model": "any"}', "{}"):
            home = self.root / str(len(held))
            home.mkdir()
            file = home / "settings.json"
            file.write_text(held, encoding="utf-8")
            _, found = install.wire("claude", home, binary)
            install.unwire(file, found)
            self.assertEqual(json.loads(file.read_text(encoding="utf-8")), json.loads(held), held)

    def test_text_outside_ascii_in_a_hook_file_is_kept_as_written(self) -> None:
        settings = self.root / "settings.json"
        settings.write_text('{"note": "café 設定"}', encoding="utf-8")
        install.wire("claude", self.root, self.root / "ake.exe")
        self.assertIn("café 設定", settings.read_text(encoding="utf-8"))

    def test_a_hook_file_that_is_not_json_is_left_as_it_is(self) -> None:
        settings = self.root / "settings.json"
        settings.write_text("{ // comment", encoding="utf-8")
        with self.assertRaises(install.failure):
            install.wire("claude", self.root, self.root / "ake.exe")
        self.assertEqual(settings.read_text(encoding="utf-8"), "{ // comment")

    def test_each_harness_gets_the_command_its_shell_can_run(self) -> None:
        spaced = Path("C:/Program Files/ake/ake.exe")
        command = {
            harness: install.handler_of(harness, spaced).get("command") for harness in install.HOOKS
        }
        self.assertEqual(command["claude"], f'"{spaced.as_posix()}" hook')
        self.assertEqual(command["codex"], f'"{spaced}" hook')
        # Grok is given the program and its argument apart, and starts no shell.
        self.assertEqual(command["grok"], spaced.as_posix())
        self.assertEqual(install.handler_of("grok", spaced)["args"], ["hook"])
        for harness in install.HOOKS:
            self.assertTrue(install.is_ours(install.handler_of(harness, spaced)), harness)
        # The forms earlier versions wrote for Grok are still taken out.
        self.assertTrue(install.is_ours({"command": f'& "{spaced}" hook'}))
        self.assertTrue(install.is_ours({"command": f"{spaced} hook"}))
        self.assertFalse(install.is_ours({"command": "orca", "args": ["hook"]}))
        self.assertFalse(install.is_ours({"command": "orca hook"}))

    def test_a_relative_root_is_refused(self) -> None:
        with self.assertRaises(install.failure):
            install.checked_root("relative/place")

    @unittest.skipUnless(sys.platform == "win32", "Windows PowerShell entry point")
    def test_powershell_entrypoint_preserves_literal_arguments_and_exit_code(self) -> None:
        pwsh = shutil.which("pwsh")
        self.assertIsNotNone(pwsh, "The Windows verifier needs PowerShell")
        assert pwsh is not None
        entry = self.root / "entry"
        placed = install.place_launchers(entry, Path(sys.executable), [])
        self.assertIn(entry / "ake.ps1", placed)
        env = dict(os.environ, PATH=str(entry) + os.pathsep + os.environ["PATH"])
        command = """
if ((Get-Command ake).Name -ne 'ake.ps1') { exit 80 }
ake -c 'import json,sys; print(json.dumps(sys.argv[1:])); sys.exit(4)' '<placeholder>' 'left&right'
exit $LASTEXITCODE
"""
        result = subprocess.run(
            [pwsh, "-NoProfile", "-NonInteractive", "-Command", command],
            env=env,
            capture_output=True,
            text=True,
            check=False,
            timeout=20,
        )
        self.assertEqual(result.returncode, 4, result.stderr)
        self.assertEqual(json.loads(result.stdout), ["<placeholder>", "left&right"])

        piped = subprocess.run(
            [
                pwsh,
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "([char]0x6E2C).ToString() | ake -c "
                "'import sys; print(sys.stdin.buffer.read().decode().strip().encode().hex())'",
            ],
            env=env,
            capture_output=True,
            text=True,
            check=False,
            timeout=20,
        )
        self.assertEqual(piped.returncode, 0, piped.stderr)
        self.assertEqual(piped.stdout.strip(), "e6b8ac")


if __name__ == "__main__":
    unittest.main()
