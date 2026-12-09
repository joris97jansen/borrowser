"""AJ10 receipt, input ownership and supervision negatives."""
import contextlib
import json
from pathlib import Path
import runpy
import sys
import tempfile
import unittest
from unittest import mock

AJ10 = runpy.run_path(str(Path(__file__).resolve().parents[1] / "aj10_assembly.py"))
# run_path's returned dict may differ from the function namespace.
NS = AJ10["parse_report"].__globals__


def report(ids, panic_strategy="unwind"):
    lines = []
    for case in ids:
        path = NS["FIXTURES"] / case
        authored = json.loads((path / "page.expected.json").read_text())
        snapshot = (path / "page.assembly.snap").read_text()
        cleanup = {
            "cancellations": 2, "css_aborts": 0, "dispatchers_joined": 3,
            "event_channel_disconnected": True, "listener_refused": True,
            "server_and_connections_retired": True,
        }
        observations = {"schema": "borrowser.static-page-assembly.observation.v1",
                        "semantic": authored["semantic"], "panic_strategy": panic_strategy,
                        "scenarios": [{"schedule": row, "cleanup": cleanup, "snapshot": snapshot}
                                      for row in authored["schedules"]]}
        declaration = f"fixtures/{case}/page.fixture.json"
        suite = "assembly" if ids == AJ10["IDS"] else "catalogue"
        lines.extend((f"PASS {case}", f"  source: {declaration}", f"  metadata: {declaration}",
                      f"  suite: {suite}", "  reproduce: cargo run test witness",
                      "  assembly: " + json.dumps(observations),
                      "  assembly expectation: " + json.dumps({
                          "status": "PASS", "metadata": "match", "expected": authored, "differences": [],
                      })))
    counts = f"PASS={len(ids)} FAIL=0 XFAIL=0 XPASS=0 UNSUPPORTED=0 SKIP=0 ERROR=0 INCOMPLETE=0"
    lines.extend(["INDEPENDENT_EXPECTATIONS XFAIL=0", "RUN harness_errors=0",
                  f"GROUP assembly/static-page {counts}", f"SUMMARY {counts}"])
    return ("\n".join(lines) + "\n").encode()


