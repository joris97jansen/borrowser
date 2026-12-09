"""Exercise the actual workflow programs and Cargo/libtest in disposable repos.

Fixtures use real Git, Cargo and libtest. A deadline-command fixture forwards
commands or injects exit 124 without making tests wait eight minutes.
No production qualification helper or alternative Rust test runner is involved.
AJ5 path-ownership fixtures stub costly Cargo/smoke commands while executing the
actual workflow shell, inventory tools and Git source safeguard.
"""

import copy
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import textwrap
import tomllib
import unittest


ROOT = Path(__file__).resolve().parents[3]
WORKFLOW = (ROOT / ".github/workflows/ci.yml").read_text()
WORKSPACE_COMMANDS = dict(re.findall(r"^        run: &(default_workspace_tests|html5_workspace_tests) (.+)$", WORKFLOW, re.MULTILINE))
INTEGRATION = "a" * 40
HEAD = "b" * 40
INTEGRATION_TREE = "c" * 40
HEAD_TREE = "d" * 40
SOURCE_JOBS = {"source_provenance", "rust_correctness", "rust_release", "aj9_release_assembly", "rust_conformance", "streaming_integration"}
INTEGRATION_OUTPUT_JOBS = SOURCE_JOBS | {"css_instrumented_fuzz"}


def workflow_program(name):
    """Read one literal run block; do not reimplement its qualification logic."""
    # A shared step may be declared as a YAML mapping anchor; read its literal body.
    match = re.search(r"^      - name: " + re.escape(name) + r"\n|^        name: " + re.escape(name) + r"\n", WORKFLOW, re.MULTILINE)
    if match is None:
        raise ValueError("workflow program missing: " + name)
    step = WORKFLOW[match.end():]
    lines = step.split("        run: |\n", 1)[1].splitlines()
    body = []
    for line in lines:
        if line.strip() and not line.startswith("          "):
            break
        body.append(line)
    return textwrap.dedent("\n".join(body)).strip() + "\n"


GATE = workflow_program("Require every qualification job to succeed")
HEAD_GUARD = workflow_program("Qualify streaming guard on exact PR head")
LANES = workflow_program("Record native streaming guard lane equivalence")
SOURCE = workflow_program("Verify qualification source")
INTEGRATION_PROGRAM = workflow_program("Verify integration source identity")
INVENTORIES = workflow_program("Audit streaming guard replacement inventories")
INTEGRATION_GUARD = workflow_program("Qualify streaming guard on integration source")
COMPLETE = workflow_program("Verify completed source qualification")
LEGACY = workflow_program("Preserve required Rust status")
INSTRUMENTED_OUTPUTS = workflow_program("Publish completed CSS qualification identity")
_css_spec = importlib.util.spec_from_file_location("css_instrumented_fuzz", ROOT / "tools/ci/css_instrumented_fuzz.py")
CSS_QUALIFIER = importlib.util.module_from_spec(_css_spec)
_css_spec.loader.exec_module(CSS_QUALIFIER)


def job_block(name):
    block = WORKFLOW.split("\n  " + name + ":\n", 1)[1]
    return re.split(r"\n  [a-z0-9_]+:\n", block, maxsplit=1)[0]


gate_job = job_block("ci_qualification")
PREREQUISITES = re.findall(r"^      - ([a-z0-9_]+)$", gate_job, re.MULTILINE)


def bash(program, environment, cwd=None):
    return subprocess.run(["bash", "-euo", "pipefail", "-c", program],
                          cwd=cwd, env=dict(os.environ, **environment),
                          capture_output=True, text=True, timeout=120)


class Aj5PersistentQualification(unittest.TestCase):
    def test_aj5_feature_loops_and_artifacts_are_owned(self):
        workflow = WORKFLOW
        for profile, owner in (("debug", "rust_correctness"), ("release", "rust_release")):
            block = job_block(owner)
            step_name = Aj5EvidenceOwnership.STEPS[profile]
            program = workflow_program(step_name)
            self.assertIn("set -euo pipefail", program)
            self.assertIn("args=(--locked)", program)
            self.assertIn(f'evidence="$RUNNER_TEMP/aj5-{profile}"', program)
            self.assertIn('mkdir -p "$evidence"', program)
            for suffix in ("listed.log", "listed.txt", "execution.log", "executed.txt"):
                self.assertIn(f'"$evidence/$features-{suffix}"', program)
            self.assertNotIn("ci_artifacts/aj5-", block)
            step = block.split("      - name: " + step_name + "\n", 1)[1].split("      - name:", 1)[0]
            self.assertIn(f"timeout-minutes: {15 if profile == 'debug' else 20}", step)
            self.assertIn("shell: bash", step)
            self.assertNotIn("continue-on-error", step)
            artifact = block.split("      - name: Retain AJ5 " + profile + " evidence\n", 1)[1]
            self.assertIn("        if: always()", artifact)
            self.assertIn("uses: actions/upload-artifact@v4", artifact)
            self.assertIn("path: ${{ runner.temp }}/aj5-" + profile + "/", artifact)
            self.assertIn("name: aj5-${{ github.job }}-${{ github.sha }}-${{ github.run_attempt }}", artifact)
            self.assertIn("if-no-files-found: error", artifact)
            self.assertIn("retention-days: 14", artifact)
            self.assertIn("path: target/cargo-timings/", block)
        self.assertEqual(workflow.count('for features in default exact; do'),2)
        self.assertEqual(workflow.count('args+=(--features "browser/conformance-observation html/parser-conformance runtime_parse/parser-failure-injection")'),2)
        for name in ("parser::tests::diagnostics::aj5_canonical_diagnostics","tests::diagnostics::aj5_runtime_diagnostics_are_finalized_and_partition_independent","tab::tests::document_response::parsed_document::aj5_authored_safe_and_exact_snapshots_and_parser_identities"):
            self.assertEqual(workflow.count("grep -Fx '"+name+"'"),2)

    def test_aj5_failure_path_smoke_uses_owned_supervision_and_retained_receipts(self):
        block=job_block("rust_release")
        self.assertIn('python3 -I -B tools/perf/aj5_diagnostics_probe.py --smoke-binary target/release/examples/aj5_document_probe --smoke-evidence "$evidence/loopback"', block)
        self.assertIn("path: ${{ runner.temp }}/aj5-release/", block)



class Aj5EvidenceOwnership(unittest.TestCase):
    """Execute real workflow shell and Git; stub only costly Cargo/smoke work.

    These fixtures prove path ownership and fail-closed behavior, not Rust test
    success or native cleanup. GitHub artifact actions need hosted qualification.
    """

    STEPS = {
        "debug": "AJ5 production and exact-observation regression evidence",
        "release": "AJ5 optimized production retention and loopback qualification",
    }
    REQUIRED = (
        "parser::tests::diagnostics::aj5_canonical_diagnostics",
        "tests::diagnostics::aj5_runtime_diagnostics_are_finalized_and_partition_independent",
        "tab::tests::document_response::parsed_document::aj5_authored_safe_and_exact_snapshots_and_parser_identities",
    )
    SMOKES = ("success", "before-navigation", "after-navigation", "after-first-terminal", "abort")

    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="aj5-evidence-tests-")
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name).resolve()
        self.repo = self.directory / "source checkout"
        self.runner = self.directory / "runner temp"
        self.binaries = self.directory / "bin"
        for directory in (self.repo, self.runner, self.binaries):
            directory.mkdir()
        self.output = self.runner / "github-output"
        self.calls = self.runner / "command-calls.jsonl"
        self.names = (*self.REQUIRED, "parser::tests::diagnostics::aj5_fixture_extra")
        self.environment = dict(
            GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
            GIT_AUTHOR_NAME="Fixture", GIT_AUTHOR_EMAIL="fixture@example.invalid",
            GIT_COMMITTER_NAME="Fixture", GIT_COMMITTER_EMAIL="fixture@example.invalid",
            GIT_AUTHOR_DATE="2001-01-01T00:00:00+0000",
            GIT_COMMITTER_DATE="2001-01-01T00:00:00+0000",
            RUNNER_TEMP=str(self.runner), GITHUB_OUTPUT=str(self.output),
            GITHUB_EVENT_NAME="pull_request", PYTHONDONTWRITEBYTECODE="1",
            AJ5_FIXTURE_NAMES=json.dumps(self.names), AJ5_FIXTURE_SMOKES=json.dumps(self.SMOKES),
            AJ5_FIXTURE_CALLS=str(self.calls), AJ5_FIXTURE_FAULT="", AJ5_FIXTURE_FEATURE="default",
        )
        self.git("init", "-q")
        self.git("config", "core.hooksPath", "/dev/null")
        self.git("config", "commit.gpgsign", "false")
        (self.repo / "source.txt").write_text("unchanged fixture source\n")
        self.git("add", "source.txt")
        self.git("commit", "-qm", "Disposable AJ5 source fixture")
        self.head = self.git("rev-parse", "HEAD")
        self.tree = self.git("rev-parse", "HEAD^{tree}")
        self.environment.update(GITHUB_SHA=self.head, PR_HEAD_SHA=self.head)
        fixture = self.binaries / "command_fixture.py"
        fixture.write_text(textwrap.dedent('''\
            import json, os, sys
            from pathlib import Path
            tool, *args = sys.argv[1:]
            with Path(os.environ["AJ5_FIXTURE_CALLS"]).open("a") as log:
                log.write(json.dumps({"tool": tool, "args": args}) + "\\n")
            fault = os.environ["AJ5_FIXTURE_FAULT"]
            if tool == "python3":
                assert args[:-1] == ["-I", "-B", "tools/perf/aj5_diagnostics_probe.py",
                                    "--smoke-binary", "target/release/examples/aj5_document_probe", "--smoke-evidence"]
                evidence = Path(args[-1])
                evidence.mkdir()
                for mode in json.loads(os.environ["AJ5_FIXTURE_SMOKES"]):
                    (evidence / (mode + ".json")).write_text(json.dumps({"fixture_only": True, "mode": mode}) + "\\n")
                    if fault == "smoke-failure":
                        sys.exit(31)
                sys.exit(0)
            assert tool == "cargo"
            if args[0] == "run":
                print("test-owned standalone smoke fixture")
                sys.exit(0)
            assert args[0] == "test"
            names = json.loads(os.environ["AJ5_FIXTURE_NAMES"])
            feature = "exact" if "--features" in args else "default"
            if feature != os.environ["AJ5_FIXTURE_FEATURE"]:
                fault = ""
            if "--list" in args:
                if fault == "empty-list": names = []
                if fault.startswith("missing-required-"): names.pop(int(fault.rsplit("-", 1)[1]))
                for name in names: print(name + ": test")
                sys.exit(29 if fault == "listing-failure" else 0)
            if fault == "execution-mismatch": names.pop()
            if fault == "execution-failure":
                print("test-owned failing Cargo command", file=sys.stderr)
                names = names[:1]
            for name in names: print("test " + name + " ... ok")
            sys.exit(23 if fault == "execution-failure" else 0)
            '''))
        for name in ("cargo", "python3"):
            wrapper = self.binaries / name
            wrapper.write_text("#!/bin/sh\nexec " + shlex.join([sys.executable, str(fixture), name]) + ' "$@"\n')
            wrapper.chmod(0o755)
        self.environment["PATH"] = str(self.binaries) + os.pathsep + os.environ["PATH"]

    def git(self, *arguments):
        return subprocess.run(["git", *arguments], cwd=self.repo,
                              env=dict(os.environ, **self.environment), capture_output=True,
                              text=True, timeout=30, check=True).stdout.strip()

    def run_evidence(self, profile, *, fault="", feature="default", complete=False, runner=None):
        program = workflow_program(self.STEPS[profile])
        if complete:
            program += "\n" + COMPLETE
        environment = dict(self.environment, AJ5_FIXTURE_FAULT=fault, AJ5_FIXTURE_FEATURE=feature)
        if runner is not None:
            environment["RUNNER_TEMP"] = str(runner)
        return bash(program, environment, self.repo)

    def assert_external_evidence(self, profile):
        evidence = self.runner / ("aj5-" + profile)
        expected = {f"{feature}-{suffix}" for feature in ("default", "exact")
                    for suffix in ("listed.log", "listed.txt", "execution.log", "executed.txt")}
        if profile == "release":
            expected.update("loopback/" + mode + ".json" for mode in self.SMOKES)
        actual = {p.relative_to(evidence).as_posix() for p in evidence.rglob("*") if p.is_file()}
        self.assertEqual(actual, expected)
        self.assertFalse(evidence.is_relative_to(self.repo))
        self.assertFalse((self.repo / "ci_artifacts").exists())
        for feature in ("default", "exact"):
            listed = (evidence / (feature + "-listed.txt")).read_text()
            self.assertEqual(listed.splitlines(), sorted(self.names))
            self.assertEqual(listed, (evidence / (feature + "-executed.txt")).read_text())
        block = job_block("rust_correctness" if profile == "debug" else "rust_release")
        self.assertIn("path: ${{ runner.temp }}/" + evidence.name + "/", block)
        self.assertEqual(self.git("status", "--porcelain", "--untracked-files=all"), "")

    def assert_commands(self, profile):
        calls = [json.loads(line) for line in self.calls.read_text().splitlines()]
        expected = []
        for feature in ("default", "exact"):
            args = ["test", "-p", "html", "-p", "runtime_parse", "-p", "browser", "--lib"]
            if profile == "release":
                args.append("--release")
            args.append("--locked")
            if feature == "exact":
                args += ["--features", "browser/conformance-observation html/parser-conformance runtime_parse/parser-failure-injection"]
            args += ["aj5_", "--"]
            expected += [{"tool": "cargo", "args": args + ["--list"]},
                         {"tool": "cargo", "args": args + ["--format", "pretty", "--color", "never"]}]
        if profile == "release":
            expected += [{"tool": "cargo", "args": ["run", "-p", "browser", "--example", "aj5_document_probe",
                                                    "--features", "conformance-observation", "--release", "--locked"]},
                         {"tool": "python3", "args": ["-I", "-B", "tools/perf/aj5_diagnostics_probe.py", "--smoke-binary",
                                                      "target/release/examples/aj5_document_probe", "--smoke-evidence",
                                                      str(self.runner / "aj5-release/loopback")]}]
        self.assertEqual(calls, expected)

    def test_debug_evidence_preserves_clean_source_and_qualified_outputs(self):
        self.check_success("debug")

    def test_release_and_smoke_evidence_preserve_clean_source_and_qualified_outputs(self):
        self.check_success("release")

    def check_success(self, profile):
        result = self.run_evidence(profile)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assert_external_evidence(profile)
        self.assert_commands(profile)
        qualified = bash(COMPLETE, self.environment, self.repo)
        self.assertEqual(qualified.returncode, 0, qualified.stdout + qualified.stderr)
        self.assertEqual(self.output.read_text(), f"qualified_sha={self.head}\nqualified_tree={self.tree}\npr_head_tree={self.tree}\n")

    def test_external_evidence_does_not_hide_untracked_source(self):
        for profile in self.STEPS:
            with self.subTest(profile=profile):
                self.assertEqual(self.run_evidence(profile).returncode, 0)
        (self.repo / "unrelated.txt").write_text("unexpected source\n")
        self.assertNotEqual(bash(COMPLETE, self.environment, self.repo).returncode, 0)
        self.assertFalse(self.output.exists())

    def test_external_evidence_does_not_hide_tracked_source_modification(self):
        self.assertEqual(self.run_evidence("debug").returncode, 0)
        (self.repo / "source.txt").write_text("modified tracked source\n")
        self.assertNotEqual(bash(COMPLETE, self.environment, self.repo).returncode, 0)
        self.assertFalse(self.output.exists())

    def test_external_evidence_does_not_hide_wrong_checkout(self):
        self.assertEqual(self.run_evidence("release").returncode, 0)
        (self.repo / "source.txt").write_text("different committed source\n")
        self.git("add", "source.txt")
        self.git("commit", "-qm", "Disposable different checkout")
        self.assertNotEqual(self.git("rev-parse", "HEAD"), self.head)
        self.assertEqual(self.git("status", "--porcelain", "--untracked-files=all"), "")
        self.assertNotEqual(bash(COMPLETE, self.environment, self.repo).returncode, 0)
        self.assertFalse(self.output.exists())

    def test_inventory_and_command_failures_remain_nonzero_with_retained_evidence(self):
        faults = ("empty-list", *("missing-required-" + str(i) for i in range(3)),
                  "execution-mismatch", "listing-failure", "execution-failure")
        for profile in self.STEPS:
            for feature in ("default", "exact"):
                for fault in faults:
                    with self.subTest(profile=profile, feature=feature, fault=fault):
                        runner = self.runner / (profile + "-" + feature + "-" + fault)
                        runner.mkdir()
                        result = self.run_evidence(profile, fault=fault, feature=feature, complete=True, runner=runner)
                        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
                        self.assertFalse(self.output.exists())
                        evidence = runner / ("aj5-" + profile)
                        self.assertTrue((evidence / (feature + "-listed.log")).is_file())
                        if fault in ("execution-mismatch", "execution-failure"):
                            self.assertTrue((evidence / (feature + "-execution.log")).is_file())
                        if fault == "execution-failure":
                            self.assertEqual(result.returncode, 23)
                            self.assertIn("test-owned failing Cargo command", result.stderr)
                        if fault == "listing-failure":
                            self.assertEqual(result.returncode, 29)
                        self.assertEqual(self.git("status", "--porcelain", "--untracked-files=all"), "")

    def test_smoke_failure_retains_external_receipt_without_qualification(self):
        result = self.run_evidence("release", fault="smoke-failure", complete=True)
        self.assertEqual(result.returncode, 31, result.stdout + result.stderr)
        receipt = self.runner / "aj5-release/loopback/success.json"
        self.assertEqual(json.loads(receipt.read_text()), {"fixture_only": True, "mode": "success"})
        self.assertFalse(self.output.exists())
        self.assertEqual(self.git("status", "--porcelain", "--untracked-files=all"), "")


