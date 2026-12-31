//! Measure control flow within each lexical scope.
use crate::{
    model::*,
    observations,
    tree::{
        attr, children, field, fingerprint, function_name, ignored, line, rust_tests, signature,
        value, Grammars,
    },
};
use anyhow::{bail, Result};
use std::collections::BTreeSet;
use tree_sitter::Node;

#[derive(Default)]
pub struct Parsers(Grammars);
impl Parsers {
    pub fn parse(&mut self, path: &str, lang: Language, source: &str) -> Result<Parsed> {
        let src = source.as_bytes();
        let tree = self.0.parse(path, lang, src)?;
        let root = tree.root_node();
        let mut parsed = Parsed {
            file: File {
                path: path.to_owned(),
                language: lang.name(),
                ..Default::default()
            },
            is_test: observations::test_path(path, lang),
            ..Default::default()
        };
        if lang == Language::Rust && source.contains("test") {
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
    fn measure(&mut self, n: Node, src: &[u8], mut depth: usize) -> usize {
        if decision(n, src) {
            self.complexity += 1
        }
        if control(n) {
            depth += 1;
            self.control(depth, n)
        }
        if let Some(test) = condition(n) {
            let size = terms(test, src);
            if size > self.condition.0 {
                self.condition = (size, line(test))
            }
        }
        depth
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

impl Analyzer<'_> {
    fn visit(&mut self, n: Node, scope: &mut Scope, depth: usize, level: usize) -> Result<()> {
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
        let depth = scope.measure(n, self.src, depth);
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
