//! Keep tests through a public entry point separate from scored test evidence.
use super::{stem, unique, Files, Graph, Groups, Language};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn subject(test: &str) -> &str {
    let name = stem(test);
    name.strip_suffix(".spec")
        .or_else(|| name.strip_suffix(".test"))
        .unwrap_or(name)
}

#[derive(Default)]
pub(super) struct Candidates<'a> {
    by_entry: BTreeMap<String, Vec<(String, &'a str)>>,
}

impl<'a> Candidates<'a> {
    pub fn consider(
        &mut self,
        test: &'a str,
        direct: &BTreeSet<String>,
        names: &Groups,
        files: &Files,
    ) {
        let Some(target) = unique(names, subject(test)) else {
            return;
        };
        if direct.contains(&target) || files[&target].functions == 0 {
            return;
        }
        for entry in direct.iter().filter(|path| stem(path) == "index") {
            self.by_entry
                .entry(entry.clone())
                .or_default()
                .push((target.clone(), test));
        }
    }

    pub fn attach(self, files: &mut Files, graph: &Graph) {
        // Walk once per relevant entry point, even for a large suite using one barrel.
        for (entry, candidates) in self.by_entry {
            let reachable = imports_from(&entry, graph);
            for (target, test) in candidates {
                if reachable.contains(target.as_str()) {
                    files
                        .get_mut(&target)
                        .unwrap()
                        .indirect_tests
                        .push(test.into());
                }
            }
        }
        order_tests(files);
    }
}

fn order_tests(files: &mut Files) {
    for (path, file) in files {
        if Language::from_path(path).is_some_and(Language::web) {
            let name = stem(path);
            file.tests.sort_by_key(|test| subject(test) != name);
            file.indirect_tests.sort();
            file.indirect_tests.dedup();
        }
    }
}

fn imports_from<'a>(entry: &'a str, graph: &'a Graph) -> BTreeSet<&'a str> {
    let mut seen = BTreeSet::new();
    let mut pending = vec![entry];
    while let Some(path) = pending.pop() {
        if seen.insert(path) {
            pending.extend(graph[path].keys().map(String::as_str));
        }
    }
    seen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indirect_candidates_follow_only_reachable_paths_even_in_cycles() {
        let graph = Graph::from([
            ("index.js".into(), BTreeMap::from([("api.js".into(), 1)])),
            ("api.js".into(), BTreeMap::from([("index.js".into(), 1)])),
            ("other.js".into(), BTreeMap::new()),
        ]);
        assert_eq!(
            imports_from("index.js", &graph),
            BTreeSet::from(["index.js", "api.js"])
        );
    }
}
