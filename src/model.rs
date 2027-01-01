use anyhow::{anyhow, ensure, Context, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::{collections::BTreeMap, sync::LazyLock};

pub static POLICY: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("rubric.json")).expect("valid embedded policy")
});

pub fn readiness_policy() -> &'static Value {
    &POLICY["readiness"]
}
pub fn readiness_limit(key: &str) -> usize {
    readiness_policy()[key].as_u64().unwrap() as usize
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    clap::ValueEnum,
    Serialize,
    serde::Deserialize,
)]
#[value(rename_all = "lower")]
pub enum Language {
    Python,
    JavaScript,
    TypeScript,
    Go,
    Rust,
}
impl Language {
    pub fn from_path(path: &str) -> Option<Self> {
        let ext = path.rsplit_once('.')?.1.to_ascii_lowercase();
        Some(match ext.as_str() {
            "py" => Self::Python,
            "js" | "jsx" | "mjs" | "cjs" => Self::JavaScript,
            "ts" | "tsx" | "mts" | "cts" => Self::TypeScript,
            "go" => Self::Go,
            "rs" => Self::Rust,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Python => "Python",
            Self::JavaScript => "JavaScript",
            Self::TypeScript => "TypeScript",
            Self::Go => "Go",
            Self::Rust => "Rust",
        }
    }
    pub fn web(self) -> bool {
        matches!(self, Self::JavaScript | Self::TypeScript)
    }
}
#[derive(Default, Debug, Serialize)]
pub struct File {
    pub path: String,
    pub language: &'static str,
    pub sloc: usize,
    pub functions: usize,
    pub annotated: usize,
    pub effects: Vec<Value>,
    pub checks: Vec<Value>,
    pub imports: Vec<String>,
    pub dependents: Vec<String>,
    pub tests: Vec<String>,
    #[serde(rename = "indirectTests", skip_serializing_if = "Vec::is_empty")]
    pub indirect_tests: Vec<String>,
    pub coverage: Option<Counts>,
    pub findings: Vec<Value>,
    pub score: u64,
    pub priority: &'static str,
    pub reasons: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<Value>,
}

#[derive(Debug, Serialize, Clone, Copy)]
pub struct Counts {
    pub total: u64,
    pub covered: u64,
}

pub type Files = BTreeMap<String, File>;
pub type Edges = BTreeMap<String, usize>;
pub type Graph = BTreeMap<String, Edges>;

pub struct Body {
    pub hash: [u8; 32],
    pub scope: String,
    pub line: usize,
    pub size: usize,
}
#[derive(Default)]
pub struct Parsed {
    pub file: File,
    pub refs: Edges,
    pub bodies: Vec<Body>,
    pub is_test: bool,
    pub has_tests: bool,
}

impl File {
    pub fn record(
        &mut self,
        rule: &str,
        value: usize,
        line: usize,
        scope: &str,
        peer: Option<&str>,
    ) {
        let def = &POLICY["rubric"]["rules"][rule];
        let overrides = &POLICY["languageLimits"][self.language][rule];
        let threshold = overrides[0]
            .as_u64()
            .unwrap_or_else(|| def["threshold"].as_u64().unwrap());
        if (value as u64) < threshold {
            return;
        }
        let severe = overrides[1]
            .as_u64()
            .unwrap_or_else(|| def["severe"].as_u64().unwrap());
        let points = &def[if value as u64 >= severe {
            "severe_points"
        } else {
            "points"
        }];
        let mut finding = json!({"rule":rule,"value":value,"line":line,"scope":scope,"points":points,"threshold":threshold,"peer":peer});
        if rule == "parameters" && self.language != "Python" {
            finding["action"] = json!(if matches!(self.language, "Go" | "Rust") {
                "Check call sites and defaults before grouping inputs into a struct."
            } else {
                "Check all callers and default values before grouping inputs into an options object."
            });
        }
        self.findings.push(finding);
    }
    pub fn supported(&self) -> bool {
        self.coverage.map_or(!self.tests.is_empty(), |c| {
            c.total > 0
                && (c.covered as u128) * 100
                    >= (c.total as u128) * POLICY["rubric"]["coverageMin"].as_u64().unwrap() as u128
        })
    }
    pub fn assess(&mut self) {
        self.findings.sort_by(|a, b| {
            b["points"]
                .as_u64()
                .cmp(&a["points"].as_u64())
                .then(a["line"].as_u64().cmp(&b["line"].as_u64()))
                .then(a["rule"].as_str().cmp(&b["rule"].as_str()))
        });
        self.score = structure_score(&self.findings);
        self.review_reasons();
        self.priority = if self.score < POLICY["rubric"]["highBelow"].as_u64().unwrap() {
            "High"
        } else if self.reasons.is_empty() {
            "Routine"
        } else {
            "Guided"
        };
    }
    fn missing_test_reason(&self) -> &'static str {
        match self.coverage {
            Some(_) => "Low or missing statement coverage",
            None if !self.indirect_tests.is_empty() => "Only indirect test candidates found",
            None => "No linked test found",
        }
    }
    fn review_reasons(&mut self) {
        let routine = POLICY["rubric"]["routineFrom"].as_u64().unwrap();
        if self.score < routine {
            self.reasons
                .push(format!("Structural score below {routine}"));
        }
        if !self.supported() {
            self.reasons.push(self.missing_test_reason().into());
        }
        if !self.effects.is_empty() {
            self.reasons.push("Possible external effects".into())
        }
        for c in &self.checks {
            let title = c["title"].as_str().unwrap().to_string();
            if !self.reasons.contains(&title) {
                self.reasons.push(title)
            }
        }
        if self.findings.iter().any(|f| f["rule"] == "cycle") {
            self.reasons.push("Import cycle".into())
        }
    }
}

