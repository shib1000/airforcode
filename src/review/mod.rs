//! Optional, read-only working tree review. This layer never mutates file scores.
mod api;
mod git;
pub mod guidance;
mod history;
pub mod repository;
pub mod resolution;
mod results;

use crate::{
    model::{File, Language},
    symbols::{Case, Facts},
    syntax::Parsers,
};
use anyhow::{Context, Result};
pub use git::visible;
use results::{Counts, Test, Tests};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub type Index = BTreeMap<String, Facts>;

pub struct Request<'a> {
    pub revision: &'a str,
    pub history: bool,
    pub results: Option<&'a Path>,
    pub prior: Option<&'a Value>,
    pub include: &'a dyn Fn(&str) -> bool,
    pub incomplete: bool,
    pub detailed: bool,
}

struct Candidate<'a> {
    path: &'a str,
    case: &'a Case,
    id: String,
}

#[derive(Default)]
struct Selection<'a> {
    calls: BTreeMap<&'a str, Vec<Candidate<'a>>>,
    sites: BTreeMap<&'a str, Vec<(&'a str, usize)>>,
    definitions: BTreeMap<&'a str, BTreeSet<&'a str>>,
    tests: Tests,
}

fn compatible(a: &str, b: &str) -> bool {
    let a = Language::from_path(a).unwrap();
    let b = Language::from_path(b).unwrap();
    a == b || (a.web() && b.web())
}

impl<'a> Selection<'a> {
    fn new(index: &'a Index) -> Self {
        let mut selection = Self::default();
        let mut used = index.keys().cloned().collect();
        for (path, facts) in index {
            for (name, line) in &facts.sites {
                selection.sites.entry(name).or_default().push((path, *line));
            }
            for function in &facts.functions {
                selection
                    .definitions
                    .entry(&function.name)
                    .or_default()
                    .insert(path);
            }
            let ids = results::case_ids(path, &facts.tests, &mut used);
            for (case, id) in facts.tests.iter().zip(ids) {
                for call in &case.calls {
                    selection.calls.entry(call).or_default().push(Candidate {
                        path,
                        case,
                        id: id.clone(),
                    });
                }
            }
        }
        selection
    }

    fn call_sites(&self, path: &str, name: &str, file: Option<&File>) -> Vec<Value> {
        let mut paths: BTreeSet<&str> = BTreeSet::from([path]);
        if let Some(file) = file {
            paths.extend(file.dependents.iter().map(String::as_str));
        }
        self.sites
            .get(name)
            .into_iter()
            .flatten()
            .filter(|(p, _)| paths.contains(p))
            .map(|(p, line)| json!({"path":p,"line":line}))
            .collect()
    }

    fn candidates(&self, path: &str, name: &str, file: Option<&File>) -> Vec<&Candidate<'a>> {
        let ambiguous = self
            .definitions
            .get(name)
            .is_some_and(|defs| defs.iter().any(|&p| p != path && compatible(path, p)));
        self.calls
            .get(name)
            .into_iter()
            .flatten()
            .filter(|candidate| {
                let linked = file.is_some_and(|f| f.tests.iter().any(|t| t == candidate.path));
                compatible(path, candidate.path) && (!ambiguous || linked)
            })
            .collect()
    }

    fn matching(&mut self, path: &str, name: &str, file: Option<&File>) -> Vec<String> {
        let mut ids = vec![];
        let matches: Vec<_> = self
            .candidates(path, name, file)
            .into_iter()
            .map(|c| (c.id.clone(), Test::pending(c.path, Some(c.case))))
            .collect();
        for (id, test) in matches {
            self.tests.entry(id.clone()).or_insert(test);
            ids.push(id);
        }
        ids
    }

    fn fallback(&mut self, path: &str) {
        self.tests
            .entry(path.into())
            .or_insert_with(|| Test::pending(path, None));
    }
}

fn kind(old: bool, new: bool) -> &'static str {
    if !old {
        "added"
    } else if !new {
        "removed"
    } else {
        "modified"
    }
}

fn changed_functions(
    path: &str,
    before: Option<&Facts>,
    now: Option<&Facts>,
    file: Option<&File>,
    selection: &mut Selection,
) -> Vec<Value> {
    let old = before.map(Facts::definitions).unwrap_or_default();
    let current = now.map(Facts::definitions).unwrap_or_default();
    let keys: BTreeSet<_> = old.keys().chain(current.keys()).collect();
    let mut changes = vec![];
    for key in keys {
        let (a, b) = (old.get(key), current.get(key));
        if a.zip(b).is_some_and(|(x, y)| x.digest == y.digest) {
            continue;
        }
        let f = b.or(a).unwrap();
        let tests = selection.matching(path, &f.name, file);
        changes.push(json!({"name":f.scope,"line":f.line,"endLine":f.end,
            "change":kind(a.is_some(),b.is_some()),"complexity":f.metrics.complexity,"maxDepth":f.metrics.depth,
            "score":f.metrics.score, "previousScore":a.map(|old|old.metrics.score),
            "callSites":selection.call_sites(path,&f.name,file),
            "tests":tests}));
    }
    changes.sort_by_key(|f| f["line"].as_u64());
    changes
}

fn surrounding_changed(before: Option<&Facts>, now: Option<&Facts>) -> bool {
    before
        .zip(now)
        .is_some_and(|(a, b)| a.surrounding_digest != b.surrounding_digest)
}

