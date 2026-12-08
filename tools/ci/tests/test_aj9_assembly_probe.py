"""Negative contracts for the real AJ9 optimized probe supervisor wrapper."""
import importlib.util
from pathlib import Path
import unittest

SOURCE = Path(__file__).resolve().parents[2] / "perf/aj9_assembly_probe.py"
SPEC = importlib.util.spec_from_file_location("aj9_assembly_probe", SOURCE)
AJ9 = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(AJ9)


def result(case="success"):
    lines = ["AJ9_SMOKE_SERVER 127.0.0.1:12345"]
    if case == "pending":
        lines.append("AJ9_PENDING_REJECTED reason=IncompleteDocument")
    lines += [f"AJ9_ASSEMBLY_PASS case={case} {AJ9.SEMANTIC}", AJ9.FINAL]
    return {"exit": 0, "failure": None, "rows": [], "records": [], "seconds": 0.01,
            "cleanup": {"pgid": 1234, "signal_while_leader_owned": True,
                        "leader_reaped": True, "verified_absent": True, "failure": None},
            "stdout": "\n".join(lines)+"\n", "stderr": ""}


class Aj9ReleaseProbe(unittest.TestCase):
    def test_exact_success_and_pending_evidence(self):
        for case in AJ9.CASES:
            with self.subTest(case=case):
                self.assertTrue(AJ9.accepted(result(case), case, True, True))

    def test_wrong_or_missing_semantics_fail(self):
        for case in AJ9.CASES:
            for old, new in ((AJ9.SEMANTIC, "sheets=3 color=wrong"),
                             (AJ9.FINAL, "AJ9_SMOKE_RESULT primary=Ok(()) cleanup_verified=false"),
                             ("AJ9_ASSEMBLY_PASS", "AJ9_WRONG_PASS")):
                with self.subTest(case=case, old=old):
                    candidate = result(case)
                    candidate["stdout"] = candidate["stdout"].replace(old, new)
                    self.assertFalse(AJ9.accepted(candidate, case, True, True))
        candidate = result("pending")
        candidate["stdout"] = candidate["stdout"].replace("AJ9_PENDING_REJECTED reason=IncompleteDocument\n", "")
        self.assertFalse(AJ9.accepted(candidate, "pending", True, True))
        candidate = result("success")
        candidate["stdout"] += f"AJ9_ASSEMBLY_PASS case=success {AJ9.SEMANTIC}\n"
        self.assertFalse(AJ9.accepted(candidate, "success", True, True))
        candidate = result("success")
        candidate["stdout"] += "unexpected output after final marker\n"
        self.assertFalse(AJ9.accepted(candidate, "success", True, True))
        candidate = result("pending")
        candidate["stdout"] = candidate["stdout"].replace(
            "AJ9_PENDING_REJECTED reason=IncompleteDocument\n", "")
        candidate["stdout"] += "AJ9_PENDING_REJECTED reason=IncompleteDocument\n"
        self.assertFalse(AJ9.accepted(candidate, "pending", True, True))

    def test_reviewed_false_acceptances_reject_reserved_record_conflicts(self):
        failures = (
            ("contradictory-terminal", "success",
             'AJ9_SMOKE_RESULT primary=Err("failure") cleanup_verified=false'),
            ("bare-additional-pending", "pending", "AJ9_PENDING_REJECTED"),
        )
        for name, case, extra in failures:
            with self.subTest(name=name):
                candidate = result(case)
                candidate["stdout"] = candidate["stdout"].replace(AJ9.FINAL, extra + "\n" + AJ9.FINAL)
                self.assertFalse(AJ9.accepted(candidate, case, True, True))

    def test_all_reserved_records_are_exact_ordered_and_unique(self):
        server = "AJ9_SMOKE_SERVER 127.0.0.1:12345"
        assembly = f"AJ9_ASSEMBLY_PASS case=success {AJ9.SEMANTIC}"
        pending = "AJ9_PENDING_REJECTED reason=IncompleteDocument"
        mutations = (
            ("duplicate-terminal", "success", lambda s: s.replace(AJ9.FINAL, AJ9.FINAL + "\n" + AJ9.FINAL)),
            ("bare-terminal", "success", lambda s: s.replace(AJ9.FINAL, "AJ9_SMOKE_RESULT\n" + AJ9.FINAL)),
            ("terminal-trailing-field", "success", lambda s: s.replace(AJ9.FINAL, AJ9.FINAL + " extra\n" + AJ9.FINAL)),
            ("bare-server", "success", lambda s: s.replace(server, server + "\nAJ9_SMOKE_SERVER")),
            ("server-trailing-field", "success", lambda s: s.replace(server, server + "\n" + server + " extra")),
            ("bare-assembly", "success", lambda s: s.replace(assembly, assembly + "\nAJ9_ASSEMBLY_PASS")),
            ("assembly-trailing-field", "success", lambda s: s.replace(assembly, assembly + "\n" + assembly + " extra")),
            ("wrong-mode-assembly", "success", lambda s: s.replace(assembly, f"AJ9_ASSEMBLY_PASS case=pending {AJ9.SEMANTIC}")),
            ("pending-in-success", "success", lambda s: s.replace(assembly, pending + "\n" + assembly)),
            ("duplicate-pending", "pending", lambda s: s.replace(pending, pending + "\n" + pending)),
            ("pending-trailing-field", "pending", lambda s: s.replace(pending, pending + "\n" + pending + " extra")),
            ("reversed-server-and-assembly", "success", lambda s: s.replace(server + "\n" + assembly, assembly + "\n" + server)),
            ("reversed-pending-and-assembly", "pending", lambda s: s.replace(pending + "\n" + f"AJ9_ASSEMBLY_PASS case=pending {AJ9.SEMANTIC}", f"AJ9_ASSEMBLY_PASS case=pending {AJ9.SEMANTIC}" + "\n" + pending)),
            ("embedded-reserved-marker", "success", lambda s: s.replace(assembly, "diagnostic AJ9_SMOKE_RESULT\n" + assembly)),
        )
        for name, case, mutate in mutations:
            with self.subTest(name=name):
                candidate = result(case)
                original = candidate["stdout"]
                candidate["stdout"] = mutate(original)
                self.assertNotEqual(candidate["stdout"], original)
                self.assertFalse(AJ9.accepted(candidate, case, True, True))

        candidate = result()
        candidate["stderr"] = 'AJ9_SMOKE_RESULT primary=Err("failure") cleanup_verified=false\n'
        self.assertFalse(AJ9.accepted(candidate, "success", True, True))
        for case in AJ9.CASES:
            candidate = result(case)
            candidate["stdout"] = candidate["stdout"].replace(
                "AJ9_SMOKE_SERVER", "ordinary diagnostic\nAJ9_SMOKE_SERVER", 1)
            candidate["stderr"] = "ordinary worker diagnostic\n"
            self.assertTrue(AJ9.accepted(candidate, case, True, True))

    def test_exit_timeout_drift_and_cleanup_fail(self):
        for key, value in (("exit", 1), ("exit", -6), ("failure", "timeout")):
            with self.subTest(key=key, value=value):
                candidate = result()
                candidate[key] = value
                self.assertFalse(AJ9.accepted(candidate, "success", True, True))
        candidate = result()
        candidate["cleanup"]["verified_absent"] = False
        self.assertFalse(AJ9.accepted(candidate, "success", True, True))
        self.assertFalse(AJ9.accepted(result(), "success", False, True))
        self.assertFalse(AJ9.accepted(result(), "success", True, False))

    def test_missing_or_malformed_supervisor_fields_fail(self):
        for field, value in (("rows", ["fabricated"]), ("records", ["fabricated"]),
                             ("seconds", float("nan")), ("seconds", 81),
                             ("stderr", None), ("exit", False)):
            with self.subTest(field=field, value=value):
                candidate = result()
                candidate[field] = value
                self.assertFalse(AJ9.accepted(candidate, "success", True, True))
        candidate = result()
        candidate["stdout"] = "é" * 33_000 + "\n" + candidate["stdout"]
        self.assertFalse(AJ9.accepted(candidate, "success", True, True),
                         "AJ5 stream limit is bytes, not Unicode scalar count")
        for field, value in (("pgid", 0), ("leader_reaped", False),
                             ("signal_while_leader_owned", None), ("no_child", True)):
            with self.subTest(field=field, value=value):
                candidate = result()
                candidate["cleanup"][field] = value
                self.assertFalse(AJ9.accepted(candidate, "success", True, True))


if __name__ == "__main__":
    unittest.main()
