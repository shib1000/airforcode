//! Render scan evidence without allowing project text to control the terminal.
mod agent;
mod repository;
use crate::{model::POLICY, readiness};
use serde_json::Value;

fn plain(v: &Value) -> String {
    v.as_str()
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}
fn readiness_summary(assessment: &Value, guide: &Value) {
    if let Some(message) = assessment.get("message") {
        println!("AI and human readiness unavailable. {}", plain(message));
        return;
    }
    println!("Each readiness score combines six dimensions. Code structure supplies 25% of each.");
    for id in ["ai", "human"] {
        let profile = &assessment[id];
        println!("\n{}  {}/100", plain(&guide[id]["label"]), profile["score"]);
        println!("{}", plain(&guide[id]["description"]));
        let items = profile["dimensions"].as_array().unwrap();
        for item in items {
            println!(
                "  {:<23} {:>5} / 100   weight {:>2}%",
                plain(&item["label"]),
                item["score"].to_string(),
                item["weight"].to_string()
            );
        }
        if let Some(action) = readiness::next_step(items) {
            println!("  Next step · {}", plain(action));
        }
    }
}
fn overview(r: &Value) {
    let stats = &r["summary"];
    println!("AIR for Code  /  {}", plain(&r["project"]));
    if stats["score"].is_null() {
        println!("Inconclusive. No supported application files were analyzed.")
    } else {
        println!(
            "{} {}/100  |  {} files  |  {} source lines",
            plain(&r["scoreGuide"]["structure"]["label"]),
            stats["score"],
            stats["files"],
            stats["sloc"]
        );
        println!("{}", plain(&r["scoreGuide"]["structure"]["description"]));
        for (lang, s) in r["languages"].as_object().unwrap() {
            println!("  {lang}  {} files · {}/100", s["files"], s["score"])
        }
        let c = &stats["counts"];
        println!(
            "High {}  Guided {}  Routine {}",
            c["High"], c["Guided"], c["Routine"]
        );
        println!(
            "Test evidence {}/{} files. No tests were executed.",
            stats["supported"], stats["files"]
        );
    }
}

fn test_candidates(f: &Value) {
    if let Some(test) = f["tests"].as_array().unwrap().first() {
        println!("  Test candidate: {}", plain(test));
    }
    if let Some(tests) = f["indirectTests"].as_array() {
        for test in tests {
            println!("  Indirect test candidate (unscored): {}", plain(test));
        }
    }
}

fn file_details(f: &Value) {
    let change = match f.get("change") {
        Some(c) if c["new"] == true => " (new file)".into(),
        Some(c) => format!(
            " ({:+}, previously {})",
            c["delta"].as_i64().unwrap(),
            plain(&c["previous"])
        ),
        None => String::new(),
    };
    println!(
        "\n{:<8} {:>3}  {}{change}",
        plain(&f["priority"]),
        f["score"],
        plain(&f["path"])
    );
    let reasons = f["reasons"].as_array().unwrap();
    if !reasons.is_empty() {
        println!(
            "  {}",
            reasons.iter().map(plain).collect::<Vec<_>>().join(" · ")
        )
    }
    test_candidates(f);
    for note in f["checks"].as_array().unwrap() {
        println!(
            "  L{} {} · {}",
            note["line"],
            plain(&note["title"]),
            plain(&note["action"])
        )
    }
    for item in f["findings"].as_array().unwrap() {
        let rule = &POLICY["rubric"]["rules"][plain(&item["rule"])];
        println!(
            "  L{} {}  {} ({} {}, -{})",
            item["line"],
            plain(&item["scope"]),
            plain(&rule["title"]),
            item["value"],
            plain(&rule["unit"]),
            item["points"]
        );
        println!(
            "    {}",
            plain(item.get("action").unwrap_or(&rule["action"]))
        );
        if !item["peer"].is_null() {
            println!("    Related file: {}", plain(&item["peer"]))
        }
    }
}