fn lacks_tests(functions: &[Value]) -> bool {
    functions.is_empty()
        || functions
            .iter()
            .any(|f| f["tests"].as_array().unwrap().is_empty())
}

struct Review<'a> {
    index: &'a Index,
    files: BTreeMap<&'a str, &'a File>,
    selection: Selection<'a>,
    changes: Vec<Value>,
    gaps: bool,
    detailed: bool,
}

fn whole_files<'a>(
    index: &Index,
    path: &'a str,
    changed_test: bool,
    file: Option<&'a File>,
) -> Vec<&'a str> {
    let mut fallback = vec![];
    if changed_test {
        fallback.push(path);
    } else if let Some(f) = file {
        fallback.extend(
            f.tests
                .iter()
                .chain(&f.indirect_tests)
                .filter(|p| index.contains_key(*p))
                .map(String::as_str),
        );
    }
    fallback
}
impl Review<'_> {
    fn add(&mut self, path: &str, before: Option<&Facts>, now: Option<&Facts>) {
        let file = self.files.get(path).copied();
        let test_only = now.or(before).unwrap().is_test;
        let functions = changed_functions(path, before, now, file, &mut self.selection);
        let outside = !test_only && surrounding_changed(before, now);
        let missing = outside || lacks_tests(&functions);
        let fallback = whole_files(
            self.index,
            path,
            test_only && now.is_some(),
            file.filter(|_| missing),
        );
        for id in &fallback {
            self.selection.fallback(id);
        }
        let gap = missing && fallback.is_empty();
        self.gaps |= gap;
        let mut change = json!({"path":path,"change":kind(before.is_some(),now.is_some()),
            "testFile":test_only,"priority":file.map(|f|f.priority),"score":file.map(|f|f.score),
            "importers":file.map(|f|&f.dependents),"functions":functions,"fileTests":fallback,
            "outsideFunctions":outside,"needsTest":gap});
        if !test_only && self.detailed {
            change["behaviorChanges"] = json!(guidance::analyze(before, now));
        }
        change["apiChanges"] = json!(api::compare(before, now));
        self.changes.push(change);
    }
}

fn compare(
    root: &Path,
    base: &str,
    include: &dyn Fn(&str) -> bool,
    review: &mut Review,
) -> Result<()> {
    let old = git::blobs(root, base, include)?;
    let mut reader = git::Reader::new(root)?;
    let mut parsers = Parsers::default();
    let paths: BTreeSet<_> = review.index.keys().chain(old.keys()).collect();
    for path in paths {
        let now = review.index.get(path);
        let Some(oid) = old.get(path) else {
            review.add(path, None, now);
            continue;
        };
        let lang = Language::from_path(path).unwrap();
        let source = reader
            .source(oid, lang)
            .with_context(|| format!("Cannot read base file {path}"))?;
        if now.is_some_and(|facts| facts.digest[..] == Sha256::digest(source.as_bytes())[..]) {
            continue;
        }
        let mut before = Facts::new(review.detailed);
        parsers
            .parse(path, lang, &source, Some(&mut before))
            .with_context(|| format!("Cannot parse base file {path}"))?;
        review.add(path, Some(&before), now);
    }
    Ok(())
}

fn fingerprint(base: &str, index: &Index, production_only: bool) -> String {
    let mut digest = Sha256::new();
    digest.update(base.as_bytes());
    for (path, facts) in index {
        if production_only && facts.is_test {
            continue;
        }
        digest.update(path.as_bytes());
        digest.update([0]);
        digest.update(facts.digest);
    }
    format!("{:x}", digest.finalize())
}

pub fn build(root: &Path, request: Request, index: &Index, files: &[File]) -> Result<Value> {
    let base = git::resolve(root, request.revision)?;
    let mut review = Review {
        index,
        files: files.iter().map(|f| (f.path.as_str(), f)).collect(),
        selection: Selection::new(index),
        changes: vec![],
        gaps: false,
        detailed: request.detailed,
    };
    compare(root, &base, request.include, &mut review)?;
    resolution::carry_forward(request.prior, index, &mut review.selection.tests)?;
    let snapshot = fingerprint(&base, index, false);
    let production_snapshot = fingerprint(&base, index, true);
    if let Some(path) = request.results {
        results::attach(path, &snapshot, &mut review.selection.tests)?;
    }
    let counts = Counts::of(&review.selection.tests);
    let status = counts.status(
        request.incomplete,
        review.gaps,
        review.changes.is_empty() && review.selection.tests.is_empty(),
    );
    let signals = if request.history {
        history::attach(root, &base, index, &mut review.changes)?
    } else {
        Value::Null
    };
    review.changes.sort_by_key(|item| {
        (
            crate::model::rank(item["priority"].as_str().unwrap_or("")),
            std::cmp::Reverse(item["history"]["correctionCommits"].as_u64().unwrap_or(0)),
            std::cmp::Reverse(item["history"]["commits"].as_u64().unwrap_or(0)),
            item["score"].as_u64(),
        )
    });
    Ok(
        json!({"base":base,"snapshot":snapshot,"productionSnapshot":production_snapshot,"status":status,"counts":counts,
        "historyCommits":signals["commits"],"correctionHistory":signals["hotspots"],"changes":review.changes,"tests":review.selection.tests}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_untested_function_leaves_a_gap() {
        assert!(lacks_tests(&[]));
        assert!(lacks_tests(&[
            json!({"tests":["one"]}),
            json!({"tests":[]})
        ]));
        assert!(!lacks_tests(&[json!({"tests":["one"]})]));
    }
}
