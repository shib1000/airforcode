//! Snapshot-local directed graph. Edges are static relationships, never coverage.
use super::{results, Index, Selection};
use crate::{
    model::File,
    symbols::{Facts, Function},
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
struct Network<'a> {
    nodes: Vec<Value>,
    edges: BTreeSet<(usize, usize, &'static str, usize)>,
    files: BTreeMap<&'a str, usize>,
    definitions: BTreeMap<&'a str, Vec<(usize, &'a Function)>>,
    cases: BTreeMap<String, usize>,
}

impl<'a> Network<'a> {
    fn node(&mut self, kind: &str, path: &str, name: &str, line: usize) -> usize {
        let id = self.nodes.len();
        self.nodes
            .push(json!({"id":id,"kind":kind,"name":name,"line":line,"path":path}));
        id
    }

    fn add(&mut self, path: &'a str, facts: &'a Facts, used: &mut BTreeSet<String>) {
        let file = self.node("file", path, path, 1);
        self.files.insert(path, file);
        let mut scopes = vec![];
        for c in &facts.containers {
            let id = self.node("type", path, &c.name, c.line);
            self.edges.insert((file, id, "defines", c.line));
            scopes.push((c.line, c.end, id, c.name.as_str()));
        }
        for f in &facts.functions {
            let parent = scopes
                .iter()
                .filter(|(_, _, _, owner)| {
                    f.scope
                        .strip_prefix(owner)
                        .is_some_and(|s| s.starts_with('.'))
                })
                .min_by_key(|(start, end, _, _)| (*start > f.line || *end < f.end, end - start))
                .map_or(file, |(_, _, id, _)| *id);
            let id = self.node("function", path, &f.scope, f.line);
            self.edges.insert((parent, id, "defines", f.line));
            self.definitions.entry(path).or_default().push((id, f));
        }
        for (c, key) in facts
            .tests
            .iter()
            .zip(results::case_ids(path, &facts.tests, used))
        {
            let id = self.node("test", path, &key, c.line);
            self.edges.insert((file, id, "defines", c.line));
            self.cases.insert(key, id);
        }
    }

    fn caller(&self, path: &str, line: usize) -> usize {
        self.definitions
            .get(path)
            .into_iter()
            .flatten()
            .filter(|(_, f)| f.line <= line && line <= f.end)
            .min_by_key(|(_, f)| f.end - f.line)
            .map_or(self.files[path], |(id, _)| *id)
    }

    fn connect(&mut self, file: &File, sel: &Selection) {
        let path = file.path.as_str();
        for dest in &file.imports {
            self.edges
                .insert((self.files[path], self.files[dest.as_str()], "imports", 0));
        }
        for &(id, f) in self.definitions.get(path).into_iter().flatten() {
            for site in sel.call_sites(path, &f.name, Some(file)) {
                let n = site["line"].as_u64().unwrap() as usize;
                let from = self.caller(site["path"].as_str().unwrap(), n);
                self.edges.insert((from, id, "mayCall", n));
            }
            for test in sel.candidates(path, &f.name, Some(file)) {
                self.edges
                    .insert((self.cases[&test.id], id, "mayTest", test.case.line));
            }
        }
    }

    fn export(&self) -> Value {
        let edges:Vec<_>=self.edges.iter().map(|(from,to,kind,line)|
            json!({"from":from,"to":to,"kind":kind,"line":(*line!=0).then_some(line)})).collect();
        json!({"nodes":self.nodes,"edges":edges})
    }
}

fn style(name: &str) -> &'static str {
    if name.trim_matches('_').contains('_') {
        "snake_case"
    } else if name.starts_with(char::is_uppercase) {
        "PascalCase"
    } else if name.chars().any(char::is_uppercase) {
        "camelCase"
    } else {
        "singleWord"
    }
}

fn conventions(files: &[File], index: &Index) -> Value {
    let mut languages = BTreeMap::new();
    for file in files {
        let names = languages.entry(file.language).or_insert_with(BTreeMap::new);
        for f in &index[&file.path].functions {
            let name = f.name.trim_start_matches('.');
            let count = names.entry(style(name)).or_insert(0);
            *count += 1;
        }
    }
    json!(languages)
}

// A common method name can attract unrelated calls from many types. Keep the
// possible edges in the graph but never recommend an ambiguous helper.
fn unique_functions(graph: &Network) -> BTreeSet<usize> {
    let mut names = BTreeMap::new();
    for (path, functions) in &graph.definitions {
        let lang = crate::model::Language::from_path(path).unwrap();
        let family = if lang.web() {
            crate::model::Language::JavaScript
        } else {
            lang
        };
        for (id, f) in functions {
            names
                .entry((family, &f.name))
                .and_modify(|v| *v = None)
                .or_insert(Some(*id));
        }
    }
    names.into_values().flatten().collect()
}

fn patterns(graph: &Network, files: &[File], index: &Index) -> Value {
    let unique = unique_functions(graph);
    let mut callers = BTreeMap::new();
    for &(from, to, kind, _) in &graph.edges {
        if kind == "mayCall" && from != to {
            callers.entry(to).or_insert_with(BTreeSet::new).insert(from);
        }
    }
    let mut reused: Vec<_> = callers
        .into_iter()
        .filter(|(id, set)| set.len() > 1 && unique.contains(id))
        .collect();
    reused.sort_by_key(|(_, set)| std::cmp::Reverse(set.len()));
    let helpers: Vec<_> = reused
        .iter()
        .map(|(id, peers)| {
            let mut item = graph.nodes[*id].clone();
            item["callerCount"] = json!(peers.len());
            item["examples"] = json!(peers
                .iter()
                .take(3)
                .map(|id| &graph.nodes[*id])
                .collect::<Vec<_>>());
            item
        })
        .collect();
    json!({"naming":conventions(files,index),"sharedFunctions":helpers})
}

pub fn build(index: &Index, files: &[File], graph: bool, examples: bool) -> Value {
    let mut net = Network::default();
    let mut used = index.keys().cloned().collect();
    for (path, facts) in index {
        net.add(path, facts, &mut used);
    }
    let selection = Selection::new(index);
    for file in files {
        net.connect(file, &selection);
    }
    let mut out = json!({"kind":"static"});
    if graph {
        out["graph"] = net.export();
    }
    if examples {
        out["patterns"] = patterns(&net, files, index);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_use_internal_word_boundaries() {
        assert_eq!(style("_make_item"), "snake_case");
        assert_eq!(style("buildOrder"), "camelCase");
        assert_eq!(style("GetItem"), "PascalCase");
    }
}
