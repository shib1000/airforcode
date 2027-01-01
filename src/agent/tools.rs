use super::Workspace;
use anyhow::{ensure, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;

const TOOLS: [(&str, &str); 5] = [
    (
        "air_pre_edit",
        "Experimental. Find relevant code, test assertions, callers and precautions. Includes untrusted excerpts.",
    ),
    (
        "air_post_edit",
        "Check the local diff for API risks, behavior and test results. Includes untrusted excerpts.",
    ),
    (
        "air_graph",
        "Find symbols, callers and tests. Use query for a name or path fragment.",
    ),
    (
        "air_patterns",
        "Find naming conventions and shared functions with usage examples.",
    ),
    (
        "air_history",
        "Locate files with possible fixes or regressions based on commit subject words.",
    ),
];

pub(super) fn known(name: &str) -> bool {
    TOOLS.iter().any(|(n, _)| *n == name)
}

fn schema(name: &str, description: &str) -> Value {
    let mut properties = json!({});
    if name.ends_with("_edit") {
        properties["task"] = json!({"type":"string","minLength":1,"maxLength":8192});
        properties["contextBudget"] = json!({"type":"integer","minimum":1,"maximum":65536});
    }
    if name == "air_graph" {
        properties["query"] = json!({"type":"string","maxLength":256});
    }
    let required = if name == "air_pre_edit" {
        vec!["task"]
    } else {
        vec![]
    };
    json!({
        "name":name, "description":description,
        "inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false},
        "annotations":{"readOnlyHint":true,"destructiveHint":false,"openWorldHint":false}
    })
}

pub(super) fn list() -> Value {
    json!({"tools":TOOLS.map(|(name, description)| schema(name, description))})
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Input {
    task: Option<String>,
    query: Option<String>,
    context_budget: Option<usize>,
}

fn validate(name: &str, args: &Value) -> Result<Input> {
    ensure!(
        args.is_object() && !args.as_object().unwrap().values().any(Value::is_null),
        "Expected tool arguments"
    );
    let input: Input = serde_json::from_value(args.clone())?;
    ensure!(
        input.task.is_some() || name != "air_pre_edit",
        "Task required"
    );
    if let Some(task) = &input.task {
        ensure!(
            name.ends_with("_edit") && !task.trim().is_empty() && task.len() <= 8192,
            "Invalid task"
        );
    }
    if let Some(n) = input.context_budget {
        ensure!(
            name.ends_with("_edit") && (1..=65536).contains(&n),
            "Invalid budget"
        );
    }
    if let Some(query) = &input.query {
        ensure!(name == "air_graph" && query.len() <= 256, "Invalid query");
    }
    Ok(input)
}

fn graph(g: &Value, q: &str) -> Value {
    let query = q.to_lowercase();
    let nodes = g["nodes"].as_array().unwrap();
    let mut matching = nodes.iter().filter(|v| {
        ["name", "path"]
            .iter()
            .any(|k| v[*k].as_str().unwrap().to_lowercase().contains(&query))
    });
    let found: BTreeSet<_> = matching
        .by_ref()
        .take(24)
        .map(|v| v["id"].as_u64().unwrap())
        .collect();
    let mut include = found.clone();
    let mut related = g["edges"].as_array().unwrap().iter().filter(|e| {
        found.contains(&e["from"].as_u64().unwrap()) || found.contains(&e["to"].as_u64().unwrap())
    });
    let edges: Vec<_> = related.by_ref().take(48).collect();
    for e in &edges {
        include.insert(e["from"].as_u64().unwrap());
        include.insert(e["to"].as_u64().unwrap());
    }
    let selection: Vec<_> = include.iter().map(|n| &nodes[*n as usize]).collect();
    json!({"matches":found,"nodes":selection,"edges":edges,"truncated":matching.next().is_some()||related.next().is_some()})
}

fn take(items: &Value, n: usize) -> Vec<&Value> {
    items.as_array().into_iter().flatten().take(n).collect()
}

fn post(r: &Value) -> Value {
    let mut tests: Vec<_> = r["tests"].as_object().unwrap().iter().collect();
    tests.sort_by_key(|(_, t)| match t["status"].as_str() {
        Some("failed") if t["previous"] == "passed" => 0,
        Some("failed") => 1,
        Some("passed") => 3,
        _ => 2,
    });
    let first: Vec<_> = tests
        .iter()
        .take(5)
        .map(|(id, t)| json!({"id":id,"status":t["status"],"failure":t["failure"]}))
        .collect();
    let api: Vec<_> = r["changes"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|c| {
            take(&c["apiChanges"], 4)
                .into_iter()
                .map(move |v| json!({"path":c["path"],"risk":v}))
        })
        .take(5)
        .collect();
    let history: Vec<_> = r["changes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["history"]["correctionCommits"].as_u64().unwrap_or(0) > 0)
        .take(3)
        .map(|c| json!({"path":c["path"],"signals":c["history"]["signals"]}))
        .collect();
    let action = match r["status"].as_str() {
        Some("failed") => {
            "Fix the failing behavior and rerun the checks, or report the task unresolved."
        }
        Some("missing") => "Add tests for unverified behavior and run the suggested checks.",
        Some("pending") => "Run outstanding checks and import results for this snapshot.",
        Some("passed") => "Review any compatibility risks and run the full suite.",
        _ => "Confirm the intended changes are in scope.",
    };
    json!({"snapshot":r["snapshot"],"status":r["status"],"counts":r["counts"],"resolution":r["resolution"],
           "nextAction":action,"checks":first,"apiChanges":api,"history":history})
}

pub(super) fn call(ws: &Workspace, name: &str, args: Value) -> Result<Value> {
    let input = validate(name, &args)?;
    let max = ws.context_budget.unwrap_or(65536) as usize;
    let report = ws.scan(name, input.task, input.context_budget.map(|n| n.min(max)))?;
    let repo = &report["repository"];
    let review = &report["review"];
    match name {
        "air_graph" => Ok(graph(&repo["graph"], input.query.as_deref().unwrap_or(""))),
        "air_history" => {
            Ok(json!({"commits":review["historyCommits"],"signals":review["correctionHistory"]}))
        }
        "air_patterns" => Ok(
            json!({"naming":repo["patterns"]["naming"],"sharedFunctions":take(&repo["patterns"]["sharedFunctions"],10)}),
        ),
        _ => {
            let g = &report["guidance"];
            let selected = g["budgetBytes"].as_u64().unwrap() as usize;
            let limit = selected.min(max);
            let text = g["text"].as_str().unwrap();
            let context = &text[..crate::review::guidance::boundary(text, limit)];
            let reason = if input.context_budget.unwrap_or(selected) > max {
                "serverLimit"
            } else {
                g["budgetReason"].as_str().unwrap()
            };
            let mut out = json!({"context":context, "budgetBytes":limit, "budgetReason":reason});
            if name == "air_post_edit" {
                out["verification"] = post(review);
            }
            Ok(out)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_unknown_arguments_and_cross_tool_options() {
        assert!(validate("air_graph", &json!({"path":"/"})).is_err());
        assert!(validate("air_history", &json!({"task":"no"})).is_err());
    }
}