class Aj10Evidence(unittest.TestCase):
    def setUp(self):
        self.cwd = contextlib.chdir(NS["ROOT"])
        self.cwd.__enter__()
        self.addCleanup(self.cwd.__exit__, None, None, None)

    def test_expected_report_has_exact_inventory(self):
        rows = AJ10["parse_report"](report(AJ10["IDS"]), AJ10["IDS"])
        self.assertEqual(len(rows), 16)
        self.assertEqual(sum(r["schedule"]["pending_frame_rejected"] for r in rows), 4)

    def test_rejects_zero_duplicate_and_wrong_case_result(self):
        ids = AJ10["IDS"]
        for malformed in (report(()), report((ids[0],) * len(ids)),
                          report(ids).replace(b"PASS assembly/", b"FAIL assembly/", 1),
                          report(ids).replace(b'  assembly: ', b'  bad: ', 1),
                          b"ERROR harness.hidden\n" + report(ids)):
            with self.assertRaises(ValueError):
                AJ10["parse_report"](malformed, ids)

    def test_rejects_mismatched_expectation_schedule_and_cleanup(self):
        ids = ("assembly/mixed-stylesheets",)
        raw = report(ids)
        for malformed in (raw.replace(b'"dispatchers_joined": 3', b'"dispatchers_joined": 2'),
                          raw.replace(b'"pending_frame_rejected": true', b'"pending_frame_rejected": false'),
                          raw.replace(b'"differences": []', b'"differences": ["style"]'),
                          raw.replace(b'"panic_strategy": "unwind"', b'"panic_strategy": "abort"')):
            with self.assertRaises(ValueError):
                AJ10["parse_report"](malformed, ids)

    def test_cargo_build_artifact_is_required_and_identified(self):
        lane = "release"
        artifact = {"reason": "compiler-artifact", "executable": str(NS["binary"](lane)),
                    "target": {"name": "borrowser-conformance", "kind": ["bin"]},
                    "manifest_path": str(NS["ROOT"] / "crates/conformance/Cargo.toml"), "fresh": False}
        success = {"reason": "build-finished", "success": True}
        def encode(*rows):
            return b"\n".join(json.dumps(row).encode() for row in rows)
        self.assertEqual(NS["cargo_artifact"](encode(artifact, success), lane), artifact)
        for bad in [encode(success), encode(artifact, artifact, success),
                    encode(artifact | {"fresh": "true"}, success), encode(artifact)]:
            with self.assertRaises(ValueError):
                NS["cargo_artifact"](bad, lane)

    def test_receipt_requires_complete_source_bound_execution(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp)
            with self.assertRaises(ValueError):
                NS["verify"]("debug", path)
            key = path / "receipt.json"
            key.write_text(json.dumps({"result": "PASS", "schema": "aj10-qualification-v1",
                                       "build": {"source": "different"}, "execution": []}))
            with mock.patch.dict(NS, verify_build=lambda *_: {"source": "current"},
                                 verified_runs=lambda *_: [{"run": "actual"}]):
                with self.assertRaises(ValueError):
                    NS["verify"]("debug", path)

    def test_retained_elapsed_time_must_fit_lane_and_operation(self):
        for lane, name, boundary, excessive in (
            ("debug", "execution-0", 95, 100),
            ("release", "execution-0", 30, 31),
            ("debug", "build", 370, 400),
            ("release", "build", 910, 911),
        ):
            with self.subTest(lane=lane, operation=name), tempfile.TemporaryDirectory() as temp:
                path = Path(temp)
                row = {"exit": 0, "failure": None, "seconds": boundary,
                       "cleanup": {"pgid": 1, "leader_reaped": True,
                                   "verified_absent": True, "failure": None}}

                def save(operation, argv, stdout):
                    record = row | {"argv": argv, "stdout_sha256": NS["sha"](stdout),
                                    "stderr_sha256": NS["sha"](b"")}
                    NS["save_run"](path, operation, record, (stdout, b""))
                    return record

                with contextlib.ExitStack() as stack:
                    if name == "build":
                        artifact = {
                            "reason": "compiler-artifact", "executable": str(NS["binary"](lane)),
                            "target": {"name": "borrowser-conformance", "kind": ["bin"]},
                            "manifest_path": str(NS["ROOT"] / "crates/conformance/Cargo.toml"),
                            "fresh": False,
                        }
                        stdout = b"\n".join(json.dumps(item).encode() for item in
                                            (artifact, {"reason": "build-finished", "success": True}))
                        record = save("build", NS["build_command"](lane), stdout)
                        receipt = {
                            "source": {"head": "test-integration"}, "lane": lane,
                            "binary_sha256": "test-binary", "artifact": artifact,
                            "toolchain": ["test-toolchain"], "build": record,
                            "profile": "package-debug" if lane == "debug" else "workspace-release-panic-abort",
                        }
                        NS["write_json"](path / "build-receipt.json", receipt)
                        stack.enter_context(mock.patch.dict(
                            NS, source=lambda _: receipt["source"],
                            binary_digest=lambda _: receipt["binary_sha256"],
                            toolchain=lambda: receipt["toolchain"],
                        ))
                        read = NS["verify_build"]
                        self.assertEqual(read(lane, path), receipt)
                    else:
                        records = []
                        for index, args in enumerate(NS["LANES"][lane][4]):
                            records.append(save(
                                f"execution-{index}", [str(NS["binary"](lane)), *args],
                                report(NS["selection"](args), "abort" if lane == "release" else "unwind"),
                            ))
                        record = records[0]
                        read = NS["verified_runs"]
                        self.assertEqual([r["run"] for r in read(lane, path)], records)

                    corrupt = record | {"seconds": excessive}
                    (path / f"{name}.json").write_text(json.dumps(corrupt))
                    if name == "build":
                        (path / "build-receipt.json").write_text(json.dumps(receipt | {"build": corrupt}))
                    with self.assertRaisesRegex(ValueError, "command or process retirement failed"):
                        read(lane, path)

    def test_supervisor_preserves_raw_streams_and_fails_closed_on_bounds(self):
        arg = [sys.executable, "-c", "import sys; sys.stdout.buffer.write(b'\\xff'); sys.stderr.buffer.write(b'abc')"]
        row, streams = NS["run_owned"](arg, 2, 8, 8)
        NS["run_passed"](row, 2)
        self.assertEqual(streams, (b"\xff", b"abc"))
        row, _ = NS["run_owned"](arg, 2, 8, 2)
        self.assertEqual(row["failure"], "output-limit")
        with self.assertRaises(ValueError):
            NS["run_passed"](row, 2)
        row, _ = NS["run_owned"]([sys.executable, "-c", "import time; time.sleep(2)"], 0.1, 8)
        self.assertEqual(row["failure"], "timeout")
        self.assertTrue(row["cleanup"]["verified_absent"])
