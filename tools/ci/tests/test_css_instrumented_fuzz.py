"""Cheap source-bound fixtures for the actual hosted CSS qualification helper."""

import copy
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import resource
import shlex
import shutil
import subprocess
import sys
import signal
import tempfile
import threading
import time
import unittest
from unittest import mock


ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools/ci"))
import check_dependency_subtrees as guard

spec = importlib.util.spec_from_file_location("css_instrumented_fuzz", ROOT / "tools/ci/css_instrumented_fuzz.py")
qualify = importlib.util.module_from_spec(spec)
spec.loader.exec_module(qualify)


class OwnedProcessTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="css-instrumented-process-")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        (self.root / "tmp").mkdir()
        (self.root / ".css-instrumented-owned").write_text(qualify.SCHEMA + "\n")
        (self.root / "corpus/css_tokenizer").mkdir(parents=True)
        (self.root / "regressions/css_tokenizer").mkdir(parents=True)
        for name in qualify.INPUTS["css_tokenizer"][1]:
            shutil.copyfile(ROOT / "fuzz/corpus/css_tokenizer" / name,
                            self.root / "corpus/css_tokenizer" / name)
        qualify._SUPERVISOR = qualify._load_supervisor(ROOT / "tools/perf/aj5_diagnostics_probe.py")
        qualify._UNRESOLVED_GROUPS.clear()
        self.tools = {"cargo": sys.executable, "rustc": sys.executable,
                      "rustup_home": str(self.root.parent / "host-rustup")}

    def command(self, source, deadline=3, limit=4096):
        with mock.patch.object(qualify, "free_bytes", return_value=qualify.INITIAL_FREE):
            return qualify.run_command([sys.executable, "-I", "-B", "-c", source],
                                       self.root, {}, deadline, limit, self.root)

    def test_owned_tiny_process_exits_and_group_is_absent(self):
        result = self.command("print('owned')", deadline=2)
        qualify.require_command(result, "fixture")
        self.assertIn("owned", result["stdout"])
        self.assertTrue(result["cleanup"]["leader_reaped"])
        self.assertTrue(result["cleanup"]["verified_absent"])
        self.assertTrue(result["disk_samples"])

    def test_deadline_and_output_limit_terminate_owned_groups(self):
        for source, deadline, limit, failure in (
                ("import time; time.sleep(5)", .1, 4096, "deadline"),
                ("print('x' * 10000)", 2, 128, "output-limit")):
            with self.subTest(failure=failure):
                result = self.command(source, deadline, limit)
                self.assertEqual(result["failure"], failure)
                self.assertTrue(result["cleanup"]["leader_reaped"])
                self.assertTrue(result["cleanup"]["verified_absent"])
                with self.assertRaises(qualify.QualificationFailure):
                    qualify.require_command(result, "fixture")

    def test_low_disk_stops_owned_process_without_reused_group_signal(self):
        with mock.patch.object(qualify, "free_bytes", side_effect=[
                qualify.INITIAL_FREE, qualify.OPERATIONAL_FREE - 1]):
            result = qualify.run_command([sys.executable, "-I", "-B", "-c",
                                          "import time; time.sleep(5)"],
                                         self.root, {}, 3, 4096, self.root)
        self.assertEqual(result["failure"], "low-disk")
        self.assertTrue(result["cleanup"]["verified_absent"])
        self.assertTrue(result["cleanup"]["leader_reaped"])

    def test_sigint_and_sigterm_produce_owned_cleanup_receipts(self):
        for signum in (signal.SIGINT, signal.SIGTERM):
            with self.subTest(signum=signum):
                main_ident = threading.get_ident()
                timer = threading.Timer(.1, signal.pthread_kill, args=(main_ident, signum))
                timer.start()
                try:
                    receipt = self.command("import time; time.sleep(5)")
                finally:
                    timer.join()
                self.assertIn("interrupted", receipt["failure"])
                self.assertTrue(receipt["cleanup"]["verified_absent"])
                self.assertTrue(receipt["cleanup"]["leader_reaped"])

    def test_uncertain_cleanup_blocks_owned_resource_deletion(self):
        actual_cleanup = qualify._cleanup_group
        def uncertain(process):
            receipt = actual_cleanup(process)
            self.assertTrue(receipt["verified_absent"])
            return {**receipt, "verified_absent": False,
                    "failure": "fixture uncertainty"}
        with mock.patch.object(qualify, "_cleanup_group", side_effect=uncertain):
            receipt = self.command("import time; time.sleep(.1)")
        self.assertFalse(receipt["cleanup"]["verified_absent"])
        (self.root / ".css-instrumented-owned").write_text(qualify.SCHEMA + "\n")
        (self.root / "source").mkdir()
        sentinel = self.root / "source/owned-sentinel"
        sentinel.write_text("preserve until absence is verified")
        with self.assertRaisesRegex(qualify.QualificationFailure, "absence uncertain"):
            qualify.cleanup_owned(self.root, {}, require_complete=False)
        self.assertTrue(sentinel.is_file())

    def test_outer_interruption_and_uncertain_aj5_receipt_preserve_artifact_and_source(self):
        (self.root / ".css-instrumented-owned").write_text(qualify.SCHEMA + "\n")
        (self.root / "source").mkdir()
        sentinel = self.root / "source/sentinel"
        sentinel.write_text("owned source")
        (self.root / "artifacts").mkdir()
        artifact = self.root / "artifacts/css_tokenizer-failure"
        artifact.write_bytes(b"owned reproducer")
        (self.root / "evidence").mkdir()
        (self.root / "corpus/css_tokenizer").mkdir(parents=True, exist_ok=True)
        binary = self.root / "tiny"
        binary.write_text("fixture")
        def interrupted(*_args, **_kwargs):
            signal.raise_signal(signal.SIGINT)
            return {"cleanup": {"pgid": 321, "leader_reaped": False,
                                "verified_absent": False, "failure": "uncertain"},
                    "failure": None, "exit": None, "stdout": "", "stderr": "", "seconds": 0.1}
        with mock.patch.object(qualify, "free_bytes", return_value=qualify.INITIAL_FREE):
            receipt, _ = qualify.run(self.root, {"binary": str(binary), "tools": self.tools},
                                     "css_tokenizer", 1873819023, {"supervise": interrupted})
        self.assertIn("external interruption", receipt["failure"])
        self.assertFalse(receipt["cleanup"]["verified_absent"])
        self.assertEqual(len(qualify._UNRESOLVED_GROUPS), 1)
        evidence = {}
        with self.assertRaisesRegex(qualify.QualificationFailure, "preserved"):
            qualify.retain_failure(self.root, evidence)
        self.assertEqual(evidence["unretained_failure_input"]["names"],
                         ["css_tokenizer-failure"])
        self.assertFalse(evidence["unretained_failure_input"]["full_bytes_retained"])
        with self.assertRaisesRegex(qualify.QualificationFailure, "absence uncertain"):
            qualify.cleanup_owned(self.root, evidence, require_complete=False)
        self.assertTrue(sentinel.is_file())
        self.assertEqual(artifact.read_bytes(), b"owned reproducer")
        self.assertFalse((self.root / "evidence/css_tokenizer-failure").exists())

    def test_direct_execution_uses_owned_directory_and_restores_caller(self):
        (self.root / "corpus/css_tokenizer").mkdir(parents=True, exist_ok=True)
        (self.root / "artifacts").mkdir()
        binary = self.root / "tiny"
        binary.write_text("fixture")
        caller = Path.cwd()
        seen = {}
        def observe(*_args, **_kwargs):
            seen["cwd"] = Path.cwd()
            seen["core"] = resource.getrlimit(resource.RLIMIT_CORE)[0]
            return {"cleanup": {"leader_reaped": True, "verified_absent": True,
                                "failure": None}, "failure": None, "exit": 0,
                    "stdout": "", "stderr": "", "seconds": 0.1}
        with mock.patch.object(qualify, "free_bytes", return_value=qualify.INITIAL_FREE):
            receipt, _ = qualify.run(self.root, {"binary": str(binary), "tools": self.tools},
                                     "css_tokenizer", 1873819023, {"supervise": observe})
        self.assertEqual(seen["cwd"], (self.root / "tmp").resolve())
        self.assertEqual(seen["core"], 0)
        self.assertEqual(Path.cwd(), caller)
        self.assertEqual(receipt["working_directory"], str(self.root / "tmp"))

    def test_sigterm_during_post_supervisor_restoration_preserves_receipt(self):
        (self.root / "corpus/css_tokenizer").mkdir(parents=True, exist_ok=True)
        (self.root / "artifacts").mkdir()
        binary = self.root / "tiny-term"
        binary.write_text("fixture")
        before_cwd, before_environment = Path.cwd(), dict(os.environ)
        original_setrlimit = resource.setrlimit
        calls = []
        def terminate_on_restoration(kind, limits):
            calls.append((kind, limits))
            if len(calls) == 2:
                signal.raise_signal(signal.SIGTERM)
            return original_setrlimit(kind, limits)
        def completed(*_args, **_kwargs):
            return {"cleanup": {"leader_reaped": True, "verified_absent": True,
                                "failure": None}, "failure": None, "exit": 0,
                    "stdout": "", "stderr": "", "seconds": 0.1}
        with mock.patch.object(qualify, "free_bytes", return_value=qualify.INITIAL_FREE), \
                mock.patch.object(qualify.resource, "setrlimit", side_effect=terminate_on_restoration):
            receipt, _ = qualify.run(self.root, {"binary": str(binary), "tools": self.tools},
                                     "css_tokenizer", 1873819023, {"supervise": completed})
        self.assertIn("external interruption outside AJ5", receipt["failure"])
        self.assertTrue(receipt["cleanup"]["verified_absent"])
        self.assertEqual(Path.cwd(), before_cwd)
        self.assertEqual(dict(os.environ), before_environment)
        self.assertEqual(len(calls), 2)
        self.assertFalse(qualify._UNRESOLVED_GROUPS)

    def test_pre_spawn_directory_failure_leaves_signal_handlers_unchanged(self):
        (self.root / "tmp").rmdir()
        before = {signum: signal.getsignal(signum) for signum in
                  (signal.SIGINT, signal.SIGTERM)}
        with mock.patch.object(qualify, "free_bytes", return_value=qualify.INITIAL_FREE):
            with self.assertRaisesRegex(qualify.QualificationFailure, "not a real directory"):
                qualify.run(self.root, {"binary": str(self.root / "tiny"),
                                        "tools": self.tools}, "css_tokenizer", 1873819023,
                            qualify._SUPERVISOR)
        self.assertEqual({signum: signal.getsignal(signum) for signum in before}, before)

    def test_operation_root_must_be_new_real_child_of_runner_temp(self):
        parent = self.root / "runner"
        parent.mkdir()
        outside = self.root / "outside"
        with self.assertRaises(SystemExit):
            qualify.main(["--checkout", str(ROOT), "--operation-root", str(outside)],
                         {"RUNNER_TEMP": str(parent)})
        link = self.root / "runner-link"
        link.symlink_to(parent, target_is_directory=True)
        with self.assertRaises(qualify.QualificationFailure):
            qualify.main(["--checkout", str(ROOT), "--operation-root", str(link / "new")],
                         {"RUNNER_TEMP": str(link)})

    def test_aggregate_budget_stops_before_unowned_late_process(self):
        qualify._OPERATION_STARTED = time.monotonic() - qualify.OPERATION_SECONDS + 2
        try:
            with self.assertRaisesRegex(qualify.QualificationFailure, "insufficient helper budget"):
                self.command("import time; time.sleep(5)")
        finally:
            qualify._OPERATION_STARTED = None

    def test_supervised_fuzz_disk_interrupt_uses_aj5_cleanup(self):
        binary = self.root / "tiny"
        binary.write_text("#!/bin/sh\nsleep 5\n")
        binary.chmod(0o755)
        for name in ("corpus", "artifacts"):
            (self.root / name).mkdir(exist_ok=True)
        (self.root / "corpus/css_tokenizer").mkdir(exist_ok=True)
        built = {"binary": str(binary), "tools": self.tools}
        with mock.patch.object(qualify, "free_bytes", side_effect=[
                qualify.INITIAL_FREE, qualify.OPERATIONAL_FREE - 1]):
            receipt, _ = qualify.run(self.root, built, "css_tokenizer", 1873819023, qualify._SUPERVISOR)
        self.assertTrue(receipt["low_disk"])
        self.assertTrue(receipt["cleanup"]["verified_absent"])
        self.assertTrue(receipt["cleanup"]["leader_reaped"])

    def test_disk_sampler_error_interrupts_aj5_and_rejects_acceptance(self):
        binary = self.root / "tiny-sampler"
        binary.write_text("#!/bin/sh\nsleep 5\n")
        binary.chmod(0o755)
        (self.root / "corpus/css_tokenizer").mkdir(parents=True, exist_ok=True)
        (self.root / "artifacts").mkdir()
        with mock.patch.object(qualify, "free_bytes", side_effect=[
                qualify.INITIAL_FREE, OSError("fixture statvfs failure")]):
            receipt, artifact = qualify.run(self.root, {"binary": str(binary), "tools": self.tools},
                                            "css_tokenizer", 1873819023, qualify._SUPERVISOR)
        self.assertIn("fixture statvfs failure", receipt["disk_monitor_failure"])
        self.assertTrue(receipt["cleanup"]["verified_absent"])
        with self.assertRaisesRegex(qualify.QualificationFailure, "disk monitoring"):
            qualify.validate_run(self.root, {"binary": str(binary)}, "css_tokenizer",
                                 receipt, artifact)

    def test_supervisor_exception_preserves_uncertain_ownership_and_disarms_monitor(self):
        binary = self.root / "tiny-exception"
        binary.write_text("#!/bin/sh\nexit 0\n")
        binary.chmod(0o755)
        (self.root / "corpus/css_tokenizer").mkdir(parents=True, exist_ok=True)
        (self.root / "artifacts").mkdir()
        (self.root / ".css-instrumented-owned").write_text(qualify.SCHEMA + "\n")
        def broken(*_args, **_kwargs):
            raise RuntimeError("fixture supervisor exception")
        with mock.patch.object(qualify, "free_bytes", return_value=qualify.INITIAL_FREE):
            with self.assertRaisesRegex(qualify.QualificationFailure, "supervisor raised"):
                qualify.run(self.root, {"binary": str(binary), "tools": self.tools},
                            "css_tokenizer", 1873819023, {"supervise": broken})
        self.assertFalse(any(thread.name == "css-fuzz-disk-monitor" and thread.is_alive()
                             for thread in threading.enumerate()))
        with self.assertRaisesRegex(qualify.QualificationFailure, "absence uncertain"):
            qualify.cleanup_owned(self.root, {}, require_complete=False)
        self.assertTrue(binary.exists())


class AcceptanceTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="css-instrumented-acceptance-")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        (self.root / ".css-instrumented-owned").write_text(qualify.SCHEMA + "\n")
        for name in ("corpus/css_tokenizer", "regressions/css_tokenizer", "artifacts",
                     "source/fuzz/corpus/css_tokenizer"):
            (self.root / name).mkdir(parents=True)
        for name, (_, digest) in qualify.INPUTS["css_tokenizer"][1].items():
            source = ROOT / "fuzz/corpus/css_tokenizer" / name
            self.assertEqual(hashlib.sha256(source.read_bytes()).hexdigest(), digest)
            shutil.copyfile(source, self.root / "corpus/css_tokenizer" / name)
            shutil.copyfile(source, self.root / "source/fuzz/corpus/css_tokenizer" / name)
        release = self.root / "release"
        (release / "deps").mkdir(parents=True)
        self.binary = release / "css_tokenizer"
        self.binary.write_bytes(b"fixture binary")
        self.binary.chmod(0o755)
        compiled = release / "deps/css_tokenizer-deadbeef"
        compiled.write_bytes(self.binary.read_bytes())
        compiled.chmod(0o755)
        self.rlib = release / "deps/libcss-fixture.rlib"
        self.rlib.write_bytes(b"fixture CSS artifact")
        self.built = {
            "target": "css_tokenizer",
            "binary": str(self.binary), "sha256": qualify.sha256(self.binary),
            "css_rlib": str(self.rlib), "css_rlib_sha256": qualify.sha256(self.rlib),
            "tools": {"rustc": sys.executable, "nm": sys.executable, "readelf": sys.executable,
                      "cargo": sys.executable, "rustup_home": str(self.root / "host-rustup"),
                      "hashes": {"rustc": qualify.sha256(Path(sys.executable))}},
        }
        self.output = ("INFO: Loaded 1 modules (17 inline 8-bit counters)\n"
                       "INFO: Loaded 1 PC tables (17 PCs)\n"
                       "#1 INITED cov: 3 ft: 4 rss: 32Mb\n"
                       "#128 DONE cov: 3 ft: 4 rss: 32Mb\nDone 128 runs in 0 second(s)\n")
        self.receipt = {
            "exit": 0, "failure": None, "low_disk": False,
            "seconds": 1.0,
            "disk_samples": [{"free_bytes": qualify.INITIAL_FREE}],
            "cleanup": {"leader_reaped": True, "verified_absent": True, "failure": None},
            "stdout": "", "stderr": self.output,
            "input_before_run": qualify.verify_run_inputs(self.root, "css_tokenizer"),
        }

    def accept(self, receipt=None, artifact=None):
        return qualify.validate_run(self.root, self.built, "css_tokenizer",
                                    self.receipt if receipt is None else receipt,
                                    self.root / "artifacts/failure" if artifact is None else artifact)

    def test_complete_runtime_witness_accepts_exact_128_without_growth_threshold(self):
        self.assertEqual(self.accept()["executions"], 128)

    def test_missing_wrong_and_truncated_coverage_or_execution_reject(self):
        for mutation in ("Loaded 0 modules", "Loaded 0 PC tables", "Done 127 runs",
                         "#127 DONE", "cov: 0", "no instrumentation",
                         "ERROR: AddressSanitizer", "ERROR: LeakSanitizer",
                         "runtime error: signed integer overflow",
                         "WARNING: no interesting inputs were found so far. Is the code instrumented for coverage?"):
            with self.subTest(mutation=mutation):
                receipt = copy.deepcopy(self.receipt)
                receipt["stderr"] = self.output.replace(
                    "Loaded 1 modules" if mutation == "Loaded 0 modules" else
                    "Loaded 1 PC tables" if mutation == "Loaded 0 PC tables" else
                    "Done 128 runs" if mutation == "Done 127 runs" else
                    "#128 DONE" if mutation == "#127 DONE" else
                    "cov: 3" if mutation == "cov: 0" else "INFO:", mutation, 1)
                if mutation == "cov: 0":
                    receipt["stderr"] = receipt["stderr"].replace("cov: 3", "cov: 0")
                with self.assertRaises(qualify.QualificationFailure):
                    self.accept(receipt)
        for contradiction in ("#64 DONE cov: 3 ft: 4\n",
                              "Done 64 runs in 0 second(s)\n",
                              "#129 NEW cov: 3 ft: 4\n",
                              "#64 NEW cov: 3 ft: 4\n"):
            with self.subTest(contradiction=contradiction):
                receipt = copy.deepcopy(self.receipt)
                receipt["stderr"] += contradiction
                with self.assertRaises(qualify.QualificationFailure):
                    self.accept(receipt)

    def test_source_input_binary_crash_and_uncertain_cleanup_reject(self):
        for fault in ("binary", "input", "artifact", "cleanup", "low-disk"):
            with self.subTest(fault=fault):
                receipt = copy.deepcopy(self.receipt)
                artifact = self.root / "artifacts/failure"
                if fault == "binary":
                    self.binary.write_bytes(b"changed")
                elif fault == "input":
                    (self.root / "corpus/css_tokenizer/empty").write_bytes(b"changed")
                elif fault == "artifact":
                    artifact.write_bytes(b"reproducer")
                elif fault == "cleanup":
                    receipt["cleanup"]["verified_absent"] = False
                else:
                    receipt["low_disk"] = True
                with self.assertRaises(qualify.QualificationFailure):
                    self.accept(receipt, artifact)
                self.binary.write_bytes(b"fixture binary")
                shutil.copyfile(ROOT / "fuzz/corpus/css_tokenizer/empty",
                                self.root / "corpus/css_tokenizer/empty")
                artifact.unlink(missing_ok=True)

    def test_pinned_seed_symlink_with_matching_bytes_rejects_after_execution(self):
        seed = self.root / "corpus/css_tokenizer/empty"
        peer = self.root / "same-bytes"
        peer.write_bytes(seed.read_bytes())
        seed.unlink()
        seed.symlink_to(peer)
        self.assertEqual(qualify.sha256(seed), qualify.INPUTS["css_tokenizer"][1]["empty"][1])
        with self.assertRaisesRegex(qualify.QualificationFailure, "copied seed changed"):
            self.accept()

    def test_compiler_and_binary_witness_requires_real_flags_and_linkage(self):
        css = str(self.rlib)
        flags = (" -Zsanitizer=address -Cpasses=sancov-module "
                 "-Cllvm-args=-sanitizer-coverage-level=4 "
                 "-Cllvm-args=-sanitizer-coverage-inline-8bit-counters "
                 "-Cllvm-args=-sanitizer-coverage-pc-table -Cdebug-assertions ")
        deps = str(self.binary.parent / "deps")
        self.built.update(compiler_log=(
            f"Running `{sys.executable} --crate-name css --edition=2021 {self.root}/source/crates/css/src/lib.rs --crate-type lib --out-dir {deps} {flags} -Cextra-filename=-fixture`\n"
            f"Running `{sys.executable} --crate-name css_tokenizer --edition=2021 fuzz_targets/css_tokenizer.rs --out-dir {deps} --extern css={css} {flags} -Cextra-filename=-deadbeef`\n"))
        symbols = ("00000001 T __asan_init\n00000002 T __sanitizer_cov_8bit_counters_init\n"
                   "00000003 T __sanitizer_cov_pcs_init\n")
        sections = "[ 1] __sancov_cntrs PROGBITS\n[ 2] __sancov_pcs PROGBITS"
        def fake_command(argv, *_args):
            return {"argv": argv, "exit": 0, "failure": None,
                    "cleanup": {"leader_reaped": True, "verified_absent": True},
                    "stdout": symbols if "--defined-only" in argv else sections}
        with mock.patch.object(qualify, "run_command", side_effect=fake_command):
            witness = qualify.check_binary(self.root, self.built, None, {"commands": []})
            self.assertEqual(witness["css_rlib_sha256"], self.built["css_rlib_sha256"])
            self.assertEqual(witness["target_source_context"], {
                "cwd": str(self.root / "source/fuzz"),
                "source_arg": "fuzz_targets/css_tokenizer.rs",
                "output": str(self.binary.parent / "deps/css_tokenizer-deadbeef")})
            for damaged in (self.built["compiler_log"].replace("-Zsanitizer=address", ""),
                            self.built["compiler_log"].replace("-Cpasses=sancov-module", ""),
                            self.built["compiler_log"].replace(sys.executable, "/wrong/rustc"),
                            self.built["compiler_log"].replace(css, "/wrong/libcss.rlib"),
                            self.built["compiler_log"].replace("-Cextra-filename=-fixture", "-Cextra-filename=-wrong"),
                            self.built["compiler_log"] + "Running `" + sys.executable + " --crate-name css_tokenizer`\n",
                            self.built["compiler_log"].replace("-Zsanitizer=address", "-Zsanitizer=thread -Zsanitizer=address"),
                            self.built["compiler_log"].replace("-Cllvm-args=-sanitizer-coverage-pc-table", "-Cllvm-args=-sanitizer-coverage-pc-table -Cllvm-args=-sanitizer-coverage-pc-table=0")):
                with self.subTest(damaged=damaged):
                    built = {**self.built, "compiler_log": damaged}
                    with self.assertRaises(qualify.QualificationFailure):
                        qualify.check_binary(self.root, built, None, {"commands": []})
            with self.assertRaisesRegex(qualify.QualificationFailure, "source identity"):
                qualify.check_binary(self.root, {**self.built, "compiler_log":
                    self.built["compiler_log"].replace(
                        "fuzz_targets/css_tokenizer.rs", "../wrong/css_tokenizer.rs")},
                    None, {"commands": []})
            reused_log = self.built["compiler_log"].splitlines()[1] + "\n"
            reused = qualify.check_binary(self.root, {**self.built, "compiler_log": reused_log},
                                          {**self.built, "css_rustc": witness["css_rustc"]},
                                          {"commands": []})
            self.assertFalse(reused["css_rebuilt"])
            with mock.patch.object(qualify, "run_command", return_value={
                    **fake_command(["nm"]), "stdout": "__asan_init"}):
                with self.assertRaises(qualify.QualificationFailure):
                    qualify.check_binary(self.root, self.built, None, {"commands": []})
            with mock.patch.object(qualify, "run_command", return_value={
                    **fake_command(["nm"]), "stdout": "                 U __asan_init\n"}):
                with self.assertRaises(qualify.QualificationFailure):
                    qualify.check_binary(self.root, self.built, None, {"commands": []})
            old = {**self.built, "css_rustc": witness["css_rustc"]}
            self.rlib.write_bytes(b"drift")
            with self.assertRaises(qualify.QualificationFailure):
                qualify.check_binary(self.root, self.built, old, {"commands": []})

    def test_approved_seeds_limits_and_input_hashes_are_fixed(self):
        self.assertEqual({name: seed for name, (seed, _) in qualify.INPUTS.items()},
                         {"css_tokenizer": 1873819023, "css_parser": 2718281828,
                          "css_cascade": 1873819023})
        self.assertEqual(sum(len(rows) for _, rows in qualify.INPUTS.values()), 13)
        self.assertEqual((qualify.INITIAL_FREE, qualify.OPERATIONAL_FREE),
                         (8 * 1024**3, 5 * 1024**3))
        self.assertEqual(qualify.PROCESS_SECONDS, 90)
        for target, (_, rows) in qualify.INPUTS.items():
            self.assertLess(len(rows), 128)
            for name, (size, digest) in rows.items():
                path = ROOT / "fuzz/corpus" / target / name
                self.assertEqual((path.stat().st_size, qualify.sha256(path)), (size, digest))

    def test_generated_corpus_receipt_carries_size_and_hash(self):
        generated = self.root / "corpus/css_tokenizer/new-unit"
        generated.write_bytes(b"new corpus entry")
        receipt = self.accept()["generated_corpus"]
        self.assertEqual(receipt, [{"name": "new-unit", "bytes": 16,
                                    "sha256": qualify.sha256(generated)}])


class ExecutionInputAdmissionTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="css-instrumented-input-admission-")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        (self.root / ".css-instrumented-owned").write_text(qualify.SCHEMA + "\n")
        for name in ("tmp", "artifacts", "corpus/css_parser", "regressions/css_parser",
                     "source/fuzz/corpus/css_parser", "source/fuzz/regressions/css_parser"):
            (self.root / name).mkdir(parents=True)
        for name in qualify.INPUTS["css_parser"][1]:
            source = ROOT / "fuzz/corpus/css_parser" / name
            shutil.copyfile(source, self.root / "corpus/css_parser" / name)
            shutil.copyfile(source, self.root / "source/fuzz/corpus/css_parser" / name)
        for name in qualify.REGRESSION_INPUTS["css_parser"]:
            source = ROOT / "fuzz/regressions/css_parser" / name
            shutil.copyfile(source, self.root / "regressions/css_parser" / name)
            shutil.copyfile(source, self.root / "source/fuzz/regressions/css_parser" / name)
        self.binary = self.root / "css_parser"
        self.binary.write_bytes(b"fixture binary")
        self.rlib = self.root / "libcss.rlib"
        self.rlib.write_bytes(b"fixture CSS")
        self.built = {"binary": str(self.binary), "sha256": qualify.sha256(self.binary),
                      "css_rlib": str(self.rlib), "css_rlib_sha256": qualify.sha256(self.rlib),
                      "tools": {"cargo": sys.executable, "rustc": sys.executable,
                                "rustup_home": str(self.root / "host-rustup")}}
        self.output = ("INFO: Loaded 1 modules (17 inline 8-bit counters)\n"
                       "INFO: Loaded 1 PC tables (17 PCs)\n"
                       "#1 INITED cov: 3 ft: 4 rss: 32Mb\n"
                       "#128 DONE cov: 3 ft: 4 rss: 32Mb\nDone 128 runs in 0 second(s)\n")

    def exercise(self, mutation=None):
        def supervise(argv, **_kwargs):
            if mutation is not None:
                mutation()
            return {"argv": argv, "exit": 0, "failure": None, "seconds": 0.1,
                    "cleanup": {"leader_reaped": True, "verified_absent": True, "failure": None},
                    "stdout": "", "stderr": self.output}
        supervisor = mock.Mock(side_effect=supervise)
        with mock.patch.object(qualify, "free_bytes", return_value=qualify.INITIAL_FREE):
            receipt, artifact = qualify.run(self.root, self.built, "css_parser", 2718281828,
                                            {"supervise": supervisor})
        return supervisor, receipt, artifact

    def reject_before_supervisor(self, expected):
        supervisor = mock.Mock()
        with mock.patch.object(qualify, "free_bytes", return_value=qualify.INITIAL_FREE):
            with self.assertRaisesRegex(qualify.QualificationFailure, expected):
                qualify.run(self.root, self.built, "css_parser", 2718281828,
                            {"supervise": supervisor})
        supervisor.assert_not_called()

    def test_exact_parser_inventory_and_order_accept(self):
        supervisor, receipt, artifact = self.exercise()
        supervisor.assert_called_once()
        before = receipt["input_before_run"]
        self.assertEqual(before["effective_count"], 7)
        self.assertEqual(before["directories"], [str(self.root / "corpus/css_parser"),
                                                  str(self.root / "regressions/css_parser")])
        self.assertEqual(receipt["argv"][1:3], before["directories"])
        accepted = qualify.validate_run(self.root, self.built, "css_parser", receipt, artifact)
        self.assertEqual(accepted["regressions_after_run"], before["regressions"])
        self.assertEqual(accepted["corpus_after_run"], before["corpus"])

    def test_extra_initial_corpus_rejects_before_supervisor(self):
        (self.root / "corpus/css_parser/undeclared").write_bytes(b"extra")
        self.reject_before_supervisor("initial corpus inventory changed")

    def test_missing_initial_corpus_rejects_before_supervisor(self):
        (self.root / "corpus/css_parser" / next(iter(qualify.INPUTS["css_parser"][1]))).unlink()
        self.reject_before_supervisor("initial corpus inventory changed")

    def test_missing_altered_and_extra_regression_reject_before_supervisor(self):
        for name in qualify.REGRESSION_INPUTS["css_parser"]:
            regression = self.root / "regressions/css_parser" / name
            source = ROOT / "fuzz/regressions/css_parser" / name
            with self.subTest(name=name):
                regression.unlink()
                self.reject_before_supervisor("copied regression inventory changed")
                shutil.copyfile(source, regression)
                regression.write_bytes(b"changed")
                self.reject_before_supervisor("copied regression changed")
                shutil.copyfile(source, regression)
                renamed = regression.with_name(name + "-renamed")
                regression.rename(renamed)
                self.reject_before_supervisor("copied regression inventory changed")
                renamed.rename(regression)
        (self.root / "regressions/css_parser/extra").write_bytes(b"extra")
        self.reject_before_supervisor("copied regression inventory changed")

    def test_symlinked_directory_and_files_reject_before_supervisor(self):
        regression_dir = self.root / "regressions/css_parser"
        external = self.root / "external-regressions"
        regression_dir.rename(external)
        regression_dir.symlink_to(external, target_is_directory=True)
        self.reject_before_supervisor("not a real directory")
        regression_dir.unlink()
        external.rename(regression_dir)
        corpus = self.root / "corpus/css_parser"
        external_corpus = self.root / "external-corpus"
        corpus.rename(external_corpus)
        corpus.symlink_to(external_corpus, target_is_directory=True)
        self.reject_before_supervisor("not a real directory")
        corpus.unlink()
        external_corpus.rename(corpus)
        copied = regression_dir / "unterminated-function-brace-eof"
        peer = self.root / "same-regression-bytes"
        peer.write_bytes(copied.read_bytes())
        copied.unlink()
        copied.symlink_to(peer)
        self.reject_before_supervisor("copied regression changed")
        copied.unlink()
        shutil.copyfile(peer, copied)
        seed = corpus / next(iter(qualify.INPUTS["css_parser"][1]))
        peer.write_bytes(seed.read_bytes())
        seed.unlink()
        seed.symlink_to(peer)
        self.reject_before_supervisor("copied seed changed")
        seed.unlink()
        seed.mkdir()
        self.reject_before_supervisor("copied seed changed")

    def test_symlinked_input_parent_rejects_before_supervisor(self):
        parent = self.root / "regressions"
        external = self.root / "external-regression-parent"
        parent.rename(external)
        parent.symlink_to(external, target_is_directory=True)
        self.reject_before_supervisor("not a real directory")

    def test_generated_during_execution_accepts_and_post_run_mutation_rejects(self):
        generated = self.root / "corpus/css_parser/generated"
        _, receipt, artifact = self.exercise(lambda: generated.write_bytes(b"new input"))
        accepted = qualify.validate_run(self.root, self.built, "css_parser", receipt, artifact)
        self.assertEqual(accepted["generated_corpus"], [{"name": "generated", "bytes": 9,
                                                          "sha256": qualify.sha256(generated)}])
        self.assertEqual(receipt["input_before_run"]["generated_corpus"], [])
        regression = self.root / "regressions/css_parser/unterminated-function-brace-eof"
        regression.write_bytes(b"changed")
        with self.assertRaises(qualify.QualificationFailure):
            qualify.validate_run(self.root, self.built, "css_parser", receipt, artifact)

    def test_original_corpus_mutation_after_execution_rejects(self):
        seed = self.root / "corpus/css_parser" / next(iter(qualify.INPUTS["css_parser"][1]))
        _, receipt, artifact = self.exercise(lambda: seed.write_bytes(b"changed"))
        with self.assertRaisesRegex(qualify.QualificationFailure, "copied seed changed"):
            qualify.validate_run(self.root, self.built, "css_parser", receipt, artifact)

    def test_replaced_real_input_directory_after_execution_rejects(self):
        directory = self.root / "regressions/css_parser"
        def replace():
            old = self.root / "old-regressions"
            directory.rename(old)
            directory.mkdir()
            for path in old.iterdir():
                shutil.copyfile(path, directory / path.name)
        _, receipt, artifact = self.exercise(replace)
        with self.assertRaisesRegex(qualify.QualificationFailure, "directory identity changed"):
            qualify.validate_run(self.root, self.built, "css_parser", receipt, artifact)


class GuardAdmissionTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temporary = tempfile.TemporaryDirectory(prefix="css-guard-admission-")
        cls.addClassCleanup(cls.temporary.cleanup)
        cls.root = Path(cls.temporary.name)
        cls.candidate = cls.root / "candidate"
        cls.env = dict(os.environ, GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
                       GIT_AUTHOR_NAME="Fixture", GIT_AUTHOR_EMAIL="fixture@example.invalid",
                       GIT_COMMITTER_NAME="Fixture", GIT_COMMITTER_EMAIL="fixture@example.invalid",
                       PYTHONDONTWRITEBYTECODE="1")
        cls.command(cls.root, "clone", "--no-local", str(ROOT), str(cls.candidate))
        for relative in guard.COMMITTED_INPUTS:
            path = cls.candidate / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / relative, path)
        shutil.rmtree(cls.candidate / guard.COMMITTED_TESTS)
        shutil.copytree(ROOT / guard.COMMITTED_TESTS, cls.candidate / guard.COMMITTED_TESTS)
        regressions = ["fuzz/regressions/css_parser/" + name
                       for name in qualify.REGRESSION_INPUTS["css_parser"]]
        for regression in regressions:
            (cls.candidate / regression).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / regression, cls.candidate / regression)
        cls.command(cls.candidate, "add", "-A", "--", *guard.COMMITTED_INPUTS,
                    guard.COMMITTED_TESTS, *regressions)
        cls.command(cls.candidate, "commit", "--allow-empty", "-m", "Disposable CSS qualification fixture")
        assert cls.command(cls.candidate, "rev-parse", "HEAD^"), "fixture parent missing"
        assert cls.command(cls.candidate, "rev-parse", "HEAD^{tree}"), "fixture tree missing"
        for regression in regressions:
            assert cls.command(cls.candidate, "rev-parse", "HEAD:" + regression) == \
                subprocess.check_output(["git", "hash-object", str(ROOT / regression)], text=True).strip()

    @classmethod
    def command(cls, cwd, *args):
        result = subprocess.run(["git", "-C", str(cwd), *args], env=cls.env,
                                capture_output=True, text=True, timeout=120)
        if result.returncode:
            raise AssertionError((args, result.returncode, result.stderr[-1000:]))
        return result.stdout.strip()

    def setUp(self):
        self.case = Path(tempfile.mkdtemp(dir=self.root))
        self.repo = self.case / "host"
        self.command(self.case, "clone", "--shared", "--no-checkout", str(self.candidate), str(self.repo))
        self.command(self.repo, "checkout", "--detach", "HEAD")
        self.helper = self.repo / "tools/ci/css_instrumented_fuzz.py"

    def hosted_environment(self):
        head = self.command(self.repo, "rev-parse", "HEAD")
        return {"GITHUB_REPOSITORY": qualify.REPOSITORY, "GITHUB_EVENT_NAME": "push",
                "GITHUB_SHA": head, "GITHUB_WORKFLOW_REF": qualify.REPOSITORY + "/" +
                qualify.WORKFLOW + "@refs/heads/master", "GITHUB_WORKFLOW_SHA": head,
                "GITHUB_RUN_ID": "123", "GITHUB_RUN_ATTEMPT": "1",
                "RUNNER_OS": "Linux", "RUNNER_ARCH": "X64", "ImageOS": "ubuntu24",
                "ImageVersion": "fixture", "RUNNER_TEMP": str(self.case)}

    def preflight(self, environment=None):
        with mock.patch.object(qualify.sys, "platform", "linux"), \
                mock.patch.object(qualify.os, "uname", return_value=type(
                    "Uname", (), {"machine": "x86_64", "sysname": "Linux",
                                  "release": "fixture"})()):
            return qualify.preflight(self.repo, self.hosted_environment()
                                     if environment is None else environment)

    def test_declared_committed_helper_and_new_test_are_admitted(self):
        self.assertIn("tools/ci/css_instrumented_fuzz.py", guard.COMMITTED_INPUTS)
        guard.check_repo(self.repo)
        self.assertEqual(self.command(self.repo, "show", "HEAD:tools/ci/css_instrumented_fuzz.py"),
                         self.helper.read_text().strip())
        tests = guard.git_entries(self.repo, "HEAD", guard.COMMITTED_TESTS)
        self.assertIn("test_css_instrumented_fuzz.py", tests)

    def test_modified_staged_missing_and_untracked_helper_reject(self):
        original = self.helper.read_bytes()
        self.helper.write_bytes(original + b"\n# altered\n")
        with self.assertRaisesRegex(ValueError, "uncommitted qualification input"):
            guard.check_python_inputs(self.repo)
        self.command(self.repo, "add", "tools/ci/css_instrumented_fuzz.py")
        self.helper.write_bytes(original)
        with self.assertRaisesRegex(ValueError, "staged qualification input"):
            guard.check_python_inputs(self.repo)
        self.command(self.repo, "reset", "--", "tools/ci/css_instrumented_fuzz.py")
        self.helper.unlink()
        with self.assertRaises(OSError):
            guard.check_python_inputs(self.repo)
        self.helper.write_bytes(original)
        self.command(self.repo, "rm", "--cached", "tools/ci/css_instrumented_fuzz.py")
        with self.assertRaisesRegex(ValueError, "untracked qualification"):
            guard.check_python_inputs(self.repo)

    def test_unrelated_undeclared_helper_and_symlink_reject(self):
        extra = self.repo / "tools/ci/unqualified_sibling.py"
        extra.write_text("# undeclared")
        with self.assertRaisesRegex(ValueError, "Unqualified Python helper"):
            guard.check_python_inputs(self.repo)
        extra.unlink()
        self.helper.unlink()
        self.helper.symlink_to(self.case / "outside")
        with self.assertRaisesRegex(ValueError, "Nonregular Python tooling"):
            guard.check_python_inputs(self.repo)

    def test_committed_extra_regression_rejected_by_source_inventory(self):
        extra = self.repo / "fuzz/regressions/css_parser/undeclared"
        extra.write_bytes(b"not an approved regression")
        self.command(self.repo, "add", "--", "fuzz/regressions/css_parser/undeclared")
        self.command(self.repo, "commit", "-m", "Disposable unexpected regression")
        self.assertEqual(self.command(self.repo, "status", "--porcelain"), "")
        with self.assertRaisesRegex(qualify.QualificationFailure, "regression inventory changed"):
            qualify.source_snapshot(self.repo)

    def test_preflight_binds_source_workflow_inputs_and_tool_environment(self):
        identity = self.preflight()
        self.assertEqual(identity["sha"], self.hosted_environment()["GITHUB_SHA"])
        self.assertEqual(identity["locks"], qualify.LOCK_SHA256)
        # The approved base predates this workflow, even when the disposable
        # fixture commit has the same tree as its already-published parent.
        old_workflow = "371c6c14063f6d4ccb12537632708f6c10dd4d29"
        self.assertNotEqual(self.command(self.repo, "rev-parse", old_workflow + ":" + qualify.WORKFLOW),
                            self.command(self.repo, "rev-parse", "HEAD:" + qualify.WORKFLOW))
        for change in ({"GITHUB_WORKFLOW_REF": qualify.REPOSITORY + "/" + qualify.WORKFLOW},
                       {"GITHUB_WORKFLOW_SHA": old_workflow},
                       {"ASAN_OPTIONS": "detect_leaks=0"}, {"RUSTFLAGS": "-Copt-level=0"},
                       {"CUSTOM_LIBFUZZER_PATH": "/wrong/runtime"},
                       {"CUSTOM_LIBFUZZER_STD_CXX": "-stdlib=wrong"},
                       {"RUSTUP_DIST_SERVER": "https://wrong.example"},
                       {"CXX": "/wrong/compiler"},
                       {"CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS": "-Cpanic=abort"}):
            with self.subTest(change=change):
                with self.assertRaises(qualify.QualificationFailure):
                    self.preflight({**self.hosted_environment(), **change})
        source = self.repo / "README.md"
        original = source.read_bytes()
        source.write_bytes(original + b"\nsource drift\n")
        with self.assertRaises(qualify.QualificationFailure):
            self.preflight()

    def assert_unapproved_committed_lock_rejected(self, name):
        self.assertEqual(self.preflight()["locks"], qualify.LOCK_SHA256)
        path = self.repo / name
        path.write_bytes(path.read_bytes() + b"\n# Unapproved lockfile bytes\n")
        self.command(self.repo, "add", "--", name)
        self.command(self.repo, "commit", "-m", "Disposable unapproved lockfile")
        self.assertEqual(self.command(self.repo, "status", "--porcelain"), "")
        with self.assertRaisesRegex(qualify.QualificationFailure,
                                    "^approved lockfile identity changed$") as caught:
            self.preflight()
        self.assertEqual(caught.exception.category, "dependency")

    def test_preflight_rejects_unapproved_committed_workspace_lock(self):
        self.assert_unapproved_committed_lock_rejected("Cargo.lock")

    def test_preflight_rejects_unapproved_committed_fuzz_lock(self):
        self.assert_unapproved_committed_lock_rejected("fuzz/Cargo.lock")

    def test_pinned_parser_regression_is_separate_and_copied_exactly(self):
        expected = qualify.REGRESSION_INPUTS["css_parser"]
        self.assertEqual({name: size for name, (size, _) in expected.items()},
                         {"discarded-rule-declaration-count": 45,
                          "unterminated-function-brace-eof": 54})
        for regression, (_, digest) in expected.items():
            self.assertEqual(qualify.sha256(ROOT / "fuzz/regressions/css_parser" / regression), digest)
        identity = self.preflight()
        self.assertEqual(identity["regression_inputs"]["css_parser"],
                         {name: digest for name, (_, digest) in expected.items()})
        operation = self.case / "regression-owned"
        operation.mkdir()
        (operation / ".css-instrumented-owned").write_text(qualify.SCHEMA + "\n")
        (operation / "evidence").mkdir()
        qualify._SUPERVISOR = qualify._load_supervisor(ROOT / "tools/perf/aj5_diagnostics_probe.py")
        with mock.patch.object(qualify, "free_bytes", return_value=qualify.INITIAL_FREE):
            qualify.prepare(self.repo, operation)
        inventory = qualify.copy_inputs(operation)
        self.assertEqual([inventory[name]["effective_count"] for name in qualify.INPUTS], [5, 7, 3])
        for regression, (_, digest) in expected.items():
            copied = operation / "regressions/css_parser" / regression
            self.assertEqual(copied.read_bytes(),
                             (self.repo / "fuzz/regressions/css_parser" / regression).read_bytes())
            self.assertEqual(qualify.sha256(copied), digest)
        binary = operation / "tools/fixture-binary"
        binary.write_bytes(b"fixture")
        rlib = operation / "tools/fixture-css.rlib"
        rlib.write_bytes(b"fixture css")
        built = {"binary": str(binary), "sha256": qualify.sha256(binary),
                 "css_rlib": str(rlib), "css_rlib_sha256": qualify.sha256(rlib)}
        receipt = {"exit": 0, "failure": None, "seconds": 1,
                   "input_before_run": qualify.verify_run_inputs(operation, "css_parser"),
                   "cleanup": {"leader_reaped": True, "verified_absent": True, "failure": None},
                   "disk_samples": [{"free_bytes": qualify.INITIAL_FREE}],
                   "stdout": "", "stderr": ("INFO: Loaded 1 modules (17 inline 8-bit counters)\n"
                                            "INFO: Loaded 1 PC tables (17 PCs)\n"
                                            "#1 INITED cov: 3 ft: 4 rss: 32Mb\n"
                                            "#128 DONE cov: 3 ft: 4 rss: 32Mb\nDone 128 runs in 0 second(s)\n")}
        for regression in expected:
            copied = operation / "regressions/css_parser" / regression
            original = copied.read_bytes()
            copied.write_bytes(b"changed")
            with self.assertRaisesRegex(qualify.QualificationFailure, "regression changed"):
                qualify.validate_run(operation, built, "css_parser", receipt,
                                     operation / "artifacts/css_parser-failure")
            copied.write_bytes(original)
        receipts = qualify.cleanup_owned(operation, {})
        self.assertTrue(all(row["verified_absent"] for row in receipts))
        for regression in expected:
            altered = self.repo / "fuzz/regressions/css_parser" / regression
            original = altered.read_bytes()
            altered.write_bytes(b"changed")
            with self.assertRaises(qualify.QualificationFailure):
                self.preflight()
            altered.unlink()
            altered.symlink_to(self.case / "outside")
            with self.assertRaises(qualify.QualificationFailure):
                self.preflight()
            altered.unlink()
            altered.write_bytes(original)

    def test_export_manifest_detects_any_source_drift_and_cleanup_retains_evidence(self):
        self.preflight()
        operation = self.case / "owned"
        operation.mkdir()
        (operation / ".css-instrumented-owned").write_text(qualify.SCHEMA + "\n")
        (operation / "evidence").mkdir()
        qualify._SUPERVISOR = qualify._load_supervisor(ROOT / "tools/perf/aj5_diagnostics_probe.py")
        with mock.patch.object(qualify, "free_bytes", return_value=qualify.INITIAL_FREE):
            exported = qualify.prepare(self.repo, operation)
        self.assertEqual(len(exported["manifest"]),
                         len(guard.git_entries(self.repo, "HEAD", "")))
        qualify.verify_export(operation / "source", exported["manifest"])
        path = operation / "source/README.md"
        path.write_bytes(b"substituted before inventory")
        with self.assertRaises(qualify.QualificationFailure):
            qualify.export_manifest(operation / "source", self.repo)
        path.write_bytes((self.repo / "README.md").read_bytes())
        directory_link = operation / "source/extra-directory-link"
        directory_link.symlink_to("tools", target_is_directory=True)
        with self.assertRaises(qualify.QualificationFailure):
            qualify.verify_export(operation / "source", exported["manifest"])
        directory_link.unlink()
        path.write_bytes(path.read_bytes() + b"\ndrift\n")
        with self.assertRaises(qualify.QualificationFailure):
            qualify.verify_export(operation / "source", exported["manifest"])
        evidence = {}
        receipts = qualify.cleanup_owned(operation, evidence)
        self.assertTrue(all(row["verified_absent"] for row in receipts))
        self.assertTrue((operation / "evidence").is_dir())

    def test_main_records_pass_only_after_source_and_owned_cleanup(self):
        operation = self.case / "campaign"
        executable_hash = qualify.sha256(Path(sys.executable))
        host_cargo = self.case / "host-cargo"
        rustup = host_cargo / "bin/rustup"
        rustup.parent.mkdir(parents=True)
        rustup.write_bytes(b"hosted rustup fixture")
        rustup.chmod(0o755)
        tool_names = ("cargo", "rustc", "clang", "clang++", "rustup", "nm",
                      "readelf", "cargo_fuzz")
        fake_tools = {"cargo": sys.executable, "rustc": sys.executable,
                      "clang": sys.executable, "clang++": sys.executable,
                      "rustup": str(rustup), "nm": sys.executable,
                      "readelf": sys.executable, "rustup_home": str(self.case / "host-rustup"),
                      "host_cargo_home": str(host_cargo),
                      "versions": {name: "fixture " + name for name in
                                   ("rustc", "cargo", "rustup", "components", "target",
                                    "clang", "clang++", "nm", "readelf")},
                      "cargo_fuzz": sys.executable,
                      "hashes": {name: (qualify.sha256(rustup) if name == "rustup"
                                        else executable_hash) for name in tool_names}}
        fake_tools["versions"].update({
            "rustc": "rustc 1.94.0-nightly (ba2142a19 2025-12-07)\n"
                     "host: x86_64-unknown-linux-gnu\nLLVM version: 21.1.0\n",
            "components": "\n".join(name + "-" + qualify.TARGET_TRIPLE
                                      for name in qualify.COMPONENT_XZ),
            "target": qualify.TARGET_TRIPLE})
        flags = ["-Zsanitizer=address", "-Cpasses=sancov-module",
                 "-Cllvm-args=-sanitizer-coverage-level=4",
                 "-Cllvm-args=-sanitizer-coverage-inline-8bit-counters",
                 "-Cllvm-args=-sanitizer-coverage-pc-table", "-Cdebug-assertions"]
        deps = operation / "target" / qualify.TARGET_TRIPLE / "release/deps"
        css_rlib = deps / "libcss-fixture.rlib"
        css_args = [sys.executable, "--crate-name", "css", "--edition=2021",
                    str(operation / "source/crates/css/src/lib.rs"), "--crate-type", "lib",
                    "--out-dir", str(deps), *flags, "-Cextra-filename=-fixture"]
        def target_args(target):
            return [sys.executable, "--crate-name", target, "--edition=2021",
                    "fuzz_targets/" + target + ".rs", "--out-dir", str(deps),
                    "--extern", "css=" + str(css_rlib), *flags,
                    "-Cextra-filename=-fixture"]
        def compiler_log(target):
            commands = ([css_args] if target == "css_tokenizer" else []) + [target_args(target)]
            return "".join("Running `" + shlex.join(args) + "`\n" for args in commands)
        def fake_build(_root, _tools, target, _evidence):
            return {"target": target,
                    "binary": str(operation / "target" / qualify.TARGET_TRIPLE / "release" / target),
                    "sha256": "a" * 64,
                    "css_rlib": str(css_rlib), "css_rlib_sha256": "b" * 64,
                    "compiler_log": compiler_log(target)}
        def fake_run(_root, _built, target, _seed, _supervisor):
            admission = qualify.verify_run_inputs(operation, target)
            output = ("INFO: Loaded 1 modules (17 inline 8-bit counters)\n"
                      "INFO: Loaded 1 PC tables (17 PCs)\n"
                      "#1 INITED cov: 3 ft: 4 rss: 32Mb\n"
                      "#128 DONE cov: 3 ft: 4 rss: 32Mb\nDone 128 runs in 0 second(s)\n")
            return ({"argv": [_built["binary"], str(operation / "corpus" / target),
                              *([str(operation / "regressions" / target)]
                                if qualify.REGRESSION_INPUTS[target] else []),
                              f"-seed={_seed}", "-runs=128", "-timeout=5", "-max_total_time=60",
                              "-rss_limit_mb=2048", "-exact_artifact_path=" +
                              str(operation / "artifacts" / (target + "-failure"))],
                     "stdout": "", "stderr": output,
                     "exit": 0, "failure": None, "seconds": 1.0,
                     "core_dump_soft_limit": 0,
                     "direct_environment": {"CXX": sys.executable, "CC": sys.executable,
                                            "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER": sys.executable,
                                            "CARGO_HOME": str(operation / "cargo-home"),
                                            "CARGO_TARGET_DIR": str(operation / "target"),
                                            "RUSTUP_HOME": fake_tools["rustup_home"]},
                     "working_directory": str(operation / "tmp"),
                     "input_before_run": admission,
                     "disk_samples": [{"free_bytes": qualify.INITIAL_FREE}],
                     "low_disk": False, "disk_monitor_failure": None,
                     "cleanup": {"leader_reaped": True, "verified_absent": True, "failure": None}},
                    operation / "artifacts" / (target + "-failure"))
        symbols = ("00000001 T __asan_init\n"
                   "00000002 T __sanitizer_cov_8bit_counters_init\n"
                   "00000003 T __sanitizer_cov_pcs_init\n")
        sections = "[ 1] __sancov_cntrs PROGBITS\n[ 2] __sancov_pcs PROGBITS"
        def fake_witness(_root, built, _previous, _evidence):
            target = built["target"]
            return {"css_rustc": css_args, "target_rustc": target_args(target),
                    "target_source_context": qualify.prove_compiler_command(
                        target_args(target), operation, target, fake_tools, deps, str(css_rlib)),
                    "css_source_context": qualify.prove_compiler_command(
                        css_args, operation, "css", fake_tools, deps),
                    "compiled_executable": str(deps / (target + "-fixture")),
                    "css_rebuilt": target == "css_tokenizer",
                    "compiler_sha256": fake_tools["hashes"]["rustc"],
                    "compiled_executable_sha256": built["sha256"],
                    "css_rlib": built["css_rlib"],
                    "css_rlib_sha256": built["css_rlib_sha256"],
                    "symbols": symbols, "sections": sections}
        def fake_verify_tools(_root, evidence, _started):
            rows = []
            for index, argv in enumerate(qualify.expected_command_argv(operation, fake_tools)):
                row = {"argv": argv, "exit": 0, "failure": None,
                       "cleanup": {"leader_reaped": True,
                                   "verified_absent": True, "failure": None},
                       "disk_samples": [{"free_bytes": qualify.INITIAL_FREE}]}
                if 2 <= index < 16:
                    row["selected_environment"] = {
                        "CARGO_HOME": str(host_cargo),
                        "RUSTUP_HOME": fake_tools["rustup_home"] if index > 2 else None,
                        "RUSTUP_TOOLCHAIN": None, "RUSTC": None,
                        "PATH_PREFIX": str(rustup.parent)}
                if 16 <= index < 20:
                    env = qualify.controlled_env(operation, fake_tools)
                    env["CARGO_TARGET_DIR"] = str(operation / "tool-build")
                    env["CARGO_NET_OFFLINE"] = "true" if index == 19 else "false"
                    row["selected_environment"] = qualify.private_environment_identity(env)
                if argv[1:3] == ["show", "home"]:
                    row["stdout"] = fake_tools["rustup_home"] + "\n"
                if argv[1:] == ["--version"] and argv[0] == fake_tools["cargo_fuzz"]:
                    row["stdout"] = "cargo-fuzz 0.13.1\n"
                if argv[1:3] == ["fuzz", "build"]:
                    target = argv[3]
                    row["compiler_log_sha256"] = hashlib.sha256(
                        compiler_log(target).encode()).hexdigest()
                    env = qualify.controlled_env(operation, fake_tools)
                    env["CARGO_NET_OFFLINE"] = "true"
                    row["selected_environment"] = qualify.private_environment_identity(env)
                if argv[1:3] == ["-g", "--defined-only"]:
                    row["stdout_sha256"] = hashlib.sha256(symbols.encode()).hexdigest()
                    row["stdout"] = "<retained in instrumentation witness>"
                if argv[1:3] == ["-W", "-S"]:
                    row["stdout_sha256"] = hashlib.sha256(sections.encode()).hexdigest()
                    row["stdout"] = "<retained in instrumentation witness>"
                rows.append(row)
            evidence["commands"] = rows
            return fake_tools
        with mock.patch.object(qualify.sys, "platform", "linux"), \
                mock.patch.object(qualify.os, "uname", return_value=type(
                    "Uname", (), {"machine": "x86_64", "sysname": "Linux",
                                  "release": "fixture"})()), \
                mock.patch.object(qualify, "free_bytes", return_value=qualify.INITIAL_FREE), \
                mock.patch.object(qualify, "verify_tools", side_effect=fake_verify_tools), \
                mock.patch.object(qualify, "install_cargo_fuzz", return_value={
                    "registry_package_sha256": "c" * 64, "packaged_lock_sha256": "d" * 64}), \
                mock.patch.object(qualify, "fetch_locked", return_value={
                    "locks": qualify.LOCK_SHA256, "cargo_fuzz_sha256": fake_tools["hashes"]["cargo_fuzz"],
                    "resolved_nodes": 1, "resolved_packages": 1,
                    "environment": {"CARGO_HOME": str(operation / "cargo-home"),
                                    "CARGO_TARGET_DIR": str(operation / "tool-build"),
                                    "RUSTUP_TOOLCHAIN": qualify.NIGHTLY,
                                    "CARGO_NET_OFFLINE": "true"}}), \
                mock.patch.object(qualify, "build", side_effect=fake_build), \
                mock.patch.object(qualify, "check_binary", side_effect=fake_witness), \
                mock.patch.object(qualify, "run", side_effect=fake_run), \
                mock.patch.object(qualify, "validate_run", side_effect=lambda _root, _built, target, _receipt, _artifact: {
                    "executions": 128, "runtime_feedback": True,
                    "max_reported_rss_mib": 32,
                    "registration": {"counters": ["1", "17"], "pc_tables": ["1", "17"]},
                    "generated_corpus": [],
                    "corpus_after_run": {name: {"bytes": size, "sha256": digest}
                                         for name, (size, digest) in qualify.INPUTS[target][1].items()},
                    "directory_identities_after_run": _receipt["input_before_run"]["directory_identities"],
                    "regressions_after_run": {name: {"bytes": size, "sha256": digest}
                                              for name, (size, digest) in qualify.REGRESSION_INPUTS[target].items()}}):
            result = qualify.main(["--checkout", str(self.repo), "--operation-root",
                                   str(operation)], self.hosted_environment())
        self.assertEqual(result, 0)
        evidence = json.loads((operation / "evidence/qualification.json").read_text())
        self.assertEqual(evidence["state"], "PASS")
        self.assertEqual(set(evidence["targets"]), set(qualify.INPUTS))
        self.assertTrue(all(row["verified_absent"] for row in evidence["cleanup"]))
        self.assertFalse((operation / "source").exists())
        self.assertTrue((operation / "evidence").is_dir())
        environment = self.hosted_environment()
        qualify.validate_pass_evidence(evidence, environment, checkout=self.repo)
        for name in qualify.LOCK_SHA256:
            with self.subTest(unapproved_source_lock=name):
                substituted = copy.deepcopy(evidence)
                for section in ("identity", "source_final", "dependencies"):
                    substituted[section]["locks"][name] = "0" * 64
                with self.assertRaisesRegex(qualify.QualificationFailure,
                                            "^approved source lock/input identities missing$"):
                    qualify.validate_pass_evidence(substituted, environment, checkout=self.repo)
            with self.subTest(unapproved_dependency_lock=name):
                substituted = copy.deepcopy(evidence)
                substituted["dependencies"]["locks"][name] = "0" * 64
                with self.assertRaisesRegex(qualify.QualificationFailure,
                                            "^tool/dependency proof incomplete$"):
                    qualify.validate_pass_evidence(substituted, environment, checkout=self.repo)

    def test_main_overflow_keeps_bounded_terminal_failure_and_complete_reproducer(self):
        operation = self.case / "overflow-campaign"
        def fake_prepare(_checkout, root):
            for name in ("source", "cargo-home", "tools", "tool-build", "target",
                         "corpus", "regressions", "artifacts", "tmp"):
                (root / name).mkdir()
            (root / "artifacts/css_tokenizer-failure").write_bytes(b"full fixture reproducer")
            return {"manifest": []}
        def huge_tool_receipt(_root, evidence, _started):
            evidence["commands"].append({"stdout": "x" * (34 * 1024 * 1024)})
            return {"cargo": sys.executable}
        with mock.patch.object(qualify.sys, "platform", "linux"), \
                mock.patch.object(qualify.os, "uname", return_value=type(
                    "Uname", (), {"machine": "x86_64", "sysname": "Linux",
                                  "release": "fixture"})()), \
                mock.patch.object(qualify, "free_bytes", return_value=qualify.INITIAL_FREE), \
                mock.patch.object(qualify, "prepare", side_effect=fake_prepare), \
                mock.patch.object(qualify, "verify_export"), \
                mock.patch.object(qualify, "verify_tools", side_effect=huge_tool_receipt), \
                mock.patch.object(qualify, "install_cargo_fuzz", side_effect=
                                  qualify.QualificationFailure("dependency", "fixture install failure")), \
                mock.patch.object(qualify, "EVIDENCE_LIMIT",
                                  qualify.FAILURE_INPUT_LIMIT + 2 * 1024 * 1024):
            result = qualify.main(["--checkout", str(self.repo), "--operation-root",
                                   str(operation)], self.hosted_environment())
        self.assertEqual(result, 1)
        manifest = operation / "evidence/qualification.json"
        evidence = json.loads(manifest.read_text())
        self.assertLess(manifest.stat().st_size, 256 * 1024)
        self.assertEqual(evidence["state"], "BLOCKED")
        self.assertTrue(evidence["detailed_manifest_unavailable"])
        self.assertEqual(evidence["primary_failure"]["category"], "dependency")
        self.assertTrue(evidence["secondary_failures"])
        self.assertEqual(evidence["failure_inputs"], [{
            "name": "css_tokenizer-failure", "bytes": len(b"full fixture reproducer"),
            "sha256": hashlib.sha256(b"full fixture reproducer").hexdigest()}])
        self.assertEqual((operation / "evidence/css_tokenizer-failure").read_bytes(),
                         b"full fixture reproducer")
        self.assertFalse((operation / "source").exists())


class EvidenceAndBuildTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="css-evidence-tests-")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        hosted = tempfile.TemporaryDirectory(prefix="host-rustup-fixture-")
        self.addCleanup(hosted.cleanup)
        self.host_rustup = Path(hosted.name)
        (self.root / ".css-instrumented-owned").write_text(qualify.SCHEMA + "\n")
        for name in ("source", "cargo-home", "tools", "tool-build", "target",
                     "corpus", "regressions", "artifacts", "tmp", "evidence"):
            (self.root / name).mkdir()

    def test_hosted_rustup_bootstrap_precedes_private_cargo_home(self):
        hosted = tempfile.TemporaryDirectory(prefix="host-cargo-fixture-")
        self.addCleanup(hosted.cleanup)
        host_cargo = Path(hosted.name).resolve()
        rustup = host_cargo / "bin/rustup"
        rustup.parent.mkdir()
        rustup.write_bytes(b"hosted rustup fixture")
        rustup.chmod(0o755)
        toolchain_bin = self.host_rustup / "toolchains" / (qualify.NIGHTLY + "-" +
                                                          qualify.TARGET_TRIPLE) / "bin"
        toolchain_bin.mkdir(parents=True)
        for name in ("rustc", "cargo"):
            binary = toolchain_bin / name
            binary.write_bytes((name + " fixture").encode())
            binary.chmod(0o755)
        manifest = "".join(
            f'[pkg.{name}.target."{qualify.TARGET_TRIPLE}"]\nxz_hash = "{digest}"\n'
            for name, digest in qualify.COMPONENT_XZ.items()).encode()
        seen = []
        fail_install = [True]

        def fake_run(argv, _cwd, env, _deadline, _limit, _root):
            seen.append((argv, dict(env)))
            output, error, code = "", "", 0
            if argv[0] == "curl":
                Path(argv[-1]).write_bytes(
                    manifest if not argv[-1].endswith(".sha256") else
                    (qualify.MANIFEST_SHA256 + "\n").encode())
            elif argv[0] == str(rustup):
                if argv[1:3] == ["show", "home"]:
                    output = str(self.host_rustup) + "\n"
                elif argv[1:3] == ["toolchain", "install"]:
                    output = "nightly installed\n"
                    if env.get("CARGO_HOME") != str(host_cargo):
                        code, error = 1, "rustup is not installed at private Cargo home"
                    elif fail_install[0]:
                        code, error = 1, "fixture installation exit failure"
                elif argv[1:2] == ["which"]:
                    output = str(toolchain_bin / argv[2]) + "\n"
                elif argv[1:3] == ["component", "list"]:
                    output = "\n".join(name + "-" + qualify.TARGET_TRIPLE
                                       for name in qualify.COMPONENT_XZ)
                elif argv[1:3] == ["target", "list"]:
                    output = qualify.TARGET_TRIPLE
                elif argv[1:] == ["--version"]:
                    output = "rustup fixture"
            elif argv[1:] == ["--version", "--verbose"]:
                output = ("rustc 1.94.0-nightly (ba2142a19 2025-12-07)\n"
                          "host: x86_64-unknown-linux-gnu\nLLVM version: 21.1.0\n")
            elif argv[1:] == ["-Vv"]:
                output = "cargo 1.94.0-nightly"
            elif argv[1:] == ["--version"]:
                output = "clang GNU fixture"
            return {"argv": argv, "exit": code, "failure": None,
                    "cleanup": {"leader_reaped": True, "verified_absent": True, "failure": None},
                    "stdout": output, "stderr": error,
                    "disk_samples": [{"free_bytes": qualify.INITIAL_FREE}]}

        def which(name):
            return str(rustup) if name == "rustup" else sys.executable

        with mock.patch.object(qualify, "run_command", side_effect=fake_run), \
                mock.patch.object(qualify.shutil, "which", side_effect=which), \
                mock.patch.object(qualify, "sha256", side_effect=lambda path: (
                    qualify.MANIFEST_SHA256 if Path(path).name == "channel-rust-nightly.toml"
                    else hashlib.sha256(Path(path).read_bytes()).hexdigest())):
            failed = {"commands": []}
            with self.assertRaisesRegex(qualify.QualificationFailure,
                                        "command failed.*toolchain.*install"):
                qualify.verify_tools(self.root, failed, time.monotonic())
            self.assertEqual(failed["commands"][-1]["exit"], 1)
            self.assertEqual(failed["commands"][-1]["stdout"], "nightly installed\n")
            self.assertIn("fixture installation exit failure", failed["commands"][-1]["stderr"])
            fail_install[0] = False
            evidence = {"commands": []}
            tools = qualify.verify_tools(self.root, evidence, time.monotonic())

        self.assertEqual(tools["host_cargo_home"], str(host_cargo))
        self.assertEqual(tools["rustup_home"], str(self.host_rustup))
        self.assertEqual(tools["rustup"], str(rustup))
        self.assertEqual(tools["rustc"], str((toolchain_bin / "rustc").resolve()))
        self.assertEqual(tools["cargo"], str((toolchain_bin / "cargo").resolve()))
        self.assertIn("--no-self-update", evidence["commands"][3]["argv"])
        self.assertTrue(all(row["selected_environment"]["CARGO_HOME"] == str(host_cargo)
                            for row in evidence["commands"][2:16]))
        self.assertTrue(all(row["selected_environment"]["RUSTUP_TOOLCHAIN"] is None
                            for row in evidence["commands"][2:16]))
        self.assertIsNone(evidence["commands"][2]["selected_environment"]["RUSTUP_HOME"])
        self.assertTrue(all(row["selected_environment"]["RUSTUP_HOME"] ==
                            str(self.host_rustup) for row in evidence["commands"][3:16]))
        private = qualify.controlled_env(self.root, tools)
        self.assertEqual(private["CARGO_HOME"], str(self.root / "cargo-home"))
        self.assertEqual(private["RUSTUP_HOME"], str(self.host_rustup))
        self.assertEqual(private["RUSTC"], tools["rustc"])
        self.assertTrue(Path(private["PATH"].split(os.pathsep)[1]).samefile(toolchain_bin))
        self.assertFalse(any((self.root / "cargo-home").iterdir()))

    def test_verified_cxx17_selection_and_private_tool_environment(self):
        hosted = tempfile.TemporaryDirectory(prefix="host-cargo-cxx-fixture-")
        self.addCleanup(hosted.cleanup)
        host_cargo = Path(hosted.name).resolve()
        rustup = host_cargo / "bin/rustup"
        rustup.parent.mkdir()
        rustup.write_bytes(b"hosted rustup fixture")
        rustup.chmod(0o755)
        manifest = "".join(
            f'[pkg.{name}.target."{qualify.TARGET_TRIPLE}"]\nxz_hash = "{digest}"\n'
            for name, digest in qualify.COMPONENT_XZ.items()).encode()
        seen = []
        def fake_run(argv, _cwd, env, _deadline, _limit, _root):
            seen.append((argv, env))
            output = ""
            if argv[0] == "curl":
                destination = Path(argv[-1])
                destination.write_bytes(manifest if destination.suffix != ".sha256"
                                        else (qualify.MANIFEST_SHA256 + "\n").encode())
            elif argv[1:3] == ["which", "rustc"] or argv[1:3] == ["which", "cargo"]:
                output = sys.executable + "\n"
            elif argv[1:3] == ["show", "home"]:
                output = str(self.host_rustup) + "\n"
            elif argv[1:3] == ["component", "list"]:
                output = "\n".join(name + "-" + qualify.TARGET_TRIPLE
                                   for name in qualify.COMPONENT_XZ)
            elif argv[1:3] == ["target", "list"]:
                output = qualify.TARGET_TRIPLE
            elif argv[1:] == ["--version", "--verbose"]:
                output = ("rustc 1.94.0-nightly (ba2142a19 2025-12-07)\n"
                          "host: x86_64-unknown-linux-gnu\nLLVM version: 21.1.0\n")
            elif argv[1:] == ["-Vv"]:
                output = "cargo 1.94.0-nightly"
            elif argv[1:] == ["--version"]:
                output = "rustup clang GNU fixture"
            return {"argv": argv, "exit": 0, "failure": None,
                    "cleanup": {"leader_reaped": True, "verified_absent": True, "failure": None},
                    "stdout": output, "stderr": "", "disk_samples": []}
        with mock.patch.object(qualify, "run_command", side_effect=fake_run), \
                mock.patch.object(qualify.shutil, "which", side_effect=lambda name: (
                    str(rustup) if name == "rustup" else sys.executable)), \
                mock.patch.object(qualify, "sha256", side_effect=lambda path: (
                    qualify.MANIFEST_SHA256 if Path(path).name == "channel-rust-nightly.toml"
                    else hashlib.sha256(Path(path).read_bytes()).hexdigest())):
            tools = qualify.verify_tools(self.root, {"commands": []}, time.monotonic())
        self.assertTrue(any("-std=c++17" in argv for argv, _env in seen))
        self.assertFalse(any("-std=c++11" in argv for argv, _env in seen))
        env = qualify.controlled_env(self.root, tools)
        self.assertEqual(env["CXX"], tools["clang++"])
        self.assertEqual(env["CC"], tools["clang"])
        self.assertEqual(env["CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER"], tools["clang"])
        self.assertEqual(env["RUSTUP_HOME"], str(self.host_rustup))
        self.assertEqual(env["CARGO_HOME"], str(self.root / "cargo-home"))
        self.assertEqual(env["RUSTC"], tools["rustc"])

    def test_failure_reproducer_moves_to_evidence_before_owned_cleanup(self):
        failure = self.root / "artifacts/css_tokenizer-failure"
        failure.write_bytes(b"exact failing input")
        evidence = {}
        qualify.retain_failure(self.root, evidence)
        qualify.retain_failure(self.root, evidence)
        self.assertEqual(len(evidence["failure_inputs"]), 1)
        self.assertFalse(failure.exists())
        self.assertEqual(evidence["failure_inputs"][0]["sha256"],
                         qualify.sha256(self.root / "evidence/css_tokenizer-failure"))
        qualify.cleanup_owned(self.root, evidence)
        first_cleanup = copy.deepcopy(evidence["cleanup"])
        qualify.cleanup_owned(self.root, evidence, require_complete=False)
        self.assertEqual(evidence["cleanup"], first_cleanup)
        self.assertTrue((self.root / "evidence/css_tokenizer-failure").is_file())
        self.assertFalse((self.root / "artifacts").exists())

    def test_oversize_reproducer_is_never_deleted_as_owned_cleanup(self):
        failure = self.root / "artifacts/css_tokenizer-failure"
        with failure.open("wb") as stream:
            stream.truncate(qualify.FAILURE_INPUT_LIMIT + 1)
        evidence = {}
        with self.assertRaisesRegex(qualify.QualificationFailure, "legitimate retention bound"):
            qualify.retain_failure(self.root, evidence)
        qualify.cleanup_owned(self.root, evidence, preserve_artifacts=True)
        self.assertTrue(failure.is_file())
        self.assertFalse(evidence["oversize_failure_input"]["full_bytes_retained"])
        self.assertIn({"path": "artifacts", "verified_absent": False,
                       "preserved_due_to_unretained_failure_input": True}, evidence["cleanup"])

    def test_nonregular_failure_artifact_has_bounded_incomplete_retention_receipt(self):
        failure = self.root / "artifacts/css_tokenizer-failure"
        failure.symlink_to(self.root / "outside")
        evidence = {}
        with self.assertRaisesRegex(qualify.QualificationFailure, "nonregular"):
            qualify.retain_failure(self.root, evidence)
        self.assertFalse(evidence["unretained_failure_input"]["full_bytes_retained"])
        qualify.cleanup_owned(self.root, evidence, preserve_artifacts=True)
        self.assertTrue(failure.is_symlink())
        self.assertTrue((self.root / "evidence").is_dir())

    def test_first_build_rejects_stale_artifacts_and_uses_locked_offline_flags(self):
        stale = self.root / "target/stale"
        stale.write_bytes(b"old")
        with self.assertRaisesRegex(qualify.QualificationFailure, "not empty"):
            qualify.build(self.root, {"cargo": "cargo"}, "css_tokenizer", {"commands": []})
        stale.unlink()
        release = self.root / "target" / qualify.TARGET_TRIPLE / "release"
        deps = release / "deps"
        binary = release / "css_tokenizer"
        def fake_command(argv, _cwd, env, _deadline, _limit, _root):
            self.assertEqual(env["CARGO_NET_OFFLINE"], "true")
            self.assertEqual(argv[1:4], ["fuzz", "build", "css_tokenizer"])
            self.assertIn("--sanitizer", argv)
            self.assertIn("--debug-assertions", argv)
            self.assertIn("--verbose", argv)
            deps.mkdir(parents=True)
            binary.write_bytes(b"binary")
            binary.chmod(0o755)
            (deps / "libcss-fixture.rlib").write_bytes(b"css")
            return {"argv": argv, "exit": 0, "failure": None,
                    "cleanup": {"leader_reaped": True, "verified_absent": True, "failure": None},
                    "stdout": "", "stderr": ""}
        with mock.patch.object(qualify, "run_command", side_effect=fake_command):
            built = qualify.build(self.root, {"cargo": sys.executable, "rustc": sys.executable,
                                              "rustup_home": str(self.host_rustup)},
                                  "css_tokenizer", {"commands": []})
        self.assertEqual(built["sha256"], qualify.sha256(binary))

    def test_linux_locked_dependency_closure_uses_isolated_preparation_target(self):
        observed = []
        libfuzzer = "registry+fixture#libfuzzer-sys@0.4.12"
        closure = {"packages": [{"id": libfuzzer, "name": "libfuzzer-sys",
                                  "version": "0.4.12"}],
                   "resolve": {"nodes": [{"id": libfuzzer}]}}
        def fake_command(argv, _cwd, env, _deadline, _limit, _root):
            observed.append((argv, dict(env)))
            stdout = (json.dumps(closure) if argv[1:2] == ["metadata"] else
                      "cargo-fuzz 0.13.1\n" if argv[1:2] == ["--version"] else "")
            return {"argv": argv, "exit": 0, "failure": None,
                    "cleanup": {"leader_reaped": True, "verified_absent": True,
                                "failure": None},
                    "stdout": stdout, "stderr": "",
                    "disk_samples": [{"free_bytes": qualify.INITIAL_FREE}]}
        def fixed_hash(path):
            name = str(path).replace(str(self.root / "source") + "/", "")
            return qualify.LOCK_SHA256.get(name, "a" * 64)
        with mock.patch.object(qualify, "run_command", side_effect=fake_command), \
                mock.patch.object(qualify, "sha256", side_effect=fixed_hash):
            result = qualify.fetch_locked(self.root, {
                "cargo": sys.executable, "rustc": sys.executable,
                "cargo_fuzz": sys.executable,
                "rustup_home": str(self.host_rustup)}, {"commands": []})
        self.assertEqual(result["locks"], qualify.LOCK_SHA256)
        self.assertTrue(all(env["CARGO_TARGET_DIR"] == str(self.root / "tool-build")
                            for _argv, env in observed))
        self.assertEqual(observed[2][0][-4:], ["--filter-platform",
                                                qualify.TARGET_TRIPLE,
                                                "--format-version", "1"])
        self.assertFalse(any((self.root / "target").iterdir()))
        closure["resolve"]["nodes"] = [{"id": "unrelated"}]
        with mock.patch.object(qualify, "run_command", side_effect=fake_command):
            with self.assertRaisesRegex(qualify.QualificationFailure, "closure incomplete"):
                qualify.fetch_locked(self.root, {"cargo": sys.executable,
                                                 "rustc": sys.executable,
                                                 "cargo_fuzz": sys.executable,
                                                 "rustup_home": str(self.host_rustup)},
                                     {"commands": []})

    def test_install_failure_and_evidence_size_overflow_are_fail_closed(self):
        failed = {"argv": ["cargo", "install"], "exit": 1, "failure": None,
                  "cleanup": {"leader_reaped": True, "verified_absent": True, "failure": None},
                  "stdout": "", "stderr": "fixture build failure"}
        with mock.patch.object(qualify, "run_command", return_value=failed):
            with self.assertRaises(qualify.QualificationFailure):
                qualify.install_cargo_fuzz(self.root, {"cargo": sys.executable,
                                                      "rustc": sys.executable,
                                                      "rustup_home": str(self.host_rustup)},
                                           {"commands": []},
                                           time.monotonic())
        with self.assertRaisesRegex(qualify.QualificationFailure, "64 MiB"):
            qualify.write_evidence(self.root, {"schema": qualify.SCHEMA,
                                               "payload": "x" * (qualify.EVIDENCE_LIMIT // 2)})
        self.assertFalse((self.root / "evidence/qualification.json").exists())
        self.assertFalse((self.root / "evidence/qualification.json.tmp").exists())


if __name__ == "__main__":
    unittest.main()
