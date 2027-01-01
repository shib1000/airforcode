//! Exercise change review against local, disposable Git history. No target tests run.
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};
use tempfile::TempDir;

fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "user.name=AIR tests",
            "-c",
            "user.email=air@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.autocrlf=false",
            "-c",
            "core.hooksPath=.disabled-hooks",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn put(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn project(files: &[(&str, &str)]) -> TempDir {
    let tmp = TempDir::new().unwrap();
    git(tmp.path(), &["init", "-q"]);
    for &(path, src) in files {
        put(tmp.path(), path, src);
    }
    git(tmp.path(), &["add", "-f", "."]);
    git(tmp.path(), &["commit", "-qm", "Before"]);
    tmp
}

fn run(root: &Path, args: &[&str], status: i32) -> Output {
    let out = Command::new(env!("CARGO_BIN_EXE_airforcode"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(status),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}
fn scan(root: &Path, args: &[&str], status: i32) -> Value {
    let mut args = args.to_vec();
    args.extend(["--json", "-"]);
    serde_json::from_slice(&run(root, &args, status).stdout).unwrap()
}

const PY: &str =
    "class Column:\n    def name(self):\n        return 'a'\n\ndef unchanged(): return 1\n";
const TEST:&str="from column import Column\nclass TestColumn:\n    def test_simple(self):\n        assert Column().name()\n    def test_text(self):\n        # name()\n        assert 'name()'\n";
const ID: &str = "tests/test_column.py::TestColumn::test_simple";

#[test]
fn scope_includes_staged_and_unstaged_edits_but_excludes_ignored_and_filtered_paths() {
    let tmp = project(&[
        ("pkg/column.py", PY),
        ("pkg/tests/test_column.py", TEST),
        ("outside.py", "old=1"),
        ("pkg/examples/demo.py", "original=1"),
        ("pkg/.gitignore", "generated/\n"),
    ]);
    let root = tmp.path().join("pkg");
    put(&root, "generated/broken.py", "class =");
    put(&root, "examples/demo.py", "pass");
    put(tmp.path(), "outside.py", "other=2");
    put(&root, "column.py", &PY.replace("'a'", "'b'"));
    git(&root, &["add", "column.py"]);
    put(&root, "column.py", &PY.replace("'a'", "1 if self else 2"));
    let args = [
        "--agent",
        "--diff",
        "HEAD",
        "--exclude",
        "examples",
        "--history",
    ];
    let report = scan(&root, &args, 0);
    let r = &report["review"];
    assert_eq!(r["changes"].as_array().unwrap().len(), 1);
    let file = &r["changes"][0];
    assert_eq!(file["path"], "column.py");
    assert_eq!(file["history"]["commits"], 1);
    assert_eq!(
        file["history"]["cochanges"][0]["path"],
        "tests/test_column.py"
    );
    assert_eq!(file["functions"].as_array().unwrap().len(), 1);
    let f = &file["functions"][0];
    assert_eq!(f["name"], "Column.name");
    assert_eq!(f["complexity"], 2);
    assert_eq!(f["tests"], json!([ID]));
    assert_eq!(r["tests"][ID]["line"], 3);
    assert_eq!(r["counts"]["pending"], 1);
    let text = String::from_utf8(run(&root, &args, 0).stdout).unwrap();
    assert!(text.contains("Column.name") && text.contains(ID));
    assert!(!text.contains("AI readiness"));
}

#[test]
fn verification_is_bound_to_the_source_and_does_not_modify_scores() {
    let tmp = project(&[("column.py", PY), ("tests/test_column.py", TEST)]);
    let root = tmp.path();
    let gate = ["--agent", "--fail-on", "verification"];
    assert_eq!(scan(root, &gate, 0)["review"]["status"], "unchanged");
    put(root, "column.py", &PY.replace("'a'", "'b'"));
    let initial = scan(root, &gate, 1);
    let snapshot = &initial["review"]["snapshot"];
    let args = [
        "--agent",
        "--fail-on",
        "verification",
        "--test-results",
        "observed.json",
    ];
    for (status, expected, code) in [
        ("failed", "failed", 1),
        ("skipped", "pending", 1),
        ("passed", "passed", 0),
    ] {
        let observed =
            json!({"snapshot":snapshot,"tests":[{"id":ID,"status":status,"previous":"passed"}]});
        put(root, "observed.json", &observed.to_string());
        let report = scan(root, &args, code);
        assert_eq!(report["review"]["status"], expected);
        assert_eq!(report["review"]["tests"][ID]["status"], status);
        assert_eq!(
            report["review"]["counts"]["regressions"]
                .as_array()
                .unwrap()
                .len(),
            usize::from(status == "failed")
        );
        for key in ["files", "summary", "readiness"] {
            assert_eq!(report[key], initial[key]);
        }
    }
    put(root, "column.py", &PY.replace("'a'", "'c'"));
    assert!(
        String::from_utf8_lossy(&run(root, &args, 2).stderr).contains("different review snapshot")
    );
}

#[test]
fn unrelated_or_repeated_observations_are_rejected_and_partial_runs_stay_pending() {
    let tmp = project(&[
        ("column.py", PY),
        ("tests/test_column.py", TEST),
        ("tests/test_other.py", "def test_two(): assert obj.name()"),
    ]);
    let root = tmp.path();
    put(root, "column.py", &PY.replace("'a'", "'b'"));
    let snapshot = &scan(root, &["--agent"], 0)["review"]["snapshot"];
    let args = [
        "--agent",
        "--test-results",
        "results.json",
        "--fail-on",
        "verification",
    ];
    let ok = json!({"id":ID,"status":"passed"});
    for invalid in [
        json!([ok, ok]),
        json!([{"id":"other","status":"passed"}]),
        json!([{"id":ID,"status":"unknown"}]),
    ] {
        put(
            root,
            "results.json",
            &json!({"snapshot":snapshot,"tests":invalid}).to_string(),
        );
        run(root, &args, 2);
    }
    put(
        root,
        "results.json",
        &json!({"snapshot":snapshot,"tests":[ok]}).to_string(),
    );
    let partial = scan(root, &args, 1);
    assert_eq!(partial["review"]["counts"]["passed"], 1);
    assert_eq!(partial["review"]["counts"]["pending"], 1);
    run(
        root,
        &[
            "--agent",
            "--test-results",
            "results.json",
            "--json",
            "results.json",
        ],
        2,
    );
}

#[test]
fn web_go_and_inline_rust_tests_are_indexed_by_call() {
    let tmp=project(&[
        ("lib/a.js","export const charge = () => 1;"),
        ("lib/a.test.js","import {charge} from './a'; test('zero', () => { charge(); });"),
        ("lib/b.ts","export function rate(): number { return 1; }"),
        ("lib/b.spec.ts","import {rate} from './b'; it('rate check', () => { expect(rate()).toBe(1); });"),
        ("a.go","package p\nfunc Quote() int { return 1 }\n"),
        ("a_test.go","package p\nfunc TestQuote(t *testing.T) { if Quote()!=1 { t.Fail() } }\n"),
        ("src/lib.rs","fn cost()->i32 { 1 }\n#[cfg(test)] mod tests { #[test] fn zero() { assert_eq!(super::cost(),1); } }"),
    ]);
    let root = tmp.path();
    for path in ["lib/a.js", "lib/b.ts", "a.go", "src/lib.rs"] {
        let content = fs::read_to_string(root.join(path)).unwrap();
        put(root, path, &content.replacen('1', "2", 1));
    }
    let report = scan(root, &["--agent"], 0);
    let tests = report["review"]["tests"].as_object().unwrap();
    for id in [
        "lib/a.test.js::zero",
        "lib/b.spec.ts::rate check",
        "a_test.go::TestQuote",
        "src/lib.rs::tests::zero",
    ] {
        assert!(tests.contains_key(id), "{id} missing from {tests:?}");
    }
    assert_eq!(tests.len(), 4);
}

#[test]
fn missing_tests_file_fallback_deletions_and_untracked_sources_are_distinct() {
    let tmp = project(&[
        ("column.py", PY),
        ("tests/test_column.py", TEST),
        ("old.py", "def remove(): pass\n"),
    ]);
    let root = tmp.path();
    put(root, "column.py", &format!("VERSION=1\n{PY}"));
    put(root, "new app.py", "def fresh(): return True\n");
    fs::remove_file(root.join("old.py")).unwrap();
    let r = &scan(root, &["--agent", "--fail-on", "verification"], 1)["review"];
    assert_eq!(r["status"], "missing");
    assert_eq!(r["tests"]["tests/test_column.py"]["name"], Value::Null);
    let changes = r["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 3);
    for (name, kind) in [("new app.py", "added"), ("old.py", "removed")] {
        let c = changes.iter().find(|c| c["path"] == name).unwrap();
        assert_eq!(c["functions"][0]["change"], kind);
        assert_eq!(c["needsTest"], true);
    }
}

#[test]
fn change_mode_requires_valid_git_inputs_and_keeps_parse_errors_inconclusive() {
    let tmp = project(&[("column.py", PY), ("other.py", "n = 0")]);
    let root = tmp.path();
    run(root, &["--diff", "unknown-ref"], 2);
    run(root, &["--diff=--help"], 2);
    run(root, &["--agent", "column.py"], 2);
    run(root, &["--fail-on", "verification"], 2);
    run(root, &["--history"], 2);
    put(root, "column.py", "class =");
    let report = scan(root, &["--agent", "--fail-on", "verification"], 2);
    assert_eq!(report["review"]["status"], "incomplete");
    assert_eq!(report["issues"][0]["path"], "column.py");
}

#[test]
fn a_common_function_name_uses_file_links_and_anonymous_callbacks_do_not_move() {
    let tmp = project(&[
        (
            "one.js",
            "export function total() { return 1; }\nexport const other = () => [1].map(v => v);",
        ),
        ("two.js", "export function total() { return 3; }"),
        (
            "one.test.js",
            "import {total} from './one'; test('case',()=>total()); test('case',()=>total());",
        ),
        (
            "two.test.js",
            "import {total} from './two'; test('unrelated',()=>total());",
        ),
    ]);
    put(
        tmp.path(),
        "one.js",
        "\nexport function total() { return 2; }\nexport const other = () => [1].map(v => v);",
    );
    let review = &scan(tmp.path(), &["--agent"], 0)["review"];
    let ids = review["tests"].as_object().unwrap();
    assert_eq!(ids.len(), 2);
    assert!(ids.keys().all(|k| k.starts_with("one.test.js::case@")));
    assert_eq!(
        review["changes"][0]["functions"].as_array().unwrap().len(),
        1
    );
}

#[test]
fn review_score_changes_are_local_to_each_function() {
    let tmp = project(&[(
        "m.py",
        "def simple(): return 0\n\ndef complex(): return 0\n",
    )]);
    let many = "    if x: return 1\n".repeat(20);
    put(
        tmp.path(),
        "m.py",
        &format!("def simple(): return 2\n\ndef complex(x):\n{many}    return 0\n"),
    );
    let r = scan(tmp.path(), &["--agent"], 0);
    let list = &r["review"]["changes"][0]["functions"];
    assert_eq!(list[0]["score"], 100);
    assert_eq!(list[1]["previousScore"], 100);
    assert!(list[1]["score"].as_u64().unwrap() < 100);
    assert_eq!(list[1]["complexity"], 21);
    let ordinary = scan(tmp.path(), &[], 0);
    assert_eq!(r["files"], ordinary["files"]);
    assert!(ordinary.get("review").is_none());
}

#[test]
fn review_never_runs_target_git_drivers_or_hooks() {
    let tmp = project(&[
        ("quote.py", "def rate(): return 2\n"),
        (".gitattributes", "*.py filter=custom diff=custom\n"),
    ]);
    let root = tmp.path();
    for (key, val) in [
        ("filter.custom.clean", "echo clean > executed"),
        ("diff.custom.textconv", "echo text > executed"),
        ("core.fsmonitor", "echo watcher > executed"),
    ] {
        git(root, &["config", key, val]);
    }
    put(root, "quote.py", "def rate(): return 3\n");
    let report = scan(root, &["--agent", "--history"], 0);
    assert!(!root.join("executed").exists());
    assert_eq!(
        report["review"]["changes"][0]["functions"][0]["name"],
        "rate"
    );
}

#[test]
fn call_sites_are_limited_to_the_changed_module_and_its_importers() {
    let tmp = project(&[
        (
            "rates.py",
            "def tax(n): return 0\n\ndef cost(n): return n + tax(n)\n",
        ),
        ("orders.py", "from rates import tax\nvat = tax(5)"),
        ("unrelated.py", "from other import tax\nvat = tax(5)"),
    ]);
    let root = tmp.path();
    put(
        root,
        "rates.py",
        "def tax(n): return n / 5\n\ndef cost(n): return n + tax(n)\n",
    );
    let review = &scan(root, &["--agent"], 0)["review"];
    let f = &review["changes"][0]["functions"][0];
    assert_eq!(
        f["callSites"],
        json!([{"path":"orders.py","line":2},{"path":"rates.py","line":3}])
    );
}

#[test]
fn rust_method_calls_and_local_helpers_do_not_select_unrelated_free_functions() {
    let src = "pub fn output() -> i32 { 1 }
pub fn helper() -> i32 { 1 }
impl Cart { pub fn total(&self) -> i32 { 1 } }
";
    let tests = "fn helper() -> i32 { 1 }
#[test] fn decoy() { command.output(); helper(); assert_eq!(helper(), 1); }
#[test] fn actual() { assert_eq!(Cart.total(), 1); }
#[test] fn direct() { Cart.total(); }
";
    let tmp = project(&[("src/lib.rs", src), ("tests/checkout.rs", tests)]);
    put(tmp.path(), "src/lib.rs", &src.replace("1 }", "2 }"));
    let r = scan(tmp.path(), &["--agent"], 0);
    let functions = &r["review"]["changes"][0]["functions"];
    assert_eq!(functions[0]["tests"], json!([]));
    assert_eq!(functions[1]["tests"], json!([]));
    assert_eq!(
        functions[2]["tests"],
        json!(["tests/checkout.rs::actual", "tests/checkout.rs::direct"])
    );
    assert_eq!(r["review"]["status"], "missing");
}

#[test]
fn changing_a_constant_and_a_function_keeps_whole_file_checks() {
    let tmp = project(&[("column.py", PY), ("tests/test_column.py", TEST)]);
    let root = tmp.path();
    put(
        root,
        "column.py",
        &format!("VERSION=1\n{}", PY.replace("'a'", "'b'")),
    );
    let initial = scan(root, &["--agent"], 0);
    let r = &initial["review"];
    assert_eq!(r["changes"][0]["outsideFunctions"], true);
    assert_eq!(
        r["changes"][0]["fileTests"],
        json!(["tests/test_column.py"])
    );
    assert_eq!(r["changes"][0]["functions"][0]["tests"], json!([ID]));
    let observed = json!({"snapshot":r["snapshot"],"tests":[{"id":ID,"status":"passed"}]});
    put(root, "observed.json", &observed.to_string());
    let gate = [
        "--agent",
        "--fail-on",
        "verification",
        "--test-results",
        "observed.json",
    ];
    assert_eq!(scan(root, &gate, 1)["review"]["status"], "pending");
    put(
        root,
        "tests/test_column.py",
        &TEST.replace("assert Column()", "assert not Column()"),
    );
    run(root, &gate, 2);
}

#[test]
fn history_orders_equal_priorities_using_only_commits_through_the_requested_base() {
    let tmp = project(&[("a.py", "x=0"), ("z app.py", "z=0"), ("peer.py", "v=0")]);
    let root = tmp.path();
    put(root, "z app.py", "z=1");
    put(root, "peer.py", "v=1");
    git(root, &["commit", "-qam", "Together"]);
    put(root, "a.py", "x=2");
    git(root, &["commit", "-qam", "Recent"]);
    put(root, "z app.py", "z=2");
    let reviewed = scan(root, &["--agent", "--diff", "HEAD^", "--history"], 0);
    let review = &reviewed["review"];
    assert_eq!(review["historyCommits"], 2);
    let top = &review["changes"][0];
    assert_eq!(top["path"], "z app.py");
    assert_eq!(top["history"]["commits"], 2);
    assert_eq!(
        top["history"]["cochanges"][0],
        json!({"path":"peer.py","commits":2})
    );
    assert_eq!(review["changes"][1]["history"]["commits"], 1);
}

fn observed(root: &Path, id: &str, outcome: &str, failure: Value) {
    let scan = scan(root, &["--agent"], 0);
    let run = json!({"snapshot":scan["review"]["snapshot"],"tests":[
        {"id":id,"status":outcome,"previous":"passed","failure":failure}
    ]});
    put(root, "observed.json", &run.to_string());
}

#[test]
fn failures_require_a_new_production_edit_and_fresh_pass_or_an_unresolved_reason() {
    let tmp = project(&[("column.py", PY), ("tests/test_column.py", TEST)]);
    let root = tmp.path();
    put(root, "column.py", &PY.replace("'a'", "'b'"));
    let failure =
        json!({"assertion":"assert name() == 'a'","expected":"a","actual":"b\n\u{1b}","line":4});
    observed(root, ID, "failed", failure.clone());
    let flags = ["--agent", "--test-results", "observed.json"];
    let output = run(
        root,
        &[flags.as_slice(), &["--json", "failed.json"]].concat(),
        1,
    );
    let text = String::from_utf8(output.stdout).unwrap();
    for part in [
        "UNRESOLVED",
        "REGRESSION",
        "Column.name",
        "L4",
        "assert name()",
        "expected",
        "actual",
    ] {
        assert!(text.contains(part), "{text}");
    }
    assert!(!text.contains('\u{1b}') && !text.contains("Snapshot"));
    let initial = scan(root, &flags, 1);
    assert_eq!(initial["review"]["tests"][ID]["failure"], failure);
    assert_eq!(initial["review"]["resolution"]["status"], "required");
    let retry = [flags.as_slice(), &["--resolve", "failed.json"]].concat();
    let reason = "Need the missing fixture";
    let declared = scan(
        root,
        &[retry.as_slice(), &["--unresolved", reason]].concat(),
        1,
    );
    assert_eq!(
        declared["review"]["resolution"],
        json!({"status":"unresolved","reason":reason,"tests":[ID]})
    );
    run(
        root,
        &[retry.as_slice(), &["--unresolved", "  "]].concat(),
        2,
    );
    run(
        root,
        &[retry.as_slice(), &["--json", "failed.json"]].concat(),
        2,
    );
    observed(root, ID, "passed", Value::Null);
    assert_eq!(
        scan(root, &retry, 1)["review"]["resolution"]["status"],
        "blocked"
    );
    put(root, "column.py", &PY.replace("'a'", "str('a')"));
    run(root, &retry, 2); // stale runner data
    let waiting = scan(root, &["--agent", "--resolve", "failed.json"], 1);
    assert_eq!(waiting["review"]["resolution"]["status"], "blocked");
    observed(root, ID, "passed", Value::Null);
    let final_run = scan(root, &retry, 0);
    assert_eq!(final_run["review"]["resolution"]["status"], "resolved");
    run(
        root,
        &[retry.as_slice(), &["--unresolved", "unnecessary"]].concat(),
        2,
    );
    run(root, &[retry.as_slice(), &["--exclude", "etc"]].concat(), 2);
}

#[test]
fn a_test_only_edit_and_malformed_diagnostics_cannot_close_a_failure() {
    let tmp = project(&[("column.py", PY), ("tests/test_column.py", TEST)]);
    let root = tmp.path();
    put(root, "column.py", &PY.replace("'a'", "'b'"));
    let flags = ["--agent", "--test-results", "observed.json"];
    for (outcome, invalid) in [
        ("passed", json!({"actual":"a"})),
        ("failed", json!({"line":0,"expected":"a"})),
        ("failed", json!({"actual":"x".repeat(4097)})),
        ("failed", json!({"unexpected":true})),
    ] {
        observed(root, ID, outcome, invalid);
        run(root, &flags, 2);
    }
    observed(root, ID, "failed", Value::Null);
    run(
        root,
        &[flags.as_slice(), &["--json", "failed.json"]].concat(),
        1,
    );
    put(
        root,
        "tests/test_column.py",
        &format!("{TEST}\n# comment\n"),
    );
    let now = scan(root, &["--agent"], 0);
    let checks: Vec<_> = now["review"]["tests"]
        .as_object()
        .unwrap()
        .keys()
        .map(|id| json!({"id":id,"status":"passed"}))
        .collect();
    put(
        root,
        "observed.json",
        &json!({"snapshot":now["review"]["snapshot"],"tests":checks}).to_string(),
    );
    let r = scan(
        root,
        &[flags.as_slice(), &["--resolve", "failed.json"]].concat(),
        1,
    );
    assert_eq!(r["review"]["status"], "passed");
    assert_eq!(r["review"]["resolution"]["status"], "blocked");
}

#[test]
fn compact_output_keeps_regressions_first_and_full_json_keeps_every_case() {
    let cases: String = (0..6)
        .map(|i| format!("def test_case_{i}(): assert foo()\n"))
        .collect();
    let tmp = project(&[("foo.py", "def foo(): return 1"), ("test_foo.py", &cases)]);
    let root = tmp.path();
    put(root, "foo.py", "def foo(): return 0");
    let before = scan(root, &["--agent"], 0);
    let mut tests = vec![];
    for i in 0..6 {
        tests.push(json!({"id":format!("test_foo.py::test_case_{i}"),"status":if i==0 {"passed"} else {"failed"},"previous":if i==5 {"passed"} else {"failed"}}));
    }
    put(
        root,
        "results.json",
        &json!({"snapshot":before["review"]["snapshot"],"tests":tests}).to_string(),
    );
    let args = ["--agent", "--history", "--test-results", "results.json"];
    let text = String::from_utf8(run(root, &args, 1).stdout).unwrap();
    assert_eq!(text.matches("test_foo.py::").count(), 3);
    assert!(
        text.contains("2 more checks")
            && !text.contains("test_case_0")
            && !text.contains("Recent edits")
    );
    assert!(text.find("test_case_5").unwrap() < text.find("test_case_1").unwrap());
    assert_eq!(
        scan(root, &args, 1)["review"]["tests"]
            .as_object()
            .unwrap()
            .len(),
        6
    );
}

#[test]
fn an_exact_revert_still_requires_the_failing_check_to_run_again() {
    let tmp = project(&[("column.py", PY), ("tests/test_column.py", TEST)]);
    let root = tmp.path();
    put(root, "column.py", &PY.replace("'a'", "'b'"));
    observed(root, ID, "failed", Value::Null);
    run(
        root,
        &[
            "--agent",
            "--test-results",
            "observed.json",
            "--json",
            "failed.json",
        ],
        1,
    );
    put(root, "column.py", PY);
    let plan = scan(root, &["--agent", "--resolve", "failed.json"], 1);
    assert_eq!(plan["review"]["status"], "pending");
    assert_eq!(plan["review"]["tests"][ID]["path"], "tests/test_column.py");
    observed(root, ID, "passed", Value::Null);
    let verified = scan(
        root,
        &[
            "--agent",
            "--test-results",
            "observed.json",
            "--resolve",
            "failed.json",
        ],
        0,
    );
    assert_eq!(verified["review"]["resolution"]["status"], "resolved");
}

#[test]
fn task_context_works_without_git_and_remains_opt_in() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    put(
        root,
        "rates.py",
        "def applyDiscount(price):\n    return price - 5 # 界\n",
    );
    put(root,"tests/test_rates.py","from rates import applyDiscount\ndef test_discount():\n    assert applyDiscount(10) == 5\n");
    put(
        root,
        "examples/discount.py",
        "def applyDiscount(): return 'excluded'",
    );
    let normal = scan(root, &["--exclude", "examples"], 0);
    assert!(normal.get("guidance").is_none());
    let args = [
        "--task",
        "apply discount",
        "--exclude",
        "examples",
        "--context-budget",
        "217",
    ];
    let report = scan(root, &args, 0);
    let info = &report["guidance"];
    assert_eq!(info["kind"], "static");
    assert_eq!(info["targets"][0]["scope"], "applyDiscount");
    assert_eq!(
        info["targets"][0]["contracts"][0]["assertion"],
        "assert applyDiscount(10) == 5"
    );
    assert!(info["targets"][0]["source"]
        .as_str()
        .unwrap()
        .contains("price - 5"));
    assert!(!info.to_string().contains("excluded"));
    assert_eq!(report["summary"], normal["summary"]);
    assert!(run(root, &args, 0).stdout.len() <= 217);
    assert!(
        scan(root, &["--task", "nonexistent"], 0)["guidance"]["targets"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    run(root, &["--task", "   "], 2);
    run(root, &["--contracts", "--context-budget", "0"], 2);
}

#[test]
fn indirect_contracts_are_advisory_and_cycles_terminate() {
    let tmp = project(&[
        ("maths.py", "def discount(x):\n    return x - 1\n"),
        (
            "orders.py",
            "from maths import discount\ndef apply(x):\n    return discount(x)\n",
        ),
        (
            "api.py",
            "from orders import apply\ndef total(x):\n    return apply(x) if x else total(1)\n",
        ),
        (
            "tests/test_api.py",
            "from api import total\ndef test_totals():\n    assert total(8) == 7\n",
        ),
    ]);
    let root = tmp.path();
    put(root, "maths.py", "def discount(x):\n    return x - 2\n");
    let report = scan(root, &["--impact", "--fail-on", "verification"], 1);
    let item = &report["guidance"]["targets"][0];
    assert_eq!(item["callers"][0]["scope"], "apply");
    assert_eq!(item["callers"][1]["scope"], "total");
    assert_eq!(item["contracts"][0]["depth"], 2);
    assert_eq!(item["contracts"][0]["assertion"], "assert total(8) == 7");
    assert_eq!(report["review"]["status"], "missing");
    assert_eq!(report["review"]["tests"], json!({}));
}

#[test]
fn risk_signals_are_scoped_to_code_and_never_report_test_failures() {
    let src = "def fits(x):\n    return x < 3\ndef other():\n    return 1\n";
    let tmp = project(&[("lib.py", src)]);
    let root = tmp.path();
    put(
        root,
        "lib.py",
        &src.replace("x < 3", "x <= 3 # throw yield"),
    );
    let r = scan(root, &["--regression-risk", "--diff", "HEAD"], 0);
    let t = &r["guidance"]["targets"][0];
    assert_eq!(t["scope"], "fits");
    assert_eq!(t["risks"][0]["kind"], "boundary");
    assert_eq!(t["risks"][0]["line"], 2);
    assert!(t["possibleGaps"].as_array().unwrap().len() >= 2);
    assert!(!t["risks"].to_string().contains("errors"));
    assert_eq!(r["review"]["counts"]["failed"], 0);
    put(root, "lib.py", &src.replace("x < 3", "x < 3 # if x <= 2"));
    let r = scan(root, &["--impact"], 0);
    assert_eq!(r["review"]["changes"][0]["behaviorChanges"], json!([]));
    assert!(scan(root, &["--agent"], 0)["review"]["changes"][0]
        .get("behaviorChanges")
        .is_none());
}

#[test]
fn contract_sources_cover_web_go_and_rust() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    for (path, src) in [
        ("lib.js", "export function twice(x){return x*2;}"),
        (
            "lib.test.js",
            "import {twice} from './lib'; test('two',()=>expect(twice(2)).toBe(4));",
        ),
        ("hello.ts", "export function triple(x:number){return x*3;}"),
        (
            "hello.test.ts",
            "import {triple} from './hello'; it('three',()=>assert.equal(triple(2),6));",
        ),
        (
            "main.go",
            "package lib\nfunc sum(x int) int { return x + 1 }",
        ),
        (
            "main_test.go",
            "package lib\nfunc TestSum(t *testing.T){ if sum(1) != 2 { t.Fatal(1) } }",
        ),
        (
            "src/lib.rs",
            "fn inc(x:i32)->i32{x+1}\n#[test] fn test_inc(){ assert_eq!(inc(1),2); }",
        ),
    ] {
        put(root, path, src);
    }
    let r = scan(root, &["--contracts"], 0);
    for scope in ["twice", "triple", "sum", "inc"] {
        let t = r["guidance"]["targets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["scope"] == scope)
            .unwrap();
        assert_eq!(t["contracts"][0]["callInAssertion"], true, "{scope}: {t}");
    }
}

#[test]
fn repository_graph_connects_types_functions_imports_tests_and_patterns() {
    let root=project(&[
        ("maths.py","class Basket:\n    def item_cost(self, n): return n*3\n"),
        ("shop.py","from maths import Basket\ndef total(n): return Basket().item_cost(n)\ndef fee(n): return Basket().item_cost(n)+1\n"),
        ("tests/test_maths.py","from maths import Basket\ndef test_cost(): assert Basket().item_cost(2)==6\n"),
        ("examples/demo.py","def item_cost(n): return n"),
    ]);
    let output = scan(
        root.path(),
        &["--graph", "--patterns", "--exclude", "examples"],
        0,
    );
    let repo = &output["repository"];
    assert!(!repo.to_string().contains("demo.py"));
    let nodes = repo["graph"]["nodes"].as_array().unwrap();
    let edges = repo["graph"]["edges"].as_array().unwrap();
    let links = |a: &str, kind: &str, b: &str| {
        edges.iter().any(|e| {
            e["kind"] == kind
                && nodes[e["from"].as_u64().unwrap() as usize]["name"] == a
                && nodes[e["to"].as_u64().unwrap() as usize]["name"] == b
        })
    };
    assert!(links("Basket", "defines", "Basket.item_cost"));
    assert!(links("shop.py", "imports", "maths.py"));
    assert!(links("fee", "mayCall", "Basket.item_cost"));
    assert!(links(
        "tests/test_maths.py::test_cost",
        "mayTest",
        "Basket.item_cost"
    ));
    assert_eq!(repo["patterns"]["naming"]["Python"]["snake_case"], 1);
    assert_eq!(repo["patterns"]["sharedFunctions"][0]["callerCount"], 2);
    assert!(scan(root.path(), &[], 0).get("repository").is_none());
}

#[test]
fn corrections_are_local_historical_hints_and_never_test_outcomes() {
    let root = project(&[("lib.py", "def price(x): return x")]);
    let path = root.path();
    for (v, msg) in [
        (1, "fix: address rounding"),
        (2, "fix a regression"),
        (3, "prefix fixtures"),
    ] {
        put(path, "lib.py", &format!("def price(x): return x+{v}"));
        git(path, &["commit", "-qam", msg]);
    }
    put(path, "lib.py", "def price(x): return x-1");
    let report = scan(path, &["--post-edit", "--history"], 0);
    let r = &report["review"];
    let h = &r["changes"][0]["history"];
    assert_eq!(h["commits"], 4);
    assert_eq!(h["correctionCommits"], 2);
    assert_eq!(h["signals"], json!({"fix":1,"regression":1}));
    assert_eq!(r["correctionHistory"][0]["path"], "lib.py");
    assert!(!h.to_string().contains("rounding"));
    assert_eq!(r["counts"]["failed"], 0);
    let earlier = scan(path, &["--diff", "HEAD~2", "--history"], 0);
    assert_eq!(
        earlier["review"]["changes"][0]["history"]["correctionCommits"],
        1
    );
}

#[test]
fn public_signature_changes_and_removals_are_separate_from_scores() {
    let root = project(&[
        (
            "cost.py",
            "def cost(x): return 1\ndef _internal(x): return x\nclass Old: pass\n",
        ),
        (
            "ui.ts",
            "export function run(x: number): number {return x;}",
        ),
        ("ui.js", "export function render(x) {return x;}"),
        ("api.go", "package api\nfunc Export(x int) int {return x}"),
        ("src/lib.rs", "pub fn get(x:i32)->i32{x}"),
    ]);
    let p = root.path();
    put(
        p,
        "cost.py",
        "def cost(x): return 'one'\ndef _internal(y,z): return y+z",
    );
    put(
        p,
        "ui.ts",
        "export function run(x: string): string {return x;}",
    );
    put(p, "ui.js", "export async function render(x) {return x;}");
    put(
        p,
        "api.go",
        "package api\nfunc Export(x int, y int) int {return x+y}",
    );
    put(p, "src/lib.rs", "fn get(x:i32)->i32{x}");
    let r = scan(p, &["--api-compat", "--fail-on", "api"], 1);
    let risks: Vec<_> = r["review"]["changes"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|c| c["apiChanges"].as_array().unwrap())
        .collect();
    for (name, reason) in [
        ("cost", "returnShape"),
        ("Old", "typeRemoved"),
        ("run", "returnType"),
        ("render", "async"),
        ("Export", "parameters"),
        ("get", "visibility"),
    ] {
        assert!(
            risks.iter().any(|v| v["symbol"] == name
                && v["reasons"].as_array().unwrap().iter().any(|t| t == reason)),
            "{name} {reason} {risks:?}"
        );
    }
    assert!(!risks.iter().any(|v| v["symbol"] == "_internal"));
    assert_eq!(r["review"]["counts"]["failed"], 0);
    assert!(r.get("guidance").is_none());
    assert_eq!(r["summary"], scan(p, &[], 0)["summary"]);
    assert_eq!(
        scan(p, &["--post-edit"], 0)["guidance"]["budgetReason"],
        "publicInterface"
    );
    run(p, &["--fail-on", "api"], 2);
}

#[test]
fn pre_edit_context_and_post_edit_results_adapt_to_evidence() {
    let tmp = project(&[
        ("limit.py", "def fits(x): return x<=1"),
        (
            "test_limit.py",
            "from limit import fits\ndef test_exact(): assert fits(1)",
        ),
    ]);
    let root = tmp.path();
    let before = scan(root, &["--pre-edit", "fits"], 0);
    let g = &before["guidance"];
    assert_eq!(g["targets"][0]["precautions"][0]["kind"], "boundary");
    assert!(g["text"].as_str().unwrap().contains("test_exact"));
    put(root, "limit.py", "def fits(x): return x<1");
    let plan = scan(root, &["--post-edit"], 0);
    let obs = json!({"snapshot":plan["review"]["snapshot"],"tests":[{"id":"test_limit.py::test_exact","status":"failed"}]});
    put(root, "results.json", &obs.to_string());
    let after = scan(root, &["--post-edit", "--test-results", "results.json"], 1);
    assert!(
        after["guidance"]["budgetBytes"].as_u64().unwrap() > g["budgetBytes"].as_u64().unwrap()
    );
    let manual = scan(
        root,
        &[
            "--post-edit",
            "--test-results",
            "results.json",
            "--context-budget",
            "99",
        ],
        1,
    );
    assert_eq!(manual["guidance"]["budgetBytes"], 99);
    assert!(manual["guidance"]["text"].as_str().unwrap().len() <= 99);
}

fn feed(root: &Path, argv: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_airforcode"))
        .args(argv)
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Invalid options can end the process before it reads any input.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    child.wait_with_output().unwrap()
}

fn protocol(root: &Path, argv: &[&str], input: &str) -> Vec<Value> {
    let result = feed(root, argv, input);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}

#[test]
fn mcp_stdio_respects_workspace_and_protocol_boundaries() {
    let tmp = project(&[
        ("lib.py", "def price(x): return x"),
        (".gitignore", "secret.py\n"),
        ("examples/decoy.py", "def price(x): return 333"),
    ]);
    put(tmp.path(), "lib.py", "def price(x,y): return x+y");
    put(tmp.path(), "secret.py", "def price(x): return 444");
    let input = r#"bad JSON
{"jsonrpc":"2.0","id":0,"method":"tools/list"}
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"ping"}
{"jsonrpc":"2.0","id":3,"method":"tools/list"}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"air_pre_edit","arguments":{"task":"price","contextBudget":8192}}}
{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"air_post_edit"}}
{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"air_graph","arguments":{"query":"price"}}}
{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"air_patterns"}}
{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"air_history"}}
{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"air_graph","arguments":{"path":".."}}}
{"jsonrpc":"2.0","id":"x","method":"tools/call","params":{"name":"other"}}
"#;
    let out = protocol(
        tmp.path(),
        &["mcp", "--exclude", "examples", "--context-budget", "300"],
        input,
    );
    assert_eq!(out.len(), 12);
    assert_eq!(out[0]["error"]["code"], -32700);
    assert_eq!(out[1]["error"]["code"], -32002);
    assert_eq!(out[2]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(out[3]["result"], json!({}));
    assert_eq!(out[4]["result"]["tools"].as_array().unwrap().len(), 5);
    assert!(out[4]["result"]["tools"][0]["description"]
        .as_str()
        .unwrap()
        .starts_with("Experimental."));
    let payload = |i: usize| {
        serde_json::from_str::<Value>(out[i]["result"]["content"][0]["text"].as_str().unwrap())
            .unwrap()
    };
    assert_eq!(payload(5)["budgetBytes"], 300);
    assert_eq!(payload(5)["budgetReason"], "serverLimit");
    assert!(payload(5)["context"]
        .as_str()
        .unwrap()
        .contains("return x+y"));
    assert_eq!(
        payload(6)["verification"]["apiChanges"][0]["risk"]["symbol"],
        "price"
    );
    assert_eq!(payload(7)["matches"].as_array().unwrap().len(), 1);
    assert!(!payload(7).to_string().contains("secret.py"));
    assert_eq!(payload(8)["naming"]["Python"]["singleWord"], 1);
    assert_eq!(payload(9)["commits"], 1);
    assert_eq!(out[10]["result"]["isError"], true);
    assert_eq!(out[11]["error"]["code"], -32602);
    assert_eq!(out[11]["id"], "x");
}

