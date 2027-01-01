//! Compare externally visible callables with the selected Git base.
use crate::{interface::Signature, symbols::Facts};
use serde_json::{json, Value};

fn differences(old: &Signature, new: &Signature) -> Vec<&'static str> {
    if !new.public {
        return vec!["visibility"];
    }
    let mut reasons = vec![];
    if old.params != new.params {
        reasons.push("parameters");
    }
    if old.output != new.output {
        reasons.push("returnType");
    }
    if old.asynchronous != new.asynchronous {
        reasons.push("async");
    }
    if !old.shapes.is_empty() && !new.shapes.is_empty() && old.shapes != new.shapes {
        reasons.push("returnShape");
    }
    reasons
}

fn containers(old: &Facts, now: Option<&Facts>) -> Vec<Value> {
    let mut findings = vec![];
    for c in old.containers.iter().filter(|c| c.public) {
        let exists = now.is_some_and(|f| f.containers.iter().any(|o| o.name == c.name && o.public));
        if !exists {
            findings.push(
                json!({"symbol":c.name,"line":c.line,"side":"base","reasons":["typeRemoved"],
                "suggestion":"Check consumers of this type and preserve or migrate the old name."}),
            );
        }
    }
    findings
}

pub fn compare(before: Option<&Facts>, now: Option<&Facts>) -> Vec<Value> {
    let Some(old) = before else { return vec![] };
    let current = now.map(Facts::definitions).unwrap_or_default();
    let mut findings = containers(old, now);
    for (key, f) in old
        .definitions()
        .into_iter()
        .filter(|(_, f)| f.signature.public)
    {
        let next = current.get(&key);
        let reasons = next.map_or_else(
            || vec!["removed"],
            |g| differences(&f.signature, &g.signature),
        );
        if reasons.is_empty() {
            continue;
        }
        let line = next.map_or(f.line, |g| g.line);
        let side = if next.is_some() { "current" } else { "base" };
        findings.push(json!({"symbol":f.scope,"line":line,"side":side,"reasons":reasons,
            "oldParameters":f.signature.params.len(),"newParameters":next.map(|g|g.signature.params.len()),
            "oldReturnShapes":f.signature.shapes,"newReturnShapes":next.map(|g|&g.signature.shapes),
            "suggestion":"Verify existing callers and add a compatibility test or document the migration."}));
    }
    findings
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::Language, syntax::Parsers};
    fn facts(src: &str) -> Facts {
        let mut f = Facts::default();
        Parsers::default()
            .parse("lib.py", Language::Python, src, Some(&mut f))
            .unwrap();
        f
    }
    #[test]
    fn parameter_whitespace_does_not_change_the_api() {
        assert!(compare(
            Some(&facts("def f(a:int): return 1")),
            Some(&facts("def f(a: int): return 2"))
        )
        .is_empty());
    }
}
