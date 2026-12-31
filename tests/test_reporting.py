from html.parser import HTMLParser
import json
from pathlib import Path
import tempfile
import unittest

from readiness import scan
from readiness.output import as_html, terminal


class Elements(HTMLParser):
    def __init__(self):
        super().__init__()
        self.ids = []
        self.scripts = 0

    def handle_starttag(self, tag, attrs):
        if tag == "script":
            self.scripts += 1
        for key, value in attrs:
            if key == "id":
                self.ids.append(value)


class ReportTests(unittest.TestCase):
    def setUp(self):
        self.example = Path(__file__).resolve().parents[1] / "examples" / "parcel-service"

    def test_example_ranking(self):
        report = scan(self.example)
        self.assertEqual(report["summary"]["counts"], {"High": 2, "Guided": 3, "Routine": 3})
        first = report["files"][0]
        self.assertEqual(first["path"], "parcel/routing.py")
        self.assertEqual(first["score"], 56)
        self.assertEqual(len(first["findings"]), 5)

    def test_portable_html(self):
        report = scan(self.example)
        report["project"] = "</script><script>alert(42)</script>"
        html = as_html(report)
        self.assertNotIn(report["project"], html)
        tags = Elements()
        tags.feed(html)
        self.assertEqual(tags.scripts, 2)
        self.assertIn("readiness", tags.ids)
        self.assertEqual(len(tags.ids), len(set(tags.ids)))
        payload = html.split('id="report">', 1)[1].split("</script>", 1)[0]
        self.assertEqual(json.loads(payload), report)
        self.assertNotIn("<!--STYLE-->", html)
        self.assertNotIn("<!--SCRIPT-->", html)
        self.assertNotIn("<!--VIEWER-->", html)

    def test_three_score_explanations(self):
        report = scan(self.example)
        output = terminal(report)
        self.assertIn("Code Structure Score 89/100", output)
        self.assertIn("25% of each", output)
        self.assertIn("Code Structure Score", as_html(report))
        for entry in report["scoreGuide"].values():
            self.assertIn(entry["label"], output)
            self.assertIn(entry["description"], output)
            value = report
            for key in entry["field"].split("."):
                value = value[key]
            self.assertIsInstance(value, (int, float))

    def test_terminal_escapes_control_characters(self):
        report = scan(self.example)
        report["project"] = "x\x1b[31m"
        self.assertNotIn("\x1b", terminal(report))

    def test_single_file_scope(self):
        report = scan(self.example / "parcel" / "weights.py")
        self.assertEqual(len(report["files"]), 1)
        self.assertEqual(report["files"][0]["tests"], [])
        self.assertEqual(report["files"][0]["priority"], "Guided")
        self.assertEqual(report["readiness"]["status"], "single-file")
        self.assertIsNone(report["readiness"]["ai"]["score"])
        self.assertIn("Scan a directory", terminal(report))

    def test_project_guidance_and_test_evidence(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "one.py").write_text("x=1")
            (root / "test_one.py").write_text("def test_one(): pass")
            (root / ".github/workflows").mkdir(parents=True)
            for name in ["pyproject.toml", "uv.lock", ".github/workflows/check.yml", "Makefile"]:
                (root / name).touch()
            (root / "README.md").write_text(
                "# Installation and usage\nExample project layout and instructions for getting started.\n"
                "## Contributing\nOpen a pull request. Use make test before making a change and always "
                "run the style checks before requesting a review.")
            (root / "CLAUDE.md").write_text(
                "Do not edit generated files. Read the style guide and run make test before you "
                "start working on a change.")
            report = scan(root)
            for key in ("ai", "human"):
                self.assertEqual(report["readiness"][key]["score"], 100)
                self.assertEqual(len(report["readiness"][key]["dimensions"]), 6)
            self.assertIn("Human readiness  100.0/100", terminal(report))
            (root / "CLAUDE.md").write_bytes(b"invalid\xff")
            self.assertEqual(scan(root)["readiness"]["status"], "partial")

    def test_omitted_and_new_files(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "a.py").write_text("x=1")
            (root / "old.py").write_text("y=2")
            (root / "test_a.py").write_text("def test_a(): pass")
            baseline = root / "original.json"
            baseline.write_text(json.dumps(scan(root)))
            (root / "old.py").rename(root / "new.py")
            (root / "test_a.py").write_text("# TODO")
            report = scan(root, baseline=baseline)
            self.assertEqual(report["comparison"], {
                "matched": 1, "removed": ["old.py"], "added": 1, "regressions": ["a.py"]
            })
