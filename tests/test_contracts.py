"""Mutation regressions for offline integrity; no runtime/security boundary claims."""

from __future__ import annotations

import base64
import copy
import hashlib
import io
import json
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from typing import cast

from tools.check_contracts import (
    contract_checker,
    contract_error,
    json_object,
    json_value,
    main,
    max_file_bytes,
    parse_document,
    read_document,
    repository_root,
    validation_scope,
)


def objects(value: json_value) -> list[json_object]:
    return cast(list[json_object], value)


def object_value(value: json_value) -> json_object:
    return cast(json_object, value)


class contract_tests(unittest.TestCase):
    schema: json_value
    checker: contract_checker
    fixture: json_object

    @classmethod
    def setUpClass(cls) -> None:
        cls.schema = read_document(repository_root / "contracts" / "wire_record_schema.json")
        cls.checker = contract_checker(cls.schema)
        cls.fixture = object_value(
            read_document(repository_root / "examples" / "knowledge_bundle.json")
        )

    def bundle(self) -> json_object:
        return copy.deepcopy(self.fixture)

    def batch(self, bundle: json_object | None = None) -> json_object:
        source = self.bundle() if bundle is None else copy.deepcopy(bundle)
        return {
            "schema_version": 1,
            "object_type": "commit_batch",
            "namespace_id": source["namespace_id"],
            "expected_generation_epoch": source["generation_epoch"],
            "policy_revision": 1,
            "idempotency_key": "8" * 32,
            "expected_heads": [
                {"record_id": item["record_id"], "revision_id": item["parent_revision_id"]}
                for item in objects(source["revisions"])
            ],
            "read_set": [],
            "evidence": source["evidence"],
            "revisions": source["revisions"],
            "withdrawals": source["withdrawals"],
        }

    def codes(self, document: json_value) -> set[str]:
        return {issue.code for issue in self.checker.validate(document)}

    def second_record(self, bundle: json_object) -> json_object:
        revision = copy.deepcopy(objects(bundle["revisions"])[0])
        revision["record_id"] = "1" * 32
        revision["revision_id"] = "2" * 32
        revision["key"] = "engineering.second_record"
        objects(bundle["revisions"]).append(revision)
        objects(bundle["heads"]).append(
            {"record_id": revision["record_id"], "revision_id": revision["revision_id"]}
        )
        return revision

    def second_revision(self, bundle: json_object) -> json_object:
        first = objects(bundle["revisions"])[0]
        revision = copy.deepcopy(first)
        revision["revision_number"] = 2
        revision["parent_revision_id"] = first["revision_id"]
        revision["revision_id"] = "3" * 32
        revision["created_at"] = "2026-12-07T00:00:01Z"
        objects(bundle["revisions"]).append(revision)
        objects(bundle["heads"])[0]["revision_id"] = revision["revision_id"]
        return revision

    def test_synthetic_bundle_and_valid_revision_chain(self) -> None:
        bundle = self.bundle()
        self.assertEqual(self.codes(bundle), set())
        self.second_revision(bundle)
        self.second_record(bundle)
        self.assertEqual(self.codes(bundle), set())

    def test_raw_bytes_base64_and_exact_digest(self) -> None:
        bundle = self.bundle()
        evidence = objects(bundle["evidence"])[0]
        raw = b"\x00\xff\r\nraw bytes"
        evidence["encoding"] = "base64"
        evidence["media_type"] = "application/octet-stream"
        evidence["body"] = base64.b64encode(raw).decode("ascii")
        evidence["body_sha256"] = hashlib.sha256(raw).hexdigest()
        objects(objects(bundle["revisions"])[0]["citations"])[0]["sha256"] = evidence["body_sha256"]
        self.assertEqual(self.codes(bundle), set())
        evidence["body"] = "YQ==\n"
        self.assertIn("invalid_base64", self.codes(bundle))
        evidence["body"] = "YR=="
        self.assertIn("noncanonical_base64", self.codes(bundle))

    def test_tampered_unicode_content_and_digest(self) -> None:
        for field in ("evidence", "revisions"):
            with self.subTest(field=field):
                bundle = self.bundle()
                objects(bundle[field])[0]["body"] = "Changed bytes 改變"
                self.assertIn("digest_mismatch", self.codes(bundle))

    def test_duplicate_object_and_revision_identities(self) -> None:
        for field in ("evidence", "revisions"):
            with self.subTest(field=field):
                bundle = self.bundle()
                objects(bundle[field]).append(copy.deepcopy(objects(bundle[field])[0]))
                self.assertIn("duplicate_id", self.codes(bundle))
        bundle = self.bundle()
        revision = self.second_revision(bundle)
        revision["revision_number"] = 1
        revision["parent_revision_id"] = None
        self.assertIn("duplicate_revision_number", self.codes(bundle))

    def test_namespace_cannot_be_mixed(self) -> None:
        for field in ("evidence", "revisions"):
            with self.subTest(field=field):
                bundle = self.bundle()
                objects(bundle[field])[0]["namespace_id"] = "9" * 32
                self.assertIn("namespace_mismatch", self.codes(bundle))

    def test_revision_aliases(self) -> None:
        # A page an agent writes carries the other names it is asked by.
        bundle = self.bundle()
        revision = objects(bundle["revisions"])[0]
        revision["aliases"] = ["build cap", "cargo jobs"]
        self.assertNotIn("schema_violation", self.codes(bundle))
        revision["aliases"] = ["name"] * 17
        self.assertIn("schema_violation", self.codes(bundle))
        revision["aliases"] = [""]
        self.assertIn("schema_violation", self.codes(bundle))

    def test_missing_evidence_and_forged_citation(self) -> None:
        bundle = self.bundle()
        citation = objects(objects(bundle["revisions"])[0]["citations"])[0]
        citation["evidence_id"] = "9" * 32
        self.assertIn("missing_evidence", self.codes(bundle))
        citation["evidence_id"] = objects(bundle["evidence"])[0]["evidence_id"]
        citation["sha256"] = "0" * 64
        self.assertIn("citation_digest_mismatch", self.codes(bundle))

    def test_parent_identity_sequence_and_chronology(self) -> None:
        cases: tuple[tuple[str, json_value, str], ...] = (
            ("parent_revision_id", "9" * 32, "missing_parent"),
            ("revision_number", 3, "invalid_revision_sequence"),
            ("created_at", "2026-12-06T00:00:00Z", "revision_time_order"),
        )
        for field, value, expected in cases:
            with self.subTest(field=field):
                bundle = self.bundle()
                revision = self.second_revision(bundle)
                revision[field] = value
                self.assertIn(expected, self.codes(bundle))
        bundle = self.bundle()
        revision = self.second_revision(bundle)
        revision["record_id"] = "9" * 32
        self.assertIn("parent_record_mismatch", self.codes(bundle))
        bundle = self.bundle()
        self.second_revision(bundle)["key"] = "unauthorized_key_change"
        self.assertIn("key_change", self.codes(bundle))

    def test_identity_realms_cannot_overlap(self) -> None:
        bundle = self.bundle()
        revision = objects(bundle["revisions"])[0]
        revision["record_id"] = objects(bundle["evidence"])[0]["evidence_id"]
        self.assertIn("duplicate_id", self.codes(bundle))
        revision["record_id"] = revision["revision_id"]
        self.assertIn("duplicate_id", self.codes(revision))
        bundle = self.bundle()
        evidence = objects(bundle["evidence"])[0]
        bundle["withdrawals"] = [
            {
                "event_id": objects(bundle["revisions"])[0]["record_id"],
                "evidence_id": evidence["evidence_id"],
                "body_sha256": evidence["body_sha256"],
                "reason": "Synthetic withdrawal.",
                "recorded_at": "2026-12-07T00:00:01Z",
            }
        ]
        self.assertIn("duplicate_id", self.codes(bundle))

    def test_heads_are_unique_latest_and_cover_every_record(self) -> None:
        bundle = self.bundle()
        self.second_revision(bundle)
        objects(bundle["heads"])[0]["revision_id"] = objects(bundle["revisions"])[0]["revision_id"]
        self.assertIn("stale_head", self.codes(bundle))
        bundle = self.bundle()
        objects(bundle["heads"]).append(copy.deepcopy(objects(bundle["heads"])[0]))
        self.assertIn("duplicate_reference", self.codes(bundle))
        bundle["heads"] = []
        self.assertIn("head_coverage", self.codes(bundle))

    def test_key_collisions_between_distinct_heads(self) -> None:
        bundle = self.bundle()
        second = self.second_record(bundle)
        second["key"] = objects(bundle["revisions"])[0]["key"]
        self.assertIn("key_collision", self.codes(bundle))

    def test_classification_cannot_downgrade_sources_or_parent(self) -> None:
        bundle = self.bundle()
        objects(bundle["revisions"])[0]["classification"] = "public"
        self.assertIn("classification_downgrade", self.codes(bundle))
        bundle = self.bundle()
        first = objects(bundle["revisions"])[0]
        first["classification"] = "private"
        revision = self.second_revision(bundle)
        revision["classification"] = "restricted"
        self.assertIn("classification_downgrade", self.codes(bundle))

    def test_dependency_record_pair_and_cycle(self) -> None:
        bundle = self.bundle()
        first = objects(bundle["revisions"])[0]
        second = self.second_record(bundle)
        first["dependencies"] = [
            {
                "record_id": second["record_id"],
                "revision_id": second["revision_id"],
                "relation": "depends_on",
            }
        ]
        second["dependencies"] = [
            {
                "record_id": first["record_id"],
                "revision_id": first["revision_id"],
                "relation": "depends_on",
            }
        ]
        self.assertIn("dependency_cycle", self.codes(bundle))
        second["dependencies"] = []
        objects(first["dependencies"])[0]["record_id"] = "9" * 32
        self.assertIn("reference_record_mismatch", self.codes(bundle))

    def test_applicability_interval_and_real_calendar_date(self) -> None:
        bundle = self.bundle()
        applicability = object_value(objects(bundle["revisions"])[0]["applicability"])
        applicability["valid_from"] = "2026-12-07T00:00:00Z"
        applicability["valid_until"] = "2026-12-06T00:00:00Z"
        self.assertIn("invalid_interval", self.codes(bundle))
        applicability["valid_from"] = "2026-02-30T00:00:00Z"
        self.assertIn("schema_violation", self.codes(bundle))
        applicability["valid_from"] = "2026-12-31T23:59:60Z"
        self.assertIn("schema_violation", self.codes(bundle))

    def test_supersession_target_and_self_reference(self) -> None:
        bundle = self.bundle()
        revision = objects(bundle["revisions"])[0]
        revision["lifecycle"] = "superseded"
        revision["superseded_by"] = {
            "record_id": revision["record_id"],
            "revision_id": revision["revision_id"],
        }
        self.assertIn("self_supersession", self.codes(bundle))
        object_value(revision["superseded_by"])["revision_id"] = "9" * 32
        self.assertIn("missing_revision", self.codes(bundle))

    def test_compilation_reference_is_checked(self) -> None:
        bundle = self.bundle()
        compilation = object_value(objects(bundle["revisions"])[0]["compilation"])
        compilation["input_revisions"] = [{"record_id": "8" * 32, "revision_id": "9" * 32}]
        self.assertIn("missing_revision", self.codes(bundle))

    def test_causal_cycle_includes_compiler_inputs_and_parent_lineage(self) -> None:
        bundle = self.bundle()
        future = self.second_revision(bundle)
        compilation = object_value(objects(bundle["revisions"])[0]["compilation"])
        compilation["input_revisions"] = [
            {"record_id": future["record_id"], "revision_id": future["revision_id"]}
        ]
        self.assertIn("dependency_cycle", self.codes(bundle))

    def test_noncausal_wiki_links_can_cycle_without_read_preconditions(self) -> None:
        bundle = self.bundle()
        first = objects(bundle["revisions"])[0]
        second = self.second_record(bundle)
        for relation in ("related_to", "contradicts"):
            with self.subTest(relation=relation):
                first["dependencies"] = [
                    {
                        "record_id": second["record_id"],
                        "revision_id": second["revision_id"],
                        "relation": relation,
                    }
                ]
                second["dependencies"] = [
                    {
                        "record_id": first["record_id"],
                        "revision_id": first["revision_id"],
                        "relation": relation,
                    }
                ]
                self.assertEqual(self.codes(bundle), set())
                self.assertEqual(self.codes(self.batch(bundle)), set())

    def test_withdrawal_digest_identity_and_retained_history(self) -> None:
        bundle = self.bundle()
        evidence = objects(bundle["evidence"])[0]
        withdrawal: json_object = {
            "event_id": "7" * 32,
            "evidence_id": evidence["evidence_id"],
            "body_sha256": evidence["body_sha256"],
            "reason": "Synthetic correction.",
            "recorded_at": "2026-12-07T00:00:01Z",
        }
        bundle["withdrawals"] = [withdrawal]
        self.assertEqual(self.codes(bundle), set())
        withdrawal["body_sha256"] = "0" * 64
        self.assertIn("withdrawal_digest_mismatch", self.codes(bundle))
        objects(bundle["withdrawals"]).append(copy.deepcopy(withdrawal))
        self.assertIn("duplicate_withdrawal", self.codes(bundle))
        self.assertIn("duplicate_id", self.codes(bundle))

    def test_privilege_fields_and_unknown_members_rejected(self) -> None:
        for name in ("grants", "namespace_policy", "principal_id", "extra"):
            with self.subTest(name=name):
                bundle = self.bundle()
                bundle[name] = "secret_payload_must_never_appear"
                issues = self.checker.validate(bundle)
                self.assertIn("schema_violation", {issue.code for issue in issues})
                self.assertNotIn("secret_payload", repr(issues))

    def test_detached_revision_and_batch_report_unverified_references(self) -> None:
        revision = copy.deepcopy(objects(self.fixture["revisions"])[0])
        objects(revision["citations"])[0]["evidence_id"] = "9" * 32
        self.assertEqual(self.codes(revision), set())
        self.assertIn("external_provenance", validation_scope("revision")[1])
        batch: json_object = {
            "schema_version": 1,
            "object_type": "commit_batch",
            "namespace_id": self.fixture["namespace_id"],
            "expected_generation_epoch": self.fixture["generation_epoch"],
            "policy_revision": 1,
            "idempotency_key": "8" * 32,
            "expected_heads": [{"record_id": revision["record_id"], "revision_id": None}],
            "read_set": [],
            "evidence": [],
            "revisions": [revision],
            "withdrawals": [],
        }
        self.assertEqual(self.codes(batch), set())
        self.assertIn("external_provenance", validation_scope("commit_batch")[1])

    def test_detached_batch_requires_correct_local_preconditions(self) -> None:
        batch = self.batch()
        self.assertEqual(self.codes(batch), set())
        batch["expected_heads"] = []
        self.assertIn("expected_head_coverage", self.codes(batch))
        batch = self.batch()
        objects(batch["expected_heads"])[0]["revision_id"] = "9" * 32
        self.assertIn("expected_head_mismatch", self.codes(batch))
        bundle = self.bundle()
        self.second_revision(bundle)
        self.assertIn("multiple_batch_revisions", self.codes(self.batch(bundle)))
        for field in ("compilation", "dependencies"):
            with self.subTest(field=field):
                batch = self.batch()
                revision = objects(batch["revisions"])[0]
                reference: json_object = {"record_id": "6" * 32, "revision_id": "7" * 32}
                if field == "compilation":
                    object_value(revision["compilation"])["input_revisions"] = [reference]
                else:
                    revision["dependencies"] = [{**reference, "relation": "depends_on"}]
                self.assertIn("missing_read_precondition", self.codes(batch))
                batch["read_set"] = [reference]
                self.assertEqual(self.codes(batch), set())

    def test_failure_envelope(self) -> None:
        envelope: json_object = {
            "ok": False,
            "trace_id": "1" * 32,
            "code": "ake.cli.command_not_recognized",
            "op": "cli",
            "detail": {"text": "Command is not recognized."},
            "cause": [
                {
                    "layer": "OS",
                    "code": "ake.os.call_rejected",
                    "op": "io",
                    "detail": {"text": "broken pipe"},
                }
            ],
        }
        self.assertEqual(self.codes(envelope), set())
        envelope["code"] = "invalid_input"
        self.assertIn("schema_violation", self.codes(envelope))

    def test_epoch_result_consistency_and_unavailable_capability_reason(self) -> None:
        result: json_object = {
            "schema_version": 1,
            "object_type": "query_result",
            "trace_id": "1" * 32,
            "namespace_id": "a" * 32,
            "generation_epoch": "f" * 32,
            "strategy": "exact",
            "snapshot_generation": 2,
            "index_generation": None,
            "index_epoch": None,
            "policy_revision": 1,
            "complete": True,
            "incomplete_reason": None,
            "hits": [],
            "next_cursor": None,
        }
        self.assertEqual(self.codes(result), set())
        result["index_generation"] = 1
        self.assertIn("index_epoch_consistency", self.codes(result))
        result["index_epoch"] = "e" * 32
        self.assertEqual(self.codes(result), set())
        result["index_generation"] = 3
        self.assertIn("index_generation_ahead", self.codes(result))
        capabilities: json_object = {
            "schema_version": 1,
            "object_type": "capabilities",
            "build_commit": "1" * 40,
            "contract_version": 1,
            "runtime_implemented": False,
            "capabilities": [{"name": "semantic", "available": False, "reason": None}],
        }
        self.assertIn("missing_capability_reason", self.codes(capabilities))
        objects(capabilities["capabilities"])[0]["reason"] = "Foundation only."
        self.assertEqual(self.codes(capabilities), set())

    def test_identifier_pattern_rejects_trailing_newline(self) -> None:
        evidence = copy.deepcopy(objects(self.fixture["evidence"])[0])
        evidence["evidence_id"] = "b" * 32 + "\n"
        self.assertIn("schema_violation", self.codes(evidence))

    def test_json_duplicate_nonfinite_surrogate_and_limits(self) -> None:
        cases = (
            (b"\xef\xbb\xbf{}", "unexpected_bom"),
            (b'{"body": "private", "body": "different"}', "duplicate_json_key"),
            (b'{"n": NaN}', "nonfinite_number"),
            (b'{"n": Infinity}', "nonfinite_number"),
            (b'{"n": 1e9999}', "nonfinite_number"),
            (b'{"body": "\\ud800"}', "unpaired_surrogate"),
            (b'"\xff"', "invalid_utf8"),
            (b"[" * 65 + b"]" * 65, "depth_limit"),
            (b" " * (max_file_bytes + 1), "size_limit"),
        )
        for raw, code in cases:
            with self.subTest(code=code):
                with self.assertRaises(contract_error) as caught:
                    parse_document(raw)
                self.assertEqual(caught.exception.issue.code, code)

    def test_remote_schema_reference_rejected_before_validation(self) -> None:
        schema = copy.deepcopy(object_value(self.schema))
        schema["$ref"] = "https://invalid.example/schema.json"
        with self.assertRaises(contract_error) as caught:
            contract_checker(schema)
        self.assertEqual(caught.exception.issue.code, "external_schema_ref")

    def test_cli_is_read_only_and_marks_runtime_unverified(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "document.json"
            raw = json.dumps(self.fixture, ensure_ascii=False).encode("utf-8")
            path.write_bytes(raw)
            output = io.StringIO()
            with redirect_stdout(output):
                status = main([str(path)])
            self.assertEqual(status, 0)
            report = object_value(parse_document(output.getvalue().encode("utf-8")))
            self.assertIs(report["runtime_verified"], False)
            self.assertEqual(path.read_bytes(), raw)
            self.assertEqual(list(Path(directory).iterdir()), [path])


if __name__ == "__main__":
    unittest.main()
