//! Literal references and review-only cues. Never resolve or call a target function.
use crate::{
    model::*,
    tree::{attr, children, field, line, value},
};
use serde_json::json;
use std::path::Path;
use tree_sitter::Node;

pub fn test_path(path: &str, lang: Language) -> bool {
    let stem = Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let directories: &[&str] = match lang {
        Language::Python => &["tests", "test", "testing"],
        Language::Go => return path.ends_with("_test.go"),
        Language::Rust => &["tests"],
        _ => &["test", "tests", "__tests__", "spec"],
    };
    path.split('/').any(|part| directories.contains(&part)) || test_name(stem, lang)
}

fn test_name(stem: &str, lang: Language) -> bool {
    if lang.web() {
        return matches!(stem.rsplit('.').next(), Some("test" | "spec"));
    }
    let python = lang == Language::Python && (stem == "conftest" || stem.starts_with("test_"));
    python || matches!(stem, "test" | "tests") || stem.ends_with("_test")
}

fn add(p: &mut Parsed, s: &str, n: Node) {
    let name = s.trim_matches(['\'', '"', '`']);
    if !name.is_empty() {
        p.refs.entry(name.into()).or_insert(line(n));
    }
}

fn python_module(path: &str, raw: &str) -> Option<String> {
    if !raw.starts_with('.') {
        return Some(raw.to_owned());
    }
    let mut parts: Vec<_> = path.trim_start_matches("src/").split('/').collect();
    let up = raw.bytes().take_while(|&c| c == b'.').count();
    if up >= parts.len() {
        return None;
    }
    parts.truncate(parts.len() - up);
    let tail = raw.trim_start_matches('.');
    if !tail.is_empty() {
        parts.push(tail)
    }
    Some(parts.join("."))
}

fn python_import(n: Node, src: &[u8], p: &mut Parsed) {
    let raw = attr(n, "module_name", src);
    let Some(module) = python_module(&p.file.path, raw) else {
        return;
    };
    if !raw.trim_matches('.').is_empty() {
        add(p, &module, n)
    }
    let mut cursor = n.walk();
    for item in n.children_by_field_name("name", &mut cursor) {
        let name = value(field(item, "name").unwrap_or(item), src);
        if module.is_empty() {
            add(p, name, n)
        } else {
            add(p, &format!("{module}.{name}"), n)
        }
    }
}

fn rust_import(n: Node, src: &[u8], p: &mut Parsed) {
    let Some(argument) = field(n, "argument") else {
        return;
    };
    let mut stack = vec![(argument, String::new())];
    while let Some((node, prefix)) = stack.pop() {
        match node.kind() {
            "use_list" => {
                for part in children(node).into_iter().rev() {
                    stack.push((part, prefix.clone()));
                }
            }
            "scoped_use_list" => {
                if let Some(list) = field(node, "list") {
                    stack.push((list, format!("{prefix}{}::", attr(node, "path", src))));
                }
            }
            _ => {
                let item = if node.kind() == "use_as_clause" {
                    attr(node, "path", src)
                } else {
                    value(node, src)
                };
                let path = format!("{prefix}{item}");
                if path.starts_with("crate::") || path.starts_with("super::") {
                    add(p, &path, node);
                }
            }
        }
    }
}

fn note(p: &mut Parsed, n: Node, title: &str, action: &str) {
    p.file
        .checks
        .push(json!({"line":line(n),"title":title,"action":action}))
}
fn web_call(n: Node, src: &[u8], p: &mut Parsed, name: &str) {
    if name
        .split('.')
        .any(|s| matches!(s, "test" | "it" | "specify"))
    {
        p.has_tests = true;
    }
    let Some(args) = field(n, "arguments") else {
        return;
    };
    let args = children(args);
    if matches!(name, "require" | "import") {
        if let Some(arg) = args.first().filter(|a| a.kind() == "string") {
            add(p, value(*arg, src), n)
        }
    }
    check_callback(n, p, name, &args);
}

