//! Verification is supplied by a runner. A static match never counts as a pass.
use crate::symbols::Case;
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Serialize)]
pub struct Test {
    path: String,
    line: Option<usize>,
    name: Option<String>,
    status: Option<Outcome>,
    previous: Option<Outcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    failure: Option<Failure>,
}

impl Test {
    pub fn pending(path: &str, case: Option<&Case>) -> Self {
        Self {
            path: path.into(),
            line: case.map(|c| c.line),
            name: case.map(|c| c.name.clone()),
            status: None,
            previous: None,
            failure: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Outcome {
    Passed,
    Failed,
    Skipped,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    snapshot: String,
    tests: Vec<Observation>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    id: String,
    status: Outcome,
    previous: Option<Outcome>,
    failure: Option<Failure>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Failure {
    #[serde(skip_serializing_if = "Option::is_none")]
    line: Option<std::num::NonZeroUsize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    assertion: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expected: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    actual: Option<String>,
}

impl Failure {
    fn validate(&self, status: Outcome) -> Result<()> {
        ensure!(
            status == Outcome::Failed,
            "Failure details require a failed outcome"
        );
        let fields = [&self.assertion, &self.expected, &self.actual];
        ensure!(fields.iter().any(|s| s.is_some()), "Supply failure details");
        ensure!(
            fields.into_iter().flatten().all(|s| s.len() <= 4096),
            "Limit each failure field to 4096 bytes"
        );
        Ok(())
    }
}

pub type Tests = BTreeMap<String, Test>;

// Reserve file paths first. A literal test title can itself contain the
// suffix generated for a duplicate, so check the final ID for collisions.
pub fn case_ids(path: &str, cases: &[Case], used: &mut BTreeSet<String>) -> Vec<String> {
    let mut names = BTreeMap::new();
    for case in cases {
        *names.entry(&case.name).or_insert(0) += 1;
    }
    let mut ids = Vec::with_capacity(cases.len());
    for (position, case) in cases.iter().enumerate() {
        let mut id = format!("{path}::{}", case.name);
        if names[&case.name] > 1 {
            id.push_str(&format!("@{}-{}", case.line, position + 1));
        }
        while !used.insert(id.clone()) {
            id.push('@');
        }
        ids.push(id);
    }
    ids
}

pub fn attach(path: &Path, snapshot: &str, tests: &mut Tests) -> Result<()> {
    let run: Run = serde_json::from_str(&crate::discovery::read(path, false)?)
        .context("Invalid test results JSON")?;
    ensure!(
        run.snapshot == snapshot,
        "Test results are for a different review snapshot"
    );
    for r in run.tests {
        let test = tests
            .get_mut(&r.id)
            .context("Test result does not match any suggested test ID")?;
        ensure!(test.status.is_none(), "Duplicate test result ID");
        if let Some(failure) = &r.failure {
            failure.validate(r.status)?;
        }
        test.failure = r.failure;
        test.status = Some(r.status);
        test.previous = r.previous;
    }
    Ok(())
}

#[derive(Default, Serialize)]
pub struct Counts {
    pub passed: usize,
    pub failed: usize,
    pub skipped: usize,
    pub pending: usize,
    pub regressions: Vec<String>,
}
impl Counts {
    pub fn of(tests: &Tests) -> Self {
        let mut counts = Self::default();
        for (id, test) in tests {
            match test.status {
                Some(Outcome::Passed) => counts.passed += 1,
                Some(Outcome::Failed) => {
                    counts.failed += 1;
                    if test.previous == Some(Outcome::Passed) {
                        counts.regressions.push(id.clone());
                    }
                }
                Some(Outcome::Skipped) => counts.skipped += 1,
                None => counts.pending += 1,
            }
        }
        counts
    }

    pub fn status(&self, incomplete: bool, gaps: bool, empty: bool) -> &'static str {
        if incomplete {
            "incomplete"
        } else if self.failed > 0 {
            "failed"
        } else if gaps {
            "missing"
        } else if self.pending + self.skipped > 0 {
            "pending"
        } else if empty {
            "unchanged"
        } else {
            "passed"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_ids_never_merge_with_literal_titles() {
        let cases = ["one", "one", "one@1-1"].map(|name| Case {
            name: name.into(),
            line: 1,
            calls: BTreeSet::new(),
            assertions: vec![],
        });
        let mut used = BTreeSet::from(["a.js::one@1-2".into()]);
        let ids = case_ids("a.js", &cases, &mut used);
        assert_eq!(ids, ["a.js::one@1-1", "a.js::one@1-2@", "a.js::one@1-1@"]);
    }

    #[test]
    fn only_a_previous_pass_can_establish_a_regression() {
        let mut tests = Tests::new();
        for (id, previous) in [
            ("first", None),
            ("again", Some(Outcome::Failed)),
            ("lost", Some(Outcome::Passed)),
        ] {
            tests.insert(
                id.into(),
                Test {
                    path: "spec.js".into(),
                    name: Some(id.into()),
                    line: None,
                    status: Some(Outcome::Failed),
                    previous,
                    failure: None,
                },
            );
        }
        let counts = Counts::of(&tests);
        assert_eq!(counts.failed, 3);
        assert_eq!(counts.regressions, ["lost"]);
        assert_eq!(counts.status(false, true, false), "failed");
        assert_eq!(counts.status(true, false, false), "incomplete");
    }
}
