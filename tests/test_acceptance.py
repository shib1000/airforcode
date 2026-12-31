"""Exercise acceptance failures offline, without building or downloading a release."""
import io
import json
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile

from scripts import acceptance


class ReleaseAcceptance(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.folder = Path(temp.name)
        self.license = (acceptance.ROOT / "LICENSE").read_bytes()

    def test_only_expected_zip_members_are_installed(self):
        archive = self.folder / "cli.zip"
        with zipfile.ZipFile(archive, "w") as package:
            package.writestr("LICENSE", self.license)
            package.writestr("airforcode.exe", b"test binary")
        binary = acceptance.install(archive, self.folder)
        self.assertEqual(binary.read_bytes(), b"test binary")
        with zipfile.ZipFile(archive, "a") as package:
            package.writestr("unexpected", b"extra")
        with self.assertRaisesRegex(ValueError, "ZIP contents"):
            acceptance.install(archive, self.folder)
        self.assertFalse((self.folder / "unexpected").exists())

    def test_reject_tar_without_execute_permission(self):
        archive = self.folder / "cli.tar.gz"
        with tarfile.open(archive, "w:gz") as package:
            for name, data in [("LICENSE", self.license), ("airforcode", b"test")]:
                member = tarfile.TarInfo(name)
                member.size = len(data)
                member.mode = 0o644
                package.addfile(member, io.BytesIO(data))
        with self.assertRaisesRegex(ValueError, "not executable"):
            acceptance.install(archive, self.folder)

    def test_isolated_invocation_does_not_inherit_tool_paths(self):
        with patch("scripts.acceptance.subprocess.check_output") as run:
            acceptance.invoke(["cli", "--version"], self.folder)
        options = run.call_args.kwargs
        self.assertEqual(options["cwd"], self.folder)
        self.assertEqual(options["env"]["PATH"], str(self.folder))
        self.assertNotIn("CARGO_HOME", options["env"])
        self.assertNotIn("PYTHONPATH", options["env"])

    def test_expected_results_allow_new_engine_but_reject_score_drift(self):
        source = acceptance.ROOT / "baselines/gin.json"
        expected = json.loads(source.read_bytes())
        actual = json.loads(source.read_bytes())
        del actual["source"]
        actual.update(engine="rust/0.9.0", created="new timestamp")
        acceptance.compare(actual, expected, "0.9.0")
        with self.assertRaisesRegex(ValueError, "engine"):
            acceptance.compare(actual, expected, "0.9.1")
        actual["readiness"]["ai"]["score"] -= 1
        with self.assertRaisesRegex(ValueError, "readiness"):
            acceptance.compare(actual, expected, "0.9.0")

    def test_html_must_embed_the_matching_scan_and_offline_viewer(self):
        reports = acceptance.ROOT / "reports"
        html = (reports / "order-tracker.html").read_text(encoding="utf-8")
        report = json.loads((reports / "order-tracker.json").read_bytes())
        acceptance.check_html(html, report)
        with self.assertRaisesRegex(ValueError, "assets"):
            acceptance.check_html(html.replace("<style>", "<!--STYLE-->"), report)
        report["summary"]["score"] -= 1
        with self.assertRaisesRegex(ValueError, "match JSON"):
            acceptance.check_html(html, report)
