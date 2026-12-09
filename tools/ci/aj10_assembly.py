"""Own the exact hosted AJ10 builds, executions and evidence verification."""
import argparse
import contextlib
import hashlib
import json
import math
import os
from pathlib import Path
import re
import runpy
import stat
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = Path("crates/conformance/fixtures")
SLUGS = (
    "base-url", "external-stylesheet", "failed-stylesheet", "inert-script",
    "inline-stylesheet", "invalid-css", "malformed-html", "mixed-stylesheets",
    "multiple-external-stylesheets", "redirected-document", "redirected-stylesheet",
    "simple-document", "unsupported-import", "unsupported-media",
)
IDS = tuple("assembly/" + slug for slug in SLUGS)
OPPOSED = ("assembly/mixed-stylesheets", "assembly/multiple-external-stylesheets")
LANES = {
    "debug": ("rust_conformance", "debug", 360, 85,
              (("--suite", "assembly"), ("--suite", "assembly"))),
    "release": ("rust_release", "release", 900, 20,
                (("assembly/mixed-stylesheets",), ("assembly/failed-stylesheet",))),
}
MAX_OUTPUT = 32 * 1024 * 1024
MAX_STDERR = 256 * 1024
INPUT_ROOT = "crates/conformance"
SUPERVISOR = runpy.run_path(str(ROOT / "tools/perf/aj5_diagnostics_probe.py"))
TOOLS = (
    "Cargo.toml", "Cargo.lock", "Makefile", "rust-toolchain.toml",
    ".github/workflows/ci.yml", "tools/ci/aj9_tests.py",
    "tools/ci/aj10_assembly.py", "tools/perf/aj5_diagnostics_probe.py",
)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def command(argv):
    return subprocess.check_output(argv, timeout=30)


def git(*args):
    return command(["git", *args])


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def read(path, cap):
    require(path.is_file() and not path.is_symlink(), f"expected regular evidence file {path.name}")
    with path.open("rb") as source:
        data = source.read(cap + 1)
    require(len(data) <= cap, f"evidence byte limit {path.name}")
    return data


def write_json(path, value):
    with path.open("x", encoding="utf-8") as out:
        json.dump(value, out, sort_keys=True, indent=2)
        out.write("\n")


def source(lane):
    job, _, _, _, _ = LANES[lane]
    head = git("rev-parse", "HEAD").decode("ascii").strip()
    tree = git("rev-parse", "HEAD^{tree}").decode("ascii").strip()
    parents = git("show", "-s", "--format=%P", "HEAD").decode("ascii").split()
    identity = runpy.run_path("tools/ci/aj9_tests.py")["hosted_identity"]({"head": head}, job)
    event = Path(os.environ["GITHUB_EVENT_PATH"])
    pr = json.loads(read(event, 1024 * 1024)).get("pull_request")
    if identity["github_event_name"] == "pull_request":
        require(pr is not None and parents == [pr["base"]["sha"], pr["head"]["sha"]],
                "AJ10 integration parent identities mismatch")
    # Include ignored files in the exact physical conformance inventory.
    untracked = git("ls-files", "--others", "-z", "--", INPUT_ROOT, *TOOLS)
    require(not untracked, "unqualified physical conformance input")
    rows = []
    for row in git("ls-tree", "-r", "-z", "HEAD", "--", INPUT_ROOT, *TOOLS).split(b"\0"):
        if not row:
            continue
        meta, name = row.split(b"\t", 1)
        mode, kind, oid = meta.decode("ascii").split()
        path = Path(os.fsdecode(name))
        info = path.lstat()
        require(kind == "blob" and mode in ("100644", "100755")
                and stat.S_ISREG(info.st_mode) and not path.is_symlink()
                and mode == ("100755" if info.st_mode & stat.S_IXUSR else "100644"),
                f"unqualified physical mode {path}")
        require(all(not parent.is_symlink() for parent in path.parents), f"substituted input path {path}")
        data = read(path, 32 * 1024 * 1024)
        sha1 = hashlib.sha1(f"blob {len(data)}\0".encode("ascii") + data).hexdigest()
        require(sha1 == oid, f"unqualified physical bytes {path}")
        rows.append({"path": path.as_posix(), "mode": mode, "sha256": sha(data)})
    assembly = {row["path"] for row in rows if row["path"].startswith(f"{FIXTURES}/assembly/")
                and row["path"].endswith(".fixture.json")}
    require(assembly == {f"{FIXTURES}/{name}/page.fixture.json" for name in IDS},
            "unexpected assembly fixture inventory")
    return {"head": head, "tree": tree, "parents": parents, "hosted": identity, "inputs": rows}


