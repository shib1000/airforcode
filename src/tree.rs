//! Grammar selection, safe parse recovery and shared Tree-sitter node operations.
use crate::model::Language;
use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use tree_sitter::{Node, Parser, Tree};

pub fn field<'t>(n: Node<'t>, name: &str) -> Option<Node<'t>> {
    n.child_by_field_name(name)
}
pub fn value<'s>(n: Node, src: &'s [u8]) -> &'s str {
    n.utf8_text(src).unwrap_or("")
}
pub fn attr<'s>(n: Node, key: &str, src: &'s [u8]) -> &'s str {
    field(n, key).map_or("", |x| value(x, src))
}
pub fn line(n: Node) -> usize {
    n.start_position().row + 1
}
pub fn children(n: Node) -> Vec<Node> {
    let mut c = n.walk();
    n.named_children(&mut c).filter(|x| !x.is_extra()).collect()
}

#[derive(Default)]
pub struct Grammars(HashMap<&'static str, Parser>);
impl Grammars {
    fn parser(&mut self, lang: Language, tsx: bool, key: &'static str) -> Result<&mut Parser> {
        use Language::*;
        let p = self.0.entry(key).or_default();
        if p.language().is_none() {
            let grammar = match lang {
                Python => tree_sitter_python::LANGUAGE,
                JavaScript => tree_sitter_javascript::LANGUAGE,
                TypeScript if tsx => tree_sitter_typescript::LANGUAGE_TSX,
                TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT,
                Go => tree_sitter_go::LANGUAGE,
                Rust => tree_sitter_rust::LANGUAGE,
            };
            p.set_language(&grammar.into())?;
        }
        Ok(p)
    }

    pub fn parse(&mut self, path: &str, lang: Language, src: &[u8]) -> Result<Tree> {
        let tsx = path.ends_with(".tsx");
        let key = if tsx { "TSX" } else { lang.name() };
        let parser = self.parser(lang, tsx, key)?;
        let tree = parser
            .parse(src, None)
            .context("Parser did not produce a tree")?;
        if !tree.root_node().has_error() {
            return Ok(tree);
        }
        if lang == Language::TypeScript {
            if let Some(repaired) = ts_overloads(parser, src) {
                return Ok(repaired);
            }
        }
        bail!(
            "Line {}: cannot parse {key} syntax",
            error_line(tree.root_node())
        )
    }
}

fn error_line(mut n: Node) -> usize {
    while !n.is_missing() && !n.is_error() {
        let mut cursor = n.walk();
        let bad = n.children(&mut cursor).find(Node::has_error);
        let Some(child) = bad else { break };
        n = child;
    }
    line(n)
}

// The grammar can read the '<' starting the next overload as a continuation
// of the previous return type. Retry with a separator in one indentation
// byte, and accept it only between two call signatures in a type body.
// The source, offsets, lines and token text used by the analyzer stay intact.
fn overload_offsets(src: &str) -> Vec<usize> {
    let mut offsets = Vec::new();
    let mut offset = 0;
    let mut previous = "";
    for row in src.split_inclusive('\n') {
        let text = row.trim();
        let indent = row.len() - row.trim_start_matches([' ', '\t']).len();
        if indent > 0
            && text.starts_with('<')
            && previous
                .ends_with(|c: char| c.is_alphanumeric() || matches!(c, '>' | ']' | ')' | '}'))
        {
            let pos = offset + indent - 1;
            offsets.push(pos);
        }
        if !text.is_empty() {
            previous = text;
        }
        offset += row.len();
    }
    offsets
}

fn separates_signatures(root: Node, pos: usize) -> Option<()> {
    let token = root.descendant_for_byte_range(pos, pos + 1)?;
    if token.kind() != ";" || !matches!(token.parent()?.kind(), "interface_body" | "object_type") {
        return None;
    }
    let neighbors = (
        token.prev_named_sibling()?.kind(),
        token.next_named_sibling()?.kind(),
    );
    (neighbors == ("call_signature", "call_signature")).then_some(())
}

fn ts_overloads(parser: &mut Parser, src: &[u8]) -> Option<Tree> {
    let offsets = overload_offsets(std::str::from_utf8(src).ok()?);
    if offsets.is_empty() {
        return None;
    }
    let mut candidate = src.to_vec();
    for &pos in &offsets {
        candidate[pos] = b';';
    }
    let tree = parser.parse(&candidate, None)?;
    let root = tree.root_node();
    if root.has_error() {
        return None;
    }
    for pos in offsets {
        separates_signatures(root, pos)?;
    }
    Some(tree)
}

pub fn rust_marked(n: Node, src: &[u8], markers: &[&str]) -> bool {
    let mut prev = n.prev_named_sibling();
    while let Some(attr) = prev {
        match attr.kind() {
            "attribute_item" => {
                let marker: String = value(attr, src).split_whitespace().collect();
                if markers.contains(&marker.as_str()) {
                    return true;
                }
            }
            "line_comment" | "block_comment" => {}
            _ => break,
        }
        prev = attr.prev_named_sibling();
    }
    false
}

// Search test-only modules before excluding them from production metrics.
pub fn rust_tests(root: Node, src: &[u8]) -> bool {
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        if n.kind() == "function_item" && rust_marked(n, src, &["#[test]"]) {
            return true;
        }
        let mut cursor = n.walk();
        stack.extend(n.named_children(&mut cursor));
    }
    false
}

