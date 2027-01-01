//! Render scan evidence without allowing project text to control the terminal.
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

pub fn print(r: &Value) {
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
    for issue in r["issues"].as_array().unwrap() {
        println!(
            "Skipped {} — {}",
            plain(&issue["path"]),
            plain(&issue["reason"])
        )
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