class QualificationGate(unittest.TestCase):
    def successful_results(self):
        results = {name: {"result": "success", "outputs": {}} for name in PREREQUISITES}
        for name in INTEGRATION_OUTPUT_JOBS:
            results[name]["outputs"] = {"qualified_sha": INTEGRATION, "qualified_tree": INTEGRATION_TREE}
        results["css_instrumented_fuzz"]["outputs"].update(
            artifact_id="123456", artifact_digest="a" * 64)
        results["rust_correctness"]["outputs"].update(
            aj9_artifact_id="123457", aj9_artifact_digest="b" * 64)
        results["aj9_release_assembly"]["outputs"].update(
            artifact_id="123458", artifact_digest="c" * 64)
        for job, artifact in (("rust_conformance", "123459"), ("rust_release", "123460")):
            results[job]["outputs"].update(aj10_artifact_id=artifact, aj10_artifact_digest="d" * 64)
        results["source_provenance"]["outputs"]["pr_head_tree"] = HEAD_TREE
        results["streaming_head"]["outputs"] = {"qualified_sha": HEAD, "qualified_tree": HEAD_TREE}
        return results

    def gate(self, results, event="pull_request"):
        return bash(GATE, {"QUALIFICATION_RESULTS": json.dumps(results),
                           "GITHUB_EVENT_NAME": event, "INTEGRATION_SHA": INTEGRATION,
                           "PR_HEAD_SHA": HEAD if event == "pull_request" else ""})

    def test_ai9_networking_executes_in_required_conformance_job(self):
        block = job_block("rust_conformance")
        step = block.split("      - name: AI9 bounded offline networking suite\n", 1)[1].split("      - name:", 1)[0]
        self.assertIn("timeout-minutes: 2", step)
        self.assertIn("run: make conformance-networking", step)
        self.assertNotIn("continue-on-error", step)
        self.assertNotIn("||", step)
        self.assertIn("rust_conformance", PREREQUISITES)

    def test_gate_covers_every_normal_job(self):
        jobs = set(re.findall(r"^  ([a-z0-9_]+):$", WORKFLOW.split("\njobs:\n", 1)[1], re.MULTILINE))
        self.assertEqual(set(PREREQUISITES), jobs - {"ci_qualification", "rust", "ag4_proxy_timing"})
        self.assertEqual(len(PREREQUISITES), len(set(PREREQUISITES)))
        self.assertIn("always()", gate_job.split("    steps:", 1)[0])

    def test_all_success_requires_matching_integration_and_head(self):
        self.assertEqual(self.gate(self.successful_results()).returncode, 0)

    def test_push_requires_integration_without_fabricating_head_execution(self):
        results = self.successful_results()
        results["streaming_head"] = {"result": "skipped", "outputs": {}}
        self.assertEqual(self.gate(results, "push").returncode, 0)

    def test_every_non_successful_prerequisite_blocks_qualification(self):
        for name in PREREQUISITES:
            for status in ("failure", "skipped", "cancelled", "timed_out", "neutral", None):
                with self.subTest(job=name, status=status):
                    results = self.successful_results()
                    results[name]["result"] = status
                    self.assertNotEqual(self.gate(results).returncode, 0)

    def test_missing_prerequisite_or_result_blocks_qualification(self):
        for name in PREREQUISITES:
            with self.subTest(job=name):
                results = self.successful_results()
                del results[name]
                self.assertNotEqual(self.gate(results).returncode, 0)
                results = self.successful_results()
                del results[name]["result"]
                self.assertNotEqual(self.gate(results).returncode, 0)

    def test_unexpected_or_malformed_results_are_rejected(self):
        results = self.successful_results()
        results["unexpected"] = {"result": "success"}
        for value in (results, [], None, {name: None for name in PREREQUISITES}):
            with self.subTest(value=value):
                self.assertNotEqual(self.gate(value).returncode, 0)
        self.assertNotEqual(bash(GATE, {"QUALIFICATION_RESULTS": "{"}).returncode, 0)

    def test_missing_or_mismatched_source_outputs_are_rejected(self):
        for name in INTEGRATION_OUTPUT_JOBS | {"streaming_head"}:
            for key in ("qualified_sha", "qualified_tree"):
                for value in (None, "e" * 40, ""):
                    with self.subTest(job=name, key=key, value=value):
                        results = copy.deepcopy(self.successful_results())
                        results[name]["outputs"][key] = value
                        self.assertNotEqual(self.gate(results).returncode, 0)

    def test_instrumented_artifact_outputs_are_mandatory(self):
        for key, value in (("artifact_id", ""), ("artifact_id", "0"),
                           ("artifact_id", "unverified"),
                           ("artifact_digest", ""), ("artifact_digest", "wrong")):
            with self.subTest(key=key, value=value):
                results = self.successful_results()
                results["css_instrumented_fuzz"]["outputs"][key] = value
                self.assertNotEqual(self.gate(results).returncode, 0)

    def test_aj10_debug_and_release_artifacts_are_mandatory(self):
        for job in ("rust_conformance", "rust_release"):
            for key, bad in (("aj10_artifact_id", ""), ("aj10_artifact_id", "0"),
                             ("aj10_artifact_digest", ""), ("aj10_artifact_digest", "wrong")):
                with self.subTest(job=job, key=key, bad=bad):
                    rows = self.successful_results()
                    rows[job]["outputs"][key] = bad
                    result = self.gate(rows)
                    self.assertNotEqual(result.returncode, 0)
                    self.assertIn("AJ10 evidence artifact is missing", result.stderr)
            rows = self.successful_results()
            rows[job]["result"] = "skipped"
            self.assertNotEqual(self.gate(rows).returncode, 0)
            rows = self.successful_results()
            rows[job]["outputs"]["qualified_tree"] = "e" * 40
            self.assertNotEqual(self.gate(rows).returncode, 0)

    def test_aj10_evidence_is_produced_and_verified_by_existing_jobs(self):
        for job, lane in (("rust_conformance", "debug"), ("rust_release", "release")):
            block = job_block(job)
            commands = [block.index(f"tools/ci/aj10_assembly.py {step} --lane {lane}")
                        for step in ("build", "execute", "verify")]
            self.assertEqual(commands, sorted(commands))
            self.assertIn(f"steps.aj10_{lane}_identity.outputs.artifact_id", block)
            self.assertIn("if-no-files-found: error", block[commands[1]:commands[2]])
            self.assertNotIn("continue-on-error", block[commands[0]:commands[2]])

    def test_aj9_debug_and_release_artifacts_are_mandatory(self):
        for job, id_key, digest_key in (("rust_correctness", "aj9_artifact_id", "aj9_artifact_digest"),
                                        ("aj9_release_assembly", "artifact_id", "artifact_digest")):
            for key, value in ((id_key, ""), (id_key, "0"), (id_key, "wrong"),
                               (digest_key, ""), (digest_key, "wrong")):
                with self.subTest(job=job, key=key, value=value):
                    results = self.successful_results()
                    results[job]["outputs"][key] = value
                    self.assertNotEqual(self.gate(results).returncode, 0)

    def test_aj9_evidence_jobs_verify_receipts_before_outputs(self):
        debug = job_block("rust_correctness")
        release = job_block("aj9_release_assembly")
        self.assertIn("timeout-minutes: 30", debug)
        self.assertIn("timeout-minutes: 25", release)
        self.assertIn("python3 -I -B tools/ci/aj9_tests.py --hosted", debug)
        self.assertIn("python3 -I -B tools/ci/aj9_tests.py --verify", debug)
        self.assertIn("-k Aj9EvidenceOwnership", debug)
        self.assertIn("build.log", release)
        self.assertIn("python3 -I -B tools/perf/aj9_assembly_probe.py --hosted", release)
        self.assertIn("python3 -I -B tools/perf/aj9_assembly_probe.py --verify", release)
        self.assertIn("key: aj9-release-assembly", release)
        for block in (debug, release):
            self.assertIn("if-no-files-found: error", block)
            self.assertIn("ARTIFACT_ID", block)
            self.assertIn("ARTIFACT_DIGEST", block)
            self.assertNotIn("continue-on-error", block)
        self.assertLess(debug.index("Retain AJ9 debug evidence"), debug.index("Publish completed AJ9 debug evidence identity"))
        self.assertLess(release.index("Retain AJ9 optimized evidence"), release.index("Publish completed AJ9 release evidence identity"))

    def test_instrumented_job_is_bounded_required_and_uncached(self):
        block = job_block("css_instrumented_fuzz")
        self.assertIn("runs-on: ubuntu-24.04", block)
        self.assertIn("timeout-minutes: 80", block)
        self.assertIn("permissions:\n      contents: read", block)
        self.assertIn("fetch-depth: 0", block)
        self.assertIn("persist-credentials: false", block)
        self.assertIn("actions/checkout@11d5960a326750d5838078e36cf38b85af677262", block)
        self.assertIn("actions/upload-artifact@ea165f8d65b6e75b540449e92b4886f43607fa02", block)
        self.assertIn("      - *integration_identity\n      - *committed_preflight\n", block)
        self.assertIn("if-no-files-found: error", block)
        self.assertIn("retention-days: 14", block)
        self.assertNotIn("rust-cache", block)
        self.assertNotIn("continue-on-error", block)
        self.assertLess(block.index("Qualify instrumented CSS targets"),
                        block.index("Retain CSS instrumented qualification evidence"))
        self.assertLess(block.index("Retain CSS instrumented qualification evidence"),
                        block.index("Publish completed CSS qualification identity"))
        self.assertIn("css_instrumented_fuzz", PREREQUISITES)

    def test_actual_output_program_requires_pass_and_upload(self):
        with tempfile.TemporaryDirectory(prefix="css-output-fixture-") as directory:
            base = Path(directory)
            repo, runner = base / "repo", base / "runner"
            repo.mkdir()
            runner.mkdir()
            subprocess.run(["git", "init", "-q", str(repo)], check=True)
            workflow = repo / ".github/workflows/ci.yml"
            workflow.parent.mkdir(parents=True)
            workflow.write_text("name: fixture\n")
            helper = repo / "tools/ci/css_instrumented_fuzz.py"
            helper.parent.mkdir(parents=True)
            shutil.copyfile(ROOT / "tools/ci/css_instrumented_fuzz.py", helper)
            regression_paths = ["fuzz/regressions/css_parser/" + name
                                for name in CSS_QUALIFIER.REGRESSION_INPUTS["css_parser"]]
            for regression_path in regression_paths:
                regression = repo / regression_path
                regression.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(ROOT / regression_path, regression)
            subprocess.run(["git", "-C", str(repo), "add", ".github/workflows/ci.yml",
                            "tools/ci/css_instrumented_fuzz.py", *regression_paths], check=True)
            subprocess.run(["git", "-C", str(repo), "-c", "user.name=Fixture",
                            "-c", "user.email=fixture@example.invalid", "commit",
                            "-qm", "fixture"], check=True)
            sha = subprocess.check_output(["git", "-C", str(repo), "rev-parse", "HEAD"], text=True).strip()
            tree = subprocess.check_output(["git", "-C", str(repo), "rev-parse", "HEAD^{tree}"], text=True).strip()
            evidence_dir = runner / "css-instrumented-7-2/evidence"
            evidence_dir.mkdir(parents=True)
            manifest = evidence_dir / "qualification.json"
            output = base / "outputs"
            environment = {"RUNNER_TEMP": str(runner), "GITHUB_RUN_ID": "7",
                           "GITHUB_RUN_ATTEMPT": "2", "GITHUB_SHA": sha,
                           "GITHUB_WORKFLOW_SHA": sha,
                           "GITHUB_WORKFLOW_REF": CSS_QUALIFIER.REPOSITORY + "/" +
                           CSS_QUALIFIER.WORKFLOW + "@refs/heads/master",
                           "GITHUB_EVENT_NAME": "push", "PR_HEAD_SHA": "", "PR_BASE_SHA": "",
                           "GITHUB_OUTPUT": str(output), "ARTIFACT_ID": "765",
                           "ARTIFACT_DIGEST": "b" * 64}
            source = {"sha": sha, "tree": tree,
                      "workflow_sha256": hashlib.sha256(workflow.read_bytes()).hexdigest(),
                      "locks": CSS_QUALIFIER.LOCK_SHA256,
                      "inputs": {name: {filename: digest for filename, (_size, digest) in rows.items()}
                                 for name, (_seed, rows) in CSS_QUALIFIER.INPUTS.items()},
                      "regression_inputs": {name: {filename: digest for filename, (_size, digest) in rows.items()}
                                            for name, rows in CSS_QUALIFIER.REGRESSION_INPUTS.items()}}
            inputs = {name: {"count": len(rows),
                             "entries": {filename: {"bytes": size, "sha256": digest}
                                         for filename, (size, digest) in rows.items()},
                             "regression_count": len(CSS_QUALIFIER.REGRESSION_INPUTS[name]),
                             "regressions": {filename: {"bytes": size, "sha256": digest}
                                             for filename, (size, digest) in CSS_QUALIFIER.REGRESSION_INPUTS[name].items()},
                             "effective_count": len(rows) + len(CSS_QUALIFIER.REGRESSION_INPUTS[name]),
                             "excluded": ["README.md"]}
                      for name, (_seed, rows) in CSS_QUALIFIER.INPUTS.items()}
            targets = {}
            compiler_flags = ["-Zsanitizer=address", "-Cpasses=sancov-module",
                              "-Cllvm-args=-sanitizer-coverage-level=4",
                              "-Cllvm-args=-sanitizer-coverage-inline-8bit-counters",
                              "-Cllvm-args=-sanitizer-coverage-pc-table", "-Cdebug-assertions"]
            runtime_output = ("INFO: Loaded 1 modules (17 inline 8-bit counters)\n"
                              "INFO: Loaded 1 PC tables (17 PCs)\n"
                              "#1 INITED cov: 3 ft: 4 rss: 32Mb\n"
                              "#128 DONE cov: 3 ft: 4 rss: 32Mb\nDone 128 runs in 0 second(s)\n")
            operation = Path("/owned/css-instrumented-fixture")
            deps = operation / "target" / CSS_QUALIFIER.TARGET_TRIPLE / "release/deps"
            css_rlib = deps / "libcss-fixture.rlib"
            rustc = sys.executable
            host_cargo = "/host/cargo"
            rustup = host_cargo + "/bin/rustup"
            css_args = [rustc, "--crate-name", "css", "--edition=2021",
                        str(operation / "source/crates/css/src/lib.rs"), "--crate-type", "lib",
                        "--out-dir", str(deps), *compiler_flags, "-Cextra-filename=-fixture"]
            def target_args(name):
                return [rustc, "--crate-name", name, "--edition=2021",
                        "fuzz_targets/" + name + ".rs", "--out-dir", str(deps),
                        "--extern", "css=" + str(css_rlib), *compiler_flags,
                        "-Cextra-filename=-fixture"]
            def compiler_log(name):
                commands = ([css_args] if name == "css_tokenizer" else []) + [target_args(name)]
                return "".join("Running `" + shlex.join(args) + "`\n" for args in commands)
            binary_symbols = ("00000001 T __asan_init\n"
                              "00000002 T __sanitizer_cov_8bit_counters_init\n"
                              "00000003 T __sanitizer_cov_pcs_init\n")
            binary_sections = "[ 1] __sancov_cntrs PROGBITS\n[ 2] __sancov_pcs PROGBITS"
            for index, (name, (seed, _rows)) in enumerate(CSS_QUALIFIER.INPUTS.items()):
                binary = operation / "target" / CSS_QUALIFIER.TARGET_TRIPLE / "release" / name
                corpus_rows = {filename: {"bytes": size, "sha256": digest}
                               for filename, (size, digest) in _rows.items()}
                regression_rows = {filename: {"bytes": size, "sha256": digest}
                                   for filename, (size, digest) in CSS_QUALIFIER.REGRESSION_INPUTS[name].items()}
                directory_identities = {key: {"device": 1, "inode": inode}
                                        for key, inode in (("root", 1), ("corpus_root", 2),
                                                           ("regressions_root", 3),
                                                           ("corpus", 4 + index),
                                                           ("regressions", 7 + index))}
                admission = {"directories": [str(operation / "corpus" / name)] +
                             ([str(operation / "regressions" / name)] if regression_rows else []),
                             "directory_identities": directory_identities,
                             "corpus": corpus_rows, "regressions": regression_rows,
                             "effective_count": len(corpus_rows) + len(regression_rows),
                             "generated_corpus": []}
                targets[name] = {"seed": seed,
                                 "build": {"target": name, "sha256": "a" * 64,
                                           "binary": str(binary), "css_rlib": str(css_rlib),
                                           "css_rlib_sha256": "c" * 64,
                                           "compiler_log": compiler_log(name)},
                                 "instrumentation": {"compiled_executable_sha256": "a" * 64,
                                                     "compiled_executable": str(deps / (name + "-fixture")),
                                                     "css_rlib_sha256": "c" * 64,
                                                     "css_rlib": str(css_rlib),
                                                     "compiler_sha256": CSS_QUALIFIER.sha256(Path(rustc)),
                                                     "target_rustc": target_args(name),
                                                     "css_rustc": css_args,
                                                     "target_source_context": CSS_QUALIFIER.prove_compiler_command(
                                                         target_args(name), operation, name,
                                                         {"rustc": rustc}, deps, str(css_rlib)),
                                                     "css_source_context": CSS_QUALIFIER.prove_compiler_command(
                                                         css_args, operation, "css",
                                                         {"rustc": rustc}, deps),
                                                     "css_rebuilt": name == "css_tokenizer",
                                                     "symbols": binary_symbols,
                                                     "sections": binary_sections},
                                 "run": {"argv": [str(binary), str(operation / "corpus" / name),
                                                  *([str(operation / "regressions" / name)]
                                                    if CSS_QUALIFIER.REGRESSION_INPUTS[name] else []),
                                                  f"-seed={seed}", "-runs=128", "-timeout=5",
                                                  "-max_total_time=60", "-rss_limit_mb=2048",
                                                  "-exact_artifact_path=" + str(operation / "artifacts" /
                                                                                (name + "-failure"))],
                                         "stdout": "", "stderr": runtime_output,
                                         "exit": 0, "failure": None, "seconds": 1.0, "low_disk": False,
                                         "core_dump_soft_limit": 0,
                                         "direct_environment": {"CXX": rustc, "CC": rustc,
                                                                "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER": rustc,
                                                                "CARGO_HOME": str(operation / "cargo-home"),
                                                                "CARGO_TARGET_DIR": str(operation / "target"),
                                                                "RUSTUP_HOME": "/host/rustup"},
                                         "working_directory": str(operation / "tmp"),
                                         "input_before_run": admission,
                                         "disk_monitor_failure": None,
                                         "disk_samples": [{"free_bytes": CSS_QUALIFIER.INITIAL_FREE}],
                                         "cleanup": {"leader_reaped": True,
                                                     "verified_absent": True, "failure": None}},
                                 "acceptance": {"executions": 128, "runtime_feedback": True,
                                                "max_reported_rss_mib": 32,
                                                "registration": {"counters": ["1", "17"],
                                                                 "pc_tables": ["1", "17"]},
                                                "generated_corpus": [],
                                                "corpus_after_run": corpus_rows,
                                                "directory_identities_after_run": copy.deepcopy(directory_identities),
                                                "regressions_after_run": {filename: {"bytes": size, "sha256": digest}
                                                                          for filename, (size, digest) in CSS_QUALIFIER.REGRESSION_INPUTS[name].items()}}}
            accepted = {"schema": CSS_QUALIFIER.SCHEMA,
                        "state": "PASS", "identity": {
                            **source, "repository": CSS_QUALIFIER.REPOSITORY, "event": "push",
                            "run_id": "7", "attempt": "2", "pr_head": "", "pr_base": "",
                            "workflow_ref": environment["GITHUB_WORKFLOW_REF"],
                            "workflow_sha": sha,
                            "workflow_blob": subprocess.check_output(
                                ["git", "-C", str(repo), "rev-parse", sha + ":.github/workflows/ci.yml"],
                                text=True).strip(),
                            "runner": {"RUNNER_OS": "Linux", "RUNNER_ARCH": "X64",
                                       "ImageOS": "ubuntu24", "ImageVersion": "fixture"},
                            "host": {"sysname": "Linux", "release": "fixture", "machine": "x86_64"}},
                        "source_final": source, "export_final_verified": True,
                        "export": {"archive_sha256": "1" * 64, "archive_bytes": 100,
                                   "manifest": [{"path": ".github/workflows/ci.yml", "mode": "100644",
                                                 "git_blob": "2" * 40, "sha256": source["workflow_sha256"],
                                                 "bytes": len(workflow.read_bytes())}],
                                   "archive_command": {"exit": 0, "failure": None,
                                                       "cleanup": {"leader_reaped": True,
                                                                   "verified_absent": True,
                                                                   "failure": None},
                                                       "disk_samples": [{"free_bytes": CSS_QUALIFIER.INITIAL_FREE}]}},
                        "initial_free_bytes": CSS_QUALIFIER.INITIAL_FREE,
                        "tools": {"hashes": {name: CSS_QUALIFIER.sha256(Path(rustc))
                                             for name in ("rustc", "cargo", "rustup", "clang",
                                                          "clang++", "nm", "readelf", "cargo_fuzz")},
                                  "rustc": rustc, "cargo": rustc, "clang": rustc,
                                  "clang++": rustc, "rustup": rustup, "nm": rustc,
                                  "readelf": rustc, "cargo_fuzz": rustc,
                                  "rustup_home": "/host/rustup",
                                  "host_cargo_home": host_cargo,
                                  "versions": {
                                      **{name: "fixture " + name for name in
                                         ("cargo", "rustup", "clang", "clang++", "nm", "readelf")},
                                      "rustc": "rustc 1.94.0-nightly (ba2142a19 2025-12-07)\n"
                                               "host: x86_64-unknown-linux-gnu\nLLVM version: 21.1.0\n",
                                      "components": "\n".join(name + "-" + CSS_QUALIFIER.TARGET_TRIPLE
                                                            for name in CSS_QUALIFIER.COMPONENT_XZ),
                                      "target": CSS_QUALIFIER.TARGET_TRIPLE}},
                        "tools_final": {name: CSS_QUALIFIER.sha256(Path(rustc))
                                        for name in ("rustc", "cargo", "rustup", "clang",
                                                     "clang++", "nm", "readelf", "cargo_fuzz")},
                        "dependencies": {"cargo_fuzz_sha256": CSS_QUALIFIER.sha256(Path(rustc)),
                                         "registry_package_sha256": "c" * 64,
                                         "packaged_lock_sha256": "d" * 64,
                                         "locks": CSS_QUALIFIER.LOCK_SHA256,
                                         "resolved_nodes": 1, "resolved_packages": 1,
                                         "environment": {
                                             "CARGO_HOME": str(operation / "cargo-home"),
                                             "CARGO_TARGET_DIR": str(operation / "tool-build"),
                                             "RUSTUP_TOOLCHAIN": CSS_QUALIFIER.NIGHTLY,
                                             "CARGO_NET_OFFLINE": "true"}},
                        "commands": [{"argv": ["cargo", "fuzz", "build", name],
                                      "exit": 0, "failure": None,
                                      "cleanup": {"leader_reaped": True, "verified_absent": True},
                                      "disk_samples": [{"free_bytes": CSS_QUALIFIER.INITIAL_FREE}]}
                                     for name in CSS_QUALIFIER.INPUTS],
                        "inputs": inputs, "targets": targets,
                        "cleanup": [{"path": path, "verified_absent": True} for path in
                                    ("source", "cargo-home", "tools", "tool-build",
                                     "target", "corpus", "regressions", "artifacts", "tmp")],
                        "failure_inputs": [], "primary_failure": None, "secondary_failures": []}
            accepted["commands"] = []
            for index, argv in enumerate(CSS_QUALIFIER.expected_command_argv(
                    operation, accepted["tools"])):
                command = {"argv": argv, "exit": 0, "failure": None,
                           "cleanup": {"leader_reaped": True, "verified_absent": True,
                                       "failure": None},
                           "disk_samples": [{"free_bytes": CSS_QUALIFIER.INITIAL_FREE}]}
                if 2 <= index < 16:
                    command["selected_environment"] = {
                        "CARGO_HOME": host_cargo,
                        "RUSTUP_HOME": "/host/rustup" if index > 2 else None,
                        "RUSTUP_TOOLCHAIN": None, "RUSTC": None,
                        "PATH_PREFIX": host_cargo + "/bin"}
                if 16 <= index < 20:
                    private = CSS_QUALIFIER.controlled_env(operation, accepted["tools"])
                    private["CARGO_TARGET_DIR"] = str(operation / "tool-build")
                    private["CARGO_NET_OFFLINE"] = "true" if index == 19 else "false"
                    command["selected_environment"] = CSS_QUALIFIER.private_environment_identity(
                        private)
                if argv[1:3] == ["show", "home"]:
                    command["stdout"] = "/host/rustup\n"
                if argv[1:] == ["--version"] and argv[0] == accepted["tools"]["cargo_fuzz"]:
                    command["stdout"] = "cargo-fuzz 0.13.1\n"
                if argv[1:3] == ["fuzz", "build"]:
                    name = argv[3]
                    command["compiler_log_sha256"] = hashlib.sha256(
                        compiler_log(name).encode()).hexdigest()
                    private = CSS_QUALIFIER.controlled_env(operation, accepted["tools"])
                    private["CARGO_NET_OFFLINE"] = "true"
                    command["selected_environment"] = CSS_QUALIFIER.private_environment_identity(
                        private)
                if argv[1:3] == ["-g", "--defined-only"]:
                    command["stdout_sha256"] = hashlib.sha256(binary_symbols.encode()).hexdigest()
                    command["stdout"] = "<retained in instrumentation witness>"
                if argv[1:3] == ["-W", "-S"]:
                    command["stdout_sha256"] = hashlib.sha256(binary_sections.encode()).hexdigest()
                    command["stdout"] = "<retained in instrumentation witness>"
                accepted["commands"].append(command)
            accepted["export"]["manifest"] = CSS_QUALIFIER.git_expected_manifest(repo)
            manifest.write_text(json.dumps(accepted))
            accepted_run = bash(INSTRUMENTED_OUTPUTS, environment, repo)
            self.assertEqual(accepted_run.returncode, 0, accepted_run.stdout + accepted_run.stderr)
            self.assertIn("qualified_sha=" + sha, output.read_text())
            for change in ({"state": "FAIL"}, {"identity": {"sha": sha, "tree": tree, "attempt": "1"}},
                           {"targets": {"css_tokenizer": targets["css_tokenizer"]}},
                           {"cleanup": []}):
                with self.subTest(change=change):
                    output.unlink(missing_ok=True)
                    manifest.write_text(json.dumps({**accepted, **change}))
                    self.assertNotEqual(bash(INSTRUMENTED_OUTPUTS, environment, repo).returncode, 0)
                    self.assertFalse(output.exists())
            def missing_target(row):
                row["targets"].pop("css_cascade")
            def missing_acceptance(row):
                row["targets"]["css_parser"].pop("acceptance")
            def contradictory_count(row):
                row["targets"]["css_tokenizer"]["acceptance"]["executions"] = 127
            def uncertain_cleanup(row):
                row["targets"]["css_cascade"]["run"]["cleanup"]["verified_absent"] = False
            def wrong_run(row):
                row["identity"]["run_id"] = "8"
            def wrong_workflow(row):
                row["identity"]["workflow_ref"] += "-wrong"
            def wrong_source(row):
                row["source_final"]["tree"] = "f" * 40
            def missing_tools(row):
                row["tools_final"] = {}
            def missing_input(row):
                row["inputs"]["css_parser"]["entries"].pop("at-rule-media")
            def missing_source_input_identity(row):
                row["identity"]["inputs"] = {}
                row["source_final"]["inputs"] = {}
            def missing_regression_source_identity(row):
                row["identity"].pop("regression_inputs")
                row["source_final"].pop("regression_inputs")
            def wrong_regression_source_identity(row):
                row["identity"]["regression_inputs"]["css_parser"]["unterminated-function-brace-eof"] = "0" * 64
                row["source_final"]["regression_inputs"]["css_parser"]["unterminated-function-brace-eof"] = "0" * 64
            def missing_second_regression_source_identity(row):
                row["identity"]["regression_inputs"]["css_parser"].pop("discarded-rule-declaration-count")
            def wrong_second_regression_source_identity(row):
                row["identity"]["regression_inputs"]["css_parser"]["discarded-rule-declaration-count"] = "0" * 64
                row["source_final"]["regression_inputs"]["css_parser"]["discarded-rule-declaration-count"] = "0" * 64
            def missing_copied_regression(row):
                row["inputs"]["css_parser"]["regressions"] = {}
            def wrong_copied_regression_hash(row):
                row["inputs"]["css_parser"]["regressions"]["unterminated-function-brace-eof"]["sha256"] = "0" * 64
            def missing_second_copied_regression(row):
                row["inputs"]["css_parser"]["regressions"].pop("discarded-rule-declaration-count")
            def wrong_second_copied_regression_hash(row):
                row["inputs"]["css_parser"]["regressions"]["discarded-rule-declaration-count"]["sha256"] = "0" * 64
            def wrong_effective_count(row):
                row["inputs"]["css_parser"]["effective_count"] = 5
            def missing_post_run_regression(row):
                row["targets"]["css_parser"]["acceptance"].pop("regressions_after_run")
            def missing_pre_execution_inventory(row):
                row["targets"]["css_parser"]["run"].pop("input_before_run")
            def wrong_pre_execution_count(row):
                row["targets"]["css_parser"]["run"]["input_before_run"]["effective_count"] = 5
            def extra_pre_execution_corpus(row):
                row["targets"]["css_parser"]["run"]["input_before_run"]["corpus"]["extra"] = {
                    "bytes": 1, "sha256": "0" * 64}
            def wrong_pre_execution_regression(row):
                row["targets"]["css_parser"]["run"]["input_before_run"]["regressions"].clear()
            def missing_second_pre_execution_regression(row):
                row["targets"]["css_parser"]["run"]["input_before_run"]["regressions"].pop(
                    "discarded-rule-declaration-count")
            def wrong_pre_execution_order(row):
                directories = row["targets"]["css_parser"]["run"]["input_before_run"]["directories"]
                directories.reverse()
            def changed_directory_after_execution(row):
                row["targets"]["css_parser"]["acceptance"]["directory_identities_after_run"]["corpus"]["inode"] += 1
            def changed_shared_input_parent_between_targets(row):
                row["targets"]["css_parser"]["run"]["input_before_run"][
                    "directory_identities"]["corpus_root"]["inode"] += 1
            def missing_post_run_corpus(row):
                row["targets"]["css_parser"]["acceptance"].pop("corpus_after_run")
            def wrong_regression_directory_order(row):
                argv = row["targets"]["css_parser"]["run"]["argv"]
                argv[1], argv[2] = argv[2], argv[1]
            def unexpected_regression(row):
                row["inputs"]["css_tokenizer"]["regressions"]["unexpected"] = {"bytes": 1, "sha256": "0" * 64}
            def wrong_lock_identity(row):
                row["identity"]["locks"] = {}
                row["source_final"]["locks"] = {}
            def missing_commands(row):
                row["commands"] = []
            def missing_tool_phase(row):
                row["commands"].pop(2)
            def wrong_hosted_cargo_home(row):
                row["commands"][3]["selected_environment"]["CARGO_HOME"] = str(
                    operation / "cargo-home")
            def premature_bootstrap_toolchain(row):
                row["commands"][2]["selected_environment"]["RUSTUP_TOOLCHAIN"] = (
                    CSS_QUALIFIER.NIGHTLY)
            def missing_self_update_suppression(row):
                row["commands"][3]["argv"].remove("--no-self-update")
            def private_cargo_home_not_selected(row):
                row["commands"][16]["selected_environment"]["CARGO_HOME"] = host_cargo
            def private_compiler_proxy(row):
                row["commands"][18]["selected_environment"]["RUSTC"] = rustup
            def changed_build_flag(row):
                next(command for command in row["commands"] if command["argv"][:4] ==
                     [rustc, "fuzz", "build", "css_parser"])["argv"].remove("--debug-assertions")
            def missing_export(row):
                row.pop("export")
            def incomplete_export(row):
                row["export"]["manifest"].pop()
            def false_binary_witness(row):
                row["targets"]["css_parser"]["instrumentation"]["symbols"] = "defined"
                next(command for command in row["commands"] if command["argv"] ==
                     [rustc, "-g", "--defined-only", str(operation / "target" /
                      CSS_QUALIFIER.TARGET_TRIPLE / "release/css_parser")])[
                          "stdout_sha256"] = hashlib.sha256(b"defined").hexdigest()
            def missing_coverage_pass(row):
                row["targets"]["css_tokenizer"]["instrumentation"]["target_rustc"].remove(
                    "-Cpasses=sancov-module")
            def contradictory_runtime(row):
                row["targets"]["css_cascade"]["run"]["stderr"] = "#128 DONE\n"
            def wrong_run_arguments(row):
                row["targets"]["css_parser"]["run"]["argv"][2] = "-seed=1"
            def zero_disk_sample(row):
                row["targets"]["css_parser"]["run"]["disk_samples"][0]["free_bytes"] = 0
            def failed_command_cleanup(row):
                row["commands"][0]["cleanup"]["failure"] = "uncertain"
            def malformed_consistent_compiler_hash(row):
                row["tools"]["hashes"]["rustc"] = "not-a-hash"
                row["tools_final"]["rustc"] = "not-a-hash"
                for target in row["targets"].values():
                    target["instrumentation"]["compiler_sha256"] = "not-a-hash"
            def incomplete_retention(row):
                row["retention_incomplete"] = True
                row["unretained_failure_input"] = {"name": "css_parser-failure",
                                                    "full_bytes_retained": False}
            def missing_compiled_output(row):
                row["targets"]["css_parser"]["instrumentation"].pop("compiled_executable")
            def wrong_compiler_output(row):
                row["targets"]["css_parser"]["instrumentation"]["target_rustc"][
                    row["targets"]["css_parser"]["instrumentation"]["target_rustc"].index(
                        "--out-dir") + 1] = "/wrong/deps"
            def missing_raw_compiler_log(row):
                row["targets"]["css_parser"]["build"].pop("compiler_log")
            def wrong_compiler_log_sha(row):
                next(command for command in row["commands"] if command["argv"][:4] ==
                     [rustc, "fuzz", "build", "css_parser"])["compiler_log_sha256"] = "f" * 64
            def wrong_relative_source(row):
                target = row["targets"]["css_parser"]
                target["instrumentation"]["target_rustc"][4] = "../wrong/css_parser.rs"
                target["instrumentation"]["target_source_context"]["source_arg"] = (
                    "../wrong/css_parser.rs")
                target["build"]["compiler_log"] = target["build"]["compiler_log"].replace(
                    "fuzz_targets/css_parser.rs", "../wrong/css_parser.rs")
                next(command for command in row["commands"] if command["argv"][:4] ==
                     [rustc, "fuzz", "build", "css_parser"])["compiler_log_sha256"] = (
                         hashlib.sha256(target["build"]["compiler_log"].encode()).hexdigest())
            def reused_css_artifact_drift(row):
                row["targets"]["css_parser"]["build"]["css_rlib_sha256"] = "f" * 64
                row["targets"]["css_parser"]["instrumentation"]["css_rlib_sha256"] = "f" * 64
            def wrong_direct_directory(row):
                row["targets"]["css_cascade"]["run"]["working_directory"] = "/unowned"
            def missing_generated_inventory(row):
                row["targets"]["css_parser"]["acceptance"].pop("generated_corpus")
            def malformed_generated_inventory(row):
                row["targets"]["css_parser"]["acceptance"]["generated_corpus"] = [
                    {"name": "../escape", "bytes": 1, "sha256": "not-a-hash"}]
            for mutation in (missing_target, missing_acceptance, contradictory_count,
                             uncertain_cleanup, wrong_run, wrong_workflow, wrong_source,
                             missing_tools, missing_input, missing_source_input_identity,
                             missing_regression_source_identity, wrong_regression_source_identity,
                             missing_second_regression_source_identity,
                             wrong_second_regression_source_identity,
                             missing_copied_regression, wrong_copied_regression_hash,
                             missing_second_copied_regression,
                             wrong_second_copied_regression_hash,
                             wrong_effective_count, missing_post_run_regression,
                             missing_pre_execution_inventory, wrong_pre_execution_count,
                             extra_pre_execution_corpus, wrong_pre_execution_regression,
                             missing_second_pre_execution_regression,
                             wrong_pre_execution_order, changed_directory_after_execution,
                             changed_shared_input_parent_between_targets,
                             missing_post_run_corpus,
                             wrong_regression_directory_order, unexpected_regression,
                             wrong_lock_identity, missing_commands, missing_export, incomplete_export,
                             missing_tool_phase, wrong_hosted_cargo_home,
                             premature_bootstrap_toolchain, missing_self_update_suppression,
                             private_cargo_home_not_selected, private_compiler_proxy,
                             changed_build_flag,
                             false_binary_witness, missing_coverage_pass,
                             contradictory_runtime, wrong_run_arguments,
                             zero_disk_sample, failed_command_cleanup,
                             malformed_consistent_compiler_hash, incomplete_retention,
                             missing_compiled_output, wrong_compiler_output,
                             missing_raw_compiler_log, wrong_compiler_log_sha,
                             wrong_relative_source, reused_css_artifact_drift,
                             wrong_direct_directory, missing_generated_inventory,
                             malformed_generated_inventory):
                with self.subTest(mutation=mutation.__name__):
                    output.unlink(missing_ok=True)
                    damaged = copy.deepcopy(accepted)
                    mutation(damaged)
                    manifest.write_text(json.dumps(damaged))
                    self.assertNotEqual(bash(INSTRUMENTED_OUTPUTS, environment, repo).returncode, 0)
                    self.assertFalse(output.exists())
            manifest.write_text(json.dumps(accepted))
            for key, value in (("ARTIFACT_ID", ""), ("ARTIFACT_DIGEST", "")):
                with self.subTest(key=key):
                    output.unlink(missing_ok=True)
                    self.assertNotEqual(bash(INSTRUMENTED_OUTPUTS,
                                             {**environment, key: value}, repo).returncode, 0)
                    self.assertFalse(output.exists())

    def test_master_push_only_allows_the_explicit_head_job_skip(self):
        results = self.successful_results()
        self.assertNotEqual(self.gate(results, "push").returncode, 0)
        results["streaming_head"] = {"result": "skipped", "outputs": {"qualified_sha": HEAD}}
        self.assertNotEqual(self.gate(results, "push").returncode, 0)
        results["streaming_head"]["outputs"] = {}
        self.assertEqual(self.gate(results, "push").returncode, 0)
        results["rust_release"]["result"] = "skipped"
        self.assertNotEqual(self.gate(results, "push").returncode, 0)

    def test_head_tree_is_independent_of_integration_tree_but_must_match_head_object(self):
        results = self.successful_results()
        self.assertNotEqual(INTEGRATION_TREE, HEAD_TREE)
        self.assertEqual(self.gate(results).returncode, 0)
        results["streaming_head"]["outputs"]["qualified_tree"] = INTEGRATION_TREE
        self.assertNotEqual(self.gate(results).returncode, 0)

    def test_missing_or_malformed_head_tree_and_unknown_events_fail(self):
        for value in (None, "", "not-a-tree"):
            results = self.successful_results()
            results["source_provenance"]["outputs"]["pr_head_tree"] = value
            self.assertNotEqual(self.gate(results).returncode, 0)
        self.assertNotEqual(self.gate(self.successful_results(), "workflow_dispatch").returncode, 0)

    def test_legacy_required_rust_context_cannot_bypass_the_final_gate(self):
        block = job_block("rust")
        self.assertIn("    name: Rust (ubuntu-latest)\n", block)
        self.assertIn("always()", block)
        self.assertEqual(re.findall(r"^      - ([a-z0-9_]+)$", block, re.MULTILINE), ["ci_qualification"])
        self.assertEqual(bash(LEGACY, {"QUALIFICATION_RESULT": "success"}).returncode, 0)
        for value in ("failure", "skipped", "cancelled", "timed_out", "neutral", ""):
            self.assertNotEqual(bash(LEGACY, {"QUALIFICATION_RESULT": value}).returncode, 0)
        self.assertNotEqual(bash(LEGACY, {}).returncode, 0)

    def test_guard_faults_propagate_through_both_gates(self):
        for name in ("streaming_integration", "streaming_head"):
            for fault in ("failure", "cancelled", "skipped", "timed_out", "missing", "no_result", "no_outputs", "wrong_sha", "wrong_tree"):
                with self.subTest(job=name, fault=fault):
                    results = self.successful_results()
                    if fault == "missing":
                        del results[name]
                    elif fault == "no_result":
                        del results[name]["result"]
                    elif fault == "no_outputs":
                        results[name]["outputs"] = {}
                    elif fault.startswith("wrong_"):
                        results[name]["outputs"]["qualified_" + fault[6:]] = "e" * 40
                    else:
                        results[name]["result"] = fault
                    rejected = self.gate(results)
                    self.assertNotEqual(rejected.returncode, 0)
                    self.assertNotIn("Every qualification succeeded", rejected.stdout)
                    status = "failure" if rejected.returncode else "success"
                    self.assertNotEqual(bash(LEGACY, {"QUALIFICATION_RESULT": status}).returncode, 0)

    def test_parallel_work_jobs_do_not_recreate_the_serial_chain(self):
        for name in SOURCE_JOBS | {"streaming_head"}:
            block = job_block(name)
            self.assertNotIn("    needs:", block)
            if name != "source_provenance":
                self.assertIn("      - *source_complete", block)
                self.assertIn("      - *integration_checkout\n      - *integration_identity\n      - *committed_preflight\n", block)
        self.assertIn("if: ${{ github.event_name == 'pull_request' }}", job_block("streaming_head"))
        self.assertIn("fetch-depth: 0", job_block("source_provenance"))

    def test_cache_namespaces_and_mutable_outputs_are_isolated(self):
        keys = []
        for name in SOURCE_JOBS | {"streaming_head"}:
            block = job_block(name)
            keys.append(re.search(r"^          key: (.+)$", block, re.MULTILINE)[1])
            self.assertIn("prefix-key: v1-ci-1458", block)
            self.assertNotIn("shared-key:", block)
            self.assertIn("cache-workspace-crates: 'false'", block)
            self.assertIn("cache-on-failure: 'false'", block)
            self.assertIn("cache-bin: 'false'", block)
        self.assertEqual(len(keys), len(set(keys)))
        self.assertIn("cache-targets: 'false'", job_block("streaming_head"))
        self.assertIn("cache-targets: 'false'", job_block("source_provenance"))
        self.assertIn('export CARGO_TARGET_DIR="$RUNNER_TEMP/ci-1458-pr-head-target"', HEAD_GUARD)
        self.assertNotIn("download-artifact", WORKFLOW)

    def test_installed_compiler_matches_the_repository_pin(self):
        pinned = tomllib.loads((ROOT / "rust-toolchain.toml").read_text())["toolchain"]["channel"]
        self.assertIn("toolchain: '" + pinned + "'", job_block("source_provenance"))
        for name in SOURCE_JOBS | {"streaming_head"}:
            if name != "source_provenance":
                self.assertIn("      - *pinned_toolchain", job_block(name))

    def test_workspace_lanes_replace_only_the_independently_required_guard(self):
        original = 'cargo test --workspace --lib --bins --tests --examples'
        suffix = ' --locked -- --skip aws::command::tests::native_procfs_ --skip runtime_parse_linear_streaming_guard'
        self.assertEqual(WORKSPACE_COMMANDS, {"default_workspace_tests": original + suffix,
                                             "html5_workspace_tests": original + ' --features html5' + suffix})
        block = job_block("streaming_integration")
        self.assertIn('DEFAULT_WORKSPACE_TEST_COMMAND: *default_workspace_tests', block)
        self.assertIn('HTML5_WORKSPACE_TEST_COMMAND: *html5_workspace_tests', block)
        for name in ("Record native streaming guard lane equivalence", "Audit streaming guard replacement inventories",
                     "Qualify streaming guard on integration source"):
            step = block.split('      - name: ' + name + '\n', 1)[1].split('      - ', 1)[0]
            self.assertNotRegex(step, r"(?m)^        (?:if|continue-on-error):")
        self.assertLess(block.index('Record native streaming guard lane equivalence'), block.index('Audit streaming guard replacement inventories'))
        self.assertLess(block.index('Audit streaming guard replacement inventories'), block.index('Qualify streaming guard on integration source'))
        self.assertLess(block.index('Qualify streaming guard on integration source'), block.index('      - *source_complete'))
        self.assertIn("--test\", \"perf_regression", LANES)
        self.assertNotIn('"-p", "runtime_parse"', LANES)

    def test_current_qualification_commands_have_explicit_owners(self):
        # Current qualification contract, independent of historical Git objects.
        # The successful original-command migration audit is retained as evidence.
        def commands(block):
            result = []
            lines = block.splitlines()
            for index, line in enumerate(lines):
                match = re.fullmatch(r"(?:      -|       ) run: (.+)", line)
                if not match:
                    continue
                command = match[1]
                if command == "|":
                    body = []
                    for row in lines[index + 1:]:
                        if row.strip() and not row.startswith("          "):
                            break
                        body.append(row)
                    command = textwrap.dedent("\n".join(body)).strip()
                command = re.sub(r"^&\w+ ", "", command)
                command = re.sub(r"\\\n\s*", " ", command)
                result.extend(line.strip() for line in command.splitlines()
                              if re.match(r"\s*(?:cargo|make|bash|python3?|env) ", line))
            return {tuple(shlex.split(re.sub(r" --timings(?=\s|$)", "", c))) for c in result}

        owned = {
            "source_provenance": ['cargo fetch --locked', 'cargo fetch --manifest-path fuzz/Cargo.toml --locked',
                                  'make check-url-dependencies', 'make check-network-dependencies'],
            "rust_correctness": [
                'cargo fmt --all -- --check',
                'cargo clippy --workspace --all-targets --locked -- -D warnings',
                'cargo clippy -p browser --all-targets --features conformance-observation --locked -- -D warnings',
                'cargo clippy --workspace --all-targets --features html5 --locked -- -D warnings',
                'cargo clippy --workspace --all-targets --features "html5 html5-fuzzing parser-conformance parser_invariants parser-failure-injection" --locked -- -D warnings',
                'cargo build --workspace --all-targets --locked',
                *WORKSPACE_COMMANDS.values(),
                'cargo test -p html --test html5_parser_conformance --features parser-conformance --locked',
                'make test-html5-external-fixtures', 'make test-html5-parser-fatal-failures',
                'cargo test -p html --test html5_golden_tree_builder --features "html5 dom-snapshot parser-conformance" --locked',
                'cargo test -p html --test html5_golden_tree_builder_patches --features html5 --locked',
                'cargo test -p html --test html5_smoke_real_pages --features "html5 dom-snapshot" --locked',
                'cargo test -p html --test html5_rawtext_script_regressions --features "html5 dom-snapshot parser_invariants" --locked',
                'cargo test -p html --test html5_pipeline_regressions --features "html5 html5-fuzzing dom-snapshot parser_invariants" --locked',
                'cargo test -p html --test wpt_html5_tree_builder --features "html5 dom-snapshot" --locked',
                'cargo build --workspace --all-targets --features html5 --locked', 'make html-entities-check'],
            "rust_release": ['python3 -I -B tools/ci/aj10_assembly.py build --lane release --evidence "$RUNNER_TEMP/aj10-release-$GITHUB_RUN_ID-$GITHUB_RUN_ATTEMPT"', 'cargo build --workspace --release --features html5 --locked',
                             'make qualify-network-release', 'cargo bench -p html --bench html_bench --features html5 --no-run --locked',
                             'make compile-css-benches',
                             'cargo run -p browser --example aj5_document_probe --features conformance-observation --release --locked'],
            "rust_conformance": ['python3 -I -B tools/ci/aj10_assembly.py build --lane debug --evidence "$RUNNER_TEMP/aj10-debug-$GITHUB_RUN_ID-$GITHUB_RUN_ATTEMPT"', 'make conformance-addressing', 'make conformance-ci'],
            "ag4_nonbillable": ['python -m pip install --require-hashes -r crates/conformance/aws/requirements.lock',
                                'python -m unittest discover -s crates/conformance/aws/tests -v',
                                'python -m unittest discover -s tools/conformance/tests -v'],
        }
        for job, required in owned.items():
            actual = commands(job_block(job))
            for command in required:
                self.assertIn(tuple(shlex.split(command)), actual, (job, command))

        fuzz = {
            'html5_tokenizer_fuzz_smoke': ['html5_tokenizer_fuzz_smoke'],
            'html5_tokenizer_script_data_fuzz_smoke': ['html5_tokenizer_script_data_fuzz_smoke'],
            'html5_tokenizer_rawtext_fuzz_smoke': ['html5_tokenizer_rawtext_fuzz_smoke'],
            'html5_tokenizer_rcdata_fuzz_smoke': ['html5_tokenizer_rcdata_fuzz_smoke'],
            'html5_tree_builder_token_fuzz_smoke': ['html5_tree_builder_tokens_fuzz_smoke'],
            'html5_pipeline_fuzz_smoke': ['html5_pipeline_fuzz_smoke'],
            'css_syntax_fuzz_smoke': ['css_tokenizer_fuzz_smoke', 'css_parser_fuzz_smoke'],
            'css_pipeline_fuzz_smoke': ['css_selector_parser_fuzz_smoke', 'css_selector_matching_fuzz_smoke', 'css_cascade_fuzz_smoke', 'css_values_fuzz_smoke'],
        }
        for job, scripts in fuzz.items():
            for script in scripts:
                self.assertIn(tuple(shlex.split(f'bash ./tools/ci/{script}.sh 2>&1 | tee ci_artifacts/{script}.log')), commands(job_block(job)))
        self.assertIn(tuple(shlex.split('cargo test -p css --features css-fuzzing --test css_fuzz_regressions --locked 2>&1 | tee ci_artifacts/css_fuzz_regressions.log')),
                      commands(job_block('css_fuzz_regressions')))

        native = commands(job_block('ag2_linux_chromium'))
        for command in ('cargo build -p borrowser-conformance --locked 2>&1 | tee "$AG2_EVIDENCE/build.log"',
                        'cargo clippy -p borrowser-conformance --all-targets --locked -- -D warnings 2>&1 | tee "$AG2_EVIDENCE/clippy.log"',
                        'cargo test -p borrowser-conformance --locked native_ -- --nocapture 2>&1 | tee "$AG2_EVIDENCE/native.log"',
                        'cargo test -p borrowser-conformance --locked -- --test-threads=1 --nocapture 2>&1 | tee "$AG2_EVIDENCE/conformance.log"',
                        'cargo run -p borrowser-conformance --locked -- --chromium > "$AG2_EVIDENCE/captures.json" 2> "$AG2_EVIDENCE/capture.stderr"',
                        'cargo run -p borrowser-conformance --locked -- --compare canvas/cascade > "$AG2_EVIDENCE/comparison.json" 2> "$AG2_EVIDENCE/comparison.stderr"'):
            self.assertIn(tuple(shlex.split(command)), native)
        for target, test, serial in (
            ('--bin borrowser-conformance', 'chromium::tests::real_chromium_capture_and_scripts', True),
            ('--bin borrowser-conformance', 'chromium::tests::real_chromium_lifecycle_and_topology', True),
            ('--bin borrowser-conformance', 'comparison::tests::real_chromium_comparison_composition', True),
            ('--bin borrowser-conformance', 'chromium::tests::real_chromium_ag5_read_only_inspection', True),
            ('--bin borrowser-conformance', 'chromium::tests::real_chromium_ag5_profile', True),
            ('--test chromium_cli', 'real_chromium_cli_has_stable_independent_observations', False),
            ('--test comparison_cli', 'real_chromium_combined_cli_is_stable_and_selects_exactly', False),
            ('--bin borrowser-conformance', 'chromium::tests::real_chromium_ag7_inert_links', True),
            ('--test comparison_cli', 'real_chromium_ag7_scoped_relationships', False),
        ):
            arguments = '--exact --ignored ' + ('--test-threads=1 ' if serial else '') + '--nocapture'
            command = f'cargo test -p borrowser-conformance --locked {target} {test} -- {arguments} 2>&1 | tee -a "$AG2_EVIDENCE/conformance.log"'
            self.assertIn(tuple(shlex.split(command)), native)
        self.assertIn(tuple(shlex.split('cargo test -p borrowser-conformance --locked --test comparison_cli ag8_real_chromium_suites_are_stable -- --exact --ignored --nocapture --test-threads=1 2>&1 | tee -a "$AG2_EVIDENCE/conformance.log"')), native)
        self.assertIn(tuple(shlex.split('env TMPDIR="$RUNNER_TEMP/ag2-profiles" BORROWSER_AG4_GUEST_HARNESS="$PWD/target/debug/borrowser-conformance" python3 -m unittest discover -s crates/conformance/aws/tests -p test_guest_capture.py 2>&1 | tee -a "$AG2_EVIDENCE/conformance.log"')), native)

    def test_each_build_job_retains_its_own_timing_reports(self):
        for name in ("rust_correctness", "rust_release", "rust_conformance"):
            block = job_block(name)
            if name == "rust_conformance":
                from runpy import run_path
                builder = run_path("tools/ci/aj10_assembly.py")["build_command"]
                self.assertIn("--timings", builder("debug"))
            else:
                self.assertIn(" --timings", block)
            self.assertIn("path: target/cargo-timings/", block)
            self.assertIn("if-no-files-found: error", block)
        self.assertIn("--message-format=json --timings", HEAD_GUARD)
        for name in ("streaming_integration", "streaming_head"):
            self.assertIn("if-no-files-found: error", job_block(name))


