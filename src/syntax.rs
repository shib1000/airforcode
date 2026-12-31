//! Parse source without evaluating it. Control-flow counters are local to one scope.
use crate::{model::*, observations};
use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap};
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
pub struct Parsers(HashMap<&'static str, Parser>);
impl Parsers {
    pub fn parse(&mut self, path: &str, lang: Language, source: &str) -> Result<Parsed> {
        use Language::*;
        let tsx = path.ends_with(".tsx");
        let key = if tsx { "TSX" } else { lang.name() };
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
        let src = source.as_bytes();
        let mut tree = p
            .parse(src, None)
            .context("Parser did not produce a tree")?;
        if lang == TypeScript && tree.root_node().has_error() {
            if let Some(reparsed) = ts_overloads(p, src) {
                tree = reparsed;
            }
        }
        let root = tree.root_node();
        if root.has_error() {
            let mut n = root;
            while !n.is_missing() && !n.is_error() {
                let mut cursor = n.walk();
                let bad = n.children(&mut cursor).find(Node::has_error);
                match bad {
                    Some(child) => n = child,
                    None => break,
                }
            }
            bail!("Line {}: cannot parse {key} syntax", line(n))
        }
        let mut parsed = Parsed {
            file: File {
                path: path.to_owned(),
                language: lang.name(),
                ..Default::default()
            },
            is_test: observations::test_path(path, lang),
            ..Default::default()
        };
        if lang == Rust && source.contains("test") {
            parsed.has_tests = rust_tests(root, src);
            if !parsed.is_test && parsed.has_tests {
                parsed.file.tests.push(path.to_string());
            }
        }
        let mut analyzer = Analyzer {
            src,
            lang,
            parsed: &mut parsed,
            lines: BTreeSet::new(),
        };
        let mut scope = Scope::new("<module>".into(), 1);
        analyzer.visit(root, &mut scope, 0, 0)?;
        scope.finish(&mut analyzer.parsed.file);
        parsed.file.sloc = analyzer.lines.len();
        Ok(parsed)
    }
}

// The grammar can read the '<' starting the next overload as a continuation
// of the previous return type. Retry with a separator in one indentation
// byte, and accept it only between two call signatures in a type body.
// The source, offsets, lines and token text used by the analyzer stay intact.
fn ts_overloads(parser: &mut Parser, src: &[u8]) -> Option<Tree> {
    let mut candidate = src.to_vec();
    let mut offsets = Vec::new();
    let mut offset = 0;
    let mut previous = "";
    for row in std::str::from_utf8(src).ok()?.split_inclusive('\n') {
        let text = row.trim();
        let indent = row.len() - row.trim_start_matches([' ', '\t']).len();
        if indent > 0
            && text.starts_with('<')
            && previous
                .ends_with(|c: char| c.is_alphanumeric() || matches!(c, '>' | ']' | ')' | '}'))
        {
            let pos = offset + indent - 1;
            candidate[pos] = b';';
            offsets.push(pos);
        }
        if !text.is_empty() {
            previous = text;
        }
        offset += row.len();
    }
    if offsets.is_empty() {
        return None;
    }
    let tree = parser.parse(&candidate, None)?;
    let root = tree.root_node();
    if root.has_error() {
        return None;
    }
    for pos in offsets {
        let token = root.descendant_for_byte_range(pos, pos + 1)?;
        if token.kind() != ";"
            || !matches!(token.parent()?.kind(), "interface_body" | "object_type")
            || token.prev_named_sibling()?.kind() != "call_signature"
            || token.next_named_sibling()?.kind() != "call_signature"
        {
            return None;
        }
    }
    Some(tree)
}

#[derive(Default)]
struct Scope {
    name: String,
    start: usize,
    complexity: usize,
    peak: (usize, usize),
    condition: (usize, usize),
    regions: usize,
    nested: bool,
}
impl Scope {
    fn new(name: String, start: usize) -> Self {
        Self {
            name,
            start,
            complexity: 1,
            ..Default::default()
        }
    }
    fn control(&mut self, depth: usize, n: Node) {
        if depth == 1 {
            self.nested = false
        }
        if depth == 2 && !self.nested {
            self.regions += 1;
            self.nested = true
        }
        if depth > self.peak.0 {
            self.peak = (depth, line(n))
        }
    }
    fn finish(&self, file: &mut File) {
        for (rule, (size, row)) in [
            ("depth", self.peak),
            ("condition", self.condition),
            ("branches", (self.complexity, self.start)),
            ("regions", (self.regions, self.start)),
        ] {
            file.record(rule, size, row, &self.name, None);
        }
    }
}
struct Analyzer<'a> {
    src: &'a [u8],
    lang: Language,
    parsed: &'a mut Parsed,
    lines: BTreeSet<usize>,
}

