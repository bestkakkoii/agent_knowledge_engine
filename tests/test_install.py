"""The parts of the installer that decide what is kept and what is removed."""

from __future__ import annotations

import hashlib
import json
import tempfile
import tomllib
import unittest
from pathlib import Path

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

    def test_the_new_executable_takes_the_place_of_the_old_and_nothing_is_left_aside(
        self,
    ) -> None:
        source, binary = self.root / "new.exe", self.root / "bin" / "ake.exe"
        binary.parent.mkdir()
        source.write_bytes(b"new")
        binary.write_bytes(b"old")
        aside = binary.with_name("ake.exe.1.old")
        aside.write_bytes(b"older")
        stops: list[int] = []
        install.put_executable(source, binary, lambda: stops.append(1))
        self.assertEqual(binary.read_bytes(), b"new")
        self.assertEqual(stops, [1])
        self.assertEqual(sorted(path.name for path in binary.parent.iterdir()), ["ake.exe"])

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


if __name__ == "__main__":
    unittest.main()
