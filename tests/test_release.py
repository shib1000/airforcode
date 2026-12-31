"""Exercise release planning and version changes without a GitHub token."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

from scripts import release


class ReleaseVersion(unittest.TestCase):
    def test_automatic_versions_follow_numeric_order(self):
        select = release.select_version
        self.assertEqual(select("0.1.0", [], "auto"), "0.1.0")
        tags = ["v0.1.9", "v0.1.10", "v0.2.0-rc.1", "unrelated"]
        self.assertEqual(select("0.1.0", tags, "auto"), "0.1.11")
        self.assertEqual(select("0.1.0", tags, "minor"), "0.2.0")
        self.assertEqual(select("0.3.0", tags, "auto"), "0.3.0")
        self.assertEqual(select("0.1.0", tags, "v0.1.12"), "0.1.12")

    def test_reject_invalid_duplicate_and_older_versions(self):
        for version in ("0.0.9", "0.1.1", "v0.1.2", "1.0.0", "0.02.0", "0.2.0-rc.1", "0.2.0\nx"):
            with self.subTest(version=version), self.assertRaises(ValueError):
                release.select_version("0.1.0", ["v0.1.2"], version)
        with self.assertRaises(ValueError):
            release.select_version("0.2.0", [], "0.1.9")

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        repo = Path(__file__).resolve().parents[1]
        for name in release.FIELDS:
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(repo / name, path)

    def test_manual_version_input_is_validated_before_display(self):
        event = self.root / "event.json"
        subprocess.run(["git", "init", "--quiet"], cwd=self.root, check=True)
        command = [sys.executable, "-B", release.__file__, "plan", "--from-event"]
        for value in ("minor", "--private-input-marker"):
            event.write_text(json.dumps({"inputs": {"version": value}}))
            result = subprocess.run(command, env={**os.environ, "GITHUB_EVENT_PATH": str(event)},
                                    cwd=self.root, text=True, capture_output=True)
            if value == "minor":
                self.assertEqual(result.returncode, 0)
                release.parts(result.stdout.strip())
            else:
                self.assertNotEqual(result.returncode, 0)
                self.assertNotIn(value, result.stdout + result.stderr)

    def test_stamp_matches_sources_and_preserves_lockfile_dependencies(self):
        current = release.current_version(self.root)
        version = release.select_version(current, [], "minor")
        lock = self.root / "Cargo.lock"
        lock.write_bytes(lock.read_text().replace("\n", "\r\n").encode())
        before = lock.read_bytes()
        release.stamp(self.root, version)
        self.assertEqual(release.current_version(self.root), version)
        for name, field in release.FIELDS.items():
            self.assertIn(field.format(version), (self.root / name).read_text(encoding="utf-8"))
        field = 'name = "airforcode"\r\nversion = "{}"'
        expected = before.replace(field.format(current).encode(), field.format(version).encode())
        self.assertEqual(lock.read_bytes(), expected)
        release.stamp(self.root, version)

    def test_refuse_inconsistent_sources_before_writing_anything(self):
        old = release.current_version(self.root)
        (self.root / "readiness/__init__.py").write_text('__version__ = "unknown"\n')
        with self.assertRaises(ValueError):
            release.stamp(self.root, release.select_version(old, [], "minor"))
        self.assertEqual(release.current_version(self.root), old)