fn function(n: Node) -> bool {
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

fn logical(n: Node, src: &[u8]) -> bool {
    n.kind() == "boolean_operator"
        || (n.kind() == "binary_expression" && matches!(attr(n, "operator", src), "&&" | "||"))
}

fn terms(root: Node, src: &[u8]) -> usize {
    let mut sum = 0;
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        if logical(n, src)
            || matches!(
                n.kind(),
                "parenthesized_expression" | "not_operator" | "unary_expression"
            )
        {
            stack.extend(children(n));
        } else {
            sum += 1
        }
    }
    sum
}

fn condition(n: Node) -> Option<Node> {
    match n.kind() {
        "if_statement" | "if_expression" | "elif_clause" | "while_statement"
        | "while_expression" | "do_statement" | "ternary_expression" | "for_clause" => {
            field(n, "condition")
        }
        "assert_statement" | "if_clause" => n.named_child(0),
        "conditional_expression" => n.named_child(1),
        "for_statement" => field(n, "condition").or_else(|| n.named_child(0)),
        _ => None,
    }
}

fn control(n: Node) -> bool {
    let parent = n.parent().map(|p| p.kind());
    if matches!(n.kind(), "if_statement" | "if_expression")
        && (parent == Some("else_clause")
            || n.parent().and_then(|p| field(p, "alternative")) == Some(n))
    {
        return false;
    }
    matches!(
        n.kind(),
        "if_statement"
            | "for_statement"
            | "for_in_statement"
            | "while_statement"
            | "do_statement"
            | "try_statement"
            | "with_statement"
            | "match_statement"
            | "switch_statement"
            | "expression_switch_statement"
            | "type_switch_statement"
            | "select_statement"
            | "if_expression"
            | "for_expression"
            | "while_expression"
            | "match_expression"
            | "loop_expression"
    )
}

fn decision(n: Node, src: &[u8]) -> bool {
    match n.kind() {
        "if_statement"
        | "elif_clause"
        | "for_statement"
        | "for_in_statement"
        | "while_statement"
        | "do_statement"
        | "conditional_expression"
        | "ternary_expression"
        | "catch_clause"
        | "except_clause"
        | "switch_case"
        | "expression_case"
        | "type_case"
        | "communication_case"
        | "for_in_clause"
        | "if_clause"
        | "if_expression"
        | "for_expression"
        | "while_expression"
        | "loop_expression" => true,
        "case_clause" => !value(n, src).starts_with("case _:"),
        "match_arm" => attr(n, "pattern", src) != "_",
        _ => logical(n, src),
    }
}

