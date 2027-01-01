use super::plain;
use serde_json::Value;

pub(super) fn summary(repo: &Value) {
    if let Some(graph) = repo.get("graph") {
        println!(
            "Repository graph · {} nodes · {} edges. Use --json for relationships.",
            graph["nodes"].as_array().unwrap().len(),
            graph["edges"].as_array().unwrap().len()
        );
    }
    if let Some(patterns) = repo.get("patterns") {
        println!("Naming by language  {}", patterns["naming"]);
        for item in patterns["sharedFunctions"]
            .as_array()
            .unwrap()
            .iter()
            .take(5)
        {
            println!(
                "Shared helper {}:{}  {} · {} possible callers",
                plain(&item["path"]),
                item["line"],
                plain(&item["name"]),
                item["callerCount"]
            );
        }
    }
}

pub(super) fn warnings(r: &Value) {
    let changes = r["changes"].as_array().unwrap();
    let api = changes.iter().flat_map(|c| {
        c["apiChanges"]
            .as_array()
            .into_iter()
            .flatten()
            .map(move |v| (c, v))
    });
    for (change, item) in api.take(5) {
        println!(
            "API risk {}:{}  {}  {}  {}",
            plain(&change["path"]),
            item["line"],
            plain(&item["symbol"]),
            item["reasons"],
            plain(&item["suggestion"])
        );
    }
    for change in changes
        .iter()
        .filter(|c| c["history"]["correctionCommits"].as_u64().unwrap_or(0) > 0)
        .take(3)
    {
        println!(
            "Correction signals {}  {} commits. Inspect earlier fixes.",
            plain(&change["path"]),
            change["history"]["correctionCommits"]
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_graph_and_review_are_printable() {
        summary(&serde_json::json!({"graph":{"nodes":[],"edges":[]}}));
        warnings(&serde_json::json!({"changes":[]}));
    }
}