pub fn structure_score(findings: &[Value]) -> u64 {
    100u64.saturating_sub(findings.iter().map(|f| f["points"].as_u64().unwrap()).sum())
}

pub fn rank(priority: &str) -> usize {
    match priority {
        "High" => 0,
        "Guided" => 1,
        "Routine" => 2,
        _ => 3,
    }
}

pub fn summary<'a>(files: impl Iterator<Item = &'a File>) -> Value {
    let (mut n, mut score, mut sloc, mut checks, mut findings, mut supported) =
        (0usize, 0u64, 0usize, 0usize, 0usize, 0usize);
    let mut counts = [0usize; 3];
    for f in files {
        n += 1;
        score += f.score;
        sloc += f.sloc;
        checks += f.checks.len();
        findings += f.findings.len();
        supported += usize::from(f.supported());
        counts[rank(f.priority)] += 1;
    }
    let avg = (n != 0).then(|| (score as f64 * 10. / n as f64).round_ties_even() / 10.);
    json!({"score":avg,"sloc":sloc,"files":n,"checks":checks,"findings":findings,"supported":supported,
        "counts":{"High":counts[0],"Guided":counts[1],"Routine":counts[2]}})
}

pub fn assess_files(entries: Files) -> (Vec<File>, BTreeMap<&'static str, Value>) {
    let mut files: Vec<_> = entries.into_values().collect();
    for f in &mut files {
        f.assess()
    }
    // Stable sort keeps the BTreeMap's path order for remaining ties.
    files.sort_by_key(|f| {
        (
            rank(f.priority),
            f.score,
            std::cmp::Reverse(f.dependents.len()),
        )
    });
    let mut languages = BTreeMap::new();
    for f in &files {
        languages
            .entry(f.language)
            .or_insert_with(|| summary(files.iter().filter(|x| x.language == f.language)));
    }
    (files, languages)
}

pub fn compare(files: &mut [File], base: &Value) -> Result<Value> {
    ensure!(
        base["schema"] == 1
            && base["rubric"] == POLICY["rubric"]
            && base["languageLimits"] == POLICY["languageLimits"],
        "Baseline has incompatible scoring rules"
    );
    let mut old = baseline_files(base)?;
    let mut regressions = vec![];
    let mut matched = 0;
    for file in files.iter_mut() {
        let worse = if let Some((priority, score)) = old.remove(file.path.as_str()) {
            matched += 1;
            let delta = file.score as i64 - score;
            file.change = Some(json!({"new":false,"delta":delta,"previous":priority}));
            delta < 0 || rank(file.priority) < rank(priority)
        } else {
            file.change = Some(json!({"new":true}));
            file.priority == "High"
        };
        if worse {
            regressions.push(file.path.clone())
        }
    }
    ensure!(matched > 0, "No shared paths with baseline");
    Ok(
        json!({"matched":matched,"regressions":regressions,"removed":old.keys().collect::<Vec<_>>(),"added":files.len()-matched}),
    )
}

fn baseline_files(base: &Value) -> Result<BTreeMap<&str, (&str, i64)>> {
    let mut old = BTreeMap::new();
    for f in base["files"].as_array().context("Invalid baseline files")? {
        let path = f["path"].as_str().context("Invalid baseline path")?;
        let priority = f["priority"].as_str().context("Invalid priority")?;
        let score = f["score"].as_i64().context("Invalid score")?;
        if !(0..=100).contains(&score)
            || rank(priority) > 2
            || old.insert(path, (priority, score)).is_some()
        {
            return Err(anyhow!("Invalid baseline entry {path}"));
        }
    }
    Ok(old)
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn measured_coverage_takes_precedence_over_test_links() {
        let mut f = File {
            tests: vec!["test_cart.py".into()],
            ..File::default()
        };
        assert!(f.supported());
        f.coverage = Some(Counts {
            total: 5,
            covered: 0,
        });
        assert!(!f.supported());
        f.assess();
        assert_eq!(f.score, 100);
        assert_eq!(f.priority, "Guided");
        assert_eq!(f.reasons, ["Low or missing statement coverage"]);
    }

    #[test]
    fn baseline_must_have_unique_paths() {
        let row = json!({"path":"cart.py","score":85,"priority":"Guided"});
        let base = json!({"schema":1,"rubric":POLICY["rubric"],
                          "languageLimits":POLICY["languageLimits"],"files":[row,row]});
        let mut files = [File {
            path: "cart.py".into(),
            ..File::default()
        }];
        let err = compare(&mut files, &base).unwrap_err();
        assert!(err.to_string().contains("Invalid baseline entry cart.py"));
        assert!(files[0].change.is_none());
    }
}
