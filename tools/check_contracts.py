"""Offline foundation conformance checks; never a storage or authorization engine."""

from __future__ import annotations

import argparse
import base64
import binascii
import hashlib
import json
import math
import re
import sys
from collections import defaultdict, deque
from collections.abc import Iterable, Sequence
from dataclasses import asdict, dataclass
from datetime import datetime
from pathlib import Path
from typing import cast

from jsonschema import Draft202012Validator, FormatChecker
from jsonschema.exceptions import SchemaError
from jsonschema.protocols import Validator
from referencing import Registry, Resource
from referencing.jsonschema import SchemaRegistry

type json_value = bool | int | float | str | list[json_value] | dict[str, json_value] | None
type json_object = dict[str, json_value]

max_file_bytes = 8 * 1024 * 1024
max_evidence_bytes = 4 * 1024 * 1024
max_depth = 64
max_issues = 64
classification_rank = {"public": 0, "restricted": 1, "private": 2}
repository_root = Path(__file__).resolve().parent.parent


@dataclass(frozen=True, slots=True)
class issue:
    code: str
    pointer: str
    detail: str


class contract_error(ValueError):
    """A safe diagnostic without interpolated document content."""

    def __init__(self, code: str, detail: str, pointer: str = "") -> None:
        self.issue = issue(code, pointer, detail)
        super().__init__(code)


class issue_collector:
    def __init__(self) -> None:
        self.items: list[issue] = []

    def add(self, code: str, pointer: str, detail: str) -> None:
        if len(self.items) < max_issues - 1:
            self.items.append(issue(code, pointer, detail))
        elif len(self.items) == max_issues - 1:
            self.items.append(issue("diagnostics_truncated", "", "issue limit reached."))


def _object(value: json_value) -> json_object:
    """Narrow a value only after its schema has been validated."""
    return cast(json_object, value)


def _objects(value: json_value) -> list[json_object]:
    return cast(list[json_object], value)


def _text(value: json_value) -> str:
    return cast(str, value)


def _pairs(pairs: list[tuple[str, json_value]]) -> json_object:
    result: json_object = {}
    for key, value in pairs:
        if key in result:
            raise contract_error("duplicate_json_key", "Duplicate JSON member rejected.")
        result[key] = value
    return result


def _nonfinite(_value: str) -> json_value:
    raise contract_error("nonfinite_number", "Non-finite JSON number rejected.")


def _check_depth(text: str) -> None:
    depth = 0
    quoted = False
    escaped = False
    for character in text:
        if quoted:
            if escaped:
                escaped = False
            elif character == "\\":
                escaped = True
            elif character == '"':
                quoted = False
        elif character == '"':
            quoted = True
        elif character in "[{":
            depth += 1
            if depth > max_depth:
                raise contract_error("depth_limit", "JSON nesting exceeds 64 containers.")
        elif character in "]}":
            depth -= 1


def _check_scalar_values(document: json_value) -> None:
    pending = [document]
    while pending:
        value = pending.pop()
        if isinstance(value, dict):
            pending.extend(value.keys())
            pending.extend(value.values())
        elif isinstance(value, list):
            pending.extend(value)
        elif isinstance(value, str):
            if any(0xD800 <= ord(character) <= 0xDFFF for character in value):
                raise contract_error("unpaired_surrogate", "Non-scalar Unicode string rejected.")
        elif isinstance(value, float) and not math.isfinite(value):
            raise contract_error("nonfinite_number", "Non-finite JSON number rejected.")


def parse_document(raw: bytes) -> json_value:
    if len(raw) > max_file_bytes:
        raise contract_error("size_limit", "Document exceeds 8 MiB.")
    if raw.startswith(b"\xef\xbb\xbf"):
        raise contract_error("unexpected_bom", "JSON documents must not contain a UTF-8 BOM.")
    try:
        text = raw.decode("utf-8")
    except UnicodeDecodeError as error:
        raise contract_error("invalid_utf8", "Document must be UTF-8.") from error
    _check_depth(text)
    try:
        document = cast(
            json_value,
            json.loads(text, object_pairs_hook=_pairs, parse_constant=_nonfinite),
        )
    except json.JSONDecodeError as error:
        raise contract_error(
            "invalid_json", f"Invalid JSON at line {error.lineno}, column {error.colno}."
        ) from error
    except (RecursionError, ValueError) as error:
        if isinstance(error, contract_error):
            raise
        raise contract_error(
            "invalid_json", "JSON parser resource or numeric limit reached."
        ) from error
    _check_scalar_values(document)
    return document