pub fn ignored(n: Node, lang: Language, src: &[u8]) -> bool {
    if matches!(
        n.kind(),
        "comment" | "line_comment" | "block_comment" | "hash_bang_line" | "shebang"
    ) {
        return true;
    }
    if lang == Language::Python
        && n.kind() == "expression_statement"
        && n.named_child(0).is_some_and(|x| x.kind() == "string")
    {
        return true;
    }
    lang == Language::Rust && test_item(n, src)
}

fn test_item(n: Node, src: &[u8]) -> bool {
    let mut item = Some(n);
    while let Some(next) = item {
        match next.kind() {
            "attribute_item" | "line_comment" | "block_comment" => item = next.next_named_sibling(),
            "function_item" | "mod_item" => {
                return rust_marked(next, src, &["#[cfg(test)]", "#[test]"])
            }
            _ => return false,
        }
    }
    false
}

// Hash a stream of typed tokens so whitespace and comment-only edits do not create new bodies.
pub fn fingerprint(root: Node, lang: Language, src: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(lang.name());
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        if ignored(n, lang, src) {
            continue;
        }
        if n.child_count() == 0 {
            h.update(n.kind());
            h.update([0]);
            h.update(&src[n.byte_range()]);
            h.update([0]);
        } else {
            let mut cursor = n.walk();
            let start = stack.len();
            stack.extend(n.children(&mut cursor));
            stack[start..].reverse()
        }
    }
    h.finalize().into()
}

pub fn function(n: Node) -> bool {
    matches!(
        n.kind(),
        "function_definition"
            | "function_item"
            | "function_declaration"
            | "function_expression"
            | "arrow_function"
            | "method_definition"
            | "generator_function"
            | "generator_function_declaration"
            | "method_declaration"
            | "func_literal"
            | "closure_expression"
    ) && field(n, "body").is_some()
}

pub fn signature(n: Node, lang: Language, src: &[u8]) -> (usize, bool) {
    if field(n, "parameter").is_some() {
        return (1, false);
    }
    let mut params = field(n, "parameters").map(children).unwrap_or_default();
    if lang == Language::Go {
        let count = params
            .iter()
            .map(|p| {
                p.children_by_field_name("name", &mut p.walk())
                    .count()
                    .max(1)
            })
            .sum();
        return (count, true);
    }
    params.retain(|p| {
        !matches!(
            p.kind(),
            "keyword_separator" | "positional_separator" | "self_parameter"
        )
    });
    if lang == Language::Python
        && params
            .first()
            .is_some_and(|p| matches!(value(*p, src).split(':').next(), Some("self" | "cls")))
    {
        params.remove(0);
    }
    let typed = lang == Language::Rust
        || (field(n, "return_type").is_some()
            && params.iter().all(|p| field(*p, "type").is_some()));
    (params.len(), typed)
}

fn binding_name(node: Node) -> Option<Node> {
    match node.kind() {
        "identifier" | "property_identifier" | "field_identifier" => Some(node),
        _ => field(node, "property"),
    }
}

pub fn function_name(n: Node, src: &[u8]) -> String {
    let name = field(n, "name").or_else(|| {
        let parent = n.parent()?;
        ["name", "key", "left", "pattern"]
            .into_iter()
            .find_map(|key| field(parent, key).and_then(binding_name))
    });
    name.map(|node| value(node, src).to_owned())
        .unwrap_or_else(|| format!("<anonymous@{}>", line(n)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_grammars_preserves_error_locations() {
        let mut parsers = Grammars::default();
        assert!(parsers
            .parse("view.tsx", Language::TypeScript, b"const v = <Card/>;")
            .is_ok());
        let error = parsers
            .parse("a.ts", Language::TypeScript, b"let n = 1;\nlet bad = ;")
            .unwrap_err();
        assert!(error.to_string().starts_with("Line 2:"));
        assert!(parsers
            .parse("a.ts", Language::TypeScript, b"let n: number = 2;")
            .is_ok());
    }
}
