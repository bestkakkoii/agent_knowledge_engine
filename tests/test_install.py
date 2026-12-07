"""The parts of the installer that decide what is kept and what is removed."""

from __future__ import annotations

import hashlib
import tempfile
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

    def test_a_relative_root_is_refused(self) -> None:
        with self.assertRaises(install.failure):
            install.checked_root("relative/place")


if __name__ == "__main__":
    unittest.main()
