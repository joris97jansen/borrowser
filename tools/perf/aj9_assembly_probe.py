#!/usr/bin/env python3
"""Supervise AJ9's actual-worker optimized probe with the unchanged AJ5 owner."""
import argparse
import json
import math
from pathlib import Path
import re
import socket
from types import ModuleType

SUPERVISOR_SOURCE = Path(__file__).with_name("aj5_diagnostics_probe.py")
aj5 = ModuleType("aj5_supervisor")
aj5.__file__ = str(SUPERVISOR_SOURCE)
exec(compile(SUPERVISOR_SOURCE.read_bytes(), str(SUPERVISOR_SOURCE), "exec"), aj5.__dict__)
SOURCE_IDENTITY = Path(__file__).resolve().parents[1] / "ci/aj9_tests.py"
aj9 = ModuleType("aj9_source_identity")
aj9.__file__ = str(SOURCE_IDENTITY)
exec(compile(SOURCE_IDENTITY.read_bytes(), str(SOURCE_IDENTITY), "exec"), aj9.__dict__)

CASES = ("success", "pending")
BUILD = ["cargo", "build", "-p", "browser", "--example", "aj9_assembly_probe",
         "--features", "conformance-observation", "--release", "--locked", "--timings"]
FINAL = "AJ9_SMOKE_RESULT primary=Ok(()) cleanup=Ok(()) fetches=disconnected cleanup_verified=true"
SEMANTIC = "sheets=3 color=34,85,136,255 box=40x12 paint=68,119,170,255 output-fill=matched"
RESERVED = ("AJ9_SMOKE_SERVER", "AJ9_PENDING_REJECTED", "AJ9_ASSEMBLY_PASS",
            "AJ9_SMOKE_RESULT")
SERVER = re.compile(r"AJ9_SMOKE_SERVER 127\.0\.0\.1:([1-9][0-9]{0,4})")

def protocol_server(stdout, stderr, case):
    """Validate every reserved record and return the one owned listener address."""
    if not isinstance(stdout, str) or not isinstance(stderr, str) or case not in CASES:
        return None
    if any(marker in stderr for marker in RESERVED):
        return None
    lines = stdout.splitlines()
    if not lines or lines[-1] != FINAL:
        return None
    records = [line for line in lines if any(marker in line for marker in RESERVED)]
    expected = (["AJ9_PENDING_REJECTED reason=IncompleteDocument"] if case == "pending" else [])
    expected += [f"AJ9_ASSEMBLY_PASS case={case} {SEMANTIC}", FINAL]
    if len(records) != len(expected) + 1 or records[1:] != expected:
        return None
    server = SERVER.fullmatch(records[0])
    if server is None or int(server.group(1)) > 65535:
        return None
    return "127.0.0.1", int(server.group(1))

def listener_closed(server):
    if server is None:
        return False
    try:
        with socket.create_connection(server, timeout=0.2):
            return False
    except ConnectionRefusedError:
        return True
    except OSError:
        return False

def accepted(result, case, closed, unchanged):
    cleanup = result.get("cleanup", {})
    stdout = result.get("stdout", "")
    seconds = result.get("seconds")
    success = (type(result.get("exit")) is int and result["exit"] == 0
               and result.get("failure") is None
               and result.get("rows") == [] and result.get("records") == []
               and type(seconds) in (int, float) and math.isfinite(seconds) and 0 <= seconds <= 80
               and isinstance(stdout, str) and len(stdout.encode("utf-8")) <= 65536
               and isinstance(result.get("stderr"), str) and len(result["stderr"].encode("utf-8")) <= 65536
               and isinstance(cleanup, dict) and type(cleanup.get("pgid")) is int
               and cleanup["pgid"] > 0 and type(cleanup.get("signal_while_leader_owned")) is bool
               and cleanup.get("leader_reaped") is True
               and cleanup.get("verified_absent") is True and cleanup.get("failure") is None
               and cleanup.get("no_child") is not True and closed and unchanged)
    if not success:
        return False
    return protocol_server(stdout, result["stderr"], case) is not None

def verify(evidence, binary, require_hosted=False):
    if (evidence / "failure.json").exists():
        raise RuntimeError("AJ9 release failure marker present")
    receipt = json.loads((evidence / "receipt.json").read_text())
    return verify_receipt(evidence, binary, receipt, require_hosted)

