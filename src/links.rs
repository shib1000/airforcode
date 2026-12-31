use crate::model::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
type Groups = BTreeMap<String, Vec<String>>;
pub type Modules = BTreeMap<String, String>;

pub fn dir(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |p| p.0)
}
fn stem(path: &str) -> &str {
    Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
}
fn join(a: &str, b: &str) -> String {
    if a.is_empty() {
        b.into()
    } else {
        format!("{a}/{b}")
    }
}
pub fn go_name(path: &str, modules: &Modules) -> Option<String> {
    let mut folder = dir(path);
    loop {
        if let Some(name) = modules.get(folder) {
            return Some(join(name, path[folder.len()..].trim_start_matches('/')));
        }
        if folder.is_empty() {
            return None;
        }
        folder = dir(folder)
    }
}
fn web_module(path: &str, name: &str, files: &Files) -> Option<String> {
    if !(name.starts_with("./") || name.starts_with("../")) {
        return None;
    }
    let mut parts: Vec<_> = dir(path).split('/').filter(|x| !x.is_empty()).collect();
    for part in name.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    let base = parts.join("/");
    let mut candidates = vec![base.clone()];
    if let Some((stem, ext)) = base.rsplit_once('.') {
        let subs: &[&str] = match ext {
            "js" => &["ts", "tsx"],
            "jsx" => &["tsx"],
            "cjs" => &["cts"],
            "mjs" => &["mts"],
            _ => &[],
        };
        candidates.extend(subs.iter().map(|s| format!("{stem}.{s}")));
    }
    for prefix in [&base, &format!("{base}/index")] {
        for ext in ["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"] {
            candidates.push(format!("{prefix}.{ext}"))
        }
    }
    candidates
        .into_iter()
        .find(|p| files.contains_key(p) && Language::from_path(p).is_some_and(Language::web))
}

fn rust_root(path: &str, files: &Files) -> String {
    let mut parent = dir(path);
    loop {
        if parent.is_empty()
            || parent.rsplit('/').next() == Some("src")
            || files.contains_key(&join(parent, "main.rs"))
            || files.contains_key(&join(parent, "lib.rs"))
        {
            return parent.to_string();
        }
        parent = dir(parent);
    }
}

fn rust_module(path: &str, name: &str, files: &Files) -> Option<String> {
    let mut parts = name.split("::");
    let mut base = match parts.next()? {
        "crate" => rust_root(path, files),
        "super" if stem(path) == "mod" => dir(dir(path)).to_owned(),
        "super" => dir(path).to_owned(),
        _ => return None,
    };
    let mut result = None;
    for item in parts {
        if item == "super" {
            base = dir(&base).to_string();
            continue;
        }
        if !item.chars().all(|c| c == '_' || c.is_alphanumeric()) {
            break;
        }
        base = join(&base, item);
        let candidate = [format!("{base}.rs"), format!("{base}/mod.rs")]
            .into_iter()
            .find(|s| files.contains_key(s));
        if candidate.is_some() {
            result = candidate
        }
    }
    result
}

#[derive(Default)]
struct Index {
    python: Groups,
    go: Groups,
    py_stems: Groups,
    web_stems: Groups,
    rs_stems: Groups,
}
fn unique(group: &Groups, name: &str) -> Option<String> {
    let paths = group.get(name)?;
    (paths.len() == 1).then(|| paths[0].clone())
}
impl Index {
    fn build(files: &Files, project: &str, modules: &Modules) -> Self {
        let mut index = Index::default();
        for path in files.keys() {
            let st = stem(path).to_owned();
            match Language::from_path(path).unwrap() {
                Language::Python => {
                    let py = path.strip_prefix("src/").unwrap_or(path);
                    let raw = py.trim_end_matches(".py").replace('/', ".");
                    let name = raw.strip_suffix(".__init__").unwrap_or(&raw);
                    if name != "__init__" {
                        index
                            .python
                            .entry(name.into())
                            .or_default()
                            .push(path.clone());
                    }
                    if files.contains_key("__init__.py") {
                        let alias = if name == "__init__" {
                            project.to_string()
                        } else {
                            format!("{project}.{name}")
                        };
                        index.python.entry(alias).or_default().push(path.clone());
                    }
                    index.py_stems.entry(st).or_default().push(path.clone())
                }
                Language::Go => {
                    if let Some(module) = go_name(path, modules) {
                        index
                            .go
                            .entry(dir(&module).into())
                            .or_default()
                            .push(path.clone())
                    }
                }
                Language::Rust => index.rs_stems.entry(st).or_default().push(path.clone()),
                _ => index.web_stems.entry(st).or_default().push(path.clone()),
            }
        }
        index
    }

