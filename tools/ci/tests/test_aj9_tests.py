"""Fail-closed tests of the real AJ9 inventory and receipt validator."""
import importlib.util
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest import mock

SOURCE = Path(__file__).resolve().parents[1] / "aj9_tests.py"
SPEC = importlib.util.spec_from_file_location("aj9_tests", SOURCE)
AJ9 = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(AJ9)


class Aj9Inventory(unittest.TestCase):
    @staticmethod
    def valid_execution(exact=True):
        names = sorted(AJ9.PREFIX + name for name in AJ9.DEFAULT + (AJ9.EXACT if exact else ()))
        execution = f"running {len(names)} tests\n"
        for name in names:
            cases = [case for case, owner in AJ9.CASE_OWNER.items() if name == AJ9.PREFIX + owner]
            if name == AJ9.REDIRECT_OWNER:
                # The actual network worker can print its bounded redirect
                # trace before the fixture's first semantic case marker.
                execution += (f"test {name} ... [net][req=1][html][stage=redirect]"
                              "[followed=0][status=302][decision=pending]\n")
                execution += "[net][req=1][html][stage=redirect][followed=1][status=302][decision=entered]\n"
                execution += "".join("AJ9_CASE_PASS " + case + "\n" for case in cases)
                execution += "ok\n"
            elif cases:
                # Actual libtest --nocapture pretty output puts the first
                # marker after the test header and later markers on own lines.
                execution += f"test {name} ... AJ9_CASE_PASS {cases[0]}\n"
                execution += "".join("AJ9_CASE_PASS " + case + "\n" for case in cases[1:])
                execution += "ok\n"
            elif name == AJ9.CLEANUP_OWNER:
                execution += f"test {name} ... {AJ9.CLEANUP_MARKER}\nok\n"
            else:
                execution += f"test {name} ... ok\n"
        execution += f"\ntest result: ok. {len(names)} passed; 0 failed; 0 ignored; 0 measured; 574 filtered out; finished in 1.27s\n"
        return names, execution

    def test_exact_list_execution_and_owned_case_membership(self):
        names, execution = self.valid_execution()
        listed = "\n".join(name + ": test" for name in names) + "\n\n13 tests, 0 benchmarks\n"
        observed, cases = AJ9.executed_names(execution)
        AJ9.reconcile(AJ9.listed_names(listed), observed, cases, True)
        self.assertEqual(len(cases), 15)

    def test_reviewed_malformed_marker_and_terminal_false_acceptances_rejected(self):
        _, execution = self.valid_execution()
        for old, new in (
            ("AJ9_CASE_PASS no-author", "AJ9_CASE_PASS no-author extra-junk"),
            ("AJ9_CASE_PASS no-author", "AJ9_CASE_PASS no-author AJ9_CASE_PASS no-author"),
            ("test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 574 filtered out;",
             "test result: FAILED. 12 passed; 1 failed; 0 ignored; 0 measured; 574 filtered out;"),
        ):
            with self.subTest(new=new), self.assertRaises(RuntimeError):
                AJ9.executed_names(execution.replace(old, new, 1))

    def test_cleanup_marker_is_exact_owned_and_required(self):
        _, execution = self.valid_execution()
        self.assertIn(AJ9.CLEANUP_MARKER, execution)
        for damaged in (
            execution.replace(AJ9.CLEANUP_MARKER, "", 1),
            execution.replace(AJ9.CLEANUP_MARKER, AJ9.CLEANUP_MARKER + " extra", 1),
            execution.replace(AJ9.CLEANUP_MARKER, AJ9.CLEANUP_MARKER + "\n" + AJ9.CLEANUP_MARKER, 1),
            execution.replace("cancellation=1", "cancellation=0", 1),
        ):
            with self.subTest(damaged=damaged), self.assertRaises(RuntimeError):
                AJ9.executed_names(damaged)

    def test_redirect_runtime_output_is_narrowly_recognized(self):
        _, execution = self.valid_execution()
        names, cases = AJ9.executed_names(execution)
        AJ9.reconcile(names, names, cases, True)
        with self.assertRaises(RuntimeError):
            AJ9.executed_names(execution.replace(
                "[decision=pending]", "[decision=pending] trailing-junk", 1))

    def test_missing_duplicate_unexpected_ignored_and_wrong_owner_rejected(self):
        names = sorted(AJ9.PREFIX + name for name in AJ9.DEFAULT)
        valid = "\n".join(name + ": test" for name in names) + "\n\n4 tests, 0 benchmarks\n"
        for listed in ("", names[0] + ": test\n" * 2,
                       valid.replace("4 tests", "3 tests"),
                       valid.replace("4 tests, 0 benchmarks", "wrong: test\n\n5 tests, 0 benchmarks"),
                       names[0] + ": ignored\n"):
            with self.subTest(listed=listed):
                try:
                    parsed = AJ9.listed_names(listed)
                    AJ9.reconcile(parsed, parsed, [], False)
                except RuntimeError:
                    continue
                self.fail("invalid AJ9 inventory accepted")
        with self.assertRaises(RuntimeError):
            AJ9.reconcile(names, names, [("no-author", names[0])], False)
        with self.assertRaises(RuntimeError):
            AJ9.executed_names("running 1 test\ntest " + names[0] + " ... ignored\n")
        with self.assertRaises(RuntimeError):
            AJ9.executed_names("AJ9_CASE_PASS no-author\n")

    def test_receipt_rejects_source_drift_and_missing_log(self):
        with tempfile.TemporaryDirectory() as directory:
            evidence = Path(directory)
            (evidence / "receipt.json").write_text(json.dumps({"result": "PASS", "identity": {"candidate_fingerprint": "wrong"}}))
            with mock.patch.object(AJ9, "source_identity", return_value={"candidate_fingerprint": "actual"}):
                with self.assertRaisesRegex(RuntimeError, "source mismatch"):
                    AJ9.verify(evidence)
            (evidence / "receipt.json").write_text(json.dumps({"schema": "aj9-debug-1", "result": "PASS", "identity": {"candidate_fingerprint": "actual"}, "lanes": {}}))
            identity = {"candidate_fingerprint": "actual"}
            (evidence / "identity.json").write_text(json.dumps(identity))
            receipt = json.loads((evidence / "receipt.json").read_text())
            receipt["identity_file_sha256"] = hashlib.sha256((evidence / "identity.json").read_bytes()).hexdigest()
            (evidence / "receipt.json").write_text(json.dumps(receipt))
            with mock.patch.object(AJ9, "source_identity", return_value={"candidate_fingerprint": "actual"}):
                with self.assertRaisesRegex(RuntimeError, "lane inventory missing"):
                    AJ9.verify(evidence)
                with self.assertRaisesRegex(RuntimeError, "hosted workflow identity missing"):
                    AJ9.verify(evidence, require_hosted=True)
            (evidence / "failure.json").write_text("{}")
            with self.assertRaisesRegex(RuntimeError, "failure marker"):
                AJ9.verify(evidence)


if __name__ == "__main__":
    unittest.main()
