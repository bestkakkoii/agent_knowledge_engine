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
        self.assertEqual(
            rust_findings("src/store.rs", "use crate :: broker;\n"),
            ["src/store.rs:1: wrong_import_direction: broker"],
        )

    def test_readme_rejects_missing_path(self) -> None:
        self.assertEqual(
            readme_findings("[Missing](docs/missing.md)\n", {"README_AI.md"}),
            ["README_AI.md:1: dead_path: docs/missing.md"],
        )

    def test_source_in_docs_is_rejected(self) -> None:
        with patch("tools.check_source.repository_files", return_value={"docs/misplaced.rs"}):
            self.assertIn("docs/misplaced.rs: wrong_place", check(Path()))
