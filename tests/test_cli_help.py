import re
import unittest
from pathlib import Path


def cli_tables(source: str) -> tuple[set[str], set[str]]:
    commands = source.split("const COMMANDS:", 1)[1].split("];", 1)[0]
    parser = source.split("fn parse(", 1)[1].split("\n}", 1)[0]
    return set(re.findall(r'"([^"]+)"', commands)), set(re.findall(r'"(-[-a-z]+)"', parser))


class Help(unittest.TestCase):
    def test_every_command_and_flag_has_help(self) -> None:
        pages = Path("src/page_commands.rs").read_text(encoding="utf-8")
        records = Path("src/record_and_admin_commands.rs").read_text(encoding="utf-8")
        commands, flags = cli_tables(pages)
        engine, options = cli_tables(records)
        help_text = pages.split("pub const HELP:", 1)[1].split('";', 1)[0]
        self.assertEqual(commands, set(re.findall(r"^  ake ([a-z-]+)", help_text, re.M)))
        contract = Path("docs/record_commands_and_transport.md").read_text(encoding="utf-8")
        table = contract.split("## Commands", 1)[1].split("\n\nThese commands", 1)[0]
        self.assertEqual(engine, set(re.findall(r"^\| `([a-z -]+)`", table, re.M)))
        self.assertIn("COMMANDS.join(", records.split("fn print_help()", 1)[1])
        help_text += records.split("fn print_help()", 1)[1].split("\n}", 1)[0]
        self.assertEqual(flags | options, set(re.findall(r"(?<!\w)-[-a-z]+", help_text)))
