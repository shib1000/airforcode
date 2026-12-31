"""Boundary cases for the reference scanner and saved reports."""
import ast
from collections import defaultdict
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest

from readiness import coverage_data, discovery, parsers, polyglot, profiles, review, structure
from readiness.__main__ import check_outputs
from scripts import baselines, check_parity, export_rules


class EvidenceTests(unittest.TestCase):
    def test_parity_checks_readiness_even_if_structure_matches(self):
        report = json.loads((baselines.OUT / "gin.json").read_bytes())
        with self.assertRaisesRegex(SystemExit, "differs from Python reference in readiness"):
            check_parity.check_results("gin", report, dict(report, readiness={}))

    def test_export_check_preserves_a_stale_policy_until_explicit_sync(self):
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder) / "rubric.json"
            out.write_text("{}")
            with self.assertRaises(SystemExit):
                export_rules.sync(out, check=True)
            self.assertEqual(out.read_text(), "{}")
            export_rules.sync(out, check=False)
            self.assertEqual(json.loads(out.read_bytes()), baselines.POLICY)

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

    def test_go_blocks_do_not_count_the_same_statement_twice(self):
        block = "proj/main.go:1.1,1.5"
        rows = ["mode: atomic", f"{block} 2 0", f"{block} 2 4", f"{block} 2 0"]
        result = dict(coverage_data.go_profile(rows))
        self.assertEqual(result["proj/main.go"], dict(covered=2, total=2))
        with self.assertRaisesRegex(ValueError, "Conflicting"):
            dict(coverage_data.go_profile(rows + [f"{block} 3 0"]))

    def test_context_limits_are_inclusive(self):
        files = [dict(sloc=300, imports=["x"] * 8), dict(sloc=301, imports=["x"] * 9)]
        self.assertEqual(profiles.context(files)[0], 500)

    def test_nested_manifests_and_agents_keep_original_paths(self):
        paths = ["src/AGENTS.md", "lib/Cargo.toml", "lib/README.md", ".github/workflows/ci.yaml"]
        setup, ci, docs, agents = discovery.project_signals(paths)
        self.assertEqual([s["paths"] for s in (setup, ci, docs, agents)],
                         [["lib/Cargo.toml"], [".github/workflows/ci.yaml"], [], ["src/AGENTS.md"]])

    def test_python_parameters_and_docstrings(self):
        code = "def send(self, value, /, *args, dry=False, **kwargs):\n    'Example'\n    return value\n"
        tree = ast.parse(code)
        self.assertEqual(structure.source_lines(tree, code), {1, 3})
        names = [a.arg for a in structure.parameters(tree.body[0])]
        self.assertEqual(names, ["value", "dry", "args", "kwargs"])

    def test_literal_imports_and_nested_async_callbacks(self):
        code = "export {x} from './x';\nconst run = () => ids.forEach(async id => send(id));\nimport(path)"
        tree = parsers.parse("a.js", code)
        self.assertEqual(parsers.module_refs(tree), [("./x", 1)])
        file = polyglot.inspect_tree("a.js", "JavaScript", tree, defaultdict(list))
        self.assertEqual(file["functions"], 2)
        self.assertEqual([c["title"] for c in file["checks"]], ["Async forEach callback"])

    def test_go_ignores_only_a_discarded_final_call_result(self):
        root = parsers.parse("a.go", "package x\nfunc f() { _, ok := lookup(); x, _ := get() }\n")
        result = {"checks": []}
        for item in parsers.nodes(root):
            review.go_check(result, item)
        self.assertEqual([c["title"] for c in result["checks"]], ["Discarded call result"])

    def test_json_stdout_is_allowed_but_cannot_overwrite_a_coverage_input(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "counts.json"
            args = SimpleNamespace(target=d, baseline=None, coverage=[path], html=None, json=Path("-"))
            check_outputs(args)
            args.json = path
            with self.assertRaisesRegex(ValueError, "separate"):
                check_outputs(args)
