//! Repository readiness is additive metadata, independent of structural baselines.
use crate::model::{File, POLICY};
use regex::{Regex, RegexBuilder};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::LazyLock,
};

type Hits = BTreeSet<String>;
static PATTERNS: LazyLock<BTreeMap<String, Regex>> = LazyLock::new(|| {
    policy()["patterns"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(key, pattern)| {
            let re = RegexBuilder::new(pattern.as_str().unwrap())
                .case_insensitive(true)
                .build()
                .unwrap();
            (key.clone(), re)
        })
        .collect()
});

fn policy() -> &'static Value {
    &POLICY["readiness"]
}
fn limit(key: &str) -> usize {
    policy()[key].as_u64().unwrap() as usize
}

fn matches_in(text: &str) -> Hits {
    let mut found: Hits = PATTERNS
        .iter()
        .filter(|(_, re)| re.is_match(text))
        .map(|(key, _)| key.clone())
        .collect();
    if text
        .split_whitespace()
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .take(limit("minGuideWords"))
        .count()
        == limit("minGuideWords")
    {
        found.insert("words".into());
    }
    found
}

fn contributor_section(text: &str) -> Option<&str> {
    let start = PATTERNS["contribute"].find(text)?.start();
    let section = &text[start..];
    let depth = section
        .trim_start()
        .chars()
        .take_while(|c| *c == '#')
        .count();
    let mut end = 0;
    for line in section.split_inclusive('\n') {
        let n = line.trim_start().chars().take_while(|c| *c == '#').count();
        if end > 0 && n > 0 && n <= depth {
            break;
        }
        end += line.len();
    }
    Some(&section[..end])
}

pub fn is_agent(path: &str) -> bool {
    path == ".github/copilot-instructions.md"
        || matches!(path.rsplit('/').next(), Some("agents.md" | "claude.md"))
}
fn is_readme(path: &str) -> bool {
    matches!(
        path,
        "readme.md" | "readme.rst" | "readme" | ".github/readme.md"
    )
}
fn is_contributor(path: &str) -> bool {
    matches!(
        path,
        "contributing.md" | "contributing.rst" | "contributing" | ".github/contributing.md"
    )
}
pub fn is_guide(path: &str) -> bool {
    is_readme(path) || is_contributor(path)
}

#[derive(Default)]
pub struct Guides {
    docs: Hits,
    contributors: Hits,
    agents: BTreeMap<String, Hits>,
    count: usize,
    unreadable: Option<String>,
}

impl Guides {
    // Read only paths already selected by discovery. Never save text or run commands.
    pub fn inspect(
        &mut self,
        path: &Path,
        name: &str,
        read: impl FnOnce(&Path) -> anyhow::Result<String>,
    ) {
        let lower = name.to_ascii_lowercase();
        if !is_guide(&lower) && !is_agent(&lower) {
            return;
        }
        self.count += 1;
        if self.count > limit("maxGuides") || self.unreadable.is_some() {
            return;
        }
        let Ok(text) = read(path) else {
            self.unreadable = Some(name.into());
            return;
        };
        let hits = matches_in(&text);
        if is_agent(&lower) {
            let scope = if lower == ".github/copilot-instructions.md" {
                ""
            } else {
                crate::links::dir(name)
            };
            self.agents.entry(scope.into()).or_default().extend(hits);
        } else if is_readme(&lower) {
            self.docs.extend(hits);
            if let Some(section) = contributor_section(&text) {
                self.contributors.extend(matches_in(section));
            }
        } else {
            self.contributors.extend(hits);
        }
    }

    fn covers(&self, file: &File, key: &str) -> bool {
        let mut dir = crate::links::dir(&file.path);
        loop {
            if self.agents.get(dir).is_some_and(|hits| hits.contains(key)) {
                return true;
            }
            if dir.is_empty() {
                return false;
            }
            dir = crate::links::dir(dir);
        }
    }

    fn guide_score(&self, id: &str, files: &[File]) -> Measurement {
        let criteria = policy()["docChecks"][id].as_object().unwrap();
        let mut evidence = vec![];
        let mut total = 0;
        for (key, label) in criteria {
            let label = label.as_str().unwrap();
            if id == "instructions" {
                let n = files.iter().filter(|f| self.covers(f, key)).count();
                total += n;
                evidence.push(format!("{label} · {n}/{} files in scope", files.len()));
            } else {
                let hits = if id == "documentation" {
                    &self.docs
                } else {
                    &self.contributors
                };
                let found = hits.contains(key);
                total += usize::from(found);
                evidence.push(check_line(label, found));
            }
        }
        let units = if id == "instructions" { files.len() } else { 1 };
        Measurement::ratio(total, criteria.len() * units, evidence)
    }
}

fn check_line(label: &str, found: bool) -> String {
    format!("{} · {label}", if found { "Found" } else { "Missing" })
}

// Keep tenths of a point as integers so the visible values reproduce both totals.
struct Measurement {
    tenths: usize,
    evidence: Vec<String>,
}
impl Measurement {
    fn ratio(matched: usize, possible: usize, evidence: Vec<String>) -> Self {
        Self {
            tenths: (matched * 1000 + possible / 2) / possible,
            evidence,
        }
    }
}