def supervisor():
    return SUPERVISOR["supervise"]


def run_owned(argv, seconds, stdout_limit, stderr_limit=MAX_STDERR):
    result = supervisor()(argv, inputs={}, process_seconds=seconds, case_seconds=seconds,
                          output_limit=stdout_limit, stderr_limit=stderr_limit,
                          measurement_records=False, raw_streams=True)
    metadata = {k: result[k] for k in ("argv", "exit", "failure", "cleanup", "seconds")}
    streams = (result["stdout"], result["stderr"])
    metadata.update(stdout_sha256=sha(streams[0]), stderr_sha256=sha(streams[1]))
    return metadata, streams


def save_run(evidence, name, metadata, streams):
    for extension, data in zip(("stdout", "stderr"), streams):
        with (evidence / f"{name}.{extension}").open("xb") as out:
            out.write(data)
    write_json(evidence / f"{name}.json", metadata)


def run_passed(row, process_seconds):
    # The supervisor measures the full operation, including cleanup.
    cleanup = row["cleanup"]
    require(type(row["exit"]) is int and row["exit"] == 0 and row["failure"] is None
            and type(row["seconds"]) in (int, float) and math.isfinite(row["seconds"])
            and 0 <= row["seconds"] <= process_seconds + SUPERVISOR["CLEANUP_SECONDS"]
            and type(cleanup["pgid"]) is int and cleanup["pgid"] > 0
            and cleanup["leader_reaped"] is True and cleanup["verified_absent"] is True
            and cleanup["failure"] is None, "command or process retirement failed")


def build_command(lane):
    args = ["cargo", "build"]
    args += ["-p", "borrowser-conformance"] if lane == "debug" else ["--workspace", "--release"]
    return args + ["--locked", "--timings", "--message-format=json-render-diagnostics"]


def binary(lane):
    return ROOT / "target" / LANES[lane][1] / "borrowser-conformance"


def cargo_artifact(data, lane):
    messages = [json.loads(line) for line in data.splitlines() if line]
    require(messages and messages[-1] == {"reason": "build-finished", "success": True},
            "missing Cargo build success record")
    artifacts = [m for m in messages if m["reason"] == "compiler-artifact"
                 and m.get("executable") == str(binary(lane))
                 and m["target"]["name"] == "borrowser-conformance"
                 and m["target"]["kind"] == ["bin"]
                 and Path(m["manifest_path"]) == ROOT / INPUT_ROOT / "Cargo.toml"]
    require(len(artifacts) == 1 and type(artifacts[0]["fresh"]) is bool,
            "missing Cargo-selected binary artifact")
    return artifacts[0]


def binary_digest(lane):
    path = binary(lane)
    require(path.is_file() and not path.is_symlink() and (path.stat().st_mode & stat.S_IXUSR),
            "missing qualified executable")
    with path.open("rb") as data:
        return hashlib.file_digest(data, "sha256").hexdigest()


def toolchain():
    return [command(["rustc", "-vV"]).decode("utf-8"), command(["cargo", "-V"]).decode("utf-8")]


def build(lane, evidence):
    evidence.mkdir(parents=True, exist_ok=False)
    before = source(lane)
    # Require Cargo to materialize the binary at its final path. Cargo may
    # relink a dependency-fingerprinted cached artifact. Preserve its fresh flag.
    binary(lane).unlink(missing_ok=True)
    row, streams = run_owned(build_command(lane), LANES[lane][2], MAX_OUTPUT, 4 * 1024 * 1024)
    save_run(evidence, "build", row, streams)
    run_passed(row, LANES[lane][2])
    artifact = cargo_artifact(streams[0], lane)
    require(source(lane) == before, "source changed during build")
    write_json(evidence / "build-receipt.json", {
        "source": before, "lane": lane, "binary_sha256": binary_digest(lane),
        "artifact": artifact, "toolchain": toolchain(), "build": row,
        "profile": "workspace-release-panic-abort" if lane == "release" else "package-debug",
    })


