"""Persistent-IPC workload for the local broker.

The script speaks the length-prefixed JSON frames directly. It does not spawn
the CLI once per operation. A run is a finalist sample only when it loads at
least 100000 records, uses at least 20 clients, warms for at least 30 seconds,
measures at least 120 seconds, and repeats at least five times. Shorter runs
are screening evidence.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import secrets
import statistics
import struct
import subprocess
import sys
import time
from collections.abc import Sequence
from pathlib import Path
from typing import IO, BinaryIO, cast

type json_value = bool | int | float | str | list[json_value] | dict[str, json_value] | None
type json_object = dict[str, json_value]

STAMP = "2026-12-07T00:00:00Z"


def _ordered_percentile(samples: Sequence[float], fraction: float) -> float:
    ordered = sorted(samples)
    index = min(len(ordered) - 1, max(0, math.ceil(fraction * len(ordered)) - 1))
    return ordered[index]


def percentile(samples: Sequence[float], fraction: float) -> float | None:
    if not samples:
        return None
    return _ordered_percentile(samples, fraction)


def summarize(samples: Sequence[float]) -> json_object:
    if not samples:
        return {"count": 0}
    return {
        "count": len(samples),
        "p50_ms": round(_ordered_percentile(samples, 0.50), 3),
        "p95_ms": round(_ordered_percentile(samples, 0.95), 3),
        "p99_ms": round(_ordered_percentile(samples, 0.99), 3),
        "max_ms": round(max(samples), 3),
        "mean_ms": round(statistics.fmean(samples), 3),
    }


def write_frame(stream: BinaryIO, value: json_object) -> None:
    body = json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
    stream.write(struct.pack(">I", len(body)))
    stream.write(body)
    stream.flush()


def read_frame(stream: BinaryIO) -> json_object:
    prefix = stream.read(4)
    if len(prefix) != 4:
        raise RuntimeError("broker closed the frame length")
    length = cast(int, struct.unpack(">I", prefix)[0])
    if length > 8 * 1024 * 1024:
        raise RuntimeError("frame exceeds 8 MiB")
    body = stream.read(length)
    if len(body) != length:
        raise RuntimeError("broker closed the frame body")
    return cast(json_object, json.loads(body))


def connect(endpoint: str) -> BinaryIO:
    last: OSError | None = None
    for _ in range(50):
        try:
            return Path(endpoint).open("r+b", buffering=0)
        except OSError as error:
            last = error
            time.sleep(0.05)
    raise RuntimeError(f"pipe unavailable: {last}")


def new_trace() -> str:
    millisecond = int(time.time() * 1000) & ((1 << 48) - 1)
    raw = bytearray(millisecond.to_bytes(6, "big") + secrets.token_bytes(10))
    raw[6] = (raw[6] & 0x0F) | 0x70
    raw[8] = (raw[8] & 0x3F) | 0x80
    return raw.hex()


class Session:
    def __init__(self, endpoint: str, token: str) -> None:
        self.stream = connect(endpoint)
        self.trace = new_trace()
        write_frame(
            self.stream,
            {
                "schema_version": 1,
                "operation": "authenticate",
                "token": token,
                "trace_id": self.trace,
            },
        )
        session = read_frame(self.stream)
        data = session.get("data") if session.get("ok") is True else None
        if not isinstance(data, dict) or data.get("authenticated") is not True:
            raise RuntimeError(f"authentication failed: {session}")

    def call(self, operation: str, payload: json_object) -> tuple[json_object, float]:
        started = time.perf_counter()
        write_frame(
            self.stream,
            {
                "schema_version": 1,
                "trace_id": self.trace,
                "operation": operation,
                "payload": payload,
            },
        )
        response = read_frame(self.stream)
        elapsed_ms = (time.perf_counter() - started) * 1000
        if response.get("ok") is False:
            raise RuntimeError(f"{operation} failed: {response}")
        data = response.get("data")
        if response.get("ok") is not True or not isinstance(data, dict):
            raise RuntimeError(f"{operation} failed: {response}")
        return data, elapsed_ms

    def close(self) -> None:
        self.stream.close()


def identifier() -> str:
    return secrets.token_hex(16)


def digest(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def evidence(namespace_id: str, body: str) -> json_object:
    return {
        "schema_version": 1,
        "object_type": "evidence",
        "namespace_id": namespace_id,
        "evidence_id": identifier(),
        "classification": "restricted",
        "body": body,
        "body_sha256": digest(body),
        "media_type": "text/plain; charset=utf-8",
        "source": {
            "kind": "observation",
            "uri": "urn:example:workload",
            "captured_at": STAMP,
            "source_version": None,
        },
        "created_at": STAMP,
        "encoding": "utf8",
    }


def revision(namespace_id: str, key: str, body: str, item: json_object) -> json_object:
    return {
        "schema_version": 1,
        "object_type": "revision",
        "namespace_id": namespace_id,
        "record_id": identifier(),
        "revision_id": identifier(),
        "revision_number": 1,
        "parent_revision_id": None,
        "key": key,
        "kind": "procedure",
        "classification": "restricted",
        "title": key,
        "body": body,
        "body_sha256": digest(body),
        "compiled": False,
        "lifecycle": "active",
        "disputed": False,
        "validation": {"level": "source_checked", "checked_at": STAMP, "method": "synthetic"},
        "applicability": {
            "project_ids": [],
            "platforms": [],
            "components": [],
            "assumptions": [],
            "valid_from": None,
            "valid_until": None,
        },
        "citations": [
            {
                "evidence_id": item["evidence_id"],
                "sha256": item["body_sha256"],
                "relation": "supports",
                "locator": None,
            }
        ],
        "dependencies": [],
        "created_at": "2026-12-07T00:00:01Z",
        "change_reason": "Synthetic workload record.",
        "compilation": None,
    }


def one_kib_body(index: int) -> str:
    prefix = f"synthetic record {index} term{index % 1000} bounded queue\n"
    encoded = prefix.encode("utf-8")
    if len(encoded) > 1024:
        raise RuntimeError("record prefix exceeds 1 KiB")
    return prefix + ("a" * (1024 - len(encoded)))


def batch(
    namespace_id: str, epoch: json_value, item: json_object, record: json_object
) -> json_object:
    return {
        "namespace_id": namespace_id,
        "idempotency_key": identifier(),
        "expected_generation_epoch": epoch,
        "policy_revision": 2,
        "evidence": [item],
        "revisions": [record],
        "withdrawals": [],
        "expected_heads": [],
        "read_set": [],
    }


def query(
    namespace_id: str,
    epoch: json_value,
    strategy: str,
    text: str | None = None,
    key: str | None = None,
) -> json_object:
    payload: json_object = {
        "namespace_id": namespace_id,
        "strategy": strategy,
        "minimum_generation": 0,
        "max_items": 20,
        "compiled_only": False,
        "freshness": "current_only",
        "max_utf8_bytes": 32768,
        "expected_generation_epoch": epoch,
    }
    if text is not None:
        payload["text"] = text
    if key is not None:
        payload["key"] = key
    return payload


def working_set(pid: int) -> int | None:
    if sys.platform == "win32":
        import ctypes
        from ctypes import wintypes

        class Counters(ctypes.Structure):
            _fields_ = [
                ("cb", wintypes.DWORD),
                ("page_fault_count", wintypes.DWORD),
                ("peak_working_set", ctypes.c_size_t),
                ("working_set", ctypes.c_size_t),
                ("quota_peak_paged", ctypes.c_size_t),
                ("quota_paged", ctypes.c_size_t),
                ("quota_peak_nonpaged", ctypes.c_size_t),
                ("quota_nonpaged", ctypes.c_size_t),
                ("pagefile", ctypes.c_size_t),
                ("peak_pagefile", ctypes.c_size_t),
            ]

        kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        psapi = ctypes.WinDLL("psapi", use_last_error=True)
        handle = kernel.OpenProcess(0x1000, False, pid)
        if not handle:
            return None
        counters = Counters()
        counters.cb = ctypes.sizeof(Counters)
        ok = psapi.GetProcessMemoryInfo(handle, ctypes.byref(counters), counters.cb)
        kernel.CloseHandle(handle)
        if not ok:
            return None
        return int(cast(int, counters.working_set))
    else:
        return None


def prepare(
    binary: str, root: Path, endpoint: str
) -> tuple[subprocess.Popen[str], Session, str, str, json_value]:
    data = root / "data"
    owner = root / "owner.token"
    worker_token = root / "worker.token"
    config_path = root / "owner.json"
    config_path.write_text(
        json.dumps(
            {
                "schema_version": 1,
                "data_root": str(data),
                "endpoint": endpoint,
                "credential_file": str(owner),
                "semantic_enabled": False,
                "max_results": 20,
                "max_output_bytes": 32768,
                "deadline_ms": 30000,
            },
            separators=(",", ":"),
        )
        + "\n",
        encoding="utf-8",
        newline="\n",
    )
    initialized = subprocess.run(
        [binary, "--config", str(config_path), "store", "init"],
        check=False,
        capture_output=True,
        text=True,
    )
    if initialized.returncode != 0:
        raise RuntimeError(initialized.stdout + initialized.stderr)
    broker = subprocess.Popen(
        [binary, "--config", str(config_path), "serve", "start"],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        receipt = cast(IO[str], broker.stdout).readline()
        parsed = cast(json_object, json.loads(receipt))
        if parsed.get("ok") is True and isinstance(parsed.get("data"), dict):
            parsed = cast(json_object, parsed["data"])
        if parsed.get("object_type") != "serve_receipt":
            raise RuntimeError(receipt)
    except Exception:
        if broker.poll() is None:
            broker.kill()
        raise
    token = owner.read_text(encoding="utf-8").strip()
    owner_session = Session(endpoint, token)
    created, _ = owner_session.call(
        "namespace_create",
        {
            "idempotency_key": identifier(),
            "policy": {
                "schema_version": 1,
                "object_type": "namespace_policy",
                "default_classification": "restricted",
                "grants": [],
            },
        },
    )
    namespace_id = cast(str, created["namespace_id"])
    epoch = created["generation_epoch"]
    principal = identifier()
    actions: list[json_value] = ["read", "write_evidence", "revise"]
    owner_session.call(
        "credential_issue",
        {
            "idempotency_key": identifier(),
            "principal_id": principal,
            "namespace_id": namespace_id,
            "actions": actions,
            "expires_at": "2027-12-07T00:00:00Z",
            "output_file": str(worker_token),
        },
    )
    owner_session.call(
        "policy_apply",
        {
            "idempotency_key": identifier(),
            "expected_policy_revision": 1,
            "expected_generation_epoch": epoch,
            "policy": {
                "schema_version": 1,
                "object_type": "namespace_policy",
                "namespace_id": namespace_id,
                "policy_revision": 2,
                "default_classification": "restricted",
                "grants": [{"principal_id": principal, "actions": actions}],
            },
        },
    )
    worker_text = worker_token.read_text(encoding="utf-8").strip()
    return broker, owner_session, worker_text, namespace_id, epoch


def load_records(
    endpoint: str,
    token: str,
    namespace_id: str,
    epoch: json_value,
    records: int,
    clients: int,
) -> json_object:
    from concurrent.futures import ThreadPoolExecutor

    sessions = [Session(endpoint, token) for _ in range(clients)]
    assigned: list[list[int]] = [[] for _ in sessions]
    for index in range(records):
        assigned[index % clients].append(index)
    started = time.perf_counter()

    def worker(session: Session, indexes: list[int]) -> tuple[list[float], list[str]]:
        samples: list[float] = []
        failures: list[str] = []
        for index in indexes:
            body = one_kib_body(index)
            item = evidence(namespace_id, body)
            record = revision(namespace_id, f"load.{index}", body, item)
            try:
                _, elapsed = session.call(
                    "record_revise",
                    {"batch": batch(namespace_id, epoch, item, record)},
                )
                samples.append(elapsed)
            except RuntimeError as error:
                failures.append(str(error))
                if len(failures) >= 5:
                    break
        return samples, failures

    def run_assigned(pair: tuple[Session, list[int]]) -> tuple[list[float], list[str]]:
        session, indexes = pair
        return worker(session, indexes)

    try:
        with ThreadPoolExecutor(max_workers=clients) as pool:
            results = list(pool.map(run_assigned, zip(sessions, assigned, strict=True)))
    finally:
        for session in sessions:
            session.close()
    samples: list[float] = []
    failures: list[str] = []
    for item in results:
        samples.extend(item[0])
        failures.extend(item[1])
    failure_sample: list[json_value] = []
    failure_sample.extend(failures[:5])
    return {
        "elapsed_s": round(time.perf_counter() - started, 3),
        "writes": summarize(samples),
        "failure_count": len(failures),
        "failure_sample": failure_sample,
    }


def verify_exact(
    endpoint: str,
    token: str,
    namespace_id: str,
    epoch: json_value,
    records: int,
) -> json_object:
    session = Session(endpoint, token)
    missing: list[int] = []
    extra: list[int] = []
    try:
        for index in range(records):
            response, _elapsed = session.call(
                "query",
                query(namespace_id, epoch, "exact", key=f"load.{index}"),
            )
            hits = cast(Sequence[object], response.get("hits") or [])
            if len(hits) == 0:
                missing.append(index)
            elif len(hits) != 1:
                extra.append(index)
    finally:
        session.close()
    missing_sample: list[json_value] = []
    duplicate_sample: list[json_value] = []
    missing_sample.extend(missing[:5])
    duplicate_sample.extend(extra[:5])
    return {
        "expected": records,
        "missing_count": len(missing),
        "duplicate_count": len(extra),
        "missing_sample": missing_sample,
        "duplicate_sample": duplicate_sample,
        "exact_singleton_count": records - len(missing) - len(extra),
    }


def measure_round(
    endpoint: str,
    token: str,
    namespace_id: str,
    epoch: json_value,
    records: int,
    clients: int,
    duration_s: float,
) -> json_object:
    sessions = [Session(endpoint, token) for _ in range(clients)]
    # Each round writes keys of its own, so a warm-up or an earlier
    # repetition shows no conflict in the round after it.
    round_id = secrets.token_hex(4)
    exact: list[float] = []
    lexical: list[float] = []
    writes: list[float] = []
    failures: list[str] = []
    read_interval = clients / 180 if clients else 1
    write_interval = clients / 20 if clients else 1
    if duration_s <= 0:
        for session in sessions:
            session.close()
        return {
            "exact": summarize([]),
            "lexical": summarize([]),
            "writes": summarize([]),
            "failures": [],
        }
    started = time.perf_counter()

    def worker(
        slot: int, session: Session
    ) -> tuple[list[float], list[float], list[float], list[str]]:
        next_read = slot * read_interval / max(clients, 1)
        next_write = slot * write_interval / max(clients, 1)
        local_exact: list[float] = []
        local_lexical: list[float] = []
        local_writes: list[float] = []
        local_failures: list[str] = []
        while True:
            if time.perf_counter() - started > duration_s + 30:
                local_failures.append("measurement exceeded the duration cap")
                break
            if next_read <= next_write:
                due = next_read
                kind = "read"
            else:
                due = next_write
                kind = "write"
            if due >= duration_s:
                break
            delay = due - (time.perf_counter() - started)
            if delay > 0:
                time.sleep(delay)
            scheduled = started + due
            index = secrets.randbelow(max(records, 1))
            try:
                if kind == "read":
                    if slot % 2 == 0:
                        session.call(
                            "query",
                            query(namespace_id, epoch, "exact", key=f"load.{index}"),
                        )
                        local_exact.append((time.perf_counter() - scheduled) * 1000)
                    else:
                        session.call(
                            "query",
                            query(
                                namespace_id,
                                epoch,
                                "lexical",
                                text=f"term{index % 1000}",
                            ),
                        )
                        local_lexical.append((time.perf_counter() - scheduled) * 1000)
                    next_read += read_interval
                else:
                    body = one_kib_body(records + slot + len(local_writes) * clients)
                    item = evidence(namespace_id, body)
                    record = revision(
                        namespace_id, f"live.{round_id}.{slot}.{len(local_writes)}", body, item
                    )
                    session.call(
                        "record_revise",
                        {"batch": batch(namespace_id, epoch, item, record)},
                    )
                    local_writes.append((time.perf_counter() - scheduled) * 1000)
                    next_write += write_interval
            except RuntimeError as error:
                local_failures.append(str(error))
                if kind == "read":
                    next_read += read_interval
                else:
                    next_write += write_interval
                if len(local_failures) >= 8:
                    break
        return local_exact, local_lexical, local_writes, local_failures

    from concurrent.futures import ThreadPoolExecutor

    def run_slot(
        pair: tuple[int, Session],
    ) -> tuple[list[float], list[float], list[float], list[str]]:
        slot, session = pair
        return worker(slot, session)

    with ThreadPoolExecutor(max_workers=clients) as pool:
        results = list(pool.map(run_slot, enumerate(sessions)))
    for session in sessions:
        session.close()
    for item in results:
        exact.extend(item[0])
        lexical.extend(item[1])
        writes.extend(item[2])
        failures.extend(item[3])
    failure_sample: list[json_value] = []
    failure_sample.extend(failures[:5])
    return {
        "exact": summarize(exact),
        "lexical": summarize(lexical),
        "writes": summarize(writes),
        "failure_count": len(failures),
        "failure_sample": failure_sample,
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", required=True)
    parser.add_argument("--root", required=True)
    parser.add_argument("--records", type=int, default=200)
    parser.add_argument("--clients", type=int, default=4)
    parser.add_argument("--warmup-seconds", type=float, default=0)
    parser.add_argument("--measure-seconds", type=float, default=0)
    parser.add_argument("--repetitions", type=int, default=1)
    raw = parser.parse_args()
    binary = cast(str, raw.binary)
    root = Path(cast(str, raw.root))
    records = cast(int, raw.records)
    clients = cast(int, raw.clients)
    warmup_seconds = cast(float, raw.warmup_seconds)
    measure_seconds = cast(float, raw.measure_seconds)
    repetitions = cast(int, raw.repetitions)
    root.mkdir(parents=True, exist_ok=True)
    endpoint = rf"\\.\pipe\ake-workload-{secrets.token_hex(6)}"
    broker, owner, token, namespace_id, epoch = prepare(binary, root, endpoint)
    try:
        loaded = load_records(endpoint, token, namespace_id, epoch, records, clients)
        verified = verify_exact(endpoint, token, namespace_id, epoch, records)
        time.sleep(1)
        resident = working_set(broker.pid)
        rounds: list[json_object] = []
        for _ in range(repetitions):
            if warmup_seconds:
                measure_round(
                    endpoint,
                    token,
                    namespace_id,
                    epoch,
                    records,
                    clients,
                    warmup_seconds,
                )
            rounds.append(
                measure_round(
                    endpoint,
                    token,
                    namespace_id,
                    epoch,
                    records,
                    clients,
                    measure_seconds,
                )
            )
        owner.call("serve_stop", {})
        code = broker.wait(timeout=20)
        report = {
            "schema_version": 1,
            "object_type": "workload_screening",
            "records_requested": records,
            "clients": clients,
            "warmup_seconds": warmup_seconds,
            "measure_seconds": measure_seconds,
            "repetitions": repetitions,
            "finalist_procedure": bool(
                records >= 100_000
                and clients >= 20
                and warmup_seconds >= 30
                and measure_seconds >= 120
                and repetitions >= 5
            ),
            "setup": loaded,
            "verification": verified,
            "working_set_bytes_after_setup": resident,
            "rounds": rounds,
            "broker_exit": code,
            "limitations": [
                "Windows named pipe only; Unix sockets were not executed.",
                "Process working set is not Linux RSS.",
                "Power loss is not inferred from process stop.",
                "Semantic retrieval stayed disabled.",
                "A run below the finalist thresholds does not establish p99 budgets.",
            ],
        }
        json.dump(report, sys.stdout, indent=2)
        sys.stdout.write("\n")
    finally:
        if broker.poll() is None:
            broker.kill()
            broker.wait(timeout=10)
        owner.close()


if __name__ == "__main__":
    try:
        main()
    except Exception as error:
        print(f"workload failed: {error}", file=sys.stderr)
        sys.exit(1)
