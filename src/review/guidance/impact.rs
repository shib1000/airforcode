//! Trace callers through internal functions and resolved imports. Keep these
//! possible effects independent of the mandatory verification test list.
use super::{Context, Target};
use crate::symbols::Function;
use serde_json::{json, Value};
use std::collections::{BTreeSet, VecDeque};

#[derive(Default)]
pub(super) struct Impact {
    pub callers: Vec<Value>,
    pub contracts: Vec<Value>,
    pub tests: BTreeSet<String>,
    pub truncated: bool,
}

impl Impact {
    fn tests_for(&mut self, ctx: &Context, path: &str, name: &str, depth: usize) {
        let file = ctx.files.get(path).copied();
        for c in ctx.selection.candidates(path, name, file) {
            if !self.tests.insert(c.id.clone()) {
                continue;
            }
            let direct = c.case.assertions.iter().any(|a| a.calls.contains(name));
            for a in &c.case.assertions {
                if direct && !a.calls.contains(name) {
                    continue;
                }
                if self.contracts.len() >= 32 {
                    self.truncated = true;
                    return;
                }
                self.contracts
                    .push(json!({"test":c.id,"line":a.line,"assertion":a.text,
                    "via":name,"depth":depth,"callInAssertion":direct}));
            }
        }
    }
}

fn enclosing(defs: &[Function], n: usize) -> Option<&Function> {
    defs.iter()
        .filter(|f| f.line <= n && n <= f.end)
        .min_by_key(|f| f.end - f.line)
}

pub(super) fn trace(ctx: &Context, target: &Target) -> Impact {
    let mut impact = Impact::default();
    let Some(f) = target.function else {
        impact.tests.extend(
            target
                .file
                .tests
                .iter()
                .chain(&target.file.indirect_tests)
                .cloned(),
        );
        return impact;
    };
    let mut pending = VecDeque::from([(target.file.path.as_str(), f.name.as_str(), 0)]);
    let mut seen = BTreeSet::new();
    while let Some((path, name, depth)) = pending.pop_front() {
        if !seen.insert((path, name)) {
            continue;
        }
        impact.tests_for(ctx, path, name, depth);
        let file = ctx.files.get(path).copied();
        for site in ctx.selection.call_sites(path, name, file) {
            if impact.callers.len() >= 32 {
                impact.truncated = true;
                return impact;
            }
            let key = site["path"].as_str().unwrap();
            let (p, facts) = ctx.index.get_key_value(key).unwrap();
            let n = site["line"].as_u64().unwrap() as usize;
            let caller = enclosing(&facts.functions, n);
            let text = super::snippet(facts, n, n, 240);
            impact
                .callers
                .push(json!({"path":p,"line":n,"calls":name,"depth":depth+1,
                "scope":caller.map(|f|&f.scope),"source":text}));
            if let Some(c) = caller {
                pending.push_back((p.as_str(), c.name.as_str(), depth + 1));
            }
        }
    }
    impact
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::Language, symbols::Facts, syntax::Parsers};
    #[test]
    fn selects_the_innermost_definition() {
        let mut facts = Facts::default();
        Parsers::default()
            .parse(
                "a.py",
                Language::Python,
                "def outer():\n    def inner():\n        return value()\n    return inner()\n",
                Some(&mut facts),
            )
            .unwrap();
        assert_eq!(enclosing(&facts.functions, 3).unwrap().scope, "outer.inner");
        assert_eq!(enclosing(&facts.functions, 4).unwrap().scope, "outer");
    }
}
