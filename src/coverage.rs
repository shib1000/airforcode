//! Offline evidence from coverage.py, Istanbul JSON and Go coverprofiles.
use crate::{
    links::{go_name, Modules},
    model::*,
};
use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

type Report = BTreeMap<String, Counts>;
fn number(v: &Value) -> Result<u64> {
    v.as_u64().context("Invalid coverage count")
}
fn counts(entry: &Value, python: bool) -> Result<Counts> {
    let (total, covered) = if python {
        let s = &entry["summary"];
        (number(&s["num_statements"])?, number(&s["covered_lines"])?)
    } else if let Some(s) = entry.get("statements") {
        (number(&s["total"])?, number(&s["covered"])?)
    } else {
        let hits = entry["s"]
            .as_object()
            .context("Missing Istanbul statements")?;
        let mut covered = 0;
        for v in hits.values() {
            covered += u64::from(number(v)? > 0)
        }
        (hits.len() as u64, covered)
    };
    ensure!(covered <= total, "Coverage exceeds statement count");
    Ok(Counts { total, covered })
}
fn go_profile(raw: &str) -> Result<Report> {
    let mut lines = raw.lines();
    ensure!(
        matches!(
            lines.next(),
            Some("mode: atomic" | "mode: set" | "mode: count")
        ),
        "Unsupported Go coverage mode"
    );
    let block = regex::Regex::new(r"^(.+):(\d+\.\d+,\d+\.\d+)\s+(\d+)\s+(\d+)$")?;
    let mut map = BTreeMap::new();
    for row in lines.filter(|l| !l.trim().is_empty()) {
        let cap = block
            .captures(row.trim())
            .context("Malformed Go coverage block")?;
        let size = cap[3].parse::<u64>()?;
        let hit = cap[4].parse::<u64>()? > 0;
        let entry = map
            .entry((cap[1].to_owned(), cap[2].to_owned()))
            .or_insert((size, false));
        ensure!(size == entry.0, "Conflicting Go coverage blocks");
        entry.1 |= hit;
    }
    let mut reports = Report::new();
    for ((path, _), (size, hit)) in map {
        let entry = reports.entry(path).or_insert(Counts {
            total: 0,
            covered: 0,
        });
        entry.total = entry
            .total
            .checked_add(size)
            .context("Invalid statement count")?;
        if hit {
            entry.covered += size
        }
    }
    Ok(reports)
}
fn read(path: &Path) -> Result<Report> {
    let content = fs::read_to_string(path)?;
    let raw = content.trim_start_matches('\u{feff}').trim();
    if raw.starts_with("mode:") {
        return go_profile(raw);
    }
    let data: Value = serde_json::from_str(raw)?;
    let python = data.get("files").is_some();
    let entries = data
        .get("files")
        .unwrap_or(&data)
        .as_object()
        .context("Invalid coverage JSON")?;
    let mut result = Report::new();
    for (name, entry) in entries {
        if name != "total" {
            result.insert(name.clone(), counts(entry, python)?);
        }
    }
    Ok(result)
}
fn go_aliases(files: &Files, modules: &Modules) -> BTreeMap<String, String> {
    files
        .keys()
        .filter(|s| s.ends_with(".go"))
        .filter_map(|path| go_name(path, modules).map(|name| (name, path.clone())))
        .collect()
}

pub fn attach(files: &mut Files, root: &Path, modules: &Modules, inputs: &[PathBuf]) -> Result<()> {
    let aliases = go_aliases(files, modules);
    for input in inputs {
        let mut matched = false;
        for (name, counts) in
            read(input).with_context(|| format!("Invalid coverage input {}", input.display()))?
        {
            let normalized = name.replace('\\', "/");
            let local = Path::new(&normalized)
                .strip_prefix(root)
                .unwrap_or_else(|_| Path::new(&normalized));
            let key = local.to_string_lossy();
            let name = aliases
                .get(key.as_ref())
                .map_or_else(|| key.trim_start_matches("./"), String::as_str);
            if let Some(file) = files.get_mut(name) {
                ensure!(file.coverage.is_none(), "Overlapping coverage for {name}");
                file.coverage = Some(counts);
                matched = true;
            }
        }
        ensure!(matched, "No matching coverage paths in {}", input.display());
    }
    Ok(())
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn repeated_go_blocks_merge_hits_but_reject_conflicting_sizes() {
        let a = "a.go:1.1,1.5";
        let report = go_profile(&format!("mode: atomic\n{a} 3 0\n{a} 3 5\n{a} 3 0")).unwrap();
        assert_eq!((report["a.go"].total, report["a.go"].covered), (3, 3));
        assert!(go_profile(&format!("mode: count\n{a} 2 1\n{a} 3 0")).is_err());
    }
}
