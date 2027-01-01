"""Verify saved baseline evidence used by CI."""
import json
import unittest

from scripts import baselines


class EvidenceTests(unittest.TestCase):
    def test_validate_rejects_changed_evidence_and_summary(self):
        report = json.loads((baselines.OUT / "gin.json").read_bytes())
        entry = report["source"]
        baselines.validate(entry, report)
        for key in ("supported", "sloc", "files", "score"):
            changed = dict(report["summary"])
            changed[key] += 1
            with self.subTest(key=key), self.assertRaises(ValueError):
                baselines.validate(entry, dict(report, summary=changed))
        report["files"][0]["coverage"] = dict(total=10, covered=9)
        with self.assertRaises(ValueError):
            baselines.validate(entry, report)
