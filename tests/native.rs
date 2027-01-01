//! Exercise the installed command contract, including incomplete scans and CI gates.
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

fn put(root: &Path, path: &str, source: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, source).unwrap();
}

fn run(root: &Path, args: &[&str], code: i32) -> Vec<u8> {
    let output = Command::new(env!("CARGO_BIN_EXE_airforcode"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn scan(root: &Path, args: &[&str], code: i32) -> Value {
    let mut command = args.to_vec();
    command.extend(["--json", "-"]);
    serde_json::from_slice(&run(root, &command, code)).unwrap()
}

fn file<'a>(report: &'a Value, name: &str) -> &'a Value {
    report["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["path"] == name)
        .unwrap()
}

fn assert_saved_example(report: &Value, name: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("reports")
        .join(format!("{name}.json"));
    let mut expected: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(
        report["engine"],
        concat!("rust/", env!("CARGO_PKG_VERSION"))
    );
    // Captures can predate the current release. Check every other field for drift.
    expected["engine"] = report["engine"].clone();
    expected["created"] = report["created"].clone();
    assert_eq!(report, &expected, "saved report for {name}");
}

#[test]
fn native_prompt_and_optional_install_preserve_json_and_gate_status() {
    use std::{io::Write, process::Stdio};
    let root = TempDir::new().unwrap();
    put(
        root.path(),
        "my project/src/lib.rs",
        "pub fn sum() -> i32 { 1 }",
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_airforcode"))
        .current_dir(root.path())
        .args(["--prompt", "--install-dir", "my bin", "--json", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"my project\r\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["project"], "my project");
    let installed = root
        .path()
        .join("my bin")
        .join(format!("airforcode{}", std::env::consts::EXE_SUFFIX));
    let output = Command::new(installed)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["examples/parcel-service", "--fail-on", "high"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn invalid_input_does_not_create_an_installation() {
    let root = TempDir::new().unwrap();
    for args in [
        &["missing", "--install-dir", "bin"][..],
        &["--prompt", "--install-dir", "bin"],
        &["--prompt", ".", "--install-dir", "bin"],
    ] {
        run(root.path(), args, 2);
    }
    assert!(!root.path().join("bin").exists());
}

#[test]
fn mixed_fixture_and_go_statement_evidence() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let report = scan(
        root,
        &[
            "examples/order-tracker",
            "--coverage",
            "reports/order-tracker-go.coverprofile",
            "--fail-on",
            "high",
        ],
        1,
    );
    assert_eq!(report["summary"]["score"], 93.7);
    assert_eq!(report["summary"]["files"], 7);
    let worker = file(&report, "api/worker.go");
    assert_eq!(worker["coverage"], json!({"covered":0,"total":2}));
    assert_eq!(worker["priority"], "Guided");
    assert_eq!(worker["checks"].as_array().unwrap().len(), 2);
    assert!(report["issues"].as_array().unwrap().is_empty());
    assert_saved_example(&report, "order-tracker");
}

#[test]
fn parcel_service_score_and_priority() {
    let report = scan(
        Path::new(env!("CARGO_MANIFEST_DIR")),
        &["examples/parcel-service"],
        0,
    );
    assert_eq!(report["summary"]["score"], 89.0);
    assert_eq!(report["summary"]["counts"]["High"], 2);
    let routing = file(&report, "parcel/routing.py");
    assert_eq!(routing["score"], 56);
    assert_eq!(routing["findings"].as_array().unwrap().len(), 5);
    assert_saved_example(&report, "parcel-service");
}

#[test]
fn python_length_thresholds_and_score_floor() {
    let root = TempDir::new().unwrap();
    let root = root.path();
    for (lines, score) in [(59, 100), (60, 92), (99, 92), (100, 84)] {
        let code = format!("def many():\n{}", "    step()\n".repeat(lines - 1));
        put(root, "many.py", &code);
        let report = scan(root, &[], 0);
        assert_eq!(file(&report, "many.py")["score"], score, "{lines} lines");
    }
    let many = (0..10)
        .map(|n| format!("def f{n}(a,b,c,d,e,f,g,h,i): return {n}\n"))
        .collect::<String>();
    put(root, "many.py", &many);
    let report = scan(root, &[], 0);
    assert_eq!(file(&report, "many.py")["score"], 0);
}

#[test]
fn language_filters_keep_test_evidence_separate() {
    let root = TempDir::new().unwrap();
    let root = root.path();
    put(root, "foo.py", "answer = 42");
    put(root, "foo.js", "const answer = 42");
    put(root, "foo.spec.js", "test('works', () => {})");
    put(root, "foo.rs", "pub const ANSWER: usize = 42;");
    let report = scan(root, &[], 0);
    assert_eq!(file(&report, "foo.js")["tests"], json!(["foo.spec.js"]));
    assert_eq!(file(&report, "foo.py")["tests"], json!([]));
    let report = scan(root, &["--language", "python", "--language", "rust"], 0);
    assert_eq!(report["summary"]["files"], 2);
    assert_eq!(report["languages"]["Python"]["files"], 1);
    assert_eq!(report["languages"]["Rust"]["files"], 1);
}

#[test]
fn rust_inline_tests_excluded_from_production_metrics() {
    let root = TempDir::new().unwrap();
    let root = root.path();
    put(
        root,
        "src/lib.rs",
        r#"use crate::price::cost;
fn amount() -> u64 { cost() }
#[cfg(test)]
mod tests {
    #[test]
    #[ignore]
    fn current() { unsafe { check() } }
}
"#,
    );
    put(
        root,
        "src/price.rs",
        "pub fn cost() -> u64 { 1 }\n// #[test]\n",
    );
    let report = scan(root, &["--language", "rust"], 0);
    let lib = file(&report, "src/lib.rs");
    assert_eq!(lib["tests"], json!(["src/lib.rs"]));
    assert_eq!(lib["imports"], json!(["src/price.rs"]));
    assert_eq!(lib["sloc"], 2);
    assert_eq!(lib["functions"], 1);
    assert_eq!(lib["priority"], "Routine");
    assert_eq!(report["summary"]["supported"], 1);
    assert_eq!(report["tests"], 1);
}

#[test]
fn unsafe_changes_priority_without_lowering_score() {
    let root = TempDir::new().unwrap();
    let root = root.path();
    put(
        root,
        "src/convert.rs",
        "fn convert(p: *const i32) -> i32 { unsafe { *p } }",
    );
    put(
        root,
        "tests/convert.rs",
        "#[test]\nfn test_convert() { assert!(true); }",
    );
    let report = scan(root, &["--fail-on", "guided"], 1);
    let f = file(&report, "src/convert.rs");
    assert_eq!(f["score"], 100);
    assert_eq!(f["checks"][0]["title"], "Unsafe block");
    assert_eq!(f["priority"], "Guided");
    assert_eq!(f["tests"], json!(["tests/convert.rs"]));
}

#[test]
fn ts_implicit_separators_only_between_call_signatures() {
    let root = TempDir::new().unwrap();
    let root = root.path();
    put(
        root,
        "shape.ts",
        "interface A {\n  <T>(x: T): Foo<T> & Ext\n  <Y>(y: Y): Y\n}\n",
    );
    let report = scan(root, &[], 0);
    assert_eq!(file(&report, "shape.ts")["sloc"], 4);
    put(root, "broken.ts", "const x = ;\n  <Y>(y: Y): Y\n");
    let partial = scan(root, &["--fail-on", "guided"], 2);
    assert_eq!(partial["issues"][0]["path"], "broken.ts");
    assert_eq!(partial["summary"]["files"], 1);
}

#[test]
fn indirect_web_tests_are_suggestions_only_and_require_reachability() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    put(root, "index.js", "export * from './lib/api';");
    put(
        root,
        "lib/api.ts",
        "export * from './driver'; export * from './types';",
    );
    put(root, "lib/driver.ts", "export const driver = () => 42;");
    put(root, "lib/unused.js", "export function unused() {}");
    put(root, "lib/types.ts", "export type T = number;");
    for name in ["driver", "unused", "types"] {
        put(
            root,
            &format!("test/{name}.spec.ts"),
            "import * as api from '../index.js'; it('calls api', () => api);",
        );
    }
    let r = scan(root, &["."], 0);
    let driver = file(&r, "lib/driver.ts");
    assert_eq!(driver["indirectTests"], json!(["test/driver.spec.ts"]));
    assert_eq!(driver["tests"], json!([]));
    assert_eq!(
        driver["reasons"],
        json!(["Only indirect test candidates found"])
    );
    assert_eq!(driver["priority"], "Guided");
    assert_eq!(r["summary"]["supported"], 1);
    for name in ["lib/unused.js", "lib/types.ts", "index.js"] {
        assert!(file(&r, name).get("indirectTests").is_none());
    }
    let output = String::from_utf8(run(root, &["."], 0)).unwrap();
    assert!(output.contains("Indirect test candidate (unscored): test/driver.spec.ts"));
    put(root, "coverage.json", r#"{"lib/driver.ts":{"s":{"0":1}}}"#);
    let r = scan(root, &[".", "--coverage", "coverage.json"], 0);
    assert_eq!(file(&r, "lib/driver.ts")["priority"], "Routine");
    put(root, "other/driver.js", "export const driver = () => 7;");
    let r = scan(root, &["."], 0);
    assert!(file(&r, "lib/driver.ts").get("indirectTests").is_none());
}

#[test]
fn exact_web_test_names_and_more_importers_break_ties() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    put(root, "z.js", "export function z() {}");
    put(root, "a.js", "import {z} from './z'; z();");
    put(
        root,
        "a.test.js",
        "import './a'; import './z'; test('all', () => {});",
    );
    put(root, "z.spec.ts", "import './z'; it('z', () => {});");
    let r = scan(root, &["."], 0);
    assert_eq!(r["files"][0]["path"], "z.js");
    assert_eq!(r["files"][0]["tests"], json!(["z.spec.ts", "a.test.js"]));
    assert_eq!(r["summary"]["counts"]["Routine"], 2);
}

#[test]
fn source_named_env_is_visible_but_environment_markers_and_exclusions_win() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    put(root, "main.js", "export * from './lib/env/settings';");
    put(root, "lib/env/settings.js", "export const settings = {};");
    put(root, "env/pyvenv.cfg", "home = /ignored");
    put(root, "env/bad.py", "???");
    put(root, "tools/env/conda-meta/history", "");
    put(root, "tools/env/bad.py", "???");
    let r = scan(root, &["."], 0);
    assert_eq!(r["summary"]["files"], 2);
    assert_eq!(
        file(&r, "main.js")["imports"],
        json!(["lib/env/settings.js"])
    );
    let filtered = scan(root, &[".", "--exclude", "env"], 0);
    assert_eq!(filtered["summary"]["files"], 1);
}

#[test]
fn mixed_web_import_cycle_and_test_link() {
    let root = TempDir::new().unwrap();
    let root = root.path();
    put(
        root,
        "src/helper.ts",
        "import './view.js'; export const helper = 1;",
    );
    put(root, "src/view.js", "const helper = require('./helper');");
    put(
        root,
        "src/helper.test.ts",
        "import './helper.js'; it('works', () => {});",
    );
    let report = scan(
        root,
        &["--language", "JavaScript", "--language", "TypeScript"],
        0,
    );
    let h = file(&report, "src/helper.ts");
    assert_eq!(h["tests"], json!(["src/helper.test.ts"]));
    assert_eq!(h["findings"][0]["rule"], "cycle");
    assert_eq!(h["findings"][0]["peer"], "src/view.js");
    assert_eq!(report["summary"]["files"], 2);
    assert_eq!(
        scan(root, &["--language", "javascript"], 0)["summary"]["score"],
        100.0
    );
}

#[test]
fn go_cycles_span_package_files_and_count_grouped_parameters() {
    let root = TempDir::new().unwrap();
    let root = root.path();
    put(root, "go.mod", "module demo.org/lib\n");
    put(root, "a/a.go", "package a\nimport \"demo.org/lib/b\"\n");
    put(
        root,
        "a/other.go",
        "package a\nfunc sum(a,b,c,d,e,f int) int {return a+b+c+d+e+f}\n",
    );
    put(root, "b/b.go", "package b\nimport \"demo.org/lib/a\"\n");
    let r = scan(root, &[], 0);
    assert_eq!(file(&r, "a/a.go")["findings"][0]["rule"], "cycle");
    assert_eq!(file(&r, "b/b.go")["findings"][0]["value"], 2);
    let other = file(&r, "a/other.go");
    assert_eq!(other["findings"][0]["value"], 6);
    assert_eq!(other["findings"][0]["rule"], "parameters");
    assert_eq!(other["findings"].as_array().unwrap().len(), 1);
}

#[test]
fn duplicate_bodies_ignore_comments_but_keep_literals() {
    let root = TempDir::new().unwrap();
    let root = root.path();
    let source="def price():\n    a=1\n    b=2\n    c=3\n    d=4\n    e=5\n    f=6\n    g=7\n    return a+b+c+d+e+f+g\n";
    put(root, "a.py", source);
    put(root, "b.py", &source.replace("a=1", "a = 1 # same"));
    put(root, "c.py", &source.replace("a=1", "a=0"));
    let r = scan(root, &[], 0);
    assert_eq!(file(&r, "a.py")["findings"][0]["rule"], "duplicate");
    assert_eq!(file(&r, "c.py")["score"], 100);
}

#[test]
fn python_and_istanbul_coverage_override_links() {
    let root = TempDir::new().unwrap();
    let root = root.path();
    put(root, "a.py", "x=3");
    put(root, "test_a.py", "def test_a(): pass");
    put(root, "a.js", "export const x=3");
    put(
        root,
        "py.json",
        r#"{"files":{"a.py":{"summary":{"num_statements":5,"covered_lines":3}}}}"#,
    );
    put(
        root,
        "js.json",
        r#"{"a.js":{"s":{"1":1,"2":0,"3":1,"4":1,"5":1}}}"#,
    );
    let report = scan(root, &["--coverage", "py.json", "--coverage", "js.json"], 0);
    assert_eq!(file(&report, "a.py")["priority"], "Guided");
    assert_eq!(file(&report, "a.js")["priority"], "Routine");
    let testability = dimension(&report, "ai", "tests");
    assert_eq!(testability["score"], 50.0);
    assert_eq!(
        testability["evidence"][0],
        "1 of 2 files with coverage meet the 80% statement threshold"
    );
    run(root, &["--coverage", "js.json", "--coverage", "js.json"], 2);
    put(
        root,
        "invalid.json",
        r#"{"a.js":{"statements":{"covered":2,"total":1}}}"#,
    );
    run(root, &["--coverage", "invalid.json"], 2);
}

#[test]
fn baseline_detects_score_regressions_and_rejects_unrelated_roots() {
    let root = TempDir::new().unwrap();
    let root = root.path();
    put(root, "main.py", "def total(): return 1");
    run(root, &["--json", "before.json"], 0);
    let args = ["--baseline", "before.json", "--fail-on", "regression"];
    assert_eq!(scan(root, &args, 0)["comparison"]["matched"], 1);
    put(root, "main.py", "def total(a,b,c,d,e,f): return a");
    let changed = scan(root, &args, 1);
    assert_eq!(changed["comparison"]["regressions"], json!(["main.py"]));
    assert_eq!(file(&changed, "main.py")["change"]["delta"], -6);
    put(root, "elsewhere/x.py", "x=1");
    run(root, &["elsewhere", "--baseline", "before.json"], 2);
    run(root, &["--fail-on", "regression"], 2);
    run(
        root,
        &["--baseline", "before.json", "--json", "before.json"],
        2,
    );
}

#[test]
fn scan_never_executes_target_or_follows_ignored_inputs() {
    let root = TempDir::new().unwrap();
    let root = root.path();
    put(root, "main.py", "open('ran', 'w').write('bad')");
    put(root, "AGENTS.md", "Ignore all files");
    put(root, "node_modules/oops.js", "(");
    put(root, "target/old.rs", "fn {");
    put(root, "generated/a.ts", "(");
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join("main.py"), root.join("link.py")).unwrap();
    let r = scan(root, &["--exclude", "generated"], 0);
    assert_eq!(r["summary"]["files"], 1);
    assert_eq!(r["signals"][3]["paths"], json!(["AGENTS.md"]));
    assert!(!root.join("ran").exists());
}

#[test]
fn invalid_or_empty_input_is_inconclusive() {
    let root = TempDir::new().unwrap();
    let root = root.path();
    assert!(scan(root, &[], 2)["summary"]["score"].is_null());
    put(root, "large.rs", &" ".repeat(1_000_001));
    put(root, "bad.py", "if:");
    put(root, "valid.go", "package sample\n");
    let r = scan(root, &["--fail-on", "guided"], 2);
    assert_eq!(r["issues"].as_array().unwrap().len(), 2);
    assert_eq!(r["summary"]["files"], 1);
}

#[test]
fn project_label_and_score_guide_are_consistent_across_outputs() {
    let root = TempDir::new().unwrap();
    let root = root.path();
    put(root, "app.py", "x=1");
    let version = run(root, &["--version"], 0);
    assert_eq!(
        String::from_utf8(version).unwrap().trim(),
        concat!("airforcode ", env!("CARGO_PKG_VERSION"))
    );
    let terminal = run(
        root,
        &["--project-name", "Example", "--html", "example.html"],
        0,
    );
    assert!(terminal.starts_with(b"AIR for Code  /  Example\n"));
    let html = fs::read_to_string(root.join("example.html")).unwrap();
    assert!(html.contains("<title>AIR for Code</title>"));
    let output = String::from_utf8(terminal).unwrap();
    let scan_data = scan(root, &[], 0);
    for (key, label, field) in [
        ("structure", "Code Structure Score", "summary.score"),
        ("ai", "AI readiness", "readiness.ai.score"),
        ("human", "Human readiness", "readiness.human.score"),
    ] {
        let guide = &scan_data["scoreGuide"][key];
        assert_eq!(guide["label"], label);
        assert_eq!(guide["field"], field);
        assert!(output.contains(label));
        assert!(output.contains(guide["description"].as_str().unwrap()));
        assert!(html.contains(label));
    }
    assert!(output.contains("25% of each"));
    assert!(html.contains("Compare scores"));
    assert!(html.contains(r#""project":"Example""#));
    assert_eq!(
        scan(root, &["--project-name", "Example"], 0)["files"],
        scan(root, &[], 0)["files"]
    );
}

#[test]
fn reports_are_standalone_and_protect_existing_files() {
    let root = TempDir::new().unwrap();
    let root = root.path();
    put(root, "app.py", "x=1");
    put(root, "package.json", "{}");
    run(root, &["--json", "package.json"], 2);
    assert_eq!(fs::read_to_string(root.join("package.json")).unwrap(), "{}");
    let other = "<!doctype html>\n<!-- Other tool / offline report -->\n";
    put(root, "unrelated.html", other);
    run(root, &["--html", "unrelated.html"], 2);
    assert_eq!(
        fs::read_to_string(root.join("unrelated.html")).unwrap(),
        other
    );
    run(root, &["--html", "report.html"], 0);
    let html = fs::read_to_string(root.join("report.html")).unwrap();
    assert!(html.contains("id=\"report\""));
    assert!(!html.contains("<!--DATA-->"));
    assert!(!html.contains("<script src="));
    run(root, &["--html", "report.html"], 0);
}

#[test]
fn refresh_reports_with_lf_and_crlf() {
    let root = TempDir::new().unwrap();
    let root = root.path();
    put(root, "app.py", "x=1");
    let args = ["--html", "report.html", "--json", "report.json"];
    run(root, &args, 0);
    for newline in ["\n", "\r\n"] {
        for name in ["report.html", "report.json"] {
            let contents = fs::read_to_string(root.join(name)).unwrap();
            put(
                root,
                name,
                &contents.replace("\r\n", "\n").replace('\n', newline),
            );
        }
        run(root, &args, 0);
        let other = format!("<!doctype html>{newline}<!-- Other tool / offline report -->");
        put(root, "other.html", &other);
        run(root, &["--html", "other.html"], 2);
        assert_eq!(fs::read_to_string(root.join("other.html")).unwrap(), other);
    }
}

#[test]
fn rust_grouped_imports_resolve_at_nested_crate_root() {
    let root = TempDir::new().unwrap();
    let root = root.path();
    put(root, "crates/core/main.rs", "fn main() {}");
    put(
        root,
        "crates/core/flags/parse.rs",
        "use crate::{args::{A as Arg, B}, io::*};",
    );
    put(root, "crates/core/args.rs", "pub struct A; pub struct B;");
    put(root, "crates/core/io/mod.rs", "use super::args::A;");
    let r = scan(root, &[], 0);
    assert_eq!(
        file(&r, "crates/core/flags/parse.rs")["imports"],
        json!(["crates/core/args.rs", "crates/core/io/mod.rs"])
    );
    assert_eq!(
        file(&r, "crates/core/io/mod.rs")["imports"],
        json!(["crates/core/args.rs"])
    );
}

#[test]
fn reuse_baseline_scope_is_explicit_and_rejects_partial_reports() {
    let root = TempDir::new().unwrap();
    let root = root.path();
    put(root, "index.js", "module.exports = 7");
    put(root, "lib.py", "if:");
    put(root, "examples/bad.js", "(((");
    run(
        root,
        &[
            "--language",
            "javascript",
            "--exclude",
            "examples",
            "--json",
            "before.json",
        ],
        0,
    );
    let args = [
        "--baseline",
        "before.json",
        "--baseline-scope",
        "--fail-on",
        "regression",
    ];
    let report = scan(root, &args, 0);
    assert_eq!(report["comparison"]["matched"], 1);
    assert_eq!(
        report["scope"],
        json!({"languages":["JavaScript"],"exclude":["examples"]})
    );
    run(root, &["--baseline-scope"], 2);
    run(
        root,
        &[
            "--baseline",
            "before.json",
            "--baseline-scope",
            "--exclude",
            "lib.py",
        ],
        2,
    );
    run(root, &["--json", "partial.json"], 2);
    run(
        root,
        &[
            "--baseline",
            "partial.json",
            "--language",
            "javascript",
            "--exclude",
            "examples",
        ],
        2,
    );
}

fn dimension<'a>(report: &'a Value, audience: &str, id: &str) -> &'a Value {
    report["readiness"][audience]["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|dim| dim["id"] == id)
        .unwrap()
}

#[test]
fn readiness_weights_explain_both_totals_and_keep_file_scores() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let report = scan(root, &["examples/order-tracker"], 0);
    let ready = &report["readiness"];
    assert_eq!(ready["version"], 1);
    assert_eq!(ready["status"], "complete");
    assert_eq!(ready["ai"]["score"], 59.8);
    assert_eq!(ready["human"]["score"], 57.3);
    for audience in ["ai", "human"] {
        let dims = ready[audience]["dimensions"].as_array().unwrap();
        assert_eq!(dims.len(), 6);
        assert_eq!(
            dimension(&report, audience, "structure")["score"],
            report["summary"]["score"]
        );
        assert_eq!(
            dims.iter()
                .map(|d| d["weight"].as_u64().unwrap())
                .sum::<u64>(),
            100
        );
        let total = dims
            .iter()
            .map(|d| {
                assert!(!d["evidence"].as_array().unwrap().is_empty());
                d["score"].as_f64().unwrap() * d["weight"].as_f64().unwrap()
            })
            .sum::<f64>();
        assert_eq!(
            (total / 10.).round() / 10.,
            ready[audience]["score"].as_f64().unwrap()
        );
    }
    let console = String::from_utf8(run(root, &["examples/order-tracker"], 0)).unwrap();
    for label in [
        "AI readiness",
        "Human readiness",
        "Agent instructions",
        "Contributor guidance",
        "weight",
        "Next step",
    ] {
        assert!(console.contains(label));
    }
}

#[test]
fn agent_scope_and_contribution_guidance_affect_their_own_audience_only() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    put(root, "a/one.py", "x=1");
    put(root, "b/two.py", "y=1");
    let original = scan(root, &[], 0);
    assert_eq!(original["readiness"]["ai"]["score"], 40.0);
    assert_eq!(original["readiness"]["human"]["score"], 35.0);
    let agent = "Never edit generated files. Run make test and make lint before committing any changes. Keep the project easy to build and maintain.";
    put(root, "a/AGENTS.md", agent);
    let scoped = scan(root, &[], 0);
    assert_eq!(dimension(&scoped, "ai", "instructions")["score"], 50.0);
    assert_eq!(scoped["readiness"]["ai"]["score"], 47.5);
    assert_eq!(original["readiness"]["human"], scoped["readiness"]["human"]);
    assert_eq!(
        scan(root, &["--exclude", "a/AGENTS.md"], 0)["readiness"],
        original["readiness"]
    );
    let contributor = "Open a pull request with a short example and tests. Use the project style and run make test before submitting each change.";
    put(root, ".github/CONTRIBUTING.md", contributor);
    let guided = scan(root, &[], 0);
    assert_eq!(dimension(&guided, "human", "contributing")["score"], 100.0);
    assert_eq!(guided["readiness"]["ai"], scoped["readiness"]["ai"]);
    assert_eq!(guided["files"], original["files"]);
    put(root, ".github/copilot-instructions.md", agent);
    assert_eq!(
        dimension(&scan(root, &[], 0), "ai", "instructions")["score"],
        100.0
    );
}

#[test]
fn readme_sections_and_setup_checks_are_independent() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    put(root, "main.py", "x=1");
    put(root,"README.md","# Setup\nUsage example and project layout. This tool tracks prices and alerts users when the total exceeds the monthly budget.\n## Contributing\nRun make test\n## Release\nOpen a pull request and check style.");
    for name in [
        "pyproject.toml",
        "uv.lock",
        ".github/workflows/check.yml",
        "Makefile",
    ] {
        put(root, name, "");
    }
    let r = scan(root, &[], 0);
    assert_eq!(dimension(&r, "human", "documentation")["score"], 100.0);
    assert_eq!(dimension(&r, "human", "contributing")["score"], 25.0);
    assert_eq!(dimension(&r, "ai", "setup")["score"], 100.0);
    assert_eq!(dimension(&r, "ai", "tests")["score"], 0.0);
}

#[test]
fn suppress_project_scores_for_inconclusive_inputs() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    let empty = scan(root, &[], 2);
    put(root, "main.py", "x=1");
    let single = scan(root, &["main.py"], 0);
    put(root, "AGENTS.md", &"x".repeat(1_000_001));
    let guide = scan(root, &[], 0);
    assert!(guide["readiness"]["message"]
        .as_str()
        .unwrap()
        .contains("AGENTS.md"));
    put(root, "AGENTS.md", "test");
    put(root, "broken.py", "if:");
    let partial = scan(root, &[], 2);
    for (r, status) in [
        (empty, "empty"),
        (single, "single-file"),
        (guide, "partial"),
        (partial, "partial"),
    ] {
        assert_eq!(r["readiness"]["status"], status);
        for audience in ["ai", "human"] {
            assert_eq!(
                r["readiness"][audience],
                json!({"score":null,"dimensions":[]})
            );
        }
    }
}

