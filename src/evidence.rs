//! Opt-in source context. Keep the parsed snapshot in memory, never re-open a
//! project path to construct a snippet after a scan.
use crate::{
    model::Language,
    tree::{attr, children, field, ignored, line, value},
};
use std::collections::BTreeMap;
use tree_sitter::Node;

#[derive(Default)]
pub struct Evidence {
    pub lines: Vec<String>,
    // Comparison keys ignore comments, indentation and blank lines. Keep
    // literals as single tokens so text inside them isn't mistaken for code.
    pub tokens: BTreeMap<usize, Vec<String>>,
}

fn literal(n: Node) -> bool {
    matches!(
        n.kind(),
        "string"
            | "string_literal"
            | "raw_string_literal"
            | "interpreted_string_literal"
            | "char_literal"
            | "regex"
    )
}

impl Evidence {
    pub fn collect(&mut self, root: Node, src: &[u8], lang: Language, test: bool) {
        self.lines = std::str::from_utf8(src)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect();
        if test {
            return;
        }
        let mut stack = vec![root];
        while let Some(n) = stack.pop() {
            if ignored(n, lang, src) || n.is_extra() {
                continue;
            }
            if n.child_count() == 0 || literal(n) {
                self.tokens
                    .entry(line(n))
                    .or_default()
                    .push(value(n, src).to_string());
            } else {
                let mut c = n.walk();
                let start = stack.len();
                stack.extend(n.children(&mut c));
                stack[start..].reverse();
            }
        }
    }
}

pub struct Assertion {
    pub line: usize,
    pub text: String,
    pub calls: std::collections::BTreeSet<String>,
}

fn check_call(n: Node, src: &[u8]) -> bool {
    let name = attr(n, "function", src);
    let leaf = name.rsplit('.').next().unwrap_or("");
    name.starts_with("assert.")
        || name.starts_with("expect(")
        || leaf.starts_with("assert")
        || matches!(leaf, "raises" | "expect")
}

fn check(n: Node, src: &[u8], lang: Language) -> bool {
    match (lang, n.kind()) {
        (Language::Python, "assert_statement") => true,
        (Language::Rust, "macro_invocation") => attr(n, "macro", src)
            .rsplit("::")
            .next()
            .is_some_and(|s| s.starts_with("assert")),
        (Language::Go, "if_statement") => field(n, "consequence").is_some_and(|body| {
            let text = value(body, src);
            ["Error(", "Errorf(", "Fatal(", "Fatalf(", "Fail("]
                .iter()
                .any(|s| text.contains(s))
        }),
        (_, "call" | "call_expression") => check_call(n, src),
        _ => false,
    }
}

pub fn assertions<'a>(body: Node<'a>, src: &[u8], lang: Language) -> Vec<Node<'a>> {
    let mut stack = vec![body];
    let mut result = vec![];
    while let Some(n) = stack.pop() {
        if check(n, src, lang) {
            result.push(n);
        } else {
            stack.extend(children(n));
        }
    }
    result.sort_by_key(Node::start_byte);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::Grammars;
    #[test]
    fn treats_literals_as_data_and_omits_comments() {
        let src = b"x = 'if n > limit' # raise\n";
        let tree = Grammars::default()
            .parse("m.py", Language::Python, src)
            .unwrap();
        let mut e = Evidence::default();
        e.collect(tree.root_node(), src, Language::Python, false);
        assert_eq!(e.tokens[&1], ["x", "=", "'if n > limit'"]);
    }
}
