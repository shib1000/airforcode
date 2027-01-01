//! Public-surface heuristics. Compare syntax rather than exposing parameter defaults.
use crate::{
    model::Language,
    tree::{attr, children, field, fingerprint, function, function_name, line, value},
};
use std::collections::BTreeSet;
use tree_sitter::Node;

pub struct Container {
    pub name: String,
    pub line: usize,
    pub end: usize,
    pub public: bool,
}

pub fn container(n: Node, src: &[u8], lang: Language) -> Option<Container> {
    let name = match n.kind() {
        "class_definition"
        | "class_declaration"
        | "abstract_class_declaration"
        | "struct_item"
        | "enum_item"
        | "trait_item"
        | "interface_declaration"
        | "type_spec" => attr(n, "name", src),
        "impl_item" => attr(n, "type", src),
        _ => return None,
    };
    if name.is_empty() {
        return None;
    }
    Some(Container {
        name: name.into(),
        line: line(n),
        end: n.end_position().row + 1,
        public: n.kind() != "impl_item" && public(n, name, lang, src),
    })
}

fn exported(n: Node, src: &[u8]) -> bool {
    let mut current = Some(n);
    while let Some(node) = current {
        if node.kind() == "export_statement" {
            return true;
        }
        if node.kind() == "assignment_expression" {
            let dest = attr(node, "left", src);
            return dest.starts_with("exports.") || dest.starts_with("module.exports");
        }
        if node != n && function(node) {
            return false;
        }
        current = node.parent();
    }
    false
}

fn public(n: Node, name: &str, lang: Language, src: &[u8]) -> bool {
    match lang {
        Language::Python => !name.starts_with('_') || name == "__init__",
        Language::Go => name.starts_with(char::is_uppercase),
        Language::Rust => children(n)
            .iter()
            .any(|item| item.kind() == "visibility_modifier" && value(*item, src) == "pub"),
        _ => {
            exported(n, src)
                && !name.starts_with('#')
                && !children(n)
                    .iter()
                    .any(|item| matches!(value(*item, src), "private" | "protected"))
        }
    }
}

pub fn method_owner<'a>(n: Node<'a>, src: &'a [u8]) -> Option<&'a str> {
    if let Some(receiver) = field(n, "receiver") {
        let ty = attr(receiver.named_child(0)?, "type", src);
        return Some(ty.trim_start_matches('*').split('[').next()?).filter(|s| !s.is_empty());
    }
    let parent = n.parent()?.parent()?;
    let field = match parent.kind() {
        "class_declaration" | "abstract_class_declaration" | "trait_item" => "name",
        "impl_item" => "type",
        _ => return None,
    };
    Some(attr(parent, field, src)).filter(|s| !s.is_empty())
}

fn shape(n: Node) -> Option<&'static str> {
    Some(match n.kind() {
        "string"
        | "string_literal"
        | "raw_string_literal"
        | "interpreted_string_literal"
        | "template_string" => "text",
        "list" | "array" | "array_expression" | "list_comprehension" => "sequence",
        "object" | "dictionary" | "dictionary_comprehension" => "mapping",
        "integer" | "float" | "number" | "int_literal" | "integer_literal" | "float_literal" => {
            "number"
        }
        "true" | "false" | "boolean_literal" => "boolean",
        "nil" | "none" | "null" | "undefined" => "empty",
        "tuple" | "tuple_expression" | "expression_list" => "tuple",
        _ => return None,
    })
}

fn returned(n: Node) -> Option<&'static str> {
    let Some(item) = n.named_child(0) else {
        return Some("empty");
    };
    if item.kind() == "expression_list" && item.named_child_count() == 1 {
        return shape(item.named_child(0)?);
    }
    shape(item)
}

fn returns(body: Node, lang: Language) -> BTreeSet<&'static str> {
    let mut stack = vec![body];
    let mut kinds = BTreeSet::new();
    kinds.extend(shape(body));
    if lang == Language::Rust {
        kinds.extend(children(body).last().and_then(|item| shape(*item)));
    }
    while let Some(n) = stack.pop() {
        match n.kind() {
            "return_statement" | "return_expression" => {
                kinds.extend(returned(n));
            }
            "yield" | "yield_expression" => {
                kinds.insert("generator");
            }
            _ if !function(n) => stack.extend(children(n)),
            _ => {}
        }
    }
    kinds
}

fn nested(n: Node) -> bool {
    let mut parent = n.parent();
    while let Some(p) = parent {
        if function(p) {
            return true;
        }
        parent = p.parent();
    }
    false
}

pub struct Signature {
    pub public: bool,
    pub params: Vec<[u8; 32]>,
    pub output: Option<[u8; 32]>,
    pub shapes: BTreeSet<&'static str>,
    pub asynchronous: bool,
}

impl Signature {
    pub fn of(n: Node, src: &[u8], lang: Language) -> Self {
        let public = public(n, &function_name(n, src), lang, src) && !nested(n);
        let params = field(n, "parameters")
            .map(children)
            .unwrap_or_else(|| field(n, "parameter").into_iter().collect());
        let output = field(n, "return_type").or_else(|| field(n, "result"));
        let asynchronous = children(n).into_iter().any(|c| {
            c.kind() == "function_modifiers"
                && value(c, src).split_whitespace().any(|s| s == "async")
        }) || n.children(&mut n.walk()).any(|c| c.kind() == "async");
        Self {
            public,
            params: params
                .into_iter()
                .map(|p| fingerprint(p, lang, src))
                .collect(),
            output: output.map(|p| fingerprint(p, lang, src)),
            shapes: field(n, "body")
                .filter(|_| public)
                .map(|body| returns(body, lang))
                .unwrap_or_default(),
            asynchronous,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::Grammars;
    #[test]
    fn nested_return_values_are_not_part_of_the_outer_contract() {
        let code = b"def f():\n    def inner(): return 'text'\n    return 1";
        let tree = Grammars::default()
            .parse("a.py", Language::Python, code)
            .unwrap();
        let sig = Signature::of(
            tree.root_node().named_child(0).unwrap(),
            code,
            Language::Python,
        );
        assert_eq!(sig.shapes, BTreeSet::from(["number"]));
    }
}
