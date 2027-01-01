//! Show the next decision and its evidence. Keep the complete record in JSON.
use super::plain;
use serde_json::Value;
use std::collections::BTreeSet;

const PREVIEW: usize = 3;

fn clip(text: &str, limit: usize) -> String {
    let mut out: String = text
        .chars()
        .take(limit)
        .map(|c| {
            if c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
                '?'
            } else {
                c
            }
        })
        .collect();
    if text.chars().nth(limit).is_some() {
        out.push('…')
    }
    out
}

pub(super) fn details(test: &Value) {
    let Some(failure) = test.get("failure") else {
        return;
    };
    for key in ["assertion", "expected", "actual"] {
        if let Some(value) = failure[key].as_str() {
            println!("  {key}  {:?}", clip(value, 150));
        }
    }
}

fn check(id: &str, test: &Value) {
    let state = if test["status"] == "failed" && test["previous"] == "passed" {
        "REGRESSION"
    } else {
        test["status"].as_str().unwrap_or("pending")
    };
    let line = test["failure"]["line"]
        .as_u64()
        .or_else(|| test["line"].as_u64());
    let location = line.map(|n| format!(" L{n}")).unwrap_or_default();
    println!("{state}  {}{location}", clip(id, 180));
    details(test);
}

pub(super) fn decision(r: &Value) {
    let resolution = &r["resolution"];
    let why = clip(&plain(&resolution["reason"]), 200);
    match resolution["status"].as_str() {
        Some("unresolved") => println!("UNRESOLVED  {why}"),
        Some("resolved") => println!("Resolved. The revised source passed all suggested checks."),
        Some("blocked" | "required") => {
            if !why.is_empty() {
                println!("Blocked. {why}")
            }
            println!("Fix the failures and rerun, or declare UNRESOLVED with a reason. Do not accept unchanged.");
        }
        _ => {}
    }
}

fn related(items: &Value, selected: &BTreeSet<&str>) -> bool {
    items
        .as_array()
        .into_iter()
        .flatten()
        .any(|id| id.as_str().is_some_and(|s| selected.contains(s)))
}

fn locations(r: &Value, selected: &BTreeSet<&str>, failures: bool) {
    let mut shown = 0;
    for file in r["changes"].as_array().unwrap() {
        let path = clip(&plain(&file["path"]), 120);
        let matches = file["functions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| !failures || related(&f["tests"], selected));
        let mut count = 0;
        for f in matches.take(PREVIEW - shown) {
            println!("{path}:{}  {}", f["line"], clip(&plain(&f["name"]), 100));
            count += 1;
        }
        if count == 0 && (!failures || related(&file["fileTests"], selected)) {
            println!("{path}");
            count = 1;
        }
        shown += count;
        if shown == PREVIEW {
            break;
        }
    }
}

pub(super) fn print(r: &Value) {
    let counts = &r["counts"];
    let failures = counts["failed"] != 0;
    println!(
        "Verification {} · {} failed, {} pending, {} skipped",
        plain(&r["status"]),
        counts["failed"],
        counts["pending"],
        counts["skipped"]
    );
    decision(r);
    if r["status"] == "missing" {
        println!("No check covers part of the change. Add a regression test.");
    }
    if matches!(r["status"].as_str(), Some("passed" | "unchanged")) {
        return;
    }
    let mut candidates: Vec<_> = r["tests"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, test)| {
            if failures {
                test["status"] == "failed"
            } else {
                test["status"] != "passed"
            }
        })
        .collect();
    candidates
        .sort_by_key(|(_, test)| (test["previous"] != "passed", test.get("failure").is_none()));
    let selected = candidates
        .iter()
        .take(PREVIEW)
        .map(|(id, _)| id.as_str())
        .collect();
    locations(r, &selected, failures);
    for (id, test) in candidates.iter().take(PREVIEW) {
        check(id, test);
    }
    if candidates.len() > PREVIEW {
        println!(
            "{} more checks in review.tests.",
            candidates.len() - PREVIEW
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn previews_are_bounded_and_safe_for_the_terminal() {
        assert_eq!(clip("x\n界\u{1b}abc", 4), "x?界?…");
        assert_eq!(clip("abc", 3), "abc");
    }
}
