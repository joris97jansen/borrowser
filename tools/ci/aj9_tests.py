#!/usr/bin/env python3
"""Source-bound AJ9 listed/executed Browser evidence; no alternate test runner."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time

PREFIX = "tab::tests::aj9_assembly::"
DEFAULT = (
    "aj9_default_document_and_stylesheet_settlement_gate",
    "aj9_default_render_completion_is_current_and_fallible",
    "aj9_default_nonreplacing_navigation_preserves_active_result",
    "aj9_default_failure_retirement_invalidates_result",
)
EXACT = (
    "aj9_exact_worker_no_css_inline_and_attribute_matrix",
    "aj9_exact_worker_external_mixed_and_reverse_completion",
    "aj9_exact_worker_failure_and_error_recovery_matrix",
    "aj9_exact_worker_redirect_base_and_script_matrix",
    "aj9_exact_snapshot_bounded_redacted_and_ordered",
    "aj9_exact_rejects_pending_preview_and_css_runtime_wait",
    "aj9_exact_rejects_fatal_stale_and_invalid_artifacts",
    "aj9_exact_discard_followup_and_reuse",
    "aj9_exact_limited_excluded_deferred_are_noncontributing",
)
CASE_OWNER = {
    "no-author": EXACT[0], "inline": EXACT[0], "attribute": EXACT[0],
    "external-only": EXACT[1], "multiple": EXACT[1], "mixed-reverse": EXACT[1],
    "one-failed": EXACT[2], "all-failed": EXACT[2], "empty-success": EXACT[2],
    "invalid-css": EXACT[2], "malformed-html": EXACT[2],
    "redirect": EXACT[3], "base": EXACT[3], "script-inert": EXACT[3],
    "inactive-deferred": EXACT[8],
}
SNAPSHOTS = (
    "crates/browser/src/tab/tests/fixtures/aj9-no-author.snap",
    "crates/browser/src/tab/tests/fixtures/aj9-mixed-order.snap",
    "crates/browser/src/tab/tests/fixtures/aj9-recovered-errors.snap",
)
CLEANUP_OWNER = PREFIX + "aj9_exact_rejects_pending_preview_and_css_runtime_wait"
CLEANUP_MARKER = "AJ9_CLEANUP_PASS cancellation=1 css-abort=1 dispatchers=3 listener=closed"
REDIRECT_OWNER = PREFIX + "aj9_exact_worker_redirect_base_and_script_matrix"
REDIRECT_RUNTIME_LINE = re.compile(
    r"\[net\]\[req=[0-9]+\]\[html\]\[stage=redirect\]"
    r"\[followed=[0-9]+\]\[status=30[0-9]\]\[decision=(?:pending|entered)\]"
)

def sha256(data):
    return hashlib.sha256(data).hexdigest()

def git(*args):
    return subprocess.check_output(["git", *args]).decode().strip()

def source_manifest():
    names = subprocess.check_output(["git", "ls-files", "--cached", "--others", "--exclude-standard", "-z"])
    rows = []
    for raw in sorted(set(names.split(b"\0"))):
        if not raw:
            continue
        path = Path(os.fsdecode(raw))
        if not path.is_file():
            raise RuntimeError(f"missing source file: {path}")
        rows.append({"path": os.fsdecode(raw), "mode": oct(path.lstat().st_mode & 0o777),
                     "sha256": sha256(path.read_bytes())})
    return rows

def source_identity():
    rows = source_manifest()
    return {"head": git("rev-parse", "HEAD"), "tree": git("rev-parse", "HEAD^{tree}"),
            "candidate_fingerprint": sha256(json.dumps(rows, sort_keys=True, separators=(",", ":")).encode()),
            "files": rows}

def listed_names(raw):
    names = re.findall(r"^([^\s]+): test$", raw, re.MULTILINE)
    summaries = re.findall(r"^([0-9]+) tests?, ([0-9]+) benchmarks?$", raw, re.MULTILINE)
    if (not names or len(names) != len(set(names))
            or re.search(r": (?:benchmark|ignored)$", raw, re.MULTILINE)
            or len(summaries) != 1 or summaries[0] != (str(len(names)), "0")):
        raise RuntimeError("zero, duplicate or ignored listed AJ9 tests")
    return sorted(names)

def executed_names(raw):
    names = []
    cases = []
    current = None
    running = None
    summary = None
    cleanup_seen = False
    header = re.compile(r"^test ([^\s]+) \.\.\. (.*)$")
    marker = re.compile(r"^AJ9_CASE_PASS ([a-z0-9]+(?:-[a-z0-9]+)*)$")
    terminal = re.compile(r"^test result: ok\. ([0-9]+) passed; 0 failed; 0 ignored; 0 measured; [0-9]+ filtered out; finished in [0-9]+(?:\.[0-9]+)?s$")
    for line in raw.splitlines():
        if summary is not None:
            if line:
                raise RuntimeError("unexpected output after AJ9 terminal summary")
            continue
        if line.startswith("test result:"):
            match = terminal.fullmatch(line)
            if match is None or current is not None:
                raise RuntimeError("AJ9 terminal summary failed or incomplete")
            summary = int(match.group(1))
            continue
        if line.startswith("running "):
            match = re.fullmatch(r"running ([0-9]+) tests?", line)
            if match is None or running is not None or current is not None or names:
                raise RuntimeError("AJ9 running inventory malformed")
            running = int(match.group(1))
            continue
        match = header.fullmatch(line)
        if match:
            if current is not None or running is None:
                raise RuntimeError("previous test lacked terminal result")
            current = match.group(1)
            tail = match.group(2)
            if tail == "ok":
                names.append(current)
                current = None
            elif tail in ("FAILED", "ignored"):
                raise RuntimeError(f"nonpassing AJ9 test: {match.group(1)}")
            elif tail:
                case = marker.fullmatch(tail)
                if case is not None:
                    cases.append((case.group(1), current))
                elif tail == CLEANUP_MARKER and current == CLEANUP_OWNER and not cleanup_seen:
                    cleanup_seen = True
                elif current == REDIRECT_OWNER and REDIRECT_RUNTIME_LINE.fullmatch(tail):
                    pass
                else:
                    raise RuntimeError("malformed AJ9 test header or case marker")
            continue
        if REDIRECT_RUNTIME_LINE.fullmatch(line):
            if current != REDIRECT_OWNER:
                raise RuntimeError("unowned AJ9 redirect runtime line")
            continue
        if "AJ9_CLEANUP_PASS" in line:
            if line != CLEANUP_MARKER or current != CLEANUP_OWNER or cleanup_seen:
                raise RuntimeError("malformed, duplicate or unowned AJ9 cleanup marker")
            cleanup_seen = True
            continue
        if "AJ9_CASE_PASS" in line:
            case = marker.fullmatch(line)
            if case is None or current is None:
                raise RuntimeError("malformed or unowned AJ9 case marker")
            cases.append((case.group(1), current))
            continue
        if line == "ok" and current is not None:
            names.append(current)
            current = None
        elif line in ("FAILED", "ignored") or line.startswith("test "):
            raise RuntimeError("failed or ignored AJ9 test")
    if (current is not None or not names or len(names) != len(set(names))
            or running != len(names) or summary != len(names)
            or len(cases) != len({case for case, _ in cases})
            or (CLEANUP_OWNER in names) != cleanup_seen):
        raise RuntimeError("incomplete, zero or duplicate AJ9 execution")
    return sorted(names), cases

def reconcile(listed, executed, cases, exact):
    expected = sorted(PREFIX + name for name in (DEFAULT + EXACT if exact else DEFAULT))
    if listed != expected or executed != expected:
        raise RuntimeError(f"AJ9 listed/executed inventory mismatch: expected={expected!r} listed={listed!r} executed={executed!r}")
    wanted = sorted((case, PREFIX + owner) for case, owner in CASE_OWNER.items()) if exact else []
    if sorted(cases) != wanted:
        raise RuntimeError(f"AJ9 fixture case mismatch: expected={wanted!r} actual={sorted(cases)!r}")

def run_command(argv, stem, evidence, before):
    start = time.monotonic()
    path = evidence / f"{stem}.log"
    with path.open("xb") as stream:
        result = subprocess.run(argv, stdout=stream, stderr=subprocess.STDOUT)
    record = {"argv": argv, "exit_code": result.returncode, "seconds": round(time.monotonic()-start, 3),
              "log": path.name, "log_sha256": sha256(path.read_bytes()), "source_fingerprint": before}
    (evidence / f"{stem}.command.json").write_text(json.dumps(record, indent=2)+"\n")
    if source_identity()["candidate_fingerprint"] != before:
        raise RuntimeError("AJ9 source drift during execution")
    if result.returncode:
        print(path.read_text(errors="replace")[-12000:], file=sys.stderr)
        raise RuntimeError(f"AJ9 {stem} exited {result.returncode}")
    return path.read_text(), record

def hosted_identity(identity, expected_job):
    if subprocess.check_output(["git", "status", "--porcelain", "--untracked-files=all"]):
        raise RuntimeError("hosted AJ9 source must be clean")
    if os.environ.get("GITHUB_SHA") != identity["head"]:
        raise RuntimeError("hosted AJ9 integration SHA mismatch")
    metadata = {key.lower(): os.environ.get(key) for key in (
        "GITHUB_RUN_ID", "GITHUB_RUN_ATTEMPT", "GITHUB_WORKFLOW", "GITHUB_EVENT_NAME",
        "GITHUB_JOB", "GITHUB_WORKFLOW_REF", "GITHUB_WORKFLOW_SHA")}
    workflow = Path(".github/workflows/ci.yml")
    metadata["workflow_file_sha256"] = sha256(workflow.read_bytes())
    if (not metadata["github_run_id"] or not metadata["github_run_attempt"]
            or not metadata["github_workflow"] or metadata["github_job"] != expected_job
            or not re.fullmatch(r"[0-9a-f]{40}", metadata["github_workflow_sha"] or "")
            or not re.fullmatch(r"[^@]+/\.github/workflows/ci\.yml@[^@]+", metadata["github_workflow_ref"] or "")):
        raise RuntimeError("hosted AJ9 workflow identity missing")
    if not metadata["github_run_id"].isdigit() or not metadata["github_run_attempt"].isdigit():
        raise RuntimeError("hosted AJ9 run identity malformed")
    if metadata["github_event_name"] not in ("pull_request", "push"):
        raise RuntimeError("unsupported AJ9 hosted event")
    try:
        workflow_blob = subprocess.check_output(
            ["git", "show", f"{metadata['github_workflow_sha']}:.github/workflows/ci.yml"],
            timeout=60,
        )
    except (subprocess.CalledProcessError, subprocess.TimeoutExpired) as error:
        raise RuntimeError("AJ9 executing workflow revision unavailable") from error
    if workflow_blob != workflow.read_bytes():
        raise RuntimeError("AJ9 executing workflow differs from integration checkout")
    return metadata

def verify(evidence, require_hosted=False):
    if (evidence / "failure.json").exists():
        raise RuntimeError("AJ9 failure marker present")
    receipt = json.loads((evidence / "receipt.json").read_text())
    return verify_receipt(evidence, receipt, require_hosted)

def verify_receipt(evidence, receipt, require_hosted=False):
    if receipt.get("schema") != "aj9-debug-1" or receipt.get("result") != "PASS" or receipt.get("identity") != source_identity():
        raise RuntimeError("AJ9 receipt source mismatch")
    identity_file = evidence / "identity.json"
    if (receipt.get("identity_file_sha256") != sha256(identity_file.read_bytes())
            or json.loads(identity_file.read_text()) != receipt["identity"]):
        raise RuntimeError("AJ9 source identity file mismatch")
    if require_hosted and not receipt.get("hosted"):
        raise RuntimeError("AJ9 hosted workflow identity missing")
    if receipt.get("hosted") and receipt["hosted"] != hosted_identity(receipt["identity"], "rust_correctness"):
        raise RuntimeError("AJ9 workflow identity mismatch")
    if set(receipt.get("lanes", {})) != {"default", "exact"}:
        raise RuntimeError("AJ9 default/exact lane inventory missing")
    for lane, data in receipt["lanes"].items():
        exact = lane == "exact"
        base = ["cargo", "test", "-p", "browser", "--lib"]
        if exact:
            base += ["--features", "conformance-observation"]
        base += ["--locked", "aj9_"]
        if data["list_command"]["argv"] != base + ["--", "--list"] or data["run_command"]["argv"] != base + ["--", "--format", "pretty", "--color", "never", "--nocapture", "--test-threads=1"]:
            raise RuntimeError("AJ9 command identity mismatch")
        for kind in ("list", "run"):
            command = data[f"{kind}_command"]
            stem = f"{lane}-{kind}"
            if (command.get("log") != stem + ".log"
                    or command.get("source_fingerprint") != receipt["identity"]["candidate_fingerprint"]
                    or json.loads((evidence / f"{stem}.command.json").read_text()) != command):
                raise RuntimeError("AJ9 command evidence file mismatch")
        listed = listed_names((evidence / data["list_command"]["log"]).read_text())
        executed, cases = executed_names((evidence / data["run_command"]["log"]).read_text())
        reconcile(listed, executed, cases, exact)
        if data.get("listed") != listed or data.get("executed") != executed or [tuple(row) for row in data.get("cases", [])] != cases:
            raise RuntimeError("AJ9 receipt inventory mismatch")
        for command in (data["list_command"], data["run_command"]):
            if command["exit_code"] or sha256((evidence / command["log"]).read_bytes()) != command["log_sha256"]:
                raise RuntimeError("AJ9 command receipt/log mismatch")
        inventory_file = evidence / f"{lane}-inventory.json"
        inventory = {"source_fingerprint": receipt["identity"]["candidate_fingerprint"],
                     "listed": listed, "executed": executed, "cases": [list(row) for row in cases],
                     "list_log_sha256": data["list_command"]["log_sha256"],
                     "run_log_sha256": data["run_command"]["log_sha256"]}
        if (data.get("inventory_file") != inventory_file.name
                or data.get("inventory_sha256") != sha256(inventory_file.read_bytes())
                or json.loads(inventory_file.read_text()) != inventory):
            raise RuntimeError("AJ9 normalized inventory evidence mismatch")
    if receipt["snapshots"] != {name: sha256(Path(name).read_bytes()) for name in SNAPSHOTS}:
        raise RuntimeError("AJ9 snapshot source mismatch")
    snapshots_file = evidence / "snapshots.json"
    if (receipt.get("snapshots_file_sha256") != sha256(snapshots_file.read_bytes())
            or json.loads(snapshots_file.read_text()) != {
                "source_fingerprint": receipt["identity"]["candidate_fingerprint"],
                "snapshots": receipt["snapshots"]}):
        raise RuntimeError("AJ9 snapshot evidence file mismatch")
    return receipt

def qualify(evidence, hosted):
    evidence.mkdir(parents=True, exist_ok=False)
    identity = source_identity()
    hosted_metadata = hosted_identity(identity, "rust_correctness") if hosted else None
    receipt = {"schema": "aj9-debug-1", "result": "PENDING", "identity": identity,
               "hosted": hosted_metadata, "lanes": {}, "snapshots": {}}
    try:
        identity_file = evidence / "identity.json"
        identity_file.write_text(json.dumps(identity, indent=2)+"\n")
        receipt["identity_file_sha256"] = sha256(identity_file.read_bytes())
        for lane in ("default", "exact"):
            base = ["cargo", "test", "-p", "browser", "--lib"]
            if lane == "exact": base += ["--features", "conformance-observation"]
            base += ["--locked", "aj9_"]
            listed, list_command = run_command(base+["--", "--list"], lane+"-list", evidence, identity["candidate_fingerprint"])
            output, run_command_record = run_command(base+["--", "--format", "pretty", "--color", "never", "--nocapture", "--test-threads=1"], lane+"-run", evidence, identity["candidate_fingerprint"])
            names = listed_names(listed)
            executed, cases = executed_names(output)
            reconcile(names, executed, cases, lane=="exact")
            inventory_file = evidence / f"{lane}-inventory.json"
            inventory = {"source_fingerprint": identity["candidate_fingerprint"],
                         "listed": names, "executed": executed, "cases": cases,
                         "list_log_sha256": list_command["log_sha256"],
                         "run_log_sha256": run_command_record["log_sha256"]}
            inventory_file.write_text(json.dumps(inventory, indent=2)+"\n")
            receipt["lanes"][lane] = {"listed": names, "executed": executed, "cases": cases,
                                      "list_command": list_command, "run_command": run_command_record,
                                      "inventory_file": inventory_file.name,
                                      "inventory_sha256": sha256(inventory_file.read_bytes())}
        receipt["snapshots"] = {name: sha256(Path(name).read_bytes()) for name in SNAPSHOTS}
        snapshots_file = evidence / "snapshots.json"
        snapshots_file.write_text(json.dumps({"source_fingerprint": identity["candidate_fingerprint"],
                                              "snapshots": receipt["snapshots"]}, indent=2)+"\n")
        receipt["snapshots_file_sha256"] = sha256(snapshots_file.read_bytes())
        if source_identity() != identity:
            raise RuntimeError("AJ9 final source drift")
        receipt["result"] = "PASS"
        verify_receipt(evidence, receipt, hosted)
        (evidence / "receipt.json").write_text(json.dumps(receipt, indent=2)+"\n")
    except Exception as error:
        receipt["result"] = "FAIL"
        receipt["error"] = str(error)
        (evidence / "failure.json").write_text(json.dumps(receipt, indent=2)+"\n")
        raise

if __name__ == "__main__":
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument("--evidence", type=Path, required=True)
    parser.add_argument("--verify", action="store_true")
    parser.add_argument("--hosted", action="store_true")
    options = parser.parse_args()
    if options.verify:
        verify(options.evidence, options.hosted)
    else:
        qualify(options.evidence, options.hosted)
