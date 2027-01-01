"""Check the policy data exported for native builds."""
import json
from pathlib import Path
import tempfile
import unittest

from scripts import export_rules


class RuleExportTests(unittest.TestCase):
    def test_check_preserves_stale_policy_until_explicit_sync(self):
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder) / "rubric.json"
            out.write_text("{}")
            with self.assertRaises(SystemExit):
                export_rules.sync(out, check=True)
            self.assertEqual(out.read_text(), "{}")
            export_rules.sync(out, check=False)
            self.assertEqual(out.read_bytes(), (export_rules.ROOT / "src/rubric.json").read_bytes())

    def test_exported_weights_and_thresholds_are_consistent(self):
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder) / "rubric.json"
            export_rules.sync(out, check=False)
            policy = json.loads(out.read_bytes())
        for audience in ("ai", "human"):
            dimensions = policy["readiness"]["dimensions"].values()
            self.assertEqual(sum(d[audience] for d in dimensions), 100)
        rules = policy["rubric"]["rules"]
        for name, rule in rules.items():
            self.assertLess(rule["threshold"], rule["severe"], name)
            self.assertLess(rule["points"], rule["severe_points"], name)
        for overrides in policy["languageLimits"].values():
            for name, (threshold, severe) in overrides.items():
                self.assertIn(name, rules)
                self.assertLess(threshold, severe, name)
