import io
import re
import sys
import unittest
from contextlib import redirect_stderr
from pathlib import Path
from unittest.mock import patch

from tools import (
    check_store_compatibility,
    install,
    lock_verification_sources,
    measure_broker_load,
    measure_recall_quality,
)
from verification_tools import create_verification_environment


def cli_tables(source: str) -> tuple[set[str], set[str]]:
    commands = source.split("const COMMANDS:", 1)[1].split("];", 1)[0]
    parser = source.split("fn parse(", 1)[1].split("\n}", 1)[0]
    return set(re.findall(r'"([^"]+)"', commands)), set(re.findall(r'"(-[\w-]+)"', parser))


class Help(unittest.TestCase):
    def test_every_command_and_flag_has_help(self) -> None:
        pages = Path("src/page_commands.rs").read_text(encoding="utf-8")
        records = Path("src/record_and_admin_commands.rs").read_text(encoding="utf-8")
        commands, flags = cli_tables(pages)
        engine, options = cli_tables(records)
        help_text = pages.split("pub const HELP:", 1)[1].split('";', 1)[0]
        self.assertEqual(commands, set(re.findall(r"^  ake ([\w-]+)", help_text, re.M)))
        contract = Path("docs/record_commands_and_transport.md").read_text(encoding="utf-8")
        table = contract.split("## Commands", 1)[1].split("\n\nThese commands", 1)[0]
        self.assertEqual(engine, set(re.findall(r"^\| `([a-z -]+)`", table, re.M)))
        self.assertIn("COMMANDS.join(", records.split("fn print_help()", 1)[1])
        help_text += records.split("fn print_help()", 1)[1].split("\n}", 1)[0]
        self.assertEqual(flags | options, set(re.findall(r"(?<!\w)-[\w-]+", help_text)))

    def test_retired_environment_names_are_never_read(self) -> None:
        for path in [*Path("src").rglob("*.rs"), *Path("tools").glob("*.py")]:
            source = path.read_text(encoding="utf-8")
            for name in ("AKE_CONFIG", "AKE_FAULT", "AKE_BROKER_STARTUP_REPORT"):
                with self.subTest(path=path, name=name):
                    self.assertNotRegex(source, rf"\b{name}\b")

    def test_tools_reject_retired_flags(self) -> None:
        for tool, required, flags in [
            (create_verification_environment, "--destination x", ["--github-env"]),
            (
                install,
                "install",
                [
                    "--root x",
                    "--entry-dir x",
                    "--skill-root x",
                    "--model 512",
                    "--model-source x",
                    "--codex-read-policy",
                    "--no-codex-read-policy",
                    "--keep-harness-memory",
                ],
            ),
            (install, "uninstall", ["--root x"]),
            (
                measure_recall_quality,
                "--binary x --corpus x --tasks x",
                ["--budget 200", "--pages 2", "--misses", "--model x"],
            ),
            (lock_verification_sources, "", ["--check", "--write"]),
            (
                check_store_compatibility,
                "--earlier-binary x --later-binary y",
                ["--old x", "--new y"],
            ),
            (measure_broker_load, "--binary x --store-root x", ["--root x"]),
        ]:
            for flag in flags:
                argv = [tool.__name__, *required.split(), *flag.split(), "--invalid"]
                with self.subTest(argv=argv), patch.object(sys, "argv", argv):
                    errors = io.StringIO()
                    with redirect_stderr(errors), self.assertRaises(SystemExit) as raised:
                        tool.main()
                    self.assertEqual(raised.exception.code, 2)
                    self.assertIn(f"unrecognized arguments: {flag}", errors.getvalue())