fn check_callback(n: Node, p: &mut Parsed, name: &str, args: &[Node]) {
    let is_async = args.iter().any(|a| {
        matches!(a.kind(), "arrow_function" | "function_expression")
            && a.child(0).is_some_and(|c| c.kind() == "async")
    });
    if is_async && name.ends_with(".forEach") {
        note(p,n,"Async forEach callback","Check completion order and rejection handling. Use an awaited loop or Promise.all when appropriate.")
    }
    if is_async && n.kind() == "new_expression" && name == "Promise" {
        note(
            p,
            n,
            "Async Promise executor",
            "Check rejected awaits. A Promise constructor ignores the executor’s return value.",
        )
    }
    if name.ends_with(".then")
        && args.len() < 2
        && n.parent()
            .is_some_and(|x| x.kind() == "expression_statement")
    {
        note(p,n,"Unobserved promise chain","Check how rejection reaches the caller. Return, await or handle the promise explicitly.")
    }
}
fn go_assignment(n: Node, src: &[u8], p: &mut Parsed) {
    if let (Some(left), Some(right)) = (field(n, "left"), field(n, "right")) {
        if children(left).last().is_some_and(|x| value(*x, src) == "_")
            && right.named_child_count() == 1
            && right
                .named_child(0)
                .is_some_and(|x| x.kind() == "call_expression")
        {
            note(p,n,"Discarded call result","Check whether the discarded final result is an error. Handle or document it explicitly.")
        }
    }
}
fn python_effect(name: &str, first: &str) -> bool {
    matches!(first, "requests" | "httpx" | "subprocess")
        || matches!(
            name,
            "open"
                | "input"
                | "print"
                | "exec"
                | "eval"
                | "os.remove"
                | "os.unlink"
                | "os.system"
                | "os.rename"
                | "os.replace"
                | "shutil.rmtree"
                | "shutil.move"
                | "socket.socket"
                | "sqlite3.connect"
                | "urllib.request.urlopen"
        )
        || matches!(
            name.rsplit('.').next(),
            Some("write_text" | "write_bytes" | "unlink" | "sendall" | "commit" | "mkdir")
        )
}

fn effect(name: &str, lang: Language) -> bool {
    let first = name.split('.').next().unwrap_or("");
    match lang {
        Language::Python => python_effect(name, first),
        Language::Go => {
            matches!(first, "os" | "http" | "sql" | "exec" | "net" | "ioutil")
                || matches!(
                    name,
                    "fmt.Print" | "fmt.Println" | "fmt.Printf" | "panic" | "log.Fatal"
                )
        }
        Language::Rust => [
            "fs::",
            "std::fs::",
            "std::process::",
            "Command::",
            "File::",
            "reqwest::",
        ]
        .iter()
        .any(|s| name.starts_with(s)),
        _ => {
            matches!(
                first,
                "fs" | "axios"
                    | "http"
                    | "https"
                    | "child_process"
                    | "localStorage"
                    | "sessionStorage"
            ) || matches!(
                name,
                "fetch" | "alert" | "eval" | "sendBeacon" | "require('fs').writeFile"
            )
        }
    }
}
fn observe_call(n: Node, src: &[u8], lang: Language, p: &mut Parsed) {
    let name = attr(
        n,
        if n.kind() == "new_expression" {
            "constructor"
        } else {
            "function"
        },
        src,
    );
    if lang.web() {
        web_call(n, src, p, name)
    }
    if effect(name, lang) {
        let label: String = name
            .split('(')
            .next()
            .unwrap_or("")
            .chars()
            .take(100)
            .collect();
        p.file.effects.push(json!({"line":line(n),"name":label}));
    }
}

fn observe_go(n: Node, src: &[u8], p: &mut Parsed) {
    match n.kind() {
        "function_declaration" => p.has_tests |= attr(n, "name", src).starts_with("Test"),
        "import_spec" => add(p, attr(n, "path", src), n),
        "go_statement" => note(
            p,
            n,
            "Goroutine lifecycle",
            "Identify who cancels and waits for this goroutine. Test early return and shutdown.",
        ),
        "short_var_declaration" | "assignment_statement" => go_assignment(n, src, p),
        _ => {}
    }
}

pub fn observe(n: Node, src: &[u8], lang: Language, p: &mut Parsed) {
    use Language::*;
    match (lang, n.kind()) {
        (Python, "function_definition") => p.has_tests |= attr(n, "name", src).starts_with("test"),
        (Python, "import_statement" | "import_from_statement") => python_import(n, src, p),
        (Rust, "use_declaration") => rust_import(n, src, p),
        (Rust, "unsafe_block") => note(
            p,
            n,
            "Unsafe block",
            "Document and test the invariants that the caller and this block must uphold.",
        ),
        (
            JavaScript | TypeScript,
            "import_statement" | "export_statement" | "import_require_clause",
        ) => add(p, attr(n, "source", src), n),
        (_, "call" | "call_expression" | "new_expression") => observe_call(n, src, lang, p),
        (Go, _) => observe_go(n, src, p),
        _ => {}
    }
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn classify_test_paths_by_language_and_directory_boundary() {
        assert!(test_path("web/__tests__/a.tsx", Language::TypeScript));
        assert!(test_path("pkg/conftest.py", Language::Python));
        assert!(!test_path("pkg/testing.go", Language::Go));
        assert!(!test_path("contest/helper.rs", Language::Rust));
        assert!(!test_path("mock.spec.jsx", Language::Python));
    }

    #[test]
    fn effects_require_a_known_prefix_or_operation() {
        assert!(effect("std::fs::write", Language::Rust));
        assert!(effect("client.sendall", Language::Python));
        assert!(effect("http.Get", Language::Go));
        assert!(!effect("httpHelpers.get", Language::JavaScript));
        assert!(!effect("FileInfo::size", Language::Rust));
    }
}