def recover_run(evidence, name, process_seconds, stderr_limit=MAX_STDERR):
    row = json.loads(read(evidence / f"{name}.json", 32 * 1024))
    run_passed(row, process_seconds)
    out = read(evidence / f"{name}.stdout", MAX_OUTPUT)
    err = read(evidence / f"{name}.stderr", stderr_limit)
    require((row["stdout_sha256"], row["stderr_sha256"]) == (sha(out), sha(err)), "raw evidence digest mismatch")
    return row, out, err


def verify_build(lane, evidence):
    receipt = json.loads(read(evidence / "build-receipt.json", 2 * 1024 * 1024))
    row, out, _ = recover_run(evidence, "build", LANES[lane][2], 4 * 1024 * 1024)
    require(row["argv"] == build_command(lane) and receipt["build"] == row
            and receipt["artifact"] == cargo_artifact(out, lane)
            and receipt["profile"] == ("workspace-release-panic-abort" if lane == "release" else "package-debug")
            and receipt["lane"] == lane and receipt["source"] == source(lane)
            and receipt["toolchain"] == toolchain()
            and receipt["binary_sha256"] == binary_digest(lane),
            "AJ10 build receipt or binary identity mismatch")
    return receipt


def parse_report(data, wanted, panic_strategy="unwind"):
    lines = data.decode("utf-8").splitlines()
    require(len(lines) == len(wanted) * 7 + 4, "unexpected report record count")
    for idx, case in enumerate(wanted):
        row = lines[idx * 7:idx * 7 + 7]
        declaration = f"fixtures/{case}/page.fixture.json"
        suite = "assembly" if tuple(wanted) == IDS else "catalogue"
        require(row[:4] == [f"PASS {case}", f"  source: {declaration}",
                             f"  metadata: {declaration}", f"  suite: {suite}"]
                and row[4].startswith("  reproduce: cargo run ")
                and row[5].startswith("  assembly: ") and row[6].startswith("  assembly expectation: "),
                "unexpected assembly report grammar")
    cases, observations, expectations = [], [], []
    verdict = re.compile(r"(PASS|FAIL|XFAIL|XPASS|UNSUPPORTED|SKIP|ERROR|INCOMPLETE) (\S+)")
    for line in lines:
        if match := verdict.fullmatch(line):
            require(match[1] == "PASS", "nonpassing assembly case")
            cases.append(match[2])
        elif line.startswith("  assembly: "):
            require(len(observations) + 1 == len(cases), "unbound assembly observation")
            observations.append(json.loads(line.removeprefix("  assembly: ")))
        elif line.startswith("  assembly expectation: "):
            require(len(expectations) + 1 == len(cases), "unbound assembly expectation")
            expectations.append(json.loads(line.removeprefix("  assembly expectation: ")))
    require(tuple(cases) == tuple(wanted) and len(observations) == len(expectations) == len(wanted),
            "AJ10 case inventory mismatch")
    counts = f"PASS={len(wanted)} FAIL=0 XFAIL=0 XPASS=0 UNSUPPORTED=0 SKIP=0 ERROR=0 INCOMPLETE=0"
    require(lines[-4:] == ["INDEPENDENT_EXPECTATIONS XFAIL=0", "RUN harness_errors=0",
                            f"GROUP assembly/static-page {counts}", f"SUMMARY {counts}"],
            "AJ10 verdict footer mismatch")
    result = []
    for case, actual, check in zip(cases, observations, expectations):
        root = FIXTURES / case
        authored = json.loads(read(root / "page.expected.json", 32 * 1024))
        golden = read(root / "page.assembly.snap", 16 * 1024).decode("utf-8")
        require(check["status"] == "PASS" and check["metadata"] == "match" and check["expected"] == authored
                and check["differences"] == [] and actual["schema"] == "borrowser.static-page-assembly.observation.v1"
                and actual["semantic"] == authored["semantic"] and actual["panic_strategy"] == panic_strategy, "independent expectation mismatch")
        scenarios = actual["scenarios"]
        require(len(scenarios) == (2 if case in OPPOSED else 1)
                and [row["schedule"] for row in scenarios] == authored["schedules"],
                "AJ10 scenario inventory mismatch")
        for row in scenarios:
            cleanup = row["cleanup"]
            require(row["snapshot"] == golden
                    and all(type(cleanup[key]) is int for key in ("cancellations", "css_aborts", "dispatchers_joined"))
                    and all(type(cleanup[key]) is bool for key in ("event_channel_disconnected", "listener_refused",
                                                                 "server_and_connections_retired"))
                    and cleanup == {
                "cancellations": 2, "css_aborts": 0, "dispatchers_joined": 3,
                "event_channel_disconnected": True, "listener_refused": True,
                "server_and_connections_retired": True,
            }, "AJ10 snapshot or cleanup evidence mismatch")
            result.append({"id": case, "schedule": row["schedule"], "snapshot_sha256": sha(golden.encode()),
                           "cleanup": cleanup})
    return result


