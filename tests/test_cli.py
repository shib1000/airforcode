import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from readiness import scan
from readiness.output import as_json


class CommandLine(unittest.TestCase):
    def setUp(self):
        root = tempfile.TemporaryDirectory()
        self.addCleanup(root.cleanup)
        self.repo = Path(root.name)
        self.source = self.repo / "logic.py"
        self.baseline = self.repo / "base.json"

    def cli(self, *args):
        return subprocess.run([sys.executable, "-B", "-m", "readiness", str(self.repo), *args],
                              text=True, capture_output=True, check=False)

    def snapshot(self):
        self.source.write_text("def price(): return 10")
        self.baseline.write_text(as_json(scan(self.repo)))

    def test_empty_and_broken_are_inconclusive(self):
        result = self.cli("--json", "-")
        self.assertIsNone(json.loads(result.stdout)["summary"]["score"])
        self.assertEqual(result.returncode, 2)
        self.source.write_text("if:")
        result = self.cli("--fail-on", "high")
        self.assertEqual(result.returncode, 2)
        self.assertIn("logic.py", result.stdout)

    def test_fail_on_and_json_output(self):
        self.snapshot()
        result = self.cli("--json", "-", "--fail-on", "guided")
        self.assertEqual(result.returncode, 1)
        self.assertEqual(json.loads(result.stdout)["summary"]["counts"]["Guided"], 1)
        self.assertEqual(self.cli("--fail-on", "high").returncode, 0)

    def test_baseline(self):
        self.snapshot()
        args = ["--baseline", self.baseline, "--fail-on", "regression", "--json", "-"]
        self.assertEqual(self.cli(*args).returncode, 0)
        self.source.write_text("def price(a, b, c, d, e, f): return a")
        result = self.cli(*args)
        self.assertEqual(result.returncode, 1)
        report = json.loads(result.stdout)
        self.assertEqual(report["files"][0]["change"]["delta"], -6)
        self.assertEqual(report["comparison"]["regressions"], ["logic.py"])

    def test_invalid_baseline(self):
        self.snapshot()
        self.baseline.write_text("{}")
        self.assertEqual(self.cli("--baseline", self.baseline).returncode, 2)
        self.assertEqual(self.cli("--fail-on", "regression").returncode, 2)
        report = scan(self.repo)
        del report["languageLimits"]
        self.baseline.write_text(as_json(report))
        self.assertEqual(self.cli("--baseline", self.baseline).returncode, 2)

    def test_html_output_preserves_unrelated_reports(self):
        self.snapshot()
        output = self.repo / "report.html"
        other = "<!doctype html>\n<!-- Other tool / offline report -->\n"
        output.write_text(other)
        self.assertEqual(self.cli("--html", output).returncode, 2)
        self.assertEqual(output.read_text(), other)

    def test_protect_input_and_unrelated_files(self):
        self.snapshot()
        self.assertEqual(self.cli("--json", self.source).returncode, 2)
        self.assertEqual(self.source.read_text(), "def price(): return 10")
        config = self.repo / "config.json"
        config.write_text("{}")
        self.assertEqual(self.cli("--json", config).returncode, 2)
        self.assertEqual(config.read_text(), "{}")

    def test_write_and_refresh_html_and_json(self):
        self.snapshot()
        html = self.repo / "output" / "index.html"
        report = self.repo / "output" / "report.json"
        args = ["--html", html, "--json", report]
        self.assertEqual(self.cli(*args).returncode, 0)
        for path in (html, report):
            path.write_bytes(path.read_text().replace("\n", "\r\n").encode())
        self.source.write_text("def price(a,b,c,d,e,f): return b")
        self.assertEqual(self.cli(*args).returncode, 0)
        self.assertEqual(json.loads(report.read_text())["summary"]["score"], 94)
        self.assertIn("Long parameter list", html.read_text())

    def test_new_high_priority_file(self):
        self.snapshot()
        (self.repo / "new.py").write_text(
            "def charge(a,b,c,d,e,f,g,h,i):\n"
            "    if a and b and c and d and e and f and g and h and i:\n"
            "        return 1"
        )
        result = self.cli("--baseline", self.baseline, "--fail-on", "regression", "--json", "-")
        self.assertEqual(result.returncode, 1)
        self.assertEqual(json.loads(result.stdout)["comparison"]["regressions"], ["new.py"])