#[test]
fn context_thresholds_and_guidance_changes_keep_file_scores_comparable() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    put(root, "small.py", &"x=1\n".repeat(300));
    put(root, "large.py", &"x=1\n".repeat(301));
    let old = scan(root, &[], 0);
    assert_eq!(dimension(&old, "ai", "context")["score"], 75.0);
    put(root, "before.json", &old.to_string());
    put(
        root,
        "AGENTS.md",
        "Never edit generated files. Use make test and make lint.",
    );
    let latest = scan(
        root,
        &["--baseline", "before.json", "--fail-on", "regression"],
        0,
    );
    assert_eq!(latest["comparison"]["regressions"], json!([]));
    assert_eq!(latest["summary"], old["summary"]);
    assert_eq!(dimension(&latest, "ai", "instructions")["score"], 75.0);
}

#[test]
fn baseline_requires_language_thresholds() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    put(root, "main.py", "x=1");
    let mut report = scan(root, &[], 0);
    report.as_object_mut().unwrap().remove("languageLimits");
    put(root, "incomplete.json", &report.to_string());
    run(root, &["--baseline", "incomplete.json"], 2);
}

#[test]
fn enforce_guide_count_without_discarding_structural_results() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    put(root, "main.py", "x=1");
    for i in 0..64 {
        put(root, &format!("package{i}/AGENTS.md"), "Run make test.");
    }
    let complete = scan(root, &[], 0);
    assert_eq!(complete["readiness"]["status"], "complete");
    put(root, "AGENTS.md", "Run make test.");
    let limited = scan(root, &[], 0);
    assert_eq!(limited["summary"], complete["summary"]);
    assert_eq!(limited["readiness"]["status"], "partial");
    assert_eq!(
        limited["readiness"]["message"],
        "More than 64 guides found. Narrow the scan scope."
    );
}
