use crate::model::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
mod web_tests;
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
fn relative_web_path(path: &str, name: &str) -> Option<String> {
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
    Some(parts.join("/"))
}

fn add_typescript_aliases(base: &str, candidates: &mut Vec<String>) {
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
}

fn web_module(path: &str, name: &str, files: &Files) -> Option<String> {
    let base = relative_web_path(path, name)?;
    let mut candidates = vec![base.clone()];
    add_typescript_aliases(&base, &mut candidates);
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
            || ["main.rs", "lib.rs"]
                .iter()
                .any(|file| files.contains_key(&join(parent, file)))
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
    fn add_python(&mut self, path: &str, project: &str, is_package: bool) {
        let py = path.strip_prefix("src/").unwrap_or(path);
        let raw = py.trim_end_matches(".py").replace('/', ".");
        let name = raw.strip_suffix(".__init__").unwrap_or(&raw);
        if name != "__init__" {
            self.python
                .entry(name.into())
                .or_default()
                .push(path.to_string());
        }
        if is_package {
            let alias = if name == "__init__" {
                project.to_string()
            } else {
                format!("{project}.{name}")
            };
            self.python.entry(alias).or_default().push(path.to_string());
        }
        self.py_stems
            .entry(stem(path).to_owned())
            .or_default()
            .push(path.to_string())
    }

    fn build(files: &Files, project: &str, modules: &Modules) -> Self {
        let mut index = Index::default();
        for path in files.keys() {
            match Language::from_path(path).unwrap() {
                Language::Python => {
                    index.add_python(path, project, files.contains_key("__init__.py"));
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
                Language::Rust => index
                    .rs_stems
                    .entry(stem(path).to_owned())
                    .or_default()
                    .push(path.clone()),
                _ => index
                    .web_stems
                    .entry(stem(path).to_owned())
                    .or_default()
                    .push(path.clone()),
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
            _ if found.is_empty() => unique(&self.web_stems, web_tests::subject(path)),
            _ => None,
        };
        if let Some(p) = name.filter(|p| files.contains_key(p)) {
            found.insert(p);
        }
        found
    }
}

pub fn resolve(
    files: &mut Files,
    refs: &Graph,
    tests: &Graph,
    project: &str,
    modules: &Modules,
) -> Graph {
    let index = Index::build(files, project, modules);
    let graph = refs
        .iter()
        .map(|(path, imports)| (path.clone(), index.resolve(path, imports, files)))
        .collect();
    let mut indirect = web_tests::Candidates::default();
    for (test, imports) in tests {
        let matches = index.test_matches(test, imports, files);
        if Language::from_path(test).is_some_and(Language::web) {
            indirect.consider(test, &matches, &index.web_stems, files);
        }
        for target in matches {
            files.get_mut(&target).unwrap().tests.push(test.clone());
        }
    }
    indirect.attach(files, &graph);
    graph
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
}