class ExactHeadGuard(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="ci-1458-fixture-")
        self.addCleanup(self.temporary.cleanup)
        self.directory = Path(self.temporary.name)
        self.repo = self.directory / "repo"
        self.repo.mkdir()
        self.runtime = self.directory / "runner"
        self.runtime.mkdir()
        self.environment = dict(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
                                GIT_AUTHOR_NAME="Fixture", GIT_AUTHOR_EMAIL="fixture@example.invalid",
                                GIT_COMMITTER_NAME="Fixture", GIT_COMMITTER_EMAIL="fixture@example.invalid",
                                GIT_AUTHOR_DATE="2001-01-01T00:00:00+0000",
                                GIT_COMMITTER_DATE="2001-01-01T00:00:00+0000",
                                CARGO_NET_OFFLINE="true", CARGO_INCREMENTAL="0",
                                DEFAULT_WORKSPACE_TEST_COMMAND=WORKSPACE_COMMANDS["default_workspace_tests"],
                                HTML5_WORKSPACE_TEST_COMMAND=WORKSPACE_COMMANDS["html5_workspace_tests"],
                                RUNNER_TEMP=str(self.runtime), GITHUB_OUTPUT=str(self.runtime / "outputs"))
        self.git("init", "-q")
        self.git("config", "core.hooksPath", "/dev/null")
        self.git("config", "commit.gpgsign", "false")
        (self.repo / "Cargo.toml").write_text(
            '[workspace]\nmembers=["crates/runtime_parse", "crates/unrelated"]\nresolver="2"\n')
        pinned = tomllib.loads((ROOT / "rust-toolchain.toml").read_text())["toolchain"]["channel"]
        (self.repo / "rust-toolchain.toml").write_text('[toolchain]\nchannel="' + pinned + '"\nprofile="minimal"\n')
        self.crate = self.repo / "crates/runtime_parse"
        (self.crate / "src").mkdir(parents=True)
        (self.crate / "tests").mkdir()
        (self.crate / "Cargo.toml").write_text(
            '[package]\nname="runtime_parse"\nversion="0.0.0"\nedition="2024"\n'
            '[features]\ndefault=["html5"]\nhtml5=[]\n')
        (self.crate / "src/lib.rs").write_text('#[test]\nfn ordinary_unit_test() {}\n')
        (self.crate / "src/main.rs").write_text('fn main() {}\n#[test]\nfn ordinary_binary_test() {}\n')
        (self.crate / "tests/unrelated.rs").write_text('#[test]\nfn ordinary_integration_test() {}\n')
        self.other = self.repo / "crates/unrelated"
        (self.other / "src").mkdir(parents=True)
        (self.other / "tests").mkdir()
        (self.other / "Cargo.toml").write_text(
            '[package]\nname="unrelated"\nversion="0.0.0"\nedition="2024"\n'
            '[features]\ndefault=["html5"]\nhtml5=[]\n')
        (self.other / "src/lib.rs").write_text('#[test]\nfn another_unit_test() {}\n')
        (self.other / "tests/unrelated.rs").write_text('#[test]\nfn another_integration_test() {}\n')
        (self.crate / "tests/perf_regression.rs").write_text('#[test]\nfn seed_test() {}\n')
        (self.repo / "Cargo.lock").write_text(
            'version = 4\n[[package]]\nname = "runtime_parse"\nversion = "0.0.0"\n'
            '[[package]]\nname = "unrelated"\nversion = "0.0.0"\n')
        self.base = self.commit_fixture()

    def git(self, *arguments, cwd=None):
        result = subprocess.run(["git", *arguments], cwd=cwd or self.repo,
                                env=dict(os.environ, **self.environment),
                                capture_output=True, text=True, timeout=30, check=True)
        return result.stdout.strip()

    def commit_fixture(self, cwd=None):
        self.git("add", ".", cwd=cwd)
        self.git("commit", "-q", "-m", "Disposable qualification fixture", cwd=cwd)
        return self.git("rev-parse", "HEAD", cwd=cwd)

    def prepare_head(self, test_source, duplicate=False):
        test = self.crate / "tests/perf_regression.rs"
        test.write_text(test_source)
        if duplicate:
            (self.crate / "src/lib.rs").write_text(test_source)
        head = self.commit_fixture()
        self.git("reset", "--hard", self.base)
        self.git("merge", "--no-ff", "--no-commit", head)
        test.write_text('#[test]\nfn runtime_parse_linear_streaming_guard() { panic!("wrong source tree"); }\n')
        integration = self.commit_fixture()
        return head, integration

    def execute_head(self, head, integration, repository=None, fail_phase=None, head_override=None):
        repository = repository or self.repo
        environment = dict(self.environment, PR_HEAD_SHA=head_override or head, GITHUB_SHA=integration)
        binaries = self.directory / "bin"
        binaries.mkdir()
        wrapper = binaries / "timeout"
        wrapper.write_text('#!/bin/sh\nset -eu\ntest "$1" = --kill-after=10s\n'
                           'case "$2" in 10m|8m|30s) ;; *) exit 70 ;; esac\n'
                           + (f'if [ "$2" = {fail_phase} ]; then exit 124; fi\n' if fail_phase else '')
                           + 'shift 2\nexec "$@"\n')
        wrapper.chmod(0o755)
        environment["PATH"] = str(binaries) + os.pathsep + os.environ["PATH"]
        result = bash(HEAD_GUARD, environment, repository)
        self.assertEqual(self.git("rev-parse", "HEAD", cwd=repository), integration)
        self.assertEqual(self.git("status", "--porcelain", cwd=repository), "")
        output = Path(environment["GITHUB_OUTPUT"])
        return result, output.read_text() if output.exists() else "", head

    def run_head(self, test_source, duplicate=False, force_timeout=False, head_override=None):
        head, integration = self.prepare_head(test_source, duplicate)
        return self.execute_head(head, integration, fail_phase="8m" if force_timeout else None,
                                 head_override=head_override)

    def integration_environment(self, head, integration):
        return dict(self.environment, GITHUB_EVENT_NAME="pull_request", GITHUB_SHA=integration,
                    PR_BASE_SHA=self.base, PR_HEAD_SHA=head,
                    GITHUB_OUTPUT=str(self.runtime / "integration-outputs"))

    def test_executes_exact_head_with_separate_target_and_success_record(self):
        result, output, head = self.run_head('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(output, f"head_sha={head}\n")
        self.assertTrue((self.runtime / "ci-1458-pr-head-target").is_dir())
        self.assertFalse((self.repo / "target").exists())
        self.assertFalse((self.runtime / "ci-1458-pr-head").exists())
        artifact = json.loads((self.runtime / "ci-1458-evidence/pr-head-guard-artifact.json").read_text())["artifact"]
        self.assertEqual(artifact["target"]["name"], "perf_regression")
        self.assertEqual(artifact["target"]["kind"], ["test"])

    def test_disposable_cargo_workspace_uses_the_repository_compiler(self):
        pinned = tomllib.loads((ROOT / "rust-toolchain.toml").read_text())["toolchain"]["channel"]
        for command in (["rustc", "-vV"], ["cargo", "-vV"]):
            version = subprocess.run(command, cwd=self.repo, env=dict(os.environ, **self.environment),
                                     check=True, capture_output=True, text=True, timeout=30).stdout
            self.assertIn("release: " + pinned + "\n", version)

    def test_actual_cargo_listing_with_multiple_targets_and_execution_summaries(self):
        (self.crate / "tests/perf_regression.rs").write_text('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n')
        self.commit_fixture()
        command = ["cargo", "test", "--workspace", "--lib", "--bins", "--tests", "--examples", "--locked",
                   "runtime_parse_linear_streaming_guard", "--", "--exact"]
        for color in ("always", "never"):
            with self.subTest(cargo_term_color=color):
                environment = dict(os.environ, **self.environment,
                                   CARGO_TARGET_DIR=str(self.runtime / "multi-target"), CARGO_TERM_COLOR=color)
                listing = subprocess.run(command + ["--list", "--format", "terse"], cwd=self.repo,
                                         env=environment, capture_output=True, text=True, timeout=120, check=True)
                # Cargo colors diagnostics even when captured; remove only SGR styling.
                diagnostics = re.sub(r"\x1b\[[0-9;]*m", "", listing.stderr)
                if color == "always":
                    self.assertNotEqual(diagnostics, listing.stderr)
                else:
                    self.assertEqual(diagnostics, listing.stderr)
                self.assertGreaterEqual(diagnostics.count("Running "), 6)
                self.assertEqual(listing.stdout, "runtime_parse_linear_streaming_guard: test\n")
                execution = subprocess.run(command, cwd=self.repo, env=environment,
                                           capture_output=True, text=True, timeout=120, check=True)
                self.assertGreaterEqual(execution.stdout.count("test result: ok. 0 passed;"), 5)
                self.assertEqual(execution.stdout.count("test runtime_parse_linear_streaming_guard ... ok"), 1)

    def test_unrelated_tests_in_bound_target_may_be_filtered_without_losing_guard(self):
        result, output, head = self.run_head(
            '#[test]\nfn runtime_parse_linear_streaming_guard() {}\n'
            '#[test]\nfn another_regression() {}\n')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(output, f"head_sha={head}\n")
        self.assertIn("1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out;", result.stdout)

    def test_custom_harness_cannot_fabricate_libtest_qualification(self):
        manifest = self.crate / "Cargo.toml"
        manifest.write_text(manifest.read_text() + '\n[[test]]\nname="perf_regression"\n'
                            'path="tests/perf_regression.rs"\nharness=false\n')
        result, output, _ = self.run_head('''fn main() {
            if std::env::args().any(|arg| arg == "--list") {
                println!("runtime_parse_linear_streaming_guard: test");
            } else {
                println!("test runtime_parse_linear_streaming_guard ... ok");
                println!("test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s");
            }
        }
        ''')
        artifacts = [json.loads(line) for line in
                     (self.runtime / "ci-1458-evidence/pr-head-artifacts.jsonl").read_text().splitlines()]
        guard = next(a for a in artifacts if a.get("reason") == "compiler-artifact"
                     and a["target"]["name"] == "perf_regression")
        # On pinned Cargo 1.92.0, this field does not distinguish a custom harness.
        self.assertIs(guard["profile"]["test"], True)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(output, "")
        self.assertIn("standard libtest harness", result.stderr)
        self.assertFalse((self.runtime / "ci-1458-evidence/pr-head-guard.log").exists())

    def test_explicit_standard_harness_accepts_guard_and_filtered_tests(self):
        manifest = self.crate / "Cargo.toml"
        manifest.write_text(manifest.read_text() + '\n[[test]]\nname="perf_regression"\n'
                            'path="tests/perf_regression.rs"\nharness=true\n')
        result, output, head = self.run_head(
            '#[test]\nfn runtime_parse_linear_streaming_guard() {}\n'
            '#[test]\nfn another_regression() {}\n')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(output, f"head_sha={head}\n")
        self.assertIn("1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out;", result.stdout)

    def test_unrelated_custom_harness_does_not_reject_standard_guard(self):
        manifest = self.crate / "Cargo.toml"
        manifest.write_text(manifest.read_text() + '\n[[test]]\nname="unrelated_custom"\n'
                            'path="tests/unrelated_custom.rs"\nharness=false\n')
        (self.crate / "tests/unrelated_custom.rs").write_text('fn main() {}\n')
        result, output, head = self.run_head('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(output, f"head_sha={head}\n")

    def test_same_name_in_unit_test_target_cannot_qualify_missing_integration_test(self):
        (self.crate / "src/lib.rs").write_text('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n')
        result, output, _ = self.run_head('#[test]\nfn other_test() {}\n')
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(output, "")

    def test_same_name_in_different_package_cannot_qualify(self):
        (self.other / "src/lib.rs").write_text('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n')
        result, output, _ = self.run_head('#[test]\nfn other_test() {}\n')
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(output, "")

    def test_same_name_in_different_integration_target_cannot_qualify(self):
        (self.crate / "tests/unrelated.rs").write_text('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n')
        result, output, _ = self.run_head('#[test]\nfn other_test() {}\n')
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(output, "")

    def test_unrelated_diagnostics_cannot_impersonate_selected_test(self):
        manifest = self.other / "Cargo.toml"
        manifest.write_text(manifest.read_text() + '\n[[test]]\nname="diagnostic"\nharness=false\n')
        (self.other / "tests/diagnostic.rs").write_text(
            'fn main() { println!("runtime_parse_linear_streaming_guard: test"); }\n')
        result, output, _ = self.run_head('#[test]\nfn other_test() {}\n')
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(output, "")

    def test_zero_selected_tests_cannot_succeed(self):
        result, output, _ = self.run_head('#[test]\nfn runtime_parse_linear_streaming_guard_suffix() {}\n')
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(output, "")

    def test_ignored_guard_cannot_satisfy_qualification(self):
        result, output, _ = self.run_head('#[test]\n#[ignore]\nfn runtime_parse_linear_streaming_guard() {}\n')
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(output, "")

    def test_duplicate_selection_cannot_satisfy_qualification(self):
        result, output, _ = self.run_head('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n', duplicate=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(output, "")

    def test_guard_failure_survives_tee(self):
        result, output, _ = self.run_head('#[test]\nfn runtime_parse_linear_streaming_guard() { panic!("failure"); }\n')
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(output, "")

    def test_compilation_failure_cannot_satisfy_qualification(self):
        result, output, _ = self.run_head('this does not compile\n')
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(output, "")

    def test_execution_timeout_cannot_publish_success(self):
        result, output, _ = self.run_head('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n', force_timeout=True)
        self.assertEqual(result.returncode, 124)
        self.assertEqual(output, "")

    def test_preparation_timeout_cannot_publish_success(self):
        head, integration = self.prepare_head('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n')
        result, output, _ = self.execute_head(head, integration, fail_phase="10m")
        self.assertEqual(result.returncode, 124)
        self.assertEqual(output, "")

    def test_cleanup_failure_cannot_publish_success(self):
        head, integration = self.prepare_head('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n')
        result, output, _ = self.execute_head(head, integration, fail_phase="30s")
        self.assertEqual(result.returncode, 124)
        self.assertEqual(output, "")
        self.assertTrue((self.runtime / "ci-1458-pr-head").exists())

    def test_unknown_head_commit_cannot_fall_back_to_integration(self):
        result, output, _ = self.run_head('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n',
                                        head_override="0" * 40)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(output, "")
        self.assertFalse((self.runtime / "ci-1458-pr-head").exists())

    def test_worktree_creation_failure_cannot_publish_success(self):
        occupied = self.runtime / "ci-1458-pr-head"
        occupied.mkdir()
        (occupied / "existing.txt").write_text("preserve existing directory")
        result, output, _ = self.run_head('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n')
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(output, "")
        self.assertEqual((occupied / "existing.txt").read_text(), "preserve existing directory")

    def test_modified_head_source_cannot_publish_success(self):
        result, output, _ = self.run_head(
            '#[test]\nfn runtime_parse_linear_streaming_guard() { '
            'std::fs::write("src/lib.rs", "modified during execution").unwrap(); }\n')
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(output, "")

    def test_head_commit_changed_during_successful_test_cannot_publish_success(self):
        result, output, _ = self.run_head(
            '#[test]\nfn runtime_parse_linear_streaming_guard() { '
            'let result = std::process::Command::new("git").args(["reset", "--hard", "'
            + self.base + '"]).output().unwrap(); assert!(result.status.success()); }\n')
        self.assertIn("test runtime_parse_linear_streaming_guard ... ok", result.stdout)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(output, "")
        self.assertEqual(self.git("rev-parse", "HEAD", cwd=self.runtime / "ci-1458-pr-head"), self.base)

    def test_phase_limits_leave_explicit_headroom_inside_outer_timeout(self):
        settings = WORKFLOW.split("      - name: Qualify streaming guard on exact PR head\n", 1)[1]
        settings = settings.split("        run: |\n", 1)[0]
        outer = int(re.search(r"timeout-minutes: (\d+)", settings)[1]) * 60
        limits = re.findall(r"timeout --kill-after=(\d+)s (\d+)(m|s) ", HEAD_GUARD)
        self.assertEqual(len(limits), 3)
        maximum = sum(int(grace) + int(amount) * (60 if unit == "m" else 1)
                      for grace, amount, unit in limits)
        self.assertGreaterEqual(outer - maximum, 60)

    def test_integration_identity_requires_exact_merge_and_parent_order(self):
        head, integration = self.prepare_head('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n')
        for key, bad in (("GITHUB_SHA", self.base), ("PR_BASE_SHA", "0" * 40),
                         ("PR_HEAD_SHA", self.base)):
            with self.subTest(key=key):
                environment = self.integration_environment(head, integration)
                environment[key] = bad
                result = bash(INTEGRATION_PROGRAM, environment, self.repo)
                self.assertNotEqual(result.returncode, 0)
                self.assertFalse(Path(environment["GITHUB_OUTPUT"]).exists())
        environment = self.integration_environment(head, integration)
        result = bash(INTEGRATION_PROGRAM, environment, self.repo)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(Path(environment["GITHUB_OUTPUT"]).read_text(), f"integration_sha={integration}\n")

    def test_master_push_identity_does_not_require_pr_parents(self):
        environment = self.integration_environment("", self.base)
        environment.update(GITHUB_EVENT_NAME="push", PR_BASE_SHA="", PR_HEAD_SHA="")
        result = bash(INTEGRATION_PROGRAM, environment, self.repo)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(Path(environment["GITHUB_OUTPUT"]).read_text(), f"integration_sha={self.base}\n")

    def test_fork_head_is_available_from_targeted_merge_fetch_without_fork_remote(self):
        fork = self.directory / "fork"
        self.git("clone", "--no-local", "--quiet", str(self.repo), str(fork))
        (fork / "crates/runtime_parse/tests/perf_regression.rs").write_text(
            '#[test]\nfn runtime_parse_linear_streaming_guard() {}\n')
        head = self.commit_fixture(cwd=fork)
        self.git("fetch", "--quiet", str(fork), head)
        self.git("merge", "--no-ff", "--no-commit", head)
        (self.crate / "tests/perf_regression.rs").write_text(
            '#[test]\nfn runtime_parse_linear_streaming_guard() { panic!("integration is not the head"); }\n')
        integration = self.commit_fixture()
        origin = self.directory / "base-origin.git"
        self.git("clone", "--bare", "--no-local", "--quiet", str(self.repo), str(origin))
        branch = self.git("symbolic-ref", "HEAD")
        self.git("update-ref", branch, self.base, cwd=origin)
        self.git("update-ref", "refs/pull/7/merge", integration, cwd=origin)
        checkout = self.directory / "checkout"
        checkout.mkdir()
        self.git("init", "--quiet", cwd=checkout)
        self.git("remote", "add", "origin", origin.as_uri(), cwd=checkout)
        # Match checkout@v4: all ordinary history, then a targeted SHA fetch if absent.
        self.git("fetch", "--quiet", "--no-tags", "origin", "+refs/heads/*:refs/remotes/origin/*", cwd=checkout)
        absent = subprocess.run(["git", "cat-file", "-e", head + "^{commit}"], cwd=checkout,
                                capture_output=True, text=True, timeout=30)
        self.assertNotEqual(absent.returncode, 0)
        self.git("fetch", "--quiet", "--no-tags", "origin", integration, cwd=checkout)
        self.git("checkout", "--quiet", "--detach", integration, cwd=checkout)
        self.git("cat-file", "-e", head + "^{commit}", cwd=checkout)
        self.assertEqual(self.git("remote", cwd=checkout), "origin")
        environment = self.integration_environment(head, integration)
        result = bash(INTEGRATION_PROGRAM, environment, checkout)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        result, output, _ = self.execute_head(head, integration, repository=checkout)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(output, f"head_sha={head}\n")

    def test_lane_evidence_records_the_real_compiled_artifacts(self):
        (self.crate / "tests/perf_regression.rs").write_text('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n')
        self.commit_fixture()
        environment = dict(self.environment, CARGO_TARGET_DIR=str(self.runtime / "lane-target"))
        result = bash(LANES, environment, self.repo)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        report = json.loads((self.runtime / "ci-1458-evidence/lane-equivalence.json").read_text())
        self.assertTrue(report["same_guard_bytes"])
        self.assertEqual(report["executed_sha"], self.git("rev-parse", "HEAD"))
        self.assertEqual([lane["lane"] for lane in report["lanes"]], ["default", "html5", "narrow"])
        self.assertTrue(report["same_workspace_configurations"])
        self.assertTrue(report["narrow_configuration_subset"])
        self.assertTrue(report["narrow_guard_bytes_equal"])

    def test_unequal_lane_evidence_does_not_authorize_dropping_execution(self):
        manifest = self.crate / "Cargo.toml"
        manifest.write_text(manifest.read_text().replace('default=["html5"]', 'default=[]'))
        (self.crate / "tests/perf_regression.rs").write_text('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n')
        self.commit_fixture()
        environment = dict(self.environment, CARGO_TARGET_DIR=str(self.runtime / "lane-target"))
        result = bash(LANES, environment, self.repo)
        self.assertNotEqual(result.returncode, 0)
        report = json.loads((self.runtime / "ci-1458-evidence/lane-equivalence.json").read_text())
        self.assertFalse(report["same_guard_bytes"])
        self.assertFalse(report["same_workspace_configurations"])
        self.assertIn("workspace lane equivalence failed", result.stderr)

    def test_configuration_mismatch_is_fatal_even_when_guard_bytes_match(self):
        manifest = self.other / "Cargo.toml"
        manifest.write_text(manifest.read_text().replace('default=["html5"]', 'default=[]'))
        environment = self.integration_fixture('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n')
        failed = bash(LANES, environment, self.repo)
        self.assertNotEqual(failed.returncode, 0)
        report = json.loads((self.runtime / "ci-1458-evidence/lane-equivalence.json").read_text())
        self.assertTrue(report["same_guard_bytes"])
        self.assertFalse(report["same_workspace_configurations"])
        fixture = QualificationGate()
        results = fixture.successful_results()
        results["streaming_integration"] = {"result": "failure" if failed.returncode else "success", "outputs": {}}
        rejected = fixture.gate(results)
        self.assertNotEqual(rejected.returncode, 0)
        self.assertNotEqual(bash(LEGACY, {"QUALIFICATION_RESULT": "failure" if rejected.returncode else "success"}).returncode, 0)
        self.assertFalse(Path(environment["GITHUB_OUTPUT"]).exists())

    def test_guard_hash_mismatch_is_fatal_even_when_configurations_match(self):
        environment = self.integration_fixture('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n')
        binaries = self.directory / "cargo-wrapper"
        binaries.mkdir()
        wrapper = binaries / "cargo"
        wrapper.write_text('#!' + shutil.which("python3") + '\n'
                           'import json, subprocess, sys\n'
                           'from pathlib import Path\n'
                           'result = subprocess.run([' + repr(shutil.which("cargo")) + ', *sys.argv[1:]], capture_output=True)\n'
                           'if result.returncode == 0 and "--features" in sys.argv and "--no-run" in sys.argv:\n'
                           '    for line in result.stdout.splitlines():\n'
                           '        item = json.loads(line)\n'
                           '        if item.get("reason") == "compiler-artifact" and item["target"]["name"] == "perf_regression":\n'
                           '            with Path(item["executable"]).open("ab") as binary:\n'
                           '                binary.write(b"changed after real Cargo compilation")\n'
                           'sys.stdout.buffer.write(result.stdout)\n'
                           'sys.stderr.buffer.write(result.stderr)\n'
                           'sys.exit(result.returncode)\n')
        wrapper.chmod(0o755)
        environment["PATH"] = str(binaries) + os.pathsep + os.environ["PATH"]
        result = bash(LANES, environment, self.repo)
        self.assertNotEqual(result.returncode, 0)
        report = json.loads((self.runtime / "ci-1458-evidence/lane-equivalence.json").read_text())
        self.assertTrue(report["same_workspace_configurations"])
        self.assertFalse(report["same_guard_bytes"])
        self.assertIn("workspace lane equivalence failed", result.stderr)

    def test_narrow_workspace_recipe_keeps_features_that_package_scoping_loses(self):
        manifest = self.crate / "Cargo.toml"
        manifest.write_text(manifest.read_text() + 'instrumented=[]\n')
        manifest = self.other / "Cargo.toml"
        manifest.write_text(manifest.read_text() + '[dev-dependencies]\n'
                            'runtime_parse={path="../runtime_parse",features=["instrumented"]}\n')
        subprocess.run(["cargo", "generate-lockfile", "--offline"], cwd=self.repo,
                       env=dict(os.environ, **self.environment), check=True, capture_output=True, timeout=30)
        environment = self.integration_fixture(
            '#[test]\nfn runtime_parse_linear_streaming_guard() { assert!(cfg!(feature="instrumented")); }\n')
        result = bash(LANES, environment, self.repo)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        report = json.loads((self.runtime / "ci-1458-evidence/lane-equivalence.json").read_text())
        self.assertTrue(report["narrow_configuration_subset"])
        self.assertTrue(report["narrow_guard_bytes_equal"])
        for lane in report["lanes"]:
            self.assertIn("instrumented", lane["artifact"]["features"])
        package_only = subprocess.run(
            ["cargo", "test", "-p", "runtime_parse", "--test", "perf_regression", "--locked", "--no-run", "--message-format=json"],
            cwd=self.repo, env=dict(os.environ, **environment), check=True, capture_output=True, text=True, timeout=120)
        artifacts = [json.loads(line) for line in package_only.stdout.splitlines()]
        guard = next(a for a in artifacts if a.get("reason") == "compiler-artifact" and a["target"]["name"] == "perf_regression")
        self.assertNotIn("instrumented", guard["features"])
        self.assertNotEqual(hashlib.sha256(Path(guard["executable"]).read_bytes()).hexdigest(), report["lanes"][0]["sha256"])

    def integration_fixture(self, source):
        (self.crate / "tests/perf_regression.rs").write_text(source)
        (self.repo / ".gitignore").write_text("/target/\n")
        revision = self.commit_fixture()
        return dict(self.environment, GITHUB_SHA=revision, GITHUB_EVENT_NAME="push",
                    CARGO_TARGET_DIR=str(self.repo / "target"))

    def test_integration_guard_executes_only_the_bound_standard_test_and_completes_source(self):
        environment = self.integration_fixture(
            '#[test]\nfn runtime_parse_linear_streaming_guard() {}\n#[test]\nfn unrelated() {}\n')
        for program in (LANES, INVENTORIES, INTEGRATION_GUARD, COMPLETE):
            result = bash(program, environment, self.repo)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        output = Path(environment["GITHUB_OUTPUT"]).read_text()
        self.assertIn("qualified_sha=" + environment["GITHUB_SHA"], output)
        self.assertIn("qualified_tree=" + self.git("rev-parse", "HEAD^{tree}"), output)
        inventory = json.loads((self.runtime / "ci-1458-evidence/replacement-inventory.json").read_text())
        self.assertEqual([x["lane"] for x in inventory], ["default", "html5"])
        self.assertTrue(all(x["before_records"] - x["after_records"] == 1 for x in inventory))
        guard_log = (self.runtime / "ci-1458-evidence/integration-guard.log").read_text()
        self.assertIn("1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out;", guard_log)

    def test_inventory_rejects_substring_filter_that_removes_another_test(self):
        environment = self.integration_fixture(
            '#[test]\nfn runtime_parse_linear_streaming_guard() {}\n'
            '#[test]\nfn runtime_parse_linear_streaming_guard_suffix() {}\n')
        result = bash(LANES, environment, self.repo)
        self.assertEqual(result.returncode, 0, result.stderr)
        result = bash(INVENTORIES, environment, self.repo)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("remove exactly", result.stderr)
        fixture = QualificationGate()
        results = fixture.successful_results()
        results["streaming_integration"] = {"result": "failure" if result.returncode else "success", "outputs": {}}
        rejected = fixture.gate(results)
        self.assertNotEqual(rejected.returncode, 0)
        self.assertNotEqual(bash(LEGACY, {"QUALIFICATION_RESULT": "failure" if rejected.returncode else "success"}).returncode, 0)

    def test_replacement_commands_execute_other_targets_and_exclude_only_the_guard(self):
        environment = self.integration_fixture(
            '#[test]\nfn runtime_parse_linear_streaming_guard() { panic!("guard must run independently"); }\n')
        for command in WORKSPACE_COMMANDS.values():
            result = subprocess.run(shlex.split(command), cwd=self.repo, env=dict(os.environ, **environment),
                                    capture_output=True, text=True, timeout=120)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            for name in ("ordinary_unit_test", "ordinary_binary_test", "ordinary_integration_test",
                         "another_unit_test", "another_integration_test"):
                self.assertIn("test " + name + " ... ok", result.stdout)
            self.assertNotIn("test runtime_parse_linear_streaming_guard ...", result.stdout)
        (self.other / "tests/unrelated.rs").write_text('#[test]\nfn another_integration_test() { panic!("remaining test failed"); }\n')
        self.commit_fixture()
        for command in WORKSPACE_COMMANDS.values():
            result = subprocess.run(shlex.split(command), cwd=self.repo, env=dict(os.environ, **environment),
                                    capture_output=True, text=True, timeout=120)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("another_integration_test ... FAILED", result.stdout)

    def test_inventory_rejects_absent_commands_and_missing_guard_exclusion(self):
        environment = self.integration_fixture('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n')
        for variable in ("DEFAULT_WORKSPACE_TEST_COMMAND", "HTML5_WORKSPACE_TEST_COMMAND"):
            for missing in (True, False):
                invalid = dict(environment)
                if missing:
                    del invalid[variable]
                else:
                    invalid[variable] = invalid[variable].rsplit(" --skip runtime_parse_linear_streaming_guard", 1)[0]
                self.assertNotEqual(bash(INVENTORIES, invalid, self.repo).returncode, 0)

    def test_inventory_is_listing_only_and_does_not_execute_any_workload(self):
        environment = self.integration_fixture(
            '#[test]\nfn runtime_parse_linear_streaming_guard() { panic!("listing executed guard"); }\n'
            '#[test]\nfn ordinary() { panic!("listing executed ordinary test"); }\n')
        self.assertEqual(bash(LANES, environment, self.repo).returncode, 0)
        result = bash(INVENTORIES, environment, self.repo)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_inventory_rejects_zero_and_duplicate_guard_names(self):
        for source in ('#[test]\nfn another() {}\n',
                       '#[test]\nfn runtime_parse_linear_streaming_guard() {}\n'):
            (self.crate / "tests/perf_regression.rs").write_text(source)
            (self.other / "tests/unrelated.rs").write_text(source)
            self.commit_fixture()
            environment = dict(self.environment, CARGO_TARGET_DIR=str(self.runtime / "inventory-target"))
            result = bash(INVENTORIES, environment, self.repo)
            self.assertNotEqual(result.returncode, 0)

    def test_integration_guard_rejects_ignored_and_failing_execution(self):
        for source in ('#[test]\n#[ignore]\nfn runtime_parse_linear_streaming_guard() {}\n',
                       '#[test]\nfn runtime_parse_linear_streaming_guard() { panic!("failure"); }\n'):
            environment = self.integration_fixture(source)
            self.assertEqual(bash(LANES, environment, self.repo).returncode, 0)
            result = bash(INTEGRATION_GUARD, environment, self.repo)
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertFalse(Path(environment["GITHUB_OUTPUT"]).exists())

    def test_integration_binding_rejects_changed_artifact_receipt(self):
        environment = self.integration_fixture('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n')
        self.assertEqual(bash(LANES, environment, self.repo).returncode, 0)
        path = self.runtime / "ci-1458-evidence/lane-equivalence.json"
        report = json.loads(path.read_text())
        report["lanes"][0]["sha256"] = "0" * 64
        path.write_text(json.dumps(report))
        result = bash(INTEGRATION_GUARD, environment, self.repo)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("artifact changed", result.stderr)

    def test_integration_binding_rejects_stale_source_evidence(self):
        environment = self.integration_fixture('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n')
        self.assertEqual(bash(LANES, environment, self.repo).returncode, 0)
        path = self.runtime / "ci-1458-evidence/lane-equivalence.json"
        original = json.loads(path.read_text())
        for field in ("executed_sha", "executed_tree"):
            report = copy.deepcopy(original)
            report[field] = "e" * 40
            path.write_text(json.dumps(report))
            result = bash(INTEGRATION_GUARD, environment, self.repo)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("source identity changed", result.stderr)

    def test_integration_binding_rejects_substituted_package_target_source_and_executable(self):
        environment = self.integration_fixture('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n')
        self.assertEqual(bash(LANES, environment, self.repo).returncode, 0)
        path = self.runtime / "ci-1458-evidence/default.jsonl"
        original = [json.loads(line) for line in path.read_text().splitlines()]
        for substitution in ("package", "target", "source", "executable"):
            with self.subTest(substitution=substitution):
                artifacts = copy.deepcopy(original)
                guard = next(a for a in artifacts if a.get("reason") == "compiler-artifact"
                             and a["target"]["name"] == "perf_regression")
                if substitution == "package":
                    guard["manifest_path"] = str(self.other / "Cargo.toml")
                elif substitution == "target":
                    guard["target"]["kind"] = ["lib"]
                elif substitution == "source":
                    guard["target"]["src_path"] = str(self.crate / "tests/unrelated.rs")
                else:
                    guard["executable"] = str(self.repo / "Cargo.lock")
                path.write_text("\n".join(json.dumps(a) for a in artifacts) + "\n")
                result = bash(INTEGRATION_GUARD, environment, self.repo)
                self.assertNotEqual(result.returncode, 0)
                self.assertFalse(Path(environment["GITHUB_OUTPUT"]).exists())

    def test_integration_collector_rejects_custom_harness(self):
        manifest = self.crate / "Cargo.toml"
        manifest.write_text(manifest.read_text() + '\n[[test]]\nname="perf_regression"\n'
                            'path="tests/perf_regression.rs"\nharness=false\n')
        environment = self.integration_fixture('fn main() {}\n')
        result = bash(LANES, environment, self.repo)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("standard libtest harness", result.stderr)

    def test_completed_source_receipt_rejects_mutation_and_wrong_commit(self):
        environment = self.integration_fixture('#[test]\nfn runtime_parse_linear_streaming_guard() {}\n')
        (self.crate / "src/lib.rs").write_text("modified source\n")
        self.assertNotEqual(bash(COMPLETE, environment, self.repo).returncode, 0)
        self.assertFalse(Path(environment["GITHUB_OUTPUT"]).exists())
        self.git("restore", "--", "crates/runtime_parse/src/lib.rs")
        environment["GITHUB_SHA"] = self.base
        self.assertNotEqual(bash(COMPLETE, environment, self.repo).returncode, 0)
        self.assertFalse(Path(environment["GITHUB_OUTPUT"]).exists())

    def test_source_check_requires_the_actual_executed_commit(self):
        actual = self.base
        good = bash(SOURCE, {"GITHUB_SHA": actual}, self.repo)
        bad = bash(SOURCE, {"GITHUB_SHA": "0" * 40}, self.repo)
        self.assertEqual(good.returncode, 0, good.stdout + good.stderr)
        self.assertNotEqual(bad.returncode, 0)


class Aj9EvidenceOwnership(unittest.TestCase):
    """Run AJ9's literal publication shell against real hosted-mode verifiers.

    Only Cargo's costly test execution is replaced by a deterministic libtest
    output fixture. Source, receipts, hashes and workflow shell remain real.
    """

    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="aj9-evidence-tests-")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()
        self.repo = self.root / "checkout"
        self.runner = self.root / "runner"
        self.bin = self.root / "bin"
        for directory in (self.repo, self.runner, self.bin):
            directory.mkdir()
        for relative in (
            ".github/workflows/ci.yml",
            "tools/ci/aj9_tests.py", "tools/perf/aj9_assembly_probe.py",
            "tools/perf/aj5_diagnostics_probe.py",
            "crates/browser/src/tab/tests/fixtures/aj9-no-author.snap",
            "crates/browser/src/tab/tests/fixtures/aj9-mixed-order.snap",
            "crates/browser/src/tab/tests/fixtures/aj9-recovered-errors.snap",
        ):
            target = self.repo / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / relative, target)
        (self.repo / ".gitignore").write_text("/target/\n")
        (self.repo / "source.txt").write_text("qualified source\n")
        self.git("init", "-q")
        self.git("config", "core.hooksPath", "/dev/null")
        self.git("config", "commit.gpgsign", "false")
        self.git("add", ".")
        self.git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                 "commit", "-qm", "AJ9 disposable source")
        self.head = self.git("rev-parse", "HEAD")
        self.environment = dict(
            RUNNER_TEMP=str(self.runner), GITHUB_OUTPUT=str(self.runner / "github-output"),
            GITHUB_SHA=self.head, GITHUB_RUN_ID="123456", GITHUB_RUN_ATTEMPT="1",
            GITHUB_WORKFLOW="CI", GITHUB_EVENT_NAME="pull_request",
            GITHUB_JOB="rust_correctness", GITHUB_WORKFLOW_SHA=self.head,
            GITHUB_WORKFLOW_REF="joris97jansen/borrowser/.github/workflows/ci.yml@refs/pull/1/merge",
            ARTIFACT_ID="1234567", ARTIFACT_DIGEST="sha256:" + "a" * 64,
            PATH=str(self.bin) + os.pathsep + os.environ["PATH"],
            GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
            PYTHONDONTWRITEBYTECODE="1",
        )
        fake_cargo = self.bin / "cargo"
        fake_cargo.write_text(textwrap.dedent('''\
            #!/usr/bin/env python3
            import os, runpy, sys
            from pathlib import Path
            if "build" in sys.argv:
                binary = Path("target/release/examples/aj9_assembly_probe")
                binary.parent.mkdir(parents=True, exist_ok=True)
                binary.write_bytes(b"bounded fake binary identity")
                print("Finished optimized AJ9 fixture build")
                if os.environ.get("AJ9_FAKE_BUILD_DRIFT") == "1":
                    Path("source.txt").write_text("drift during build\\n")
                sys.exit(0)
            spec = runpy.run_path("tools/ci/aj9_tests.py")
            exact = "--features" in sys.argv
            names = sorted(spec["PREFIX"] + name for name in
                           spec["DEFAULT"] + (spec["EXACT"] if exact else ()))
            if "--list" in sys.argv:
                for name in names: print(name + ": test")
                print(f"\\n{len(names)} tests, 0 benchmarks")
            else:
                print("running", len(names), "tests")
                for name in names:
                    cases = [case for case, owner in spec["CASE_OWNER"].items()
                             if name == spec["PREFIX"] + owner]
                    if cases:
                        print("test " + name + " ... " + "\\n".join("AJ9_CASE_PASS " + case for case in cases))
                        print("ok")
                    elif name == spec["CLEANUP_OWNER"]:
                        print("test " + name + " ... " + spec["CLEANUP_MARKER"])
                        print("ok")
                    else:
                        print("test " + name + " ... ok")
                print(f"\\ntest result: ok. {len(names)} passed; 0 failed; 0 ignored; 0 measured; 574 filtered out; finished in 0.01s")
        '''))
        fake_cargo.chmod(0o755)

    def git(self, *args):
        return subprocess.check_output(["git", *args], cwd=self.repo, text=True).strip()

    def alternate_workflow_sha(self):
        """Keep the qualified checkout fixed; retain a real wrong workflow commit."""
        self.git("switch", "-c", "aj9-other-workflow")
        workflow = self.repo / ".github/workflows/ci.yml"
        workflow.write_text(workflow.read_text() + "\n# different executing workflow bytes\n")
        self.git("add", ".github/workflows/ci.yml")
        self.git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                 "commit", "-qm", "Alternate workflow revision")
        other = self.git("rev-parse", "HEAD")
        self.git("switch", "-")
        self.assertEqual(self.git("rev-parse", "HEAD"), self.head)
        return other

    def command(self, *args):
        return subprocess.run(args, cwd=self.repo, env=dict(os.environ, **self.environment),
                              capture_output=True, text=True, timeout=30)

    def debug_evidence(self):
        self.environment["GITHUB_JOB"] = "rust_correctness"
        evidence = self.runner / "aj9-debug-123456-1/qualification"
        result = self.command("python3", "-I", "-B", "tools/ci/aj9_tests.py", "--hosted",
                              "--evidence", str(evidence))
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        receipt = json.loads((evidence / "receipt.json").read_text())
        self.assertEqual(set(receipt["lanes"]), {"default", "exact"})
        self.assertEqual(len(receipt["lanes"]["exact"]["cases"]), 15)
        return evidence

    def release_evidence(self):
        self.environment["GITHUB_JOB"] = "aj9_release_assembly"
        build_result = bash(workflow_program("Build AJ9 optimized assembly probe"), self.environment, self.repo)
        self.assertEqual(build_result.returncode, 0, build_result.stdout + build_result.stderr)
        binary = self.repo / "target/release/examples/aj9_assembly_probe"
        digest = hashlib.sha256(binary.read_bytes()).hexdigest()
        build = self.runner / "aj9-release-123456-1/build.json"
        build_receipt = json.loads(build.read_text())
        self.assertEqual(build_receipt["result"], "PASS")
        build_log = self.runner / "aj9-release-123456-1/build.log"
        self.assertTrue(build_log.is_file())
        self.assertEqual(build_receipt["build_log_sha256"], hashlib.sha256(build_log.read_bytes()).hexdigest())
        identity = {"source": build_receipt["source"], "binary_sha256": digest,
                    "binary": str(binary)}
        hosted = build_receipt["hosted"]
        evidence = self.runner / "aj9-release-123456-1/qualification"
        evidence.mkdir(parents=True)
        import socket
        listener = socket.socket()
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]
        listener.close()
        for case in ("success", "pending"):
            lines = [f"AJ9_SMOKE_SERVER 127.0.0.1:{port}"]
            if case == "pending":
                lines.append("AJ9_PENDING_REJECTED reason=IncompleteDocument")
            lines.extend([
                f"AJ9_ASSEMBLY_PASS case={case} sheets=3 color=34,85,136,255 box=40x12 paint=68,119,170,255 output-fill=matched",
                "AJ9_SMOKE_RESULT primary=Ok(()) cleanup=Ok(()) fetches=disconnected cleanup_verified=true",
            ])
            result = {"case": case, "argv": [str(binary), "--case", case], "exit": 0,
                      "failure": None, "rows": [], "records": [], "seconds": 0.01,
                      "cleanup": {"pgid": 1234, "signal_while_leader_owned": True,
                                  "leader_reaped": True, "verified_absent": True, "failure": None},
                      "stdout": "\n".join(lines) + "\n", "stderr": "",
                      "listener_verified_closed": True, "source_unchanged": True,
                      "binary_sha256": digest, "qualification_passed": True}
            (evidence / f"{case}.json").write_text(json.dumps(result))
        identity_file = evidence / "identity.json"
        identity_file.write_text(json.dumps({"identity": identity, "hosted": hosted}))
        (evidence / "receipt.json").write_text(json.dumps({
            "schema": "aj9-release-1", "result": "PASS", "identity": identity,
            "hosted": hosted, "cases": ["success", "pending"],
            "identity_file_sha256": hashlib.sha256(identity_file.read_bytes()).hexdigest(),
            "build_sha256": hashlib.sha256(build.read_bytes()).hexdigest()}))
        return evidence

    def test_literal_release_build_receipt_rejects_source_drift(self):
        self.environment["GITHUB_JOB"] = "aj9_release_assembly"
        self.environment["AJ9_FAKE_BUILD_DRIFT"] = "1"
        result = bash(workflow_program("Build AJ9 optimized assembly probe"), self.environment, self.repo)
        self.assertNotEqual(result.returncode, 0)
        receipt = json.loads((self.runner / "aj9-release-123456-1/build.json").read_text())
        self.assertEqual(receipt["result"], "FAIL")
        self.assertFalse(receipt["source_unchanged"])

    def test_literal_debug_publication_requires_real_complete_evidence(self):
        evidence = self.debug_evidence()
        program = workflow_program("Publish completed AJ9 debug evidence identity")
        success = bash(program, self.environment, self.repo)
        self.assertEqual(success.returncode, 0, success.stdout + success.stderr)
        self.assertIn("artifact_id=1234567", (self.runner / "github-output").read_text())
        receipt = evidence / "receipt.json"
        original = receipt.read_text()
        original_files = {path.name: path.read_bytes() for path in evidence.iterdir() if path.is_file()}
        alternate_workflow = self.alternate_workflow_sha()
        for fault in ("missing", "empty-lanes", "missing-hosted", "missing-command",
                      "missing-inventory", "missing-snapshots", "missing-identity",
                      "tampered-command", "tampered-inventory", "wrong-sha",
                      "wrong-workflow-sha", "wrong-workflow-blob", "wrong-job", "source-drift", "wrong-artifact"):
            with self.subTest(fault=fault):
                for name, content in original_files.items():
                    (evidence / name).write_bytes(content)
                (self.repo / "source.txt").write_text("qualified source\n")
                self.environment["ARTIFACT_ID"] = "1234567"
                self.environment["GITHUB_WORKFLOW_SHA"] = self.head
                self.environment["GITHUB_JOB"] = "rust_correctness"
                if fault == "missing": receipt.unlink()
                elif fault in ("empty-lanes", "missing-hosted"):
                    altered = json.loads(original)
                    altered["lanes" if fault == "empty-lanes" else "hosted"] = {} if fault == "empty-lanes" else None
                    receipt.write_text(json.dumps(altered))
                elif fault == "missing-command": (evidence / "default-list.command.json").unlink()
                elif fault == "missing-inventory": (evidence / "exact-inventory.json").unlink()
                elif fault == "missing-snapshots": (evidence / "snapshots.json").unlink()
                elif fault == "missing-identity": (evidence / "identity.json").unlink()
                elif fault == "tampered-command": (evidence / "exact-run.command.json").write_text("{}")
                elif fault == "tampered-inventory": (evidence / "default-inventory.json").write_text("{}")
                elif fault == "wrong-sha": self.environment["GITHUB_SHA"] = "0" * 40
                elif fault == "wrong-workflow-sha": self.environment["GITHUB_WORKFLOW_SHA"] = "0" * 40
                elif fault == "wrong-workflow-blob":
                    self.environment["GITHUB_WORKFLOW_SHA"] = alternate_workflow
                    altered = json.loads(original)
                    altered["hosted"]["github_workflow_sha"] = alternate_workflow
                    receipt.write_text(json.dumps(altered))
                elif fault == "wrong-job": self.environment["GITHUB_JOB"] = "wrong_job"
                elif fault == "source-drift": (self.repo / "source.txt").write_text("drift\n")
                elif fault == "wrong-artifact": self.environment["ARTIFACT_ID"] = "0"
                output = self.runner / "github-output"
                output.unlink(missing_ok=True)
                failed = bash(program, self.environment, self.repo)
                self.assertNotEqual(failed.returncode, 0, failed.stdout + failed.stderr)
                if fault == "wrong-workflow-blob":
                    self.assertIn("AJ9 executing workflow differs from integration checkout",
                                  failed.stdout + failed.stderr)
                self.assertFalse(output.exists())
                self.environment["GITHUB_SHA"] = self.head
        self.environment["GITHUB_JOB"] = "rust_correctness"
        self.environment["GITHUB_WORKFLOW_SHA"] = self.head

    def test_literal_release_publication_rejects_receipt_and_source_faults(self):
        evidence = self.release_evidence()
        program = workflow_program("Publish completed AJ9 release evidence identity")
        success = bash(program, self.environment, self.repo)
        self.assertEqual(success.returncode, 0, success.stdout + success.stderr)
        receipt = evidence / "receipt.json"
        original = receipt.read_text()
        pending = evidence / "pending.json"
        pending_original = pending.read_text()
        build = evidence.parent / "build.json"
        build_original = build.read_text()
        build_log = evidence.parent / "build.log"
        build_log_original = build_log.read_bytes()
        identity_file = evidence / "identity.json"
        identity_original = identity_file.read_bytes()
        for fault in ("missing", "missing-hosted", "missing-build", "missing-build-log",
                      "wrong-build-hash", "wrong-build-log", "missing-identity",
                      "wrong-semantics", "contradictory-terminal", "bare-pending",
                      "missing-cleanup", "wrong-duration",
                      "wrong-qualification-pass", "source-drift", "wrong-digest"):
            with self.subTest(fault=fault):
                receipt.write_text(original)
                pending.write_text(pending_original)
                build.write_text(build_original)
                build_log.write_bytes(build_log_original)
                identity_file.write_bytes(identity_original)
                (self.repo / "source.txt").write_text("qualified source\n")
                self.environment["ARTIFACT_DIGEST"] = "sha256:" + "a" * 64
                if fault == "missing": receipt.unlink()
                elif fault == "missing-hosted":
                    altered = json.loads(original); altered["hosted"] = None
                    receipt.write_text(json.dumps(altered))
                elif fault == "missing-build": build.unlink()
                elif fault == "missing-build-log": build_log.unlink()
                elif fault == "wrong-build-hash": build.write_text(build_original + " ")
                elif fault == "wrong-build-log": build_log.write_bytes(build_log_original + b"drift")
                elif fault == "missing-identity": identity_file.unlink()
                elif fault == "wrong-semantics":
                    altered = json.loads(pending_original); altered["stdout"] = "missing semantic marker\n"
                    pending.write_text(json.dumps(altered))
                elif fault in ("contradictory-terminal", "bare-pending"):
                    altered = json.loads(pending_original)
                    terminal = "AJ9_SMOKE_RESULT primary=Ok(()) cleanup=Ok(()) fetches=disconnected cleanup_verified=true"
                    extra = ('AJ9_SMOKE_RESULT primary=Err("failure") cleanup_verified=false'
                             if fault == "contradictory-terminal" else "AJ9_PENDING_REJECTED")
                    altered["stdout"] = altered["stdout"].replace(terminal, extra + "\n" + terminal)
                    pending.write_text(json.dumps(altered))
                elif fault in ("missing-cleanup", "wrong-duration", "wrong-qualification-pass"):
                    altered = json.loads(pending_original)
                    if fault == "missing-cleanup": del altered["cleanup"]["leader_reaped"]
                    elif fault == "wrong-duration": altered["seconds"] = 81
                    else: altered["qualification_passed"] = "yes"
                    pending.write_text(json.dumps(altered))
                elif fault == "source-drift": (self.repo / "source.txt").write_text("drift\n")
                elif fault == "wrong-digest": self.environment["ARTIFACT_DIGEST"] = "wrong"
                output = self.runner / "github-output"
                output.unlink(missing_ok=True)
                failed = bash(program, self.environment, self.repo)
                self.assertNotEqual(failed.returncode, 0, failed.stdout + failed.stderr)
                self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main(verbosity=2)