fn signature(n: Node, lang: Language, src: &[u8]) -> (usize, bool) {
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

fn function_name(n: Node, src: &[u8]) -> String {
    if let Some(name) = field(n, "name") {
        return value(name, src).to_owned();
    }
    if let Some(parent) = n.parent() {
        for key in ["name", "key", "left", "pattern"] {
            if let Some(x) = field(parent, key) {
                if matches!(
                    x.kind(),
                    "identifier" | "property_identifier" | "field_identifier"
                ) {
                    return value(x, src).to_owned();
                }
                if let Some(p) = field(x, "property") {
                    return value(p, src).to_owned();
                }
            }
        }
    }
    format!("<anonymous@{}>", line(n))
}

fn rust_marked(n: Node, src: &[u8], markers: &[&str]) -> bool {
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
fn rust_tests(root: Node, src: &[u8]) -> bool {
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

fn ignored(n: Node, lang: Language, src: &[u8]) -> bool {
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
    if lang == Language::Rust && matches!(n.kind(), "mod_item" | "function_item") {
        return rust_marked(n, src, &["#[cfg(test)]", "#[test]"]);
    }
    if lang == Language::Rust && n.kind() == "attribute_item" {
        let mut sibling = n.next_named_sibling();
        while let Some(next) = sibling {
            match next.kind() {
                "attribute_item" | "line_comment" | "block_comment" => {
                    sibling = next.next_named_sibling()
                }
                "function_item" | "mod_item" => {
                    return rust_marked(next, src, &["#[cfg(test)]", "#[test]"])
                }
                _ => break,
            }
        }
    }
    false
}

// Hash a stream of typed tokens so whitespace and comment-only edits do not create new bodies.
fn fingerprint(root: Node, lang: Language, src: &[u8]) -> [u8; 32] {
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

impl Analyzer<'_> {
    fn visit(&mut self, n: Node, scope: &mut Scope, mut depth: usize, level: usize) -> Result<()> {
        if level > 384 {
            bail!("Line {}: syntax tree exceeds nesting limit", line(n))
        }
        if ignored(n, self.lang, self.src) {
            return Ok(());
        }
        if n.child_count() == 0 && n.end_byte() > n.start_byte() {
            self.lines.extend(line(n)..=n.end_position().row + 1);
        }
        if !n.is_named() {
            return Ok(());
        }
        observations::observe(n, self.src, self.lang, self.parsed);
        if function(n) || n.kind() == "class_definition" {
            return self.inner(n, scope, level);
        }
        if decision(n, self.src) {
            scope.complexity += 1
        }
        if control(n) {
            depth += 1;
            scope.control(depth, n)
        }
        if let Some(test) = condition(n) {
            let size = terms(test, self.src);
            if size > scope.condition.0 {
                scope.condition = (size, line(test))
            }
        }
        let mut cursor = n.walk();
        for child in n.children(&mut cursor) {
            self.visit(child, scope, depth, level + 1)?
        }
        Ok(())
    }

    fn inner(&mut self, n: Node, outer: &Scope, level: usize) -> Result<()> {
        let mut name = function_name(n, self.src);
        if outer.name != "<module>" {
            name = format!("{}.{}", outer.name, name)
        }
        let mut scope = Scope::new(name, line(n));
        let mut cursor = n.walk();
        for child in n.children(&mut cursor) {
            self.visit(child, &mut scope, 0, level + 1)?
        }
        scope.finish(&mut self.parsed.file);
        if n.kind() == "class_definition" {
            return Ok(());
        }
        let file = &mut self.parsed.file;
        let (params, typed) = signature(n, self.lang, self.src);
        file.functions += 1;
        file.annotated += usize::from(typed);
        let end = n.end_position().row + 1;
        let length = self.lines.range(line(n)..=end).count();
        file.record("parameters", params, line(n), &scope.name, None);
        file.record("length", length, line(n), &scope.name, None);
        if let Some(body) = field(n, "body") {
            let size = self.lines.range(line(body)..=end).count();
            if size
                >= POLICY["rubric"]["rules"]["duplicate"]["threshold"]
                    .as_u64()
                    .unwrap() as usize
            {
                self.parsed.bodies.push(Body {
                    hash: fingerprint(body, self.lang, self.src),
                    scope: scope.name,
                    line: line(n),
                    size,
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn arrow_functions_keep_assignment_names_and_inner_scope() {
        let source = "const cart = { charge: (a,b,c,d,e) => a+b };";
        let parsed = Parsers::default()
            .parse("cart.ts", Language::TypeScript, source)
            .unwrap();
        let finding = &parsed.file.findings[0];
        assert_eq!(finding["rule"], "parameters");
        assert_eq!(finding["scope"], "charge");
        assert_eq!(finding["value"], 5);
        assert_eq!(parsed.file.functions, 1);
    }

    #[test]
    fn rust_test_attributes_skip_only_the_marked_item() {
        let src = "#[cfg(test)]\n// test helper\nmod tests { #[test] fn unit() {} }\nfn real() {}";
        let parsed = Parsers::default()
            .parse("src/cart.rs", Language::Rust, src)
            .unwrap();
        assert_eq!(parsed.file.tests, ["src/cart.rs"]);
        assert_eq!((parsed.file.functions, parsed.file.sloc), (1, 1));
    }
}