def selection(args):
    return IDS if args == ("--suite", "assembly") else args


def verify_diagnostics(data):
    record = re.compile(r"\[net\]\[req=1\]\[(?:css|html)\]\[stage=redirect\]"
                        r"\[followed=[01]\]\[status=(?:302|307)\]\[decision=(?:pending|entered)\]")
    require(all(record.fullmatch(line) for line in data.decode("utf-8").splitlines()),
            "unexpected qualification diagnostics")


def verified_runs(lane, evidence):
    records, outputs = [], []
    for index, args in enumerate(LANES[lane][4]):
        row, out, err = recover_run(evidence, f"execution-{index}", LANES[lane][3])
        verify_diagnostics(err)
        require(row["argv"] == [str(binary(lane)), *args], "unexpected qualification invocation")
        records.append({"run": row,
                        "scenarios": parse_report(out, selection(args), "abort" if lane == "release" else "unwind")})
        outputs.append((out, err))
    if lane == "debug":
        require(outputs[0] == outputs[1], "fresh owned listeners did not produce identical debug reports")
    return records


def execute(lane, evidence):
    bound_build = verify_build(lane, evidence)
    run = supervisor()
    executable = str(binary(lane))
    with tempfile.TemporaryDirectory(prefix="aj10-standalone-", dir=os.environ["RUNNER_TEMP"]) as temp:
        for index, args in enumerate(LANES[lane][4]):
            # Only the absolute shipped executable is available from this cwd.
            with contextlib.chdir(temp):
                result = run([executable, *args], inputs={}, process_seconds=LANES[lane][3],
                             case_seconds=LANES[lane][3], output_limit=MAX_OUTPUT,
                             stderr_limit=MAX_STDERR, measurement_records=False, raw_streams=True)
            out, err = result["stdout"], result["stderr"]
            record = {k: result[k] for k in ("argv", "exit", "failure", "seconds", "cleanup")}
            record.update(stdout_sha256=sha(out), stderr_sha256=sha(err))
            save_run(evidence, f"execution-{index}", record, (out, err))
            run_passed(record, LANES[lane][3])
    require(verify_build(lane, evidence) == bound_build, "build identity changed during execution")
    write_json(evidence / "receipt.json", {
        "result": "PASS", "schema": "aj10-qualification-v1", "build": bound_build,
        "execution": verified_runs(lane, evidence),
    })


def verify(lane, evidence):
    receipt = json.loads(read(evidence / "receipt.json", 4 * 1024 * 1024))
    require(receipt == {"result": "PASS", "schema": "aj10-qualification-v1",
                        "build": verify_build(lane, evidence),
                        "execution": verified_runs(lane, evidence)}, "AJ10 receipt mismatch")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("build", "execute", "verify"))
    parser.add_argument("--lane", required=True, choices=LANES)
    parser.add_argument("--evidence", required=True, type=Path)
    args = parser.parse_args()
    evidence = args.evidence.resolve()
    require(evidence.is_relative_to(Path(os.environ["RUNNER_TEMP"]).resolve())
            and not evidence.is_relative_to(ROOT), "evidence must be outside the source checkout")
    with contextlib.chdir(ROOT):
        {"build": build, "execute": execute, "verify": verify}[args.action](args.lane, evidence)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, TypeError, OSError, RuntimeError, subprocess.SubprocessError) as error:
        sys.exit(f"AJ10 qualification: {error}")