def verify_receipt(evidence, binary, receipt, require_hosted=False):
    identity = receipt["identity"]
    if receipt.get("schema") != "aj9-release-1" or receipt.get("result") != "PASS" or receipt.get("cases") != list(CASES) or identity["source"] != aj9.source_identity():
        raise RuntimeError("AJ9 release source identity mismatch")
    if identity.get("binary") != str(binary) or identity["binary_sha256"] != aj5.digest(binary):
        raise RuntimeError("AJ9 release binary identity mismatch")
    identity_file = evidence / "identity.json"
    if (receipt.get("identity_file_sha256") != aj5.digest(identity_file)
            or json.loads(identity_file.read_text()) != {
                "identity": identity, "hosted": receipt.get("hosted")}):
        raise RuntimeError("AJ9 release identity file mismatch")
    if require_hosted and not receipt.get("hosted"):
        raise RuntimeError("AJ9 release hosted workflow identity missing")
    if receipt.get("hosted") and receipt["hosted"] != aj9.hosted_identity(identity["source"], "aj9_release_assembly"):
        raise RuntimeError("AJ9 release workflow identity mismatch")
    if require_hosted:
        build_path = evidence.parent / "build.json"
        build = json.loads(build_path.read_text())
        build_log = evidence.parent / "build.log"
        if (build.get("schema") != "aj9-release-build-1" or build.get("result") != "PASS"
                or build.get("argv") != BUILD or build.get("exit_code") != 0
                or type(build.get("seconds")) not in (int, float)
                or not math.isfinite(build["seconds"]) or build["seconds"] < 0
                or build.get("build_log") != build_log.name
                or not build_log.read_bytes()
                or build.get("build_log_sha256") != aj5.digest(build_log)
                or build.get("source") != identity["source"]
                or build.get("hosted") != receipt["hosted"]
                or build.get("source_unchanged") is not True
                or build.get("binary_sha256") != identity["binary_sha256"]
                or receipt.get("build_sha256") != aj5.digest(build_path)):
            raise RuntimeError("AJ9 release build receipt rejected")
    for case in CASES:
        result = json.loads((evidence / f"{case}.json").read_text())
        if (result.get("case") != case or result.get("argv") != [str(binary), "--case", case]
                or result.get("qualification_passed") is not True
                or result.get("binary_sha256") != identity["binary_sha256"]):
            raise RuntimeError(f"AJ9 release receipt rejected: {case}")
        server = protocol_server(result.get("stdout"), result.get("stderr"), case)
        closed = result.get("listener_verified_closed") is True and listener_closed(server)
        unchanged = result.get("source_unchanged") is True
        if not accepted(result, case, closed, unchanged):
            raise RuntimeError(f"AJ9 release semantic evidence rejected: {case}")
    return receipt

def qualify(binary, evidence, hosted):
    evidence.mkdir(parents=True, exist_ok=False)
    identity = {"source": aj9.source_identity(), "binary_sha256": aj5.digest(binary), "binary": str(binary)}
    hosted_metadata = aj9.hosted_identity(identity["source"], "aj9_release_assembly") if hosted else None
    identity_file = evidence / "identity.json"
    identity_file.write_text(json.dumps({"identity": identity, "hosted": hosted_metadata}, indent=2)+"\n")
    try:
        for case in CASES:
            if identity["source"] != aj9.source_identity() or identity["binary_sha256"] != aj5.digest(binary):
                raise RuntimeError("AJ9 source or binary drift before probe")
            result = aj5.supervise([str(binary), "--case", case], inputs={}, process_seconds=70,
                                   case_seconds=70, output_limit=65536, measurement_records=False)
            server = protocol_server(result.get("stdout"), result.get("stderr"), case)
            closed = listener_closed(server)
            unchanged = identity["source"] == aj9.source_identity() and identity["binary_sha256"] == aj5.digest(binary)
            result.update(case=case, listener_verified_closed=closed,
                          source_unchanged=unchanged, binary_sha256=identity["binary_sha256"])
            result["qualification_passed"] = accepted(result, case, closed, unchanged)
            (evidence / f"{case}.json").write_text(json.dumps(result, indent=2)+"\n")
            if not result["qualification_passed"]:
                raise RuntimeError(f"AJ9 {case} rejected: {result.get('failure')}")
        receipt = {"schema": "aj9-release-1", "result": "PASS", "identity": identity,
                   "hosted": hosted_metadata, "cases": list(CASES),
                   "identity_file_sha256": aj5.digest(identity_file),
                   "build_sha256": aj5.digest(evidence.parent / "build.json") if hosted else None}
        verify_receipt(evidence, binary, receipt, hosted)
        (evidence / "receipt.json").write_text(json.dumps(receipt, indent=2)+"\n")
    except Exception as error:
        (evidence / "failure.json").write_text(json.dumps({"result": "FAIL", "error": str(error), "identity": identity}, indent=2)+"\n")
        raise

if __name__ == "__main__":
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    parser.add_argument("--hosted", action="store_true")
    parser.add_argument("--verify", action="store_true")
    args = parser.parse_args()
    binary = args.binary.resolve()
    if args.verify:
        verify(args.evidence, binary, args.hosted)
    else:
        qualify(binary, args.evidence, args.hosted)
