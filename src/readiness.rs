//! Repository readiness is additive metadata, independent of structural baselines.
use crate::{
    discovery::Guides,
    model::{readiness_limit, readiness_policy, File, POLICY},
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

impl Guides {
    fn guide_score(&self, id: &str, files: &[File]) -> Measurement {
        let criteria = readiness_policy()["docChecks"][id].as_object().unwrap();
        let mut evidence = vec![];
        let mut total = 0;
        for (key, label) in criteria {
            let label = label.as_str().unwrap();
            if id == "instructions" {
                let n = files.iter().filter(|f| self.covers(f, key)).count();
                total += n;
                evidence.push(format!("{label} · {n}/{} files in scope", files.len()));
            } else {
                let found = self.found(id, key);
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
    for (label, candidates) in readiness_policy()["setupFiles"].as_object().unwrap() {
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
    let lines = readiness_limit("maxLines");
    let imports = readiness_limit("maxImports");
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
    for (id, rule) in readiness_policy()["dimensions"].as_object().unwrap() {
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
        json!({"version":readiness_policy()["version"],"status":status,"message":message,"ai":blank,"human":blank})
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
    let max = readiness_limit("maxGuides");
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
    json!({"version":readiness_policy()["version"],"status":"complete",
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