#[test]
fn hooks_only_return_guidance_for_relevant_events() {
    let tmp = project(&[("app.py", "def check(x): return x<0")]);
    let root = tmp.path();
    let pre = protocol(
        root,
        &["hook"],
        r#"{"hook_event_name":"UserPromptSubmit","prompt":"adjust check"}"#,
    );
    assert!(pre[0]["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap()
        .contains("boundary"));
    put(root, "app.py", "def check(x): return x<=0");
    let post = protocol(
        root,
        &["hook"],
        r#"{"hook_event_name":"PostToolUse","tool_name":"Edit"}"#,
    );
    assert!(post[0]["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap()
        .contains("verification"));
    assert_eq!(
        protocol(
            root,
            &["hook"],
            r#"{"hook_event_name":"PostToolUse","tool_name":"Read"}"#
        ),
        vec![json!({})]
    );
}

fn hook_error(root: &Path, args: &[&str], event: &Value) -> String {
    let out = feed(root, &[&["hook"], args].concat(), &event.to_string());
    let message = String::from_utf8(out.stderr).unwrap();
    // Exit 2 would make the client discard the user's prompt.
    assert_eq!(out.status.code(), Some(1), "{message}");
    assert!(out.stdout.is_empty());
    message
}

#[test]
fn hook_errors_never_block_a_long_prompt() {
    let tmp = project(&[("app.py", "def check(x): return x<0")]);
    let event = |n| json!({"hook_event_name":"UserPromptSubmit","prompt":"x".repeat(n)});
    assert!(hook_error(tmp.path(), &[], &event(8193)).contains("Invalid task"));
    protocol(tmp.path(), &["hook"], &event(8192).to_string());
}

#[test]
fn hook_errors_never_block_when_a_source_file_is_broken() {
    let tmp = project(&[
        ("app.py", "def check(x): return x<0"),
        ("bad.py", "def f(:"),
    ]);
    for event in [
        json!({"hook_event_name":"UserPromptSubmit","prompt":"fix the syntax error"}),
        json!({"hook_event_name":"PostToolUse","tool_name":"Edit"}),
    ] {
        assert!(hook_error(tmp.path(), &[], &event).contains("Incomplete scan"));
    }
}

#[test]
fn hook_errors_never_block_without_supported_source() {
    let tmp = project(&[("notes.md", "Plans")]);
    let event = json!({"hook_event_name":"UserPromptSubmit","prompt":"draft a plan"});
    assert!(hook_error(tmp.path(), &[], &event).contains("Incomplete scan"));
}

#[test]
fn hook_errors_never_block_on_invalid_options() {
    let tmp = project(&[("app.py", "def check(x): return x<0")]);
    let event = json!({"hook_event_name":"UserPromptSubmit","prompt":"adjust check"});
    for args in [["--root", "missing"], ["--context-budget", "0"]] {
        assert!(!hook_error(tmp.path(), &args, &event).is_empty());
    }
    run(tmp.path(), &["mcp", "--context-budget", "0"], 2);
}

#[test]
fn api_risks_follow_method_owners_and_simple_return_values() {
    let tmp = project(&[
        (
            "ui.js",
            "export class A { cost(n) {return n;} }\nexport class B { cost() {return 0;} }",
        ),
        (
            "api.go",
            "package api\ntype Item struct{}\nfunc (i *Item) Price() any { return 1 }",
        ),
        (
            "src/lib.rs",
            "pub struct Item;\nimpl Item { pub fn cost() -> impl Display { 1 } }",
        ),
    ]);
    let p = tmp.path();
    put(p, "ui.js", "export class B { cost() {return 0;} }\nexport class A { cost(n, discount) {return n-discount;} }");
    put(
        p,
        "api.go",
        "package api\ntype Item struct{}\nfunc (i *Item) Price() any { return \"free\" }",
    );
    put(
        p,
        "src/lib.rs",
        "pub struct Item;\nimpl Item { pub fn cost() -> impl Display { \"free\" } }",
    );
    let r = scan(p, &["--api-compat", "--graph"], 0);
    let risks: Vec<_> = r["review"]["changes"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|c| c["apiChanges"].as_array().unwrap())
        .collect();
    assert_eq!(risks.len(), 3, "{risks:?}");
    for (symbol, reason) in [
        ("A.cost", "parameters"),
        ("Item.Price", "returnShape"),
        ("Item.cost", "returnShape"),
    ] {
        assert!(
            risks
                .iter()
                .any(|v| v["symbol"] == symbol && v["reasons"] == json!([reason])),
            "{risks:?}"
        );
    }
}

#[test]
fn ambiguous_names_stay_out_of_helper_recommendations() {
    let tmp = project(&[("items.py", "class Item:\n    def price(self): return 1\nclass Gift:\n    def price(self): return 0\ndef fee(x): return x.price()\ndef total(x): return x.price()+1")]);
    let r = scan(tmp.path(), &["--patterns"], 0);
    assert_eq!(r["repository"]["patterns"]["sharedFunctions"], json!([]));
}

#[test]
fn hook_checks_snapshot_before_surfacing_observed_failures() {
    let tmp = project(&[
        ("lib.py", "def fits(n): return n<=3"),
        (
            "test_lib.py",
            "from lib import fits\ndef test_exact(): assert fits(3)",
        ),
    ]);
    let p = tmp.path();
    put(p, "lib.py", "def fits(n): return n<3");
    let plan = scan(p, &["--diff", "HEAD"], 0);
    let obs = json!({"snapshot":plan["review"]["snapshot"],"tests":[{"id":"test_lib.py::test_exact","status":"failed","previous":"passed","failure":{"expected":"true","actual":"false"}}]});
    put(p, "results.json", &obs.to_string());
    let args = [
        "hook",
        "--test-results",
        "results.json",
        "--context-budget",
        "64",
    ];
    let event = r#"{"hook_event_name":"PostToolUse","tool_name":"Write"}"#;
    let out = protocol(p, &args, event);
    let body = out[0]["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap()
        .split_once('\n')
        .unwrap()
        .1;
    let data: Value = serde_json::from_str(body).unwrap();
    assert!(data["context"].as_str().unwrap().len() <= 64);
    assert_eq!(
        data["verification"]["checks"][0]["failure"]["expected"],
        "true"
    );
    assert_eq!(data["verification"]["resolution"]["status"], "required");
    assert_eq!(
        data["verification"]["counts"]["regressions"],
        json!(["test_lib.py::test_exact"])
    );
    put(p, "lib.py", "def fits(n): return 3>=n");
    run(p, &["--post-edit", "--test-results", "results.json"], 2);
}