    fn resolve(&self, path: &str, refs: &Edges, files: &Files) -> Edges {
        let lang = Language::from_path(path).unwrap();
        let mut edges = Edges::new();
        for (name, &line) in refs {
            let dest = match lang {
                Language::Python => unique(&self.python, name),
                Language::Rust => rust_module(path, name, files),
                Language::Go => {
                    for target in self
                        .go
                        .get(name)
                        .into_iter()
                        .flatten()
                        .filter(|p| dir(p) != dir(path))
                    {
                        edges.insert(target.clone(), line);
                    }
                    None
                }
                _ => web_module(path, name, files),
            };
            if let Some(target) = dest.filter(|dest| dest != path) {
                edges
                    .entry(target)
                    .and_modify(|n| *n = (*n).min(line))
                    .or_insert(line);
            }
        }
        edges
    }
    fn test_matches(&self, path: &str, refs: &Edges, files: &Files) -> BTreeSet<String> {
        let st = stem(path);
        let mut found: BTreeSet<_> = self.resolve(path, refs, files).into_keys().collect();
        let name = match Language::from_path(path).unwrap() {
            Language::Python => unique(
                &self.py_stems,
                st.trim_start_matches("test_").trim_end_matches("_test"),
            ),
            Language::Go => {
                found.clear();
                Some(format!("{}.go", path.trim_end_matches("_test.go")))
            }
            Language::Rust => unique(&self.rs_stems, st.trim_end_matches("_test")),
            _ if found.is_empty() => unique(
                &self.web_stems,
                st.trim_end_matches(".spec").trim_end_matches(".test"),
            ),
            _ => None,
        };
        if let Some(p) = name.filter(|p| files.contains_key(p)) {
            found.insert(p);
        }
        found
    }
}

// Iterative Kosaraju traversal, including long chains that exceed the call stack.
fn cycles(graph: &Graph) -> BTreeMap<String, (usize, usize)> {
    let mut reverse: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut order = Vec::new();
    for (node, edges) in graph {
        for dest in edges.keys() {
            reverse.entry(dest).or_default().push(node);
        }
        let mut pending = vec![(node.as_str(), false)];
        while let Some((n, done)) = pending.pop() {
            if done {
                order.push(n)
            } else if seen.insert(n) {
                pending.push((n, true));
                pending.extend(graph[n].keys().map(|p| (p.as_str(), false)))
            }
        }
    }
    let mut result = BTreeMap::new();
    for (id, node) in order.into_iter().rev().enumerate() {
        if !seen.remove(node) {
            continue;
        }
        let mut group = vec![node];
        let mut i = 0;
        while i < group.len() {
            for &next in reverse.get(group[i]).into_iter().flatten() {
                if seen.remove(next) {
                    group.push(next);
                }
            }
            i += 1;
        }
        let size = group.len();
        if size > 1 {
            for n in group {
                result.insert(n.to_owned(), (id, size));
            }
        }
    }
    result
}
fn unit(path: &str) -> String {
    if path.ends_with(".go") {
        format!("go:{}", dir(path))
    } else {
        path.into()
    }
}
pub fn connect(files: &mut Files, refs: &Graph, tests: &Graph, project: &str, modules: &Modules) {
    let index = Index::build(files, project, modules);
    for (test, imports) in tests {
        for target in index.test_matches(test, imports, files) {
            files.get_mut(&target).unwrap().tests.push(test.clone());
        }
    }
    let mut resolved = Graph::new();
    let mut graph = Graph::new();
    for (path, imports) in refs {
        let edges = index.resolve(path, imports, files);
        let entry = graph.entry(unit(path)).or_default();
        for (dest, &line) in &edges {
            entry.insert(unit(dest), line);
            files.get_mut(dest).unwrap().dependents.push(path.clone());
        }
        resolved.insert(path.clone(), edges);
    }
    let groups = cycles(&graph);
    for (path, edges) in resolved {
        let file = files.get_mut(&path).unwrap();
        if let Some(group) = groups.get(&unit(&path)) {
            if let Some((dest, &line)) = edges
                .iter()
                .filter(|(p, _)| groups.get(&unit(p)) == Some(group))
                .min_by_key(|(_, line)| **line)
            {
                let scope = if file.language == "Go" {
                    "<package>"
                } else {
                    "<module>"
                };
                file.record("cycle", group.1, line, scope, Some(dest));
            }
        }
        file.imports = edges.into_keys().collect();
    }
}

pub fn duplicates(files: &mut Files, bodies: BTreeMap<[u8; 32], Vec<(String, Body)>>) {
    for group in bodies.values().filter(|group| group.len() > 1) {
        for (i, (path, body)) in group.iter().enumerate() {
            let (other, peer) = &group[usize::from(i == 0)];
            let location = format!("{other}:{}", peer.line);
            files.get_mut(path).unwrap().record(
                "duplicate",
                body.size,
                body.line,
                &body.scope,
                Some(&location),
            );
        }
    }
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn prefer_exact_web_paths_and_do_not_walk_above_root() {
        let mut files = Files::new();
        for path in ["lib/id.ts", "lib/id.js", "lib/id/index.ts"] {
            files.insert(path.into(), File::default());
        }
        let resolve = |files: &Files| web_module("src/cart.ts", "../lib/id.js", files);
        assert_eq!(resolve(&files).as_deref(), Some("lib/id.js"));
        files.remove("lib/id.js");
        assert_eq!(resolve(&files).as_deref(), Some("lib/id.ts"));
        assert!(web_module("app.ts", "../lib/id.js", &files).is_none());
    }

    #[test]
    fn cycle_excludes_incoming_and_outgoing_edges() {
        let mut graph = Graph::new();
        for (from, to) in [("caller", "a"), ("a", "b"), ("b", "a"), ("a", "leaf")] {
            graph.entry(from.into()).or_default().insert(to.into(), 1);
            graph.entry(to.into()).or_default();
        }
        let groups = cycles(&graph);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups["a"], groups["b"]);
        assert_eq!(groups["a"].1, 2);
    }
}