def read_document(path: Path) -> json_value:
    try:
        if not path.is_file():
            raise contract_error("not_a_file", "Input is not a regular file.")
        with path.open("rb") as stream:
            raw = stream.read(max_file_bytes + 1)
    except OSError as error:
        raise contract_error("io_error", f"Read failed; OS error code {error.errno}.") from error
    return parse_document(raw)


def _utc_datetime(value: object) -> bool:
    """Validate UTC whole seconds and real calendar dates; leap seconds are excluded."""
    if not isinstance(value, str):
        return True
    if re.fullmatch(r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z", value) is None:
        return False
    datetime.fromisoformat(value)
    return True


def _schema_fields_and_refs(schema: json_object) -> set[str]:
    fields: set[str] = set()
    pending: list[json_value] = [schema]
    while pending:
        value = pending.pop()
        if isinstance(value, list):
            pending.extend(value)
        elif isinstance(value, dict):
            properties = value.get("properties")
            if isinstance(properties, dict):
                fields.update(properties)
            for keyword in ("$ref", "$dynamicRef"):
                reference = value.get(keyword)
                if reference is not None:
                    if not isinstance(reference, str) or not reference.startswith("#/"):
                        raise contract_error(
                            "external_schema_ref", "Only local schema refs allowed."
                        )
                    target: json_value = schema
                    for part in reference[2:].split("/"):
                        name = part.replace("~1", "/").replace("~0", "~")
                        if not isinstance(target, dict) or name not in target:
                            raise contract_error(
                                "broken_schema_ref", "Unresolved local schema ref."
                            )
                        target = target[name]
            pending.extend(value.values())
    return fields


def _pointer(parts: Iterable[object], known_fields: set[str]) -> str:
    safe: list[str] = []
    for part in parts:
        if isinstance(part, int):
            safe.append(str(part))
        elif isinstance(part, str) and part in known_fields:
            safe.append(part.replace("~", "~0").replace("/", "~1"))
        else:
            safe.append("<field>")
    return "/" + "/".join(safe) if safe else ""


class contract_checker:
    def __init__(self, schema: json_value) -> None:
        if not isinstance(schema, dict):
            raise contract_error("invalid_schema", "Schema must be an object.")
        self.known_fields = _schema_fields_and_refs(schema)
        try:
            Draft202012Validator.check_schema(schema)
        except SchemaError as error:
            raise contract_error(
                "invalid_schema", "Schema fails its Draft 2020-12 metaschema."
            ) from error
        checker = FormatChecker()
        checker.checks("date-time", raises=ValueError)(_utc_datetime)
        schema_id = schema.get("$id")
        if not isinstance(schema_id, str):
            raise contract_error("invalid_schema", "Schema requires a string identifier.")
        # Registry's upstream default refuses retrieval; only this local resource is registered.
        registry: SchemaRegistry = Registry()
        registry = registry.with_resource(schema_id, Resource.from_contents(schema))
        self.validator = Draft202012Validator(schema, registry=registry, format_checker=checker)
        self.variants: dict[str, json_object] = {}
        definitions = schema.get("$defs")
        if isinstance(definitions, dict):
            for definition in definitions.values():
                if not isinstance(definition, dict):
                    continue
                properties = definition.get("properties")
                if not isinstance(properties, dict):
                    continue
                discriminator = properties.get("object_type")
                if isinstance(discriminator, dict):
                    name = discriminator.get("const")
                    if isinstance(name, str):
                        self.variants[name] = definition
        self.failure_schema: json_object | None = None
        if isinstance(definitions, dict):
            error_definition = definitions.get("error")
            if isinstance(error_definition, dict):
                self.failure_schema = error_definition

    def validate(self, document: json_value) -> list[issue]:
        issues = issue_collector()
        try:
            _check_scalar_values(document)
        except contract_error as error:
            return [error.issue]
        if (
            isinstance(document, dict)
            and document.get("ok") is False
            and self.failure_schema is not None
        ):
            for validation_error in self.validator.evolve(schema=self.failure_schema).iter_errors(
                document
            ):
                issues.add(
                    "schema_violation",
                    _pointer(validation_error.absolute_path, self.known_fields),
                    f"Schema constraint failed: {validation_error.validator}.",
                )
                if len(issues.items) >= max_issues:
                    break
            return issues.items
        validator: Validator = self.validator
        discriminator = document.get("object_type") if isinstance(document, dict) else None
        if isinstance(discriminator, str) and discriminator in self.variants:
            validator = validator.evolve(schema=self.variants[discriminator])
        for validation_error in validator.iter_errors(document):
            issues.add(
                "schema_violation",
                _pointer(validation_error.absolute_path, self.known_fields),
                f"Schema constraint failed: {validation_error.validator}.",
            )
            if len(issues.items) >= max_issues:
                break
        if issues.items:
            return issues.items
        value = _object(document)
        kind = value["object_type"]
        if kind == "evidence":
            _check_evidence(value, "", issues)
        elif kind == "revision":
            _check_revision(value, "", issues)
        elif kind in ("knowledge_bundle", "commit_batch"):
            _check_collection(value, issues, complete=kind == "knowledge_bundle")
        elif kind == "commit_receipt":
            ids = cast(list[str], value["evidence_ids"])
            if len(set(ids)) != len(ids):
                issues.add("duplicate_id", "/evidence_ids", "Duplicate evidence identity.")
            _unique_refs(_objects(value["heads"]), "/heads", issues, unique_record=True)
        elif kind == "namespace_policy":
            principals = [_text(item["principal_id"]) for item in _objects(value["grants"])]
            if len(principals) != len(set(principals)):
                issues.add("duplicate_principal", "/grants", "Principal grants must be combined.")
        elif kind == "capabilities":
            capabilities = _objects(value["capabilities"])
            names = [_text(item["name"]) for item in capabilities]
            if len(names) != len(set(names)):
                issues.add(
                    "duplicate_capability", "/capabilities", "Capability names must be unique."
                )
            for index, capability in enumerate(capabilities):
                reason = capability["reason"]
                if not capability["available"] and (
                    not isinstance(reason, str) or not reason.strip()
                ):
                    issues.add(
                        "missing_capability_reason",
                        f"/capabilities/{index}/reason",
                        "Unavailable capability requires a nonblank reason.",
                    )
        elif kind == "query_result":
            index_generation = value["index_generation"]
            if (index_generation is None) != (value["index_epoch"] is None):
                issues.add(
                    "index_epoch_consistency",
                    "",
                    "Index generation and epoch must both be null or set.",
                )
            if index_generation is not None and (
                cast(int, index_generation) > cast(int, value["snapshot_generation"])
            ):
                issues.add(
                    "index_generation_ahead",
                    "/index_generation",
                    "Index generation cannot exceed the canonical snapshot.",
                )
        return issues.items


def _check_evidence(record: json_object, pointer: str, issues: issue_collector) -> None:
    body = _text(record["body"])
    if record["encoding"] == "base64":
        try:
            raw = base64.b64decode(body, validate=True)
        except (binascii.Error, ValueError):
            issues.add("invalid_base64", pointer + "/body", "Strict base64 decoding failed.")
            return
        if base64.b64encode(raw).decode("ascii") != body:
            issues.add("noncanonical_base64", pointer + "/body", "Canonical base64 required.")
    else:
        raw = body.encode("utf-8")
    if not raw or len(raw) > max_evidence_bytes:
        issues.add("evidence_size", pointer + "/body", "Decoded evidence must be 1 byte to 4 MiB.")
    if hashlib.sha256(raw).hexdigest() != record["body_sha256"]:
        issues.add(
            "digest_mismatch", pointer + "/body_sha256", "Evidence digest does not match bytes."
        )


def _check_revision(record: json_object, pointer: str, issues: issue_collector) -> None:
    if record["record_id"] == record["revision_id"]:
        issues.add("duplicate_id", pointer, "Record and revision identities must be disjoint.")
    body = _text(record["body"])
    if not body.strip():
        issues.add(
            "empty_body", pointer + "/body", "Revision body must contain non-whitespace text."
        )
    if hashlib.sha256(body.encode("utf-8")).hexdigest() != record["body_sha256"]:
        issues.add(
            "digest_mismatch", pointer + "/body_sha256", "Revision digest does not match UTF-8."
        )
    applicability = _object(record["applicability"])
    start, end = applicability["valid_from"], applicability["valid_until"]
    if isinstance(start, str) and isinstance(end, str) and start > end:
        issues.add("invalid_interval", pointer + "/applicability", "Validity interval is reversed.")
    citations = _objects(record["citations"])
    citation_keys = [(item["evidence_id"], item["relation"], item["locator"]) for item in citations]
    if len(set(cast(list[tuple[str, str, str | None]], citation_keys))) != len(citation_keys):
        issues.add("duplicate_citation", pointer + "/citations", "Duplicate citation identity.")
    _unique_refs(_objects(record["dependencies"]), pointer + "/dependencies", issues)
    compilation = record["compilation"]
    if isinstance(compilation, dict):
        _unique_refs(
            _objects(compilation["input_revisions"]),
            pointer + "/compilation/input_revisions",
            issues,
        )


def _unique_refs(
    references: list[json_object],
    pointer: str,
    issues: issue_collector,
    *,
    unique_record: bool = False,
) -> None:
    seen: set[tuple[str | None, ...]] = set()
    for index, reference in enumerate(references):
        key: tuple[str | None, ...] = (_text(reference["record_id"]),)
        if not unique_record:
            key += (cast(str | None, reference["revision_id"]),)
            if "relation" in reference:
                key += (_text(reference["relation"]),)
        if key in seen:
            issues.add("duplicate_reference", f"{pointer}/{index}", "Duplicate reference identity.")
        seen.add(key)


def _classification(
    record: json_object, source: json_object, pointer: str, issues: issue_collector
) -> None:
    rank = classification_rank[_text(record["classification"])]
    source_rank = classification_rank[_text(source["classification"])]
    if rank < source_rank:
        issues.add("classification_downgrade", pointer, "Classification cannot weaken its source.")


def _resolve_reference(
    reference: json_object,
    revisions: dict[str, json_object],
    pointer: str,
    issues: issue_collector,
    *,
    complete: bool,
) -> json_object | None:
    target = revisions.get(_text(reference["revision_id"]))
    if target is None:
        if complete:
            issues.add(
                "missing_revision", pointer, "Referenced revision is absent from complete bundle."
            )
    elif target["record_id"] != reference["record_id"]:
        issues.add("reference_record_mismatch", pointer, "Reference record and revision disagree.")
        return None
    return target


def _acyclic(edges: dict[str, set[str]], issues: issue_collector) -> None:
    incoming = dict.fromkeys(edges, 0)
    for targets in edges.values():
        for target in targets:
            incoming[target] = incoming.get(target, 0) + 1
    ready = deque(node for node, degree in incoming.items() if degree == 0)
    visited = 0
    while ready:
        node = ready.popleft()
        visited += 1
        for target in edges.get(node, set()):
            incoming[target] -= 1
            if incoming[target] == 0:
                ready.append(target)
    if visited != len(incoming):
        issues.add("dependency_cycle", "/revisions", "Causal revision graph must be acyclic.")


def _check_collection(bundle: json_object, issues: issue_collector, *, complete: bool) -> None:
    evidence: dict[str, json_object] = {}
    revisions: dict[str, json_object] = {}
    by_record: dict[str, dict[int, json_object]] = defaultdict(dict)
    for field, target, id_field in (
        ("evidence", evidence, "evidence_id"),
        ("revisions", revisions, "revision_id"),
    ):
        for index, record in enumerate(_objects(bundle[field])):
            pointer = f"/{field}/{index}"
            identifier = _text(record[id_field])
            if identifier in target:
                issues.add(
                    "duplicate_id", pointer + "/" + id_field, "Object identity is duplicated."
                )
            else:
                target[identifier] = record
            if record["namespace_id"] != bundle["namespace_id"]:
                issues.add(
                    "namespace_mismatch", pointer + "/namespace_id", "Mixed namespace rejected."
                )
            if field == "evidence":
                _check_evidence(record, pointer, issues)
            else:
                _check_revision(record, pointer, issues)
                versions = by_record[_text(record["record_id"])]
                number = cast(int, record["revision_number"])
                if number in versions:
                    issues.add(
                        "duplicate_revision_number", pointer, "Duplicate record revision number."
                    )
                versions[number] = record
    if evidence.keys() & revisions.keys():
        issues.add("duplicate_id", "", "Evidence and revision object identities overlap.")
    record_ids = set(by_record)
    if record_ids & (evidence.keys() | revisions.keys()):
        issues.add("duplicate_id", "", "Record identities overlap immutable object identities.")
    _check_withdrawals(bundle, evidence, revisions, record_ids, issues, complete=complete)
    edges: dict[str, set[str]] = {identifier: set() for identifier in revisions}
    for index, record in enumerate(_objects(bundle["revisions"])):
        pointer = f"/revisions/{index}"
        for citation_index, citation in enumerate(_objects(record["citations"])):
            location = f"{pointer}/citations/{citation_index}"
            source = evidence.get(_text(citation["evidence_id"]))
            if source is None:
                if complete:
                    issues.add(
                        "missing_evidence", location, "Complete bundle lacks cited evidence."
                    )
            else:
                if citation["sha256"] != source["body_sha256"]:
                    issues.add("citation_digest_mismatch", location, "Citation digest mismatch.")
                _classification(record, source, location, issues)
        parent_id = record["parent_revision_id"]
        if isinstance(parent_id, str):
            parent = revisions.get(parent_id)
            if parent is None:
                if complete:
                    issues.add(
                        "missing_parent", pointer, "Parent revision is absent from complete bundle."
                    )
            else:
                edges[_text(record["revision_id"])].add(parent_id)
                if parent["record_id"] != record["record_id"]:
                    issues.add(
                        "parent_record_mismatch", pointer, "Parent belongs to another record."
                    )
                if cast(int, parent["revision_number"]) + 1 != record["revision_number"]:
                    issues.add(
                        "invalid_revision_sequence", pointer, "Revision must equal parent plus one."
                    )
                if _text(parent["created_at"]) > _text(record["created_at"]):
                    issues.add("revision_time_order", pointer, "Revision predates its parent.")
                if parent["key"] != record["key"]:
                    issues.add(
                        "key_change", pointer + "/key", "Revision key must equal its parent."
                    )
                _classification(record, parent, pointer + "/classification", issues)
        for dependency_index, dependency in enumerate(_objects(record["dependencies"])):
            location = f"{pointer}/dependencies/{dependency_index}"
            source = _resolve_reference(dependency, revisions, location, issues, complete=complete)
            if source is not None:
                _classification(record, source, location, issues)
                if dependency["relation"] == "depends_on":
                    edges[_text(record["revision_id"])].add(_text(source["revision_id"]))
        compilation = record["compilation"]
        if isinstance(compilation, dict):
            for input_index, reference in enumerate(_objects(compilation["input_revisions"])):
                location = f"{pointer}/compilation/input_revisions/{input_index}"
                source = _resolve_reference(
                    reference, revisions, location, issues, complete=complete
                )
                if source is not None:
                    _classification(record, source, location, issues)
                    edges[_text(record["revision_id"])].add(_text(source["revision_id"]))
        superseded = record["superseded_by"]
        if isinstance(superseded, dict):
            _resolve_reference(
                superseded, revisions, pointer + "/superseded_by", issues, complete=complete
            )
            if superseded["revision_id"] == record["revision_id"]:
                issues.add(
                    "self_supersession",
                    pointer + "/superseded_by",
                    "A revision cannot supersede itself.",
                )
    _acyclic(edges, issues)
    if complete:
        _check_heads(bundle, revisions, by_record, issues)
    else:
        _check_batch_preconditions(bundle, issues)


def _check_batch_preconditions(bundle: json_object, issues: issue_collector) -> None:
    expected_heads = _objects(bundle["expected_heads"])
    read_set = _objects(bundle["read_set"])
    _unique_refs(expected_heads, "/expected_heads", issues, unique_record=True)
    _unique_refs(read_set, "/read_set", issues, unique_record=True)
    expected = {_text(item["record_id"]): item["revision_id"] for item in expected_heads}
    reads = {(_text(item["record_id"]), _text(item["revision_id"])) for item in read_set}
    targets: set[str] = set()
    for index, record in enumerate(_objects(bundle["revisions"])):
        pointer = f"/revisions/{index}"
        record_id = _text(record["record_id"])
        if record_id in targets:
            issues.add("multiple_batch_revisions", pointer, "Batch allows one revision per record.")
        targets.add(record_id)
        if record_id in expected and expected[record_id] != record["parent_revision_id"]:
            issues.add(
                "expected_head_mismatch",
                pointer,
                "Expected head must equal proposed parent or null.",
            )
        causal_references = [
            item for item in _objects(record["dependencies"]) if item["relation"] == "depends_on"
        ]
        compilation = record["compilation"]
        if isinstance(compilation, dict):
            causal_references.extend(_objects(compilation["input_revisions"]))
        for reference in causal_references:
            pair = (_text(reference["record_id"]), _text(reference["revision_id"]))
            if pair not in reads:
                issues.add(
                    "missing_read_precondition", pointer, "Causal input must occur in the read set."
                )
    if targets != expected.keys():
        issues.add(
            "expected_head_coverage", "/expected_heads", "Expected heads must exactly cover writes."
        )


def _check_withdrawals(
    bundle: json_object,
    evidence: dict[str, json_object],
    revisions: dict[str, json_object],
    record_ids: set[str],
    issues: issue_collector,
    *,
    complete: bool,
) -> None:
    event_ids: set[str] = set()
    withdrawn: set[str] = set()
    for index, withdrawal in enumerate(_objects(bundle["withdrawals"])):
        pointer = f"/withdrawals/{index}"
        event_id = _text(withdrawal["event_id"])
        evidence_id = _text(withdrawal["evidence_id"])
        if (
            event_id in event_ids
            or event_id in evidence
            or event_id in revisions
            or event_id in record_ids
        ):
            issues.add(
                "duplicate_id", pointer + "/event_id", "Withdrawal event identity is duplicated."
            )
        if evidence_id in withdrawn:
            issues.add(
                "duplicate_withdrawal",
                pointer + "/evidence_id",
                "Evidence has multiple terminal withdrawals.",
            )
        event_ids.add(event_id)
        withdrawn.add(evidence_id)
        source = evidence.get(evidence_id)
        if source is None:
            if complete:
                issues.add("missing_evidence", pointer, "Complete bundle lacks withdrawn evidence.")
        else:
            if source["body_sha256"] != withdrawal["body_sha256"]:
                issues.add(
                    "withdrawal_digest_mismatch", pointer, "Withdrawal and evidence digests differ."
                )
            if _text(withdrawal["recorded_at"]) < _text(source["created_at"]):
                issues.add(
                    "withdrawal_time_order", pointer, "Withdrawal predates evidence creation."
                )


def _check_heads(
    bundle: json_object,
    revisions: dict[str, json_object],
    by_record: dict[str, dict[int, json_object]],
    issues: issue_collector,
) -> None:
    heads = _objects(bundle["heads"])
    _unique_refs(heads, "/heads", issues, unique_record=True)
    seen_records: set[str] = set()
    keys: set[str] = set()
    for index, head in enumerate(heads):
        pointer = f"/heads/{index}"
        record_id = _text(head["record_id"])
        seen_records.add(record_id)
        target = _resolve_reference(head, revisions, pointer, issues, complete=True)
        if target is None:
            continue
        versions = by_record[record_id]
        if versions[max(versions)]["revision_id"] != head["revision_id"]:
            issues.add("stale_head", pointer, "Head must select the latest record revision.")
        key = _text(target["key"])
        if key in keys:
            issues.add("key_collision", pointer, "Distinct record heads cannot share a key.")
        keys.add(key)
    if seen_records != by_record.keys():
        issues.add("head_coverage", "/heads", "Every record needs exactly one valid head.")


def check_engine_status(root: Path) -> list[issue]:
    issues = issue_collector()
    manifest = read_document(root / "engine_status.json")
    expected: json_object = {
        "schema_version": 1,
        "phase": "implementation",
        "engine_implemented": True,
        "runtime_language": "rust",
        "runtime_language_status": "selected",
        "storage_backend": "log_structured_group_commit",
        "contract_version": 1,
        "entry_point": "README_AI.md",
        "skill_path": "skills/agent-knowledge-engine",
        "production_release_allowed": False,
    }
    if not isinstance(manifest, dict):
        return [issue("invalid_manifest", "", "Foundation manifest must be an object.")]
    allowed = set(expected) | {"imported_prototype_commit"}
    if set(manifest) != allowed:
        issues.add("invalid_manifest", "", "Foundation manifest members do not match its contract.")
    for key, value in expected.items():
        actual = manifest.get(key)
        if type(actual) is not type(value) or actual != value:
            issues.add("invalid_manifest", "/" + key, "Foundation declaration is inconsistent.")
    baseline = manifest.get("imported_prototype_commit")
    if (
        not isinstance(baseline, str)
        or re.fullmatch(r"[0-9a-f]{40}(?:[0-9a-f]{24})?", baseline) is None
    ):
        issues.add(
            "invalid_manifest", "/imported_prototype_commit", "Full baseline commit is required."
        )
    if not (root / "README_AI.md").is_file():
        issues.add("missing_entry_point", "/entry_point", "Authoritative entry point is missing.")
    skill = root / "skills" / "agent-knowledge-engine" / "SKILL.md"
    try:
        with skill.open("rb") as stream:
            raw = stream.read(max_file_bytes + 1)
        if len(raw) > max_file_bytes:
            raise contract_error("size_limit", "Skill exceeds the checker file limit.")
        text = raw.decode("utf-8-sig")
    except (OSError, UnicodeDecodeError) as error:
        raise contract_error("skill_read_error", "Could not read UTF-8 Skill metadata.") from error
    lines = text.splitlines()
    if not lines or lines[0] != "---" or "---" not in lines[1:]:
        issues.add("skill_metadata", "", "Skill requires delimited frontmatter.")
        return issues.items
    frontmatter = lines[1 : lines.index("---", 1)]
    for name in ("name", "description"):
        matches = [
            line.partition(":")[2].strip() for line in frontmatter if line.startswith(name + ":")
        ]
        if len(matches) != 1 or not matches[0].strip("\"'"):
            issues.add(
                "skill_metadata", "/" + name, "Metadata field must occur once and be nonempty."
            )
        elif name == "name" and matches[0].strip("\"'") != skill.parent.name:
            issues.add("skill_metadata", "/name", "Skill name must match its directory.")
    return issues.items


def validation_scope(kind: json_value) -> tuple[str, list[str]]:
    pending = ["runtime_authorization", "stored_state", "durability"]
    if kind == "knowledge_bundle":
        return "complete_bundle_integrity", pending
    if kind == "commit_batch":
        return "detached_batch_local_integrity", [
            *pending,
            "external_provenance",
            "head_and_read_set_conflicts",
        ]
    if kind == "revision":
        return "standalone_revision_integrity", [*pending, "external_provenance", "parent_chain"]
    return "standalone_shape_and_local_integrity", pending


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("files", metavar="JSON", nargs="*", type=Path)
    arguments = parser.parse_args(argv)
    files = cast(list[Path], arguments.files)
    reports: list[json_value] = []
    try:
        checker = contract_checker(
            read_document(repository_root / "contracts" / "wire_record_schema.json")
        )
        if not files:
            engine_status_issues = check_engine_status(repository_root)
            reports.append(
                {
                    "file": "engine_status.json + Skill metadata",
                    "issues": cast(json_value, [asdict(issue) for issue in engine_status_issues]),
                }
            )
            files = sorted((repository_root / "examples").rglob("*.json"))
            if not files:
                raise contract_error(
                    "missing_examples", "Foundation must contain conformance examples."
                )
        for index, path in enumerate(files):
            label = (
                path.relative_to(repository_root).as_posix()
                if path.is_relative_to(repository_root)
                else f"input_{index + 1}"
            )
            try:
                document = read_document(path)
                issues = checker.validate(document)
                kind = document.get("object_type") if isinstance(document, dict) else None
                scope, pending = validation_scope(kind)
                reports.append(
                    {
                        "file": label,
                        "validation_scope": scope,
                        "pending_checks": cast(json_value, pending),
                        "issues": cast(json_value, [asdict(issue) for issue in issues]),
                    }
                )
            except contract_error as error:
                reports.append({"file": label, "issues": cast(json_value, [asdict(error.issue)])})
    except contract_error as error:
        reports.append(
            {"file": "foundation_configuration", "issues": cast(json_value, [asdict(error.issue)])}
        )
    failed = any(_object(report)["issues"] for report in reports)
    print(
        json.dumps(
            {"ok": not failed, "runtime_verified": False, "reports": reports}, ensure_ascii=True
        )
    )
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
