import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from textwrap import dedent
import unittest

from readiness import scan
from readiness.output import as_html
from readiness.project_links import go_name


class MultilingualTests(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)

    def put(self, name, content):
        path = self.root / name
        path.parent.mkdir(exist_ok=True, parents=True)
        path.write_text(dedent(content), encoding="utf-8")
        return path

    def files(self, **kwargs):
        report = scan(self.root, **kwargs)
        self.assertFalse(report["issues"])
        return {item["path"]: item for item in report["files"]}

    def test_all_languages_and_filter(self):
        self.put("app.py", "def f(): return 3")
        self.put("app.js", "export const f=()=>3")
        self.put("app.ts", "export const f=():number=>3")
        self.put("app.go", "package demo\nfunc f() int {return 3}")
        report = scan(self.root)
        self.assertEqual(set(report["languages"]), {"Python", "JavaScript", "TypeScript", "Go"})
        self.assertEqual(report["summary"]["files"], 4)
        self.assertEqual(set(self.files(languages=["go", "typescript"])), {"app.ts", "app.go"})
        self.assertEqual(set(self.files(languages="javascript")), {"app.js"})
        html = as_html(report)
        self.assertIn("Language filter", html)
        self.assertNotIn("Local Python analysis", html)

    def test_jsx_tsx_and_module_extensions(self):
        self.put("item.jsx", "export const App = () => <a>Hello</a>")
        self.put("item.tsx", "export const Box = (v:string): JSX.Element => <p>{v}</p>")
        for ext in ("mjs", "cjs", "cts", "mts"):
            self.put("value." + ext, "const id=x=>x")
        files = self.files()
        self.assertEqual(len(files), 6)
        self.assertEqual(files["item.tsx"]["annotated"], 1)
        self.assertEqual(files["item.jsx"]["language"], "JavaScript")
        self.assertEqual(files["value.mts"]["language"], "TypeScript")

    def test_branching_regions_and_location(self):
        self.put("complex.js", """\
        export function check(a,b,c,d,e) {
          if (a && b && (c || d)) {
            for (const item of e) {
              if (item) {
                if (d) return item
              }
            }
          }
          for (const other of e) {
            if (other && a) return other
          }
        }
        """)
        file = self.files()["complex.js"]
        metrics = {f["rule"]: (f["value"], f["line"]) for f in file["findings"]}
        self.assertEqual(metrics, dict(depth=(4,5), branches=(11,1), regions=(2,1),
                                       condition=(4,2), parameters=(5,1)))
        self.assertEqual(file["score"], 56)
        self.assertEqual(file["priority"], "High")

    def test_class_and_nested_callbacks(self):
        self.put("stuff.ts", """\
        class Calculator {
          run(a: number, b: number, c: number, d: number, e?: number): number {
            const inner = (a,b,c,d,e) => a
            return inner(a,b,c,d,e)
          }
        }
        """)
        item = self.files()["stuff.ts"]
        self.assertEqual([i["scope"] for i in item["findings"]], ["run", "run.inner"])
        self.assertEqual(item["functions"], 2)
        self.assertEqual(item["annotated"], 1)

    def test_ignores_comments_and_strings_and_does_not_execute(self):
        marker = self.root / "executed"
        self.put("a.cjs", f"""\
        // if (a && b && c && d) {{ go run() }}
        const message = 'list.forEach(async x=>await x())';
        require('fs').writeFileSync({json.dumps(str(marker))}, "oops");
        """)
        file = self.files()["a.cjs"]
        self.assertFalse(marker.exists())
        self.assertEqual(file["checks"], [])
        self.assertEqual(file["sloc"], 2)
        self.assertEqual(file["score"], 100)

    def test_promises_are_review_notes(self):
        self.put("jobs.mjs", """\
        rows.forEach(async row => {await send(row)});
        load().then(use);
        const a=new Promise(async (resolve) => resolve(1));
        load().then(use).catch(error);
        async function handled(){return load().then(use)}
        """)
        file = self.files()["jobs.mjs"]
        self.assertEqual([c["line"] for c in file["checks"]], [1, 2, 3])
        self.assertEqual(file["score"], 100)
        self.assertEqual(file["priority"], "Guided")

    def test_js_ts_import_graph_and_web_tests(self):
        self.put("src/a.ts", "export {x} from './b.jsx'")
        self.put("src/b.jsx", "const a = require('./a.js'); export const x=1;")
        self.put("src/extra/index.js", "export const value=1")
        self.put("src/use.ts", "const lazy = import('./extra')")
        self.put("tests/widgets.spec.ts", "import {x} from '../src/a'; it('runs',()=>x)")
        self.put("src/use.test.js", "test('use',()=>{})")
        self.put("src/b.test.jsx", "// no test cases")
        files = self.files()
        self.assertEqual(len(files), 4)
        self.assertEqual(files["src/a.ts"]["tests"], ["tests/widgets.spec.ts"])
        self.assertEqual(files["src/a.ts"]["findings"][0]["rule"], "cycle")
        self.assertEqual(files["src/b.jsx"]["dependents"], ["src/a.ts"])
        self.assertEqual(files["src/b.jsx"]["tests"], [])
        self.assertEqual(files["src/use.ts"]["imports"], ["src/extra/index.js"])
        self.assertEqual(files["src/use.ts"]["priority"], "Routine")

    def test_no_cross_language_credit(self):
        self.put("foo.py", "answer=42")
        self.put("foo.js", "const answer=42")
        self.put("foo.go", "package demo\nconst answer=42")
        self.put("foo.spec.js", "test('works',()=>{})")
        files = self.files()
        self.assertEqual([p for p in files if files[p]["tests"]], ["foo.js"])

    def test_indirect_web_tests_need_unique_reachable_implementation(self):
        self.put("index.ts", "export * from './src/api'")
        self.put("src/api.ts", "export * from './driver'; export * from './types'")
        self.put("src/driver.js", "export const run = () => 42")
        self.put("src/types.ts", "export type Name = string")
        self.put("src/unrelated.ts", "export const other = () => 1")
        for stem in ("driver", "types", "unrelated"):
            self.put(f"test/{stem}.spec.ts", "import '../index'; it('works', () => {})")
        files = self.files()
        driver = files["src/driver.js"]
        self.assertEqual(driver["indirectTests"], ["test/driver.spec.ts"])
        self.assertEqual(driver["tests"], [])
        self.assertEqual(driver["priority"], "Guided")
        self.assertEqual(driver["reasons"], ["Only indirect test candidates found"])
        self.assertEqual([p for p, f in files.items() if "indirectTests" in f], ["src/driver.js"])
        self.put("elsewhere/driver.ts", "export const driver = () => 0")
        self.assertNotIn("indirectTests", self.files()["src/driver.js"])

    def test_web_tests_rank_exact_subject_first_and_shared_modules_break_ties(self):
        self.put("z.js", "export const z = () => 1")
        self.put("a.js", "import {z} from './z'; z()")
        self.put("a.test.ts", "import './a'; import './z'; it('all', () => {})")
        self.put("z.spec.js", "import './z'; test('z', () => {})")
        files = self.files()
        self.assertEqual(list(files), ["z.js", "a.js"])
        self.assertEqual(files["z.js"]["tests"], ["z.spec.js", "a.test.ts"])
        self.assertEqual([f["priority"] for f in files.values()], ["Routine", "Routine"])

    def test_source_env_is_included_unless_excluded_or_marked_as_an_environment(self):
        self.put("lib/env/settings.js", "export const value = 1")
        self.put("env/pyvenv.cfg", "")
        self.put("env/bad.py", "???")
        self.put("tools/env/conda-meta/history", "")
        self.put("tools/env/bad.py", "???")
        self.assertEqual(list(self.files()), ["lib/env/settings.js"])
        self.assertEqual(self.files(exclude=["env"]), {})

    def test_go_method_result_goroutine_and_tests(self):
        self.put("api.go", """\
        package main
        type Service struct {}
        func (s *Service) Run(a,b,c,d,e int, opts ...string) {
           go publish()
           result, _ := fetch()
           _ = result
        }
        """)
        self.put("api_test.go", 'package main\nimport "testing"\nfunc TestRun(t *testing.T) {}')
        file = self.files()["api.go"]
        self.assertEqual(file["functions"], 1)
        self.assertEqual(file["findings"][0]["value"], 6)
        self.assertEqual([note["line"] for note in file["checks"]], [4, 5])
        self.assertEqual(file["tests"], ["api_test.go"])
        self.assertEqual(file["priority"], "Guided")

    def test_go_cycle_across_packages_and_nested_module(self):
        self.put("go.mod", "module example.org/repo")
        self.put("pkg/go.mod", 'module "example.org/module"\n\ngo 1.20')
        self.put("pkg/a/first.go", 'package a\nimport "example.org/module/b"')
        self.put("pkg/a/second.go", 'package a\nconst A=42')
        self.put("pkg/b/api.go", 'package b\nimport (a "example.org/module/a")')
        files = self.files()
        self.assertEqual(files["pkg/a/first.go"]["imports"], ["pkg/b/api.go"])
        self.assertEqual(files["pkg/b/api.go"]["imports"], ["pkg/a/first.go","pkg/a/second.go"])
        self.assertEqual(files["pkg/b/api.go"]["findings"][0]["rule"], "cycle")
        self.assertEqual(files["pkg/a/second.go"]["findings"], [])
        self.assertEqual(go_name("pkg/a.go", {"": "root", "pkg": "chosen"}), "chosen/a.go")

    def test_go_boolean_expression_and_branch_threshold(self):
        self.put("main.go", "package main\nfunc run(){for a && b || c && d {break}\n" +
                 "if ready {work()}\n" * 6 + "}")
        file = self.files()["main.go"]
        self.assertEqual([f["rule"] for f in file["findings"]], ["condition"])

    def test_duplicates_ignore_whitespace_and_comments(self):
        body = "\n".join(f"  step({n});" for n in range(9))
        self.put("a.js", "function first() {\n" + body + "\n}")
        self.put("b.js", "export function second(){\n// note\n" + body + "\n}")
        files = self.files()
        self.assertEqual(files["a.js"]["findings"][0]["peer"], "b.js:1")
        self.assertEqual(files["b.js"]["score"], 90)

    def test_skipped_invalid_code_and_exclusions(self):
        for path in ("bad.jsx", "bad.ts", "bad.go", "vendor/bad.go", "node_modules/bad.js"):
            self.put(path, "function {")
        self.put("good.ts", "export const one = 1")
        report = scan(self.root)
        self.assertEqual({i["path"] for i in report["issues"]}, {"bad.jsx","bad.go","bad.ts"})
        self.assertEqual(report["summary"]["files"], 1)
        self.assertTrue(all("Line " in issue["reason"] for issue in report["issues"]))

    def test_istanbul_go_and_python_coverage(self):
        self.put("go.mod", "module local.dev/service")
        self.put("sum.go", "package x\nfunc Sum()int{return 1}")
        self.put("price.ts", "export const price=()=>42")
        self.put("math.js", "export const sum=()=>42")
        self.put("one.py", "x=1")
        go = self.put("coverage.out", "mode: atomic\nlocal.dev/service/sum.go:2.1,2.9 5 2\n"
                                      "local.dev/service/sum.go:2.10,2.19 1 0\n")
        js = self.put("coverage-final.json", json.dumps({str(self.root / "math.js"): {"s":{"0":1,"1":0}}}))
        ts = self.put("coverage-summary.json", json.dumps({"total":{},"price.ts":{
            "statements":{"total":5,"covered":4}}}))
        py = self.put("coverage.json", json.dumps({"files":{"one.py":{"summary":{
            "num_statements":2, "covered_lines":1}}}}))
        files = self.files(coverage=[go, js, ts, py])
        self.assertEqual(files["sum.go"]["coverage"], {"total":6,"covered":5})
        self.assertEqual(files["math.js"]["coverage"], {"total":2,"covered":1})
        self.assertEqual(files["price.ts"]["priority"], "Routine")
        self.assertEqual(files["one.py"]["priority"], "Guided")
        with self.assertRaisesRegex(ValueError,"Overlapping"):
            scan(self.root, coverage=[go,go])

    def test_cli_mixed_and_single_file(self):
        self.put("a.js","export const item=42")
        path = self.put("b.go","package calc\nconst x = 1")
        self.assertEqual(scan(path)["files"][0]["language"], "Go")
        proc = subprocess.run([sys.executable,"-B","-m","readiness",str(self.root),
                               "--language","javascript","--json","-"], text=True, capture_output=True)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertEqual(list(json.loads(proc.stdout)["languages"]), ["JavaScript"])
