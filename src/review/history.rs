//! Subject words are historical signals, never evidence that a defect occurred.
use super::{git, Index};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Default)]
struct Commit {
    id: String,
    signal: Option<&'static str>,
    paths: BTreeSet<String>,
}

fn classify(subject: &str) -> Option<&'static str> {
    let lower = subject.to_lowercase();
    let words: BTreeSet<_> = lower.split(|c: char| !c.is_alphanumeric()).collect();
    let categories = [
        ("revert", &["revert", "reverts", "rollback"][..]),
        ("regression", &["regression", "regressions", "regressed"]),
        ("crash", &["crash", "panic", "crashes", "panics"]),
        (
            "fix",
            &["fix", "fixes", "fixed", "bug", "bugs", "bugfix", "hotfix"],
        ),
    ];
    categories
        .into_iter()
        .find(|(_, terms)| terms.iter().any(|w| words.contains(w)))
        .map(|(name, _)| name)
}

fn commits(root: &Path, base: &str) -> Result<Vec<Commit>> {
    let bytes = git::history(root, base)?;
    let mut fields = std::str::from_utf8(&bytes)?.split_terminator('\0');
    let mut commits = Vec::<Commit>::new();
    while let Some(entry) = fields.next() {
        if entry.is_empty() {
            let hash = fields.next().context("Missing commit ID")?;
            ensure!(
                matches!(hash.len(), 40 | 64) && hash.bytes().all(|b| b.is_ascii_hexdigit()),
                "Invalid commit ID"
            );
            let subject = fields.next().context("Missing subject")?;
            commits.push(Commit {
                id: hash.into(),
                signal: classify(subject),
                paths: BTreeSet::new(),
            });
        } else {
            let commit = commits.last_mut().context("Missing history header")?;
            let path = if commit.paths.is_empty() {
                entry.strip_prefix('\n').unwrap_or(entry)
            } else {
                entry
            };
            commit.paths.insert(path.into());
        }
    }
    Ok(commits)
}

fn recent(path: &str, history: &[Commit], index: &Index) -> Value {
    let mut peers = BTreeMap::new();
    let mut signals = BTreeMap::new();
    let mut examples = vec![];
    let mut count = 0;
    for commit in history.iter().filter(|c| c.paths.contains(path)) {
        count += 1;
        if let Some(topic) = commit.signal {
            *signals.entry(topic).or_insert(0) += 1;
            examples.push(json!({"commit":commit.id,"signal":topic}));
        }
        for other in commit
            .paths
            .iter()
            .filter(|p| p.as_str() != path && index.contains_key(*p))
        {
            *peers.entry(other).or_insert(0) += 1;
        }
    }
    let mut peers: Vec<_> = peers.into_iter().collect();
    peers.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let cochanges: Vec<_> = peers
        .iter()
        .take(5)
        .map(|(p, n)| json!({"path":p,"commits":n}))
        .collect();
    json!({"commits":count,"cochanges":cochanges,"correctionCommits":examples.len(),
        "signals":signals,"examples":examples.iter().take(5).collect::<Vec<_>>()})
}

pub(super) fn attach(
    root: &Path,
    base: &str,
    index: &Index,
    changes: &mut [Value],
) -> Result<Value> {
    let history = commits(root, base)?;
    for item in changes {
        item["history"] = recent(item["path"].as_str().unwrap(), &history, index);
    }
    let mut by_path = BTreeMap::new();
    for commit in history.iter().filter(|c| c.signal.is_some()) {
        for path in commit.paths.iter().filter(|p| index.contains_key(*p)) {
            *by_path.entry(path).or_insert(0) += 1;
        }
    }
    let mut sorted: Vec<_> = by_path.into_iter().collect();
    sorted.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let hotspots: Vec<_> = sorted
        .iter()
        .take(20)
        .map(|(p, _)| json!({"path":p,"history":recent(p,&history,index)}))
        .collect();
    Ok(json!({"commits":history.len(),"hotspots":hotspots}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cochanges_are_counted_only_when_the_changed_path_was_present() {
        let files: Index = ["a", "b", "c"]
            .into_iter()
            .map(|p| (p.into(), Default::default()))
            .collect();
        let history = ["abx", "bc", "abc"].map(|s| Commit {
            paths: s.chars().map(|c| c.to_string()).collect(),
            ..Default::default()
        });
        let result = recent("a", &history, &files);
        assert_eq!(result["commits"], 2);
        assert_eq!(
            result["cochanges"],
            json!([{"path":"b","commits":2},{"path":"c","commits":1}])
        );
    }
    #[test]
    fn subject_terms_are_whole_words() {
        assert_eq!(classify("prefix fixtures"), None);
        assert_eq!(classify("fix(parser): regression"), Some("regression"));
    }
}
