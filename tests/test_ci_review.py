"""Offline checks for pull request reporting and the Cargo result adapter."""
import io
import unittest

from scripts import ci_review


UNIT = """     Running unittests src/main.rs (target/debug/deps/airforcode-example)

running 2 tests
test agent::tests::one ... ok
test tests::two ... FAILED

failures:
    tests::two
test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
"""
INTEGRATION = """     Running tests/native.rs (target/debug/deps/native-other)
running 2 tests
test works ... ok
test rarely ... ignored, slow
test result: ok. 1 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.01s
"""


class CargoAdapter(unittest.TestCase):
    def results(self, log):
        tests = {
            "one": {"path": "src/agent/mod.rs", "name": "tests::one"},
            "two": {"path": "src/main.rs", "name": "tests::two"},
            "three": {"path": "tests/native.rs", "name": None},
            "four": {"path": "tests/native.rs", "name": "works"},
            "unobserved": {"path": "src/agent/mod.rs", "name": None},
            "unrelated": {"path": "tests/native.py", "name": "works"},
        }
        result = ci_review.observations({"review": {"snapshot": "before", "tests": tests}},
                                        io.StringIO(log))
        self.assertEqual(result["snapshot"], "before")
        self.assertTrue(all(set(t) == {"id", "status"} for t in result["tests"]))
        return {t["id"]: t["status"] for t in result["tests"]}

    def test_only_matches_completed_runs_and_exact_modules(self):
        self.assertEqual(self.results(UNIT + INTEGRATION),
                         {"one": "passed", "two": "failed", "three": "skipped", "four": "passed"})

    def test_never_credits_partial_duplicate_filtered_or_inconsistent_runs(self):
        for log in (UNIT.split("failures:")[0], UNIT + UNIT, UNIT.replace("0 filtered", "1 filtered"),
                    UNIT.replace("1 passed", "9 passed"), UNIT.replace("tests::two", "agent::tests::one")):
            with self.subTest(log=log):
                self.assertEqual(self.results(log), {})


class Summary(unittest.TestCase):
    def test_unknown_previous_outcomes_are_not_reported_as_zero_regressions(self):
        test = {"status": "passed"}
        review = {"tests": {"case": test}, "counts": {"regressions": []}}
        self.assertEqual(ci_review.regression_count(review), "No base comparison")
        test["previous"] = "passed"
        self.assertEqual(ci_review.regression_count(review), "0")

    def test_summary_is_bounded_and_omits_untrusted_details(self):
        item = {"path": "file|<img>\n# bad", "apiChanges": [{"symbol": "x", "reasons": ["async"]}],
                "behaviorChanges": [{"kind": "boundary", "source": "raw_source"}], "needsTest": True,
                "history": {"correctionCommits": 3}}
        review = {"changes": [item] * 21, "status": "failed",
                  "counts": {"passed": 7, "failed": 1, "pending": 2, "skipped": 1, "regressions": ["x"]},
                  "tests": {"x\n`<script>": {"status": "failed", "failure": {"actual": "secret_value"}},
                            "pending_case": {"status": None}}}
        md = ci_review.summarize({"review": review, "issues": [], "guidance": {"text": "raw_context"}})
        self.assertIn("| 7 | 1 | 2 | 1 | 1 |", md)
        self.assertIn("1 additional changes omitted", md)
        self.assertIn("pending_case", md)
        self.assertIn("boundary", md)
        for text in ("<script>", "file|", "\n# bad", "<img>", "secret_value", "raw_context", "raw_source"):
            self.assertNotIn(text, md)
        with self.assertRaises(ValueError):
            ci_review.summarize({"review": review, "issues": ["incomplete"]})
