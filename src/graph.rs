//! Detect import cycles between files or Go packages, retaining the first offending line.
use crate::{links::dir, model::*};
use std::collections::{BTreeMap, BTreeSet};

// Iterative Kosaraju traversal, including long chains that exceed the call stack.
type Groups = BTreeMap<String, (usize, usize)>;
type Reverse<'a> = BTreeMap<&'a str, Vec<&'a str>>;

fn traversal<'a>(graph: &'a Graph, seen: &mut BTreeSet<&'a str>) -> (Vec<&'a str>, Reverse<'a>) {
    let mut reverse: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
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
    (order, reverse)
}

fn component<'a>(
    node: &'a str,
    reverse: &Reverse<'a>,
    remaining: &mut BTreeSet<&'a str>,
) -> Vec<&'a str> {
    let mut group = vec![node];
    let mut i = 0;
    while i < group.len() {
        for &next in reverse.get(group[i]).into_iter().flatten() {
            if remaining.remove(next) {
                group.push(next);
            }
        }
        i += 1;
    }
    group
}

fn cycles(graph: &Graph) -> Groups {
    let mut seen = BTreeSet::new();
    let (order, reverse) = traversal(graph, &mut seen);
    let mut result = BTreeMap::new();
    for (id, node) in order.into_iter().rev().enumerate() {
        if !seen.remove(node) {
            continue;
        }
        let group = component(node, &reverse, &mut seen);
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
fn record_cycle(file: &mut File, path: &str, edges: &Edges, groups: &Groups) {
    let Some(group) = groups.get(&unit(path)) else {
        return;
    };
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

pub fn connect(files: &mut Files, resolved: Graph) {
    let mut graph = Graph::new();
    for (path, edges) in &resolved {
        let entry = graph.entry(unit(path)).or_default();
        for (dest, &line) in edges {
            entry.insert(unit(dest), line);
            files.get_mut(dest).unwrap().dependents.push(path.clone());
        }
    }
    let groups = cycles(&graph);
    for (path, edges) in resolved {
        let file = files.get_mut(&path).unwrap();
        record_cycle(file, &path, &edges, &groups);
        file.imports = edges.into_keys().collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
