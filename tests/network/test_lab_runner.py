"""Runner checks: comparable cohorts, robust alerts, units and bounded cleanup."""
import importlib.util
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("lab", Path(__file__).resolve().parents[2] / "scripts/lab.py")
lab = importlib.util.module_from_spec(spec)
spec.loader.exec_module(lab)


def row(value=100, profiled=False):
    return {"status": "passed", "environment": {"profiled": profiled, "backend": "loopback", "scenario_sha256": "fixture"},
            "result": {"fetch_p95_ms": value}, "resources": {"peak_rss_bytes": 32 * 1048576}}


class RunnerTests(unittest.TestCase):
    def test_only_compatible_passing_history_contributes(self):
        self.assertEqual(lab.deviations(row(1000), [row(), row(profiled=True), row(profiled=True)])["alerts"], [])
        result = lab.deviations(row(1000), [row()] * 3)
        self.assertEqual(result["alerts"][0]["direction"], "regression")
        failed = row()
        failed["status"] = "failed"
        self.assertEqual(lab.deviations(row(1000), [row(), row(), failed])["baseline_runs"], 2)

    def test_noise_and_small_changes_are_not_automatically_regressions(self):
        self.assertEqual(lab.deviations(row(110), [row(95), row(100), row(105)])["alerts"], [])
        self.assertEqual(lab.deviations(row(200), [row(50), row(100), row(150)])["alerts"], [])
        self.assertEqual(lab.deviations(row(30), [row()] * 3)["alerts"][0]["direction"], "improvement")

    def test_platform_memory_units(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "time.txt"
            path.write_text("123456 maximum resident set size\n")
            self.assertEqual(lab.parse_resources(path, False)["peak_rss_bytes"], 123456)
            path.write_text("Maximum resident set size (kbytes): 123\n")
            self.assertEqual(lab.parse_resources(path, True)["peak_rss_bytes"], 123 * 1024)

    def test_overlapping_runs_cannot_share_artifacts(self):
        with tempfile.TemporaryDirectory() as root, patch.object(lab, "OUTPUT", Path(root)):
            with lab.exclusive_run():
                with self.assertRaises(lab.RunBusy):
                    with lab.exclusive_run():
                        self.fail("Second run acquired the lock")
            with lab.exclusive_run():
                pass  # The original lock is released after completion.

    def test_no_build_rejects_a_replaced_binary(self):
        with tempfile.TemporaryDirectory() as root, patch.object(lab, "OUTPUT", Path(root)), \
                patch.object(lab, "fingerprint", return_value="unchanged"), \
                patch.object(lab, "artifact_identity", return_value="different-binary"):
            lab.write_json(Path(root) / "native-build.json", {"source": "unchanged", "artifact": "original-binary"})
            with self.assertRaisesRegex(RuntimeError, "artifact changed"):
                lab.build(False, True)

    def test_child_timeout_is_bounded(self):
        with tempfile.TemporaryDirectory() as root:
            with self.assertRaises(TimeoutError):
                lab.execute([sys.executable, "-c", "import time; time.sleep(30)"], Path(root) / "process.log", 0.1)


if __name__ == "__main__":
    unittest.main()
