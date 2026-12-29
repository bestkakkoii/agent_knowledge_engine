import unittest
from pathlib import Path
from unittest.mock import patch

from tools.check_source import check, readme_findings, rust_findings, source_findings


class SourceRulesTests(unittest.TestCase):
    def test_ordinary_comments_are_rejected(self) -> None:
        self.assertEqual(
            source_findings("src/store.rs", 'fn f() { let _s = r#"// data"#; } // ordinary\n'),
            ["src/store.rs:1: ordinary_comment"],
        )
        self.assertEqual(
            source_findings("tools/verify.py", 'value = "# data"  # ordinary\n'),
            ["tools/verify.py:1: ordinary_comment"],
        )

    def test_rust_docs_and_literals_are_allowed(self) -> None:
        self.assertEqual(
            rust_findings("src/store.rs", '/// Public item.\npub const A: &str = "/* data */";'),
            [],
        )

    def test_storage_cannot_import_the_broker(self) -> None:
        for root in ("crate", "super"):
            with self.subTest(root=root):
                self.assertEqual(
                    rust_findings("src/store.rs", f"use {root} :: broker;\n"),
                    ["src/store.rs:1: wrong_import_direction: broker"],
                )

    def test_toml_rejects_inline_comments_and_preserves_string_hashes(self) -> None:
        sample = 'value = "# data" # ordinary\nscript = """\n# data\n""" # ordinary\n'
        self.assertEqual(
            source_findings("pyproject.toml", sample),
            ["pyproject.toml:1: ordinary_comment", "pyproject.toml:4: ordinary_comment"],
        )

    def test_workflow_rejects_inline_comments_and_preserves_scalar_hashes(self) -> None:
        sample = (
            'name: "# data" # ordinary\n'
            "value: plain#data\n"
            "run: | # ordinary\n"
            "  # data\n"
            "  echo 'data' # still part of the script\n"
            "other: >-\n"
            "    # data\n"
            "  # ordinary\n"
            'quoted: "first line\n'
            '  # data" # ordinary\n'
            "steps:\n"
            "  - run: |2\n"
            "      # data\n"
            "    # ordinary\n"
        )
        self.assertEqual(
            source_findings(".github/workflows/ci.yml", sample),
            [f".github/workflows/ci.yml:{line}: ordinary_comment" for line in (1, 3, 8, 10, 14)],
        )

    def test_readme_rejects_missing_path(self) -> None:
        self.assertEqual(
            readme_findings("[Missing](docs/missing.md)\n", {"README_AI.md"}),
            ["README_AI.md:1: dead_path: docs/missing.md"],
        )

    def test_ini_style_rejects_full_line_comments_and_preserves_values(self) -> None:
        sample = (
            "# ordinary\n"
            "[section]\n"
            "  ; ordinary\n"
            'quoted = "# value; data"\n'
            "literal = value # data; still data\n"
        )
        for name in (".editorconfig", "settings.ini"):
            with self.subTest(name=name):
                self.assertEqual(
                    source_findings(name, sample),
                    [f"{name}:1: ordinary_comment", f"{name}:3: ordinary_comment"],
                )

    def test_source_in_docs_is_rejected(self) -> None:
        with patch("tools.check_source.repository_files", return_value={"docs/misplaced.rs"}):
            self.assertIn("docs/misplaced.rs: wrong_place", check(Path()))
