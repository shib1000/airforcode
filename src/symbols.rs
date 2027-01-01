//! Optional index for change reviews. Only explicit guidance requests retain source.
use crate::{
    evidence::{self, Assertion, Evidence},
    model::Language,
    tree::{attr, children, field, function_name, line, rust_marked, value},
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};
use tree_sitter::Node;

#[derive(Default)]
pub struct Facts {
    pub digest: [u8; 32],
    pub surrounding_digest: [u8; 32],
    pub functions: Vec<Function>,
    pub containers: Vec<crate::interface::Container>,
    pub tests: Vec<Case>,
    pub sites: Vec<(String, usize)>,
    pub is_test: bool,
    pub evidence: Option<Evidence>,
}

pub struct Function {
    span: Range<usize>,
    pub scope: String,
    pub name: String,
    pub line: usize,
    pub end: usize,
    pub metrics: Metrics,
    pub signature: crate::interface::Signature,
    pub digest: [u8; 32],
}

pub struct Metrics {
    pub complexity: usize,
    pub depth: usize,
    pub score: u64,
}
pub struct Case {
    pub name: String,
    pub line: usize,
    pub calls: BTreeSet<String>,
    pub assertions: Vec<Assertion>,
}

impl Facts {
    pub fn new(context: bool) -> Self {
        Self {
            evidence: context.then(Evidence::default),
            ..Self::default()
        }
    }

    pub fn collect(&mut self, root: Node, src: &[u8], lang: Language, is_test: bool) {
        self.digest = Sha256::digest(src).into();
        self.is_test = is_test;
        if let Some(e) = &mut self.evidence {
            e.collect(root, src, lang, is_test);
        }
        if !is_test && lang != Language::Rust {
            return;
        }
        let helpers = local_helpers(root, src, is_test);
        let mut stack = vec![root];
        while let Some(n) = stack.pop() {
            if let Some((name, body)) = test_case(n, src, lang) {
                let assertions = self
                    .evidence
                    .as_ref()
                    .map(|_| {
                        evidence::assertions(body, src, lang)
                            .into_iter()
                            .map(|a| Assertion {
                                line: line(a),
                                text: value(a, src).chars().take(512).collect(),
                                calls: calls(a, src, lang, &helpers),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                self.tests.push(Case {
                    assertions,
                    name,
                    line: line(n),
                    calls: calls(body, src, lang, &helpers),
                });
            } else {
                stack.extend(children(n));
            }
        }
        self.tests.sort_by_key(|t| t.line);
    }

    // Keep occurrences separate when method names repeat in the same file.
    pub fn definitions(&self) -> BTreeMap<(&str, usize), &Function> {
        let mut map = BTreeMap::new();
        let mut occurrences = BTreeMap::new();
        for f in &self.functions {
            let count = occurrences.entry(&f.scope).or_insert(0);
            map.insert((f.scope.as_str(), *count), f);
            *count += 1;
        }
        map
    }

    pub fn call_site(&mut self, node: Node, src: &[u8], lang: Language) {
        if !self.is_test {
            if let Some(owner) = crate::interface::container(node, src, lang) {
                self.containers.push(owner);
            }
            if let Some(name) = called(node, src) {
                self.sites.push((name, line(node)));
            }
        }
    }

    // A matched function must not hide a simultaneous edit to an import,
    // constant or other code outside named definitions. Skip nested spans.
    pub fn finish(&mut self, src: &[u8]) {
        self.functions.sort_by_key(|f| f.span.start);
        let mut hash = Sha256::new();
        let mut offset = 0;
        for f in &self.functions {
            if f.span.start >= offset {
                let surrounding = src[offset..f.span.start].trim_ascii();
                if !surrounding.is_empty() {
                    hash.update(surrounding);
                    hash.update([0]);
                }
                offset = f.span.end;
            }
        }
        hash.update(src[offset..].trim_ascii());
        self.surrounding_digest = hash.finalize().into();
    }

    pub fn function(&mut self, n: Node, src: &[u8], scope: &str, metrics: Metrics, lang: Language) {
        // A body-only edit inside a closure is already part of its enclosing
        // function. Anonymous names contain lines and shift on unrelated edits.
        if self.is_test || scope.contains("<anonymous@") {
            return;
        }
        let item = n
            .parent()
            .filter(|p| p.kind() == "decorated_definition")
            .unwrap_or(n);
        self.functions.push(Function {
            span: item.byte_range(),
            name: definition_key(n, src),
            scope: crate::interface::method_owner(n, src)
                .map_or_else(|| scope.into(), |owner| format!("{owner}.{scope}")),
            line: line(n),
            end: n.end_position().row + 1,
            metrics,
            signature: crate::interface::Signature::of(n, src, lang),
            digest: Sha256::digest(&src[item.byte_range()]).into(),
        });
    }
}

// A bare call in a test file can resolve to a helper declared in that file.
// Inline Rust tests share a file with production definitions.
fn local_helpers<'s>(root: Node, src: &'s [u8], is_test: bool) -> BTreeSet<&'s str> {
    if !is_test {
        return BTreeSet::new();
    }
    children(root)
        .into_iter()
        .filter(|n| {
            matches!(
                n.kind(),
                "function_item" | "function_definition" | "function_declaration"
            )
        })
        .map(|n| attr(n, "name", src))
        .collect()
}

// Rust method syntax requires a receiver. Keep method calls in a separate
// bucket so command.output() cannot select an unrelated free fn output().
fn definition_key(n: Node, src: &[u8]) -> String {
    let name = function_name(n, src);
    let receiver = n.kind() == "function_item"
        && field(n, "parameters")
            .and_then(|p| p.named_child(0))
            .is_some_and(|p| p.kind() == "self_parameter");
    if receiver {
        format!(".{name}")
    } else {
        name
    }
}

fn test_case<'a>(node: Node<'a>, src: &[u8], lang: Language) -> Option<(String, Node<'a>)> {
    use Language::*;
    let name = attr(node, "name", src);
    let kind = node.kind();
    let mut id = match lang {
        Python if kind == "function_definition" && name.starts_with("test") => name.to_string(),
        Go if kind == "function_declaration" && name.starts_with("Test") => name.to_string(),
        Rust if kind == "function_item"
            && rust_marked(
                node,
                src,
                &["#[test]", "#[tokio::test]", "#[async_std::test]"],
            ) =>
        {
            name.to_string()
        }
        JavaScript | TypeScript if kind == "call_expression" => return web_case(node, src),
        _ => return None,
    };
    id = qualify(node, src, id)?;
    Some((id, field(node, "body")?))
}

fn qualify(node: Node, src: &[u8], mut id: String) -> Option<String> {
    let mut parent = node.parent();
    while let Some(n) = parent {
        match n.kind() {
            "class_definition" | "mod_item" => id = format!("{}::{id}", attr(n, "name", src)),
            "function_definition" => return None,
            _ => {}
        }
        parent = n.parent();
    }
    Some(id)
}

fn web_case<'a>(n: Node<'a>, src: &[u8]) -> Option<(String, Node<'a>)> {
    let callee = attr(n, "function", src);
    if !callee
        .split('.')
        .any(|part| matches!(part, "test" | "it" | "specify"))
    {
        return None;
    }
    let args = children(field(n, "arguments")?);
    let title = args.first().filter(|a| a.kind() == "string")?;
    let body = args
        .iter()
        .find(|a| matches!(a.kind(), "arrow_function" | "function_expression"))?;
    let name = value(*title, src).trim_matches(['\'', '"']);
    if name.is_empty() || name.len() > 256 {
        return None;
    }
    Some((name.to_string(), *body))
}

