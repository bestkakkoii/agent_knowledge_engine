"""`ake recall --json` answers with a success envelope."""

from __future__ import annotations

import json
import unittest
from pathlib import Path
from unittest import mock

from tools import measure_recall_quality


class recall_envelope(unittest.TestCase):
    def test_hits_and_tokens_come_from_the_envelope(self) -> None:
        body = {
            "ok": True,
            "trace_id": "ab" * 16,
            "data": {"hits": [{"key": "one"}, {"key": "two"}], "used_tokens": 12},
        }
        with mock.patch.object(measure_recall_quality, "run", return_value=(0, json.dumps(body))):
            found = measure_recall_quality.ask("ake", Path("config"), "task", ["one"], [])
        self.assertEqual((found.found, found.returned, found.tokens), (1, 2, 12))

    def test_a_bare_document_is_refused(self) -> None:
        bare = {"hits": [{"key": "one"}], "used_tokens": 1}
        with (
            mock.patch.object(measure_recall_quality, "run", return_value=(0, json.dumps(bare))),
            self.assertRaises(SystemExit),
        ):
            measure_recall_quality.ask("ake", Path("config"), "task", ["one"], [])


if __name__ == "__main__":
    unittest.main()