fn setup(paths: &[String], signals: &[Value]) -> Measurement {
    let mut checks = Vec::new();
    for s in signals.iter().take(2) {
        let first = s["paths"][0].as_str();
        checks.push((s["label"].as_str().unwrap(), first));
    }
    let names: BTreeMap<_, _> = paths
        .iter()
        .map(|p| {
            (
                p.rsplit('/').next().unwrap().to_ascii_lowercase(),
                p.as_str(),
            )
        })
        .collect();
    for (label, candidates) in policy()["setupFiles"].as_object().unwrap() {
        let found = candidates
            .as_array()
            .unwrap()
            .iter()
            .find_map(|n| names.get(n.as_str().unwrap()).copied());
        checks.push((label, found));
    }
    let matched = checks.iter().filter(|(_, found)| found.is_some()).count();
    let evidence = checks
        .iter()
        .map(|(label, found)| match found {
            Some(path) => format!("{label} · {path}"),
            None => check_line(label, false),
        })
        .collect();
    Measurement::ratio(matched, checks.len(), evidence)
}

fn context(files: &[File]) -> Measurement {
    let lines = limit("maxLines");
    let imports = limit("maxImports");
    let n = files.len();
    let small = files.iter().filter(|f| f.sloc <= lines).count();
    let local = files.iter().filter(|f| f.imports.len() <= imports).count();
    Measurement::ratio(
        small + local,
        2 * n,
        vec![
            format!("{small}/{n} files have at most {lines} source lines"),
            format!("{local}/{n} files have at most {imports} direct local imports"),
        ],
    )
}

fn tests(files: &[File]) -> Measurement {
    let n = files.len();
    let supplied = files.iter().filter(|f| f.coverage.is_some()).count();
    let covered = files
        .iter()
        .filter(|f| f.coverage.is_some() && f.supported())
        .count();
    let linked = files
        .iter()
        .filter(|f| f.coverage.is_none() && f.supported())
        .count();
    let minimum = &POLICY["rubric"]["coverageMin"];
    let mut evidence = Vec::new();
    if supplied < n {
        evidence.push(format!(
            "{linked} of {} files without coverage have a candidate test link",
            n - supplied
        ));
    }
    if supplied > 0 {
        evidence.push(format!(
            "{covered} of {supplied} files with coverage meet the {minimum}% statement threshold"
        ));
    } else {
        evidence.push("No statement coverage was supplied.".into());
    }
    evidence.push("This measures static test evidence. Tests were not run.".into());
    Measurement::ratio(covered + linked, n, evidence)
}

fn profile(audience: &str, values: &BTreeMap<&str, Measurement>) -> Value {
    let mut total = 0;
    let mut dimensions = vec![];
    for (id, rule) in policy()["dimensions"].as_object().unwrap() {
        let weight = rule[audience].as_u64().unwrap() as usize;
        if weight == 0 {
            continue;
        }
        let measure = &values[id.as_str()];
        total += measure.tenths * weight;
        dimensions.push(json!({
            "id":id, "label":rule["label"], "weight":weight, "score":measure.tenths as f64/10.,
            "evidence":measure.evidence, "action":rule["action"]
        }));
    }
    json!({"score":((total+50)/100) as f64/10., "dimensions":dimensions})
}

/// Recommend the change with the most points still available in this profile.
pub fn next_step(dimensions: &[Value]) -> Option<&Value> {
    dimensions
        .iter()
        .filter(|item| item["score"].as_f64().unwrap() < 100.)
        .max_by_key(|item| {
            let remaining = ((100. - item["score"].as_f64().unwrap()) * 10.).round() as u64;
            remaining * item["weight"].as_u64().unwrap()
        })
        .map(|item| &item["action"])
}

pub fn assess(
    report: &Value,
    files: &[File],
    paths: &[String],
    guides: &Guides,
    single: bool,
) -> Value {
    let unavailable = |status: &str, message: &str| {
        let blank = json!({"score":null,"dimensions":[]});
        json!({"version":policy()["version"],"status":status,"message":message,"ai":blank,"human":blank})
    };
    if files.is_empty() {
        return unavailable("empty", "No application files could be scored.");
    }
    if !report["issues"].as_array().unwrap().is_empty() {
        return unavailable(
            "partial",
            "Readiness needs a complete scan. Check skipped files.",
        );
    }
    if single {
        return unavailable(
            "single-file",
            "Scan a directory to assess project readiness.",
        );
    }
    let max = limit("maxGuides");
    if guides.count > max {
        return unavailable(
            "partial",
            &format!("More than {max} guides found. Narrow the scan scope."),
        );
    }
    if let Some(path) = &guides.unreadable {
        return unavailable(
            "partial",
            &format!("Cannot read {path} as a UTF-8 guide within the 1 MB limit."),
        );
    }
    let stats = &report["summary"];
    let structure = Measurement {
        tenths: (stats["score"].as_f64().unwrap() * 10.).round() as usize,
        evidence: vec![
            format!("File scores averaged · {}", files.len()),
            format!("{} structural findings", stats["findings"]),
        ],
    };
    let values = BTreeMap::from([
        ("structure", structure),
        ("tests", tests(files)),
        ("context", context(files)),
        ("setup", setup(paths, report["signals"].as_array().unwrap())),
        ("documentation", guides.guide_score("documentation", files)),
        ("instructions", guides.guide_score("instructions", files)),
        ("contributing", guides.guide_score("contributing", files)),
    ]);
    json!({"version":policy()["version"],"status":"complete",
        "ai":profile("ai",&values), "human":profile("human",&values)})
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn recommendation_uses_available_points_instead_of_raw_gap() {
        let dims = json!([
            {"score":40.0,"weight":10,"action":"small"},
            {"score":55.0,"weight":20,"action":"large"},
            {"score":100.0,"weight":25,"action":"done"}
        ]);
        assert_eq!(next_step(dims.as_array().unwrap()).unwrap(), "large");
        assert!(next_step(&dims.as_array().unwrap()[2..]).is_none());
    }
}