fn called(n: Node, src: &[u8]) -> Option<String> {
    if !matches!(n.kind(), "call" | "call_expression" | "new_expression") {
        return None;
    }
    let f = field(n, "function").or_else(|| field(n, "constructor"))?;
    if f.kind() == "field_expression" {
        return Some(format!(".{}", attr(f, "field", src)));
    }
    let leaf = ["attribute", "property", "field", "name"]
        .into_iter()
        .find_map(|key| field(f, key))
        .unwrap_or(f);
    matches!(
        leaf.kind(),
        "identifier" | "field_identifier" | "property_identifier" | "type_identifier"
    )
    .then(|| value(leaf, src).to_owned())
}

fn calls(body: Node, src: &[u8], lang: Language, helpers: &BTreeSet<&str>) -> BTreeSet<String> {
    let mut stack = vec![body];
    let mut found = BTreeSet::new();
    while let Some(n) = stack.pop() {
        if let Some(name) = called(n, src).filter(|name| {
            !helpers.contains(name.as_str())
                || field(n, "function").is_some_and(|f| f.kind() != "identifier")
        }) {
            found.insert(name);
        }
        // In assert_eq!(f(), x), Rust exposes f and the parentheses as tokens.
        if lang == Language::Rust {
            if let Some(name) = macro_call(n, src, helpers) {
                found.insert(name);
            }
        }
        stack.extend(children(n));
    }
    found
}

fn macro_call(n: Node, src: &[u8], helpers: &BTreeSet<&str>) -> Option<String> {
    if n.kind() != "identifier" || n.parent()?.kind() != "token_tree" {
        return None;
    }
    let next = n.next_named_sibling()?;
    if next.kind() != "token_tree" || !value(next, src).starts_with('(') {
        return None;
    }
    let name = value(n, src);
    match n.prev_sibling().map(|p| p.kind()) {
        Some(".") => Some(format!(".{name}")),
        Some("::") => Some(name.into()),
        _ if helpers.contains(name) => None,
        _ => Some(name.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::Grammars;

    #[test]
    fn test_names_comments_and_literals_are_not_calls() {
        let src=b"def test_decoy():\n    # skipped()\n    assert 'skipped()'\n    assert order.price(1) == price(1)";
        let tree = Grammars::default()
            .parse("test_case.py", Language::Python, src)
            .unwrap();
        let mut facts = Facts::default();
        facts.collect(tree.root_node(), src, Language::Python, true);
        assert_eq!(facts.tests.len(), 1);
        assert_eq!(facts.tests[0].calls, BTreeSet::from(["price".into()]));
    }
}
