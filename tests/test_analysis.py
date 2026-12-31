import json
from pathlib import Path
import tempfile
import textwrap
import unittest

from readiness import scan
from readiness.links import components
from readiness.rules import assess, record


class Project(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def put(self, path, text):
        out = self.root / path
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(textwrap.dedent(text), encoding="utf-8")
        return out

    def files(self, **kwargs):
        report = scan(self.root, **kwargs)
        self.assertEqual(report["issues"], [])
        return {file["path"]: file for file in report["files"]}

    def test_five_signals_and_locations(self):
        self.put("logic.py", """\
        def process(a, b, c, d, e, f):
            if a and b and (c or d):
                for i in e:
                    if i:
                        if f:
                            return i
            for j in e:
                if j and f:
                    return j
        """)
        file = self.files()["logic.py"]
        values = {item["rule"]: (item["value"], item["line"]) for item in file["findings"]}
        self.assertEqual(values, dict(branches=(11, 1), parameters=(6, 1), depth=(4, 5),
                                      regions=(2, 1), condition=(4, 2)))
        self.assertEqual((file["score"], file["priority"]), (56, "High"))

    def test_module_scope_and_elif(self):
        self.put("main.py", "if a:\n    if b:\n        for x in y:\n            if c: pass\n")
        self.put("flat.py", "if a: pass\nelif b: pass\nelif c: pass\nelif d: pass\n")
        files = self.files()
        self.assertEqual(files["main.py"]["findings"][0]["scope"], "<module>")
        self.assertEqual(files["flat.py"]["findings"], [])

    def test_nested_scopes_and_signature(self):
        self.put("obj.py", """\
        class Counter:
            async def count(self, a: int, b: int, c: int, d: int, e: int) -> int:
                def inner(a, b, /, c, *, d, e, f):
                    return a
                return a
        """)
        file = self.files()["obj.py"]
        self.assertEqual((file["functions"], file["annotated"]), (2, 1))
        self.assertEqual([f["scope"] for f in file["findings"]], ["Counter.count.inner"])

    def test_variables_and_comments_do_not_create_false_positives(self):
        self.put("clean.py", """\
        '''text
        only'''
        # if a and b and c and d:
        def explain() -> str:
            "documentation"
            return "if a: print(a)"
        """)
        file = self.files()["clean.py"]
        self.assertEqual((file["sloc"], file["effects"], file["score"]), (2, [], 100))
        self.assertEqual(file["priority"], "Guided")

    def test_exact_duplicates_cross_file(self):
        body = "".join(f"    a += {i}\n" for i in range(8))
        self.put("a.py", "def f(a):\n" + body)
        self.put("b.py", "def g(a):\n    # ignore me\n" + body)
        files = self.files()
        self.assertEqual(files["a.py"]["findings"][0]["peer"], "b.py:1")
        self.assertEqual(files["b.py"]["score"], 90)

    def test_control_flow_without_importing_project(self):
        marker = self.root / "sentinel"
        self.put("script.py", f"from pathlib import Path\nPath({str(marker)!r}).write_text('oops')")
        file = self.files()["script.py"]
        self.assertFalse(marker.exists())
        self.assertEqual(file["effects"], [{"line": 2, "name": "write_text"}])

    def test_relative_imports_src_layout_and_test_link(self):
        self.put("src/pkg/a.py", "from . import b")
        self.put("src/pkg/b.py", "import pkg.a")
        self.put("src/pkg/c.py", "from .a import demo")
        self.put("tests/test_api.py", "import pkg.c\ndef test_c(): assert pkg.c")
        self.put("tests/test_a.py", "def test_a(): pass")
        self.put("tests/test_b.py", "# TODO")
        files = self.files()
        self.assertEqual(files["src/pkg/a.py"]["dependents"], ["src/pkg/b.py", "src/pkg/c.py"])
        self.assertEqual(files["src/pkg/a.py"]["findings"][0]["rule"], "cycle")
        self.assertEqual(files["src/pkg/a.py"]["priority"], "Guided")
        self.assertEqual(files["src/pkg/b.py"]["tests"], [])
        self.assertEqual(files["src/pkg/c.py"]["priority"], "Routine")
        self.assertEqual(len(files), 3)

    def test_duplicate_stems_do_not_receive_test_credit(self):
        self.put("x/foo.py", "x = 1")
        self.put("y/foo.py", "x = 1")
        self.put("tests/test_foo.py", "def test_x(): pass")
        self.assertFalse(any(file["tests"] for file in self.files().values()))

    def test_long_acyclic_import_chain(self):
        graph = {i: [i + 1] if i < 2000 else [] for i in range(2001)}
        reverse = {i: [i - 1] if i else [] for i in graph}
        self.assertEqual(len(list(components(graph, reverse))), len(graph))

    def test_coverage_overrides_filename(self):
        self.put("x.py", "x = 1")
        self.put("tests/test_x.py", "def test_x(): pass")
        for count, priority in ((0, "Guided"), (79, "Guided"), (80, "Routine")):
            data = {"files": {"x.py": {"summary": {"num_statements": 100, "covered_lines": count}}}}
            evidence = self.put("cov.json", json.dumps(data))
            self.assertEqual(self.files(coverage=evidence)["x.py"]["priority"], priority)

    def test_reject_unmatched_or_invalid_coverage(self):
        self.put("x.py", "x = 1")
        for name in ("other.py", "x.py"):
            path = self.put("cov.json", json.dumps({"files": {name: {}}}))
            with self.assertRaises(ValueError):
                scan(self.root, coverage=path)

    def test_discovery_and_partial_scan(self):
        self.put(".venv/bad.py", "?")
        self.put("migrations/bad.py", "?")
        self.put("tests/test_bad.py", "return 1")
        self.put("empty.py", "# no code")
        self.put("huge.py", "#" * 1_000_001)
        self.put("README.md", "usage")
        good = self.put("good.py", "x = 2")
        (self.root / "alias.py").symlink_to(good)
        report = scan(self.root, exclude=["migrations"])
        self.assertEqual(report["empty"], 1)
        self.assertEqual({i["path"] for i in report["issues"]}, {"huge.py", "tests/test_bad.py"})
        self.assertEqual(len(report["files"]), 1)
        self.assertEqual(report["signals"][2]["paths"], ["README.md"])

    def test_score_clamps_at_zero(self):
        file = {"findings": [], "tests": [], "effects": [], "coverage": None}
        for i in range(8):
            record(file, "depth", (6, i), "work")
        assess(file)
        self.assertEqual(file["score"], 0)

    def test_legacy_encoding(self):
        path = self.root / "legacy.py"
        path.write_bytes(b"# coding: latin-1\nname = 'caf\xe9'\n")
        self.assertEqual(self.files()["legacy.py"]["sloc"], 1)

    def test_long_function_thresholds(self):
        for lines, points in [(59, 0), (60, 8), (99, 8), (100, 16)]:
            with self.subTest(sloc=lines):
                self.put("many.py", "def many():\n" + "    step()\n" * (lines-1))
                file = self.files()["many.py"]
                self.assertEqual(file["score"], 100 - points)
                self.assertEqual(file["sloc"], lines)

    def test_match_does_not_imply_covering_a_branch(self):
        source = self.put("price.py", "def price(x): return x <= 100")
        self.put("test_price.py", "def test_placeholder(): pass")
        before = self.files()["price.py"]
        source.write_text("def price(x): return x < 100")
        after = self.files()["price.py"]
        self.assertEqual(after["tests"], ["test_price.py"])
        self.assertEqual(after["score"], before["score"])
        self.assertIsNone(after["coverage"])
