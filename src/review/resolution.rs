//! Evidence for a repair must come from a subsequent production edit and run.
use super::{
    results::{case_ids, Test, Tests},
    Index,
};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{collections::BTreeSet, fs, path::Path};

fn failed(review: &Value) -> Result<BTreeSet<String>> {
    let tests = review["tests"]
        .as_object()
        .context("Missing review tests")?;
    let ids: BTreeSet<_> = tests
        .iter()
        .filter(|(_, test)| test["status"] == "failed")
        .map(|(id, _)| id.clone())
        .collect();
    ensure!(
        review["counts"]["failed"].as_u64() == Some(ids.len() as u64),
        "Inconsistent failed check count"
    );
    Ok(ids)
}

pub fn load(path: &Path) -> Result<Value> {
    let prior: Value =
        serde_json::from_slice(&fs::read(path)?).context("Invalid prior review JSON")?;
    let old = &prior["review"];
    ensure!(
        prior["schema"] == 1 && old["status"] == "failed" && !failed(old)?.is_empty(),
        "--resolve requires a failed AIR report"
    );
    ensure!(
        old["productionSnapshot"]
            .as_str()
            .is_some_and(|s| s.len() == 64),
        "The failed review is missing its production snapshot"
    );
    Ok(prior)
}

// A correct repair can restore the base exactly. Rediscover previous checks
// from the current source even when there is no longer a matching diff.
pub(super) fn carry_forward(prior: Option<&Value>, index: &Index, tests: &mut Tests) -> Result<()> {
    let Some(prior) = prior else {
        return Ok(());
    };
    let needed = failed(&prior["review"])?;
    let mut used = index.keys().cloned().collect();
    for (path, facts) in index {
        if needed.contains(path) && (facts.is_test || !facts.tests.is_empty()) {
            tests
                .entry(path.clone())
                .or_insert_with(|| Test::pending(path, None));
        }
        let ids = case_ids(path, &facts.tests, &mut used);
        for (case, id) in facts.tests.iter().zip(ids) {
            if needed.contains(&id) {
                tests
                    .entry(id)
                    .or_insert_with(|| Test::pending(path, Some(case)));
            }
        }
    }
    Ok(())
}

fn blocked(current: &Value, old: &Value, ids: &BTreeSet<String>) -> Option<&'static str> {
    if current["productionSnapshot"] == old["productionSnapshot"] {
        return Some("Production source is unchanged.");
    }
    if ids
        .iter()
        .any(|id| current["tests"][id]["status"] != "passed")
    {
        return Some("Every originally failing check needs a fresh pass.");
    }
    if current["status"] != "passed" {
        return Some("Finish verification of the revised change.");
    }
    None
}

pub fn assess(report: &mut Value, prior: Option<&Value>, reason: Option<&str>) -> Result<()> {
    let current = &report["review"];
    let mut ids = failed(current)?;
    let mut status = "required";
    let mut message = None;
    if let Some(prior) = prior {
        let old = &prior["review"];
        ensure!(
            prior["scope"] == report["scope"] && old["base"] == report["review"]["base"],
            "The failed review has a different base or scan scope"
        );

        ids.extend(failed(old)?);
        message = blocked(current, old, &ids);
        status = if message.is_some() {
            "blocked"
        } else {
            "resolved"
        };
    }
    if let Some(why) = reason.map(str::trim) {
        ensure!(
            !ids.is_empty() && status != "resolved",
            "No outstanding failures to declare"
        );
        ensure!(
            !why.is_empty() && why.chars().count() <= 500 && !why.chars().any(char::is_control),
            "Supply a one-line unresolved reason of 1 to 500 characters"
        );
        status = "unresolved";
        message = Some(why);
    }
    if !ids.is_empty() {
        report["review"]["resolution"] = json!({"status": status,"reason": message,"tests":ids});
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_failures_cannot_disappear_from_a_review() {
        let old = json!({"productionSnapshot":"before"});
        let new = json!({"productionSnapshot":"after","status":"passed","tests":{"b":{"status":"passed"}}});
        assert!(blocked(&new, &old, &BTreeSet::from(["a".into()])).is_some());
    }
}
