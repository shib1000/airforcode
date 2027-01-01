//! Presentation budgets only. Nothing here contributes to a project score.
use crate::model::File;
use serde_json::Value;

fn any_api(review: &Value) -> bool {
    review["changes"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|c| c["apiChanges"].as_array().is_some_and(|a| !a.is_empty()))
}

pub(super) fn budget(
    items: &[Value],
    review: &Value,
    explicit: Option<usize>,
) -> (usize, &'static str) {
    if let Some(n) = explicit {
        return (n, "explicit");
    }
    if review["status"] == "failed" {
        return (6144, "failedTests");
    }
    if any_api(review) {
        return (5120, "publicInterface");
    }
    let Some(first) = items.first() else {
        return (1024, "noTarget");
    };
    let routine = crate::model::POLICY["rubric"]["routineFrom"]
        .as_u64()
        .unwrap();
    if first["priority"] == "High"
        || first["impactTruncated"] == true
        || first["functionScore"].as_u64().is_some_and(|n| n < routine)
    {
        return (4608, "highImpact");
    }
    if items.len() > 1 || first["callers"].as_array().is_some_and(|c| !c.is_empty()) {
        return (3072, "relatedScopes");
    }
    (1536, "singleScope")
}

pub(super) fn examples<'a>(patterns: &'a Value, file: &File, scope: &str) -> Vec<&'a Value> {
    patterns["sharedFunctions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| {
            f["examples"]
                .as_array()
                .unwrap()
                .iter()
                .any(|caller| caller["path"] == file.path && caller["name"] == scope)
        })
        .take(2)
        .collect()
}

pub(super) fn prelude(text: &mut String, item: &Value) {
    for hint in item["precautions"].as_array().into_iter().flatten() {
        text.push_str(&format!(
            "Before editing L{} ({})  {}\n",
            hint["line"],
            hint["kind"].as_str().unwrap(),
            hint["suggestion"].as_str().unwrap()
        ));
    }
    for f in item["examples"].as_array().into_iter().flatten() {
        text.push_str(&format!(
            "Shared helper {} L{}  {} ({} possible callers)\n",
            f["path"], f["line"], f["name"], f["callerCount"]
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn failure_expands_the_default_but_respects_a_manual_limit() {
        let failed = json!({"status":"failed"});
        assert!(budget(&[], &failed, None).0 > budget(&[], &Value::Null, None).0);
        assert_eq!(budget(&[], &failed, Some(38)), (38, "explicit"));
    }

    #[test]
    fn function_structure_can_expand_the_budget_within_a_routine_file() {
        let item = json!({"priority":"Routine","functionScore":75});
        assert_eq!(budget(&[item], &Value::Null, None).1, "highImpact");
    }
}