fn review_file(file: &Value) {
    let priority = plain(&file["priority"]);
    println!(
        "\n{}  {}  {}",
        plain(&file["change"]),
        plain(&file["path"]),
        priority
    );
    if let Some(history) = file.get("history") {
        println!("  Recent edits in {} commits", history["commits"]);
        for peer in history["cochanges"].as_array().unwrap() {
            println!(
                "    Also changed  {}  ({} commits)",
                plain(&peer["path"]),
                peer["commits"]
            );
        }
    }
    if let Some(importers) = file["importers"].as_array().filter(|a| !a.is_empty()) {
        println!(
            "  {} direct importers · {}",
            importers.len(),
            importers
                .iter()
                .take(5)
                .map(plain)
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
}

fn review_test(id: &Value, tests: &Value) {
    let test = &tests[id.as_str().unwrap()];
    let status = if test["status"].is_null() {
        "pending".into()
    } else {
        plain(&test["status"])
    };
    let location = test["failure"]["line"]
        .as_u64()
        .or_else(|| test["line"].as_u64())
        .map(|n| format!("  L{n}"))
        .unwrap_or_default();
    let lost = if test["previous"] == "passed" && test["status"] == "failed" {
        "  REGRESSION"
    } else {
        ""
    };
    println!("    {status:<8} {}{location}{lost}", plain(id));
    agent::details(test);
}

fn review_function(f: &Value, tests: &Value) {
    let delta = match (f["previousScore"].as_i64(), f["score"].as_i64()) {
        (Some(old), Some(score)) if old != score => format!(" ({:+})", score - old),
        _ => String::new(),
    };
    println!(
        "  L{}  {} {}  ·  score {}/100{delta}  ·  complexity {}  ·  nesting {}",
        f["line"],
        plain(&f["change"]),
        plain(&f["name"]),
        f["score"],
        f["complexity"],
        f["maxDepth"]
    );
    let sites = f["callSites"].as_array().unwrap();
    if !sites.is_empty() {
        let first = sites
            .iter()
            .take(5)
            .map(|s| format!("{}:{}", plain(&s["path"]), s["line"]))
            .collect::<Vec<_>>();
        println!(
            "    {} possible call sites · {}",
            sites.len(),
            first.join(", ")
        );
    }
    let ids = f["tests"].as_array().unwrap();
    if ids.is_empty() {
        println!("    No matching test call found");
    }
    for id in ids {
        review_test(id, tests);
    }
}

fn review_tests(file: &Value, tests: &Value) {
    if file["outsideFunctions"] == true {
        println!("  Review changes outside named functions as well.");
    }
    for f in file["functions"].as_array().unwrap() {
        review_function(f, tests);
    }
    let files = file["fileTests"].as_array().unwrap();
    if !files.is_empty() {
        println!("  Whole-file checks");
        for id in files {
            review_test(id, tests);
        }
    }
    if file["needsTest"] == true {
        println!("  No candidate for part of this change. Add a regression test.");
    }
}

fn review(r: &Value) {
    let counts = &r["counts"];
    println!(
        "Change review  ·  {}  ·  base {}",
        r["changes"].as_array().unwrap().len(),
        plain(&r["base"])
    );
    println!("Snapshot  {}", plain(&r["snapshot"]));
    println!(
        "Verification  {}  ·  {} passed, {} failed, {} skipped, {} pending",
        plain(&r["status"]),
        counts["passed"],
        counts["failed"],
        counts["skipped"],
        counts["pending"]
    );
    println!("AIR did not execute tests. Outcomes come from supplied results.");
    agent::decision(r);
    if let Some(count) = r["historyCommits"].as_u64() {
        println!("History covers {count} local non-merge commits.");
    }
    if !r["tests"].as_object().unwrap().is_empty() {
        println!("Preserve the cases named below. Confirm the matches and test the changed behavior separately.");
    }
    for file in r["changes"].as_array().unwrap() {
        review_file(file);
        review_tests(file, &r["tests"]);
    }
}

pub fn print(r: &Value, agent: bool) {
    if !agent {
        full(r);
    }
    repository::summary(&r["repository"]);
    if let Some(changes) = r.get("review") {
        if agent {
            agent::print(changes);
        } else {
            review(changes);
        }
        if !agent || changes["status"] != "failed" {
            repository::warnings(changes);
        }
    }
    if let Some(text) = r["guidance"]["text"].as_str() {
        print!("{text}");
    }
    for issue in r["issues"].as_array().unwrap() {
        println!(
            "Skipped {} — {}",
            plain(&issue["path"]),
            plain(&issue["reason"])
        );
    }
}

fn full(r: &Value) {
    overview(r);
    readiness_summary(&r["readiness"], &r["scoreGuide"]);
    for f in r["files"].as_array().unwrap() {
        file_details(f);
    }
    if let Some(c) = r.get("comparison") {
        println!(
            "\n{} matched, {} added, {} missing, {} regressions",
            c["matched"],
            c["added"],
            c["removed"].as_array().unwrap().len(),
            c["regressions"].as_array().unwrap().len()
        );
        for path in c["regressions"].as_array().unwrap() {
            println!("  Regression: {}", plain(path))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths_cannot_inject_terminal_control_characters() {
        let name = Value::String("src/δ\n\x1b[2J.rs".into());
        assert_eq!(plain(&name), "src/δ??[2J.rs");
    }
}
