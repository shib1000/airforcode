mod coverage;
mod links;
mod model;
mod observations;
mod readiness;
mod scan;
mod syntax;

use anyhow::{ensure, Context, Result};
use clap::{Parser, ValueEnum};
use glob::Pattern;
use model::{Language, POLICY};
use serde_json::Value;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Clone, Copy, ValueEnum)]
enum Gate {
    High,
    Guided,
    Regression,
}

#[derive(Parser)]
#[command(
    name = "airforcode",
    version,
    about = "AIR for Code checks code structure, AI readiness and human readiness without running the target"
)]
struct Cli {
    #[arg(default_value = ".")]
    target: PathBuf,
    /// Override the project label in reports
    #[arg(long, value_name = "NAME")]
    project_name: Option<String>,
    /// Write a standalone interactive report
    #[arg(long)]
    html: Option<PathBuf>,
    /// Write structured evidence, or - for stdout
    #[arg(long)]
    json: Option<PathBuf>,
    /// Limit to these languages (repeatable)
    #[arg(long, ignore_case = true, value_enum)]
    language: Vec<Language>,
    /// Skip a name or relative path (repeatable)
    #[arg(long)]
    exclude: Vec<Pattern>,
    /// Read coverage.py, Istanbul JSON or a Go coverprofile (repeatable)
    #[arg(long)]
    coverage: Vec<PathBuf>,
    /// Compare with an earlier JSON report
    #[arg(long)]
    baseline: Option<PathBuf>,
    /// Apply the baseline's recorded language and exclusion filters
    #[arg(long, requires = "baseline", conflicts_with_all = ["language", "exclude"])]
    baseline_scope: bool,
    /// Exit 1 on the selected priority or worse, or on a regression
    #[arg(long)]
    fail_on: Option<Gate>,
}
fn html(report: &Value) -> String {
    include_str!("../readiness/web/index.html")
        .replace("<!--STYLE-->", include_str!("../readiness/web/report.css"))
        .replace("<!--SCRIPT-->", include_str!("../readiness/web/report.js"))
        .replace("<!--DATA-->", &report.to_string().replace('<', "\\u003c"))
}
fn plain(v: &Value) -> String {
    v.as_str()
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}
fn readiness_summary(assessment: &Value, guide: &Value) {
    if let Some(message) = assessment.get("message") {
        println!("AI and human readiness unavailable. {}", plain(message));
        return;
    }
    println!("Each readiness score combines six dimensions. Code structure supplies 25% of each.");
    for id in ["ai", "human"] {
        let profile = &assessment[id];
        println!("\n{}  {}/100", plain(&guide[id]["label"]), profile["score"]);
        println!("{}", plain(&guide[id]["description"]));
        let items = profile["dimensions"].as_array().unwrap();
        for item in items {
            println!(
                "  {:<23} {:>5} / 100   weight {:>2}%",
                plain(&item["label"]),
                item["score"].to_string(),
                item["weight"].to_string()
            );
        }
        if let Some(action) = readiness::next_step(items) {
            println!("  Next step · {}", plain(action));
        }
    }
}
fn terminal(r: &Value) {
    let stats = &r["summary"];
    println!("AIR for Code  /  {}", plain(&r["project"]));
    if stats["score"].is_null() {
        println!("Inconclusive. No supported application files were analyzed.")
    } else {
        println!(
            "{} {}/100  |  {} files  |  {} source lines",
            plain(&r["scoreGuide"]["structure"]["label"]),
            stats["score"],
            stats["files"],
            stats["sloc"]
        );
        println!("{}", plain(&r["scoreGuide"]["structure"]["description"]));
        for (lang, s) in r["languages"].as_object().unwrap() {
            println!("  {lang}  {} files · {}/100", s["files"], s["score"])
        }
        let c = &stats["counts"];
        println!(
            "High {}  Guided {}  Routine {}",
            c["High"], c["Guided"], c["Routine"]
        );
        println!(
            "Test evidence {}/{} files. No tests were executed.",
            stats["supported"], stats["files"]
        );
    }
    readiness_summary(&r["readiness"], &r["scoreGuide"]);
    for f in r["files"].as_array().unwrap() {
        let change = match f.get("change") {
            Some(c) if c["new"] == true => " (new file)".into(),
            Some(c) => format!(
                " ({:+}, previously {})",
                c["delta"].as_i64().unwrap(),
                plain(&c["previous"])
            ),
            None => String::new(),
        };
        println!(
            "\n{:<8} {:>3}  {}{change}",
            plain(&f["priority"]),
            f["score"],
            plain(&f["path"])
        );
        let reasons = f["reasons"].as_array().unwrap();
        if !reasons.is_empty() {
            println!(
                "  {}",
                reasons.iter().map(plain).collect::<Vec<_>>().join(" · ")
            )
        }
        for note in f["checks"].as_array().unwrap() {
            println!(
                "  L{} {} · {}",
                note["line"],
                plain(&note["title"]),
                plain(&note["action"])
            )
        }
        for item in f["findings"].as_array().unwrap() {
            let rule = &POLICY["rubric"]["rules"][plain(&item["rule"])];
            println!(
                "  L{} {}  {} ({} {}, -{})",
                item["line"],
                plain(&item["scope"]),
                plain(&rule["title"]),
                item["value"],
                plain(&rule["unit"]),
                item["points"]
            );
            println!(
                "    {}",
                plain(item.get("action").unwrap_or(&rule["action"]))
            );
            if !item["peer"].is_null() {
                println!("    Related file: {}", plain(&item["peer"]))
            }
        }
    }
    if let Some(c) = r.get("comparison") {
        println!(
            "\n{} matched, {} added, {} missing, {} regressions",
            c["matched"],
            c["added"],
            c["removed"].as_array().unwrap().len(),
            c["regressions"].as_array().unwrap().len()
        );
        for path in c["regressions"].as_array().unwrap() {
            println!("  Regression: {}", plain(path))
        }
    }
    for issue in r["issues"].as_array().unwrap() {
        println!(
            "Skipped {} — {}",
            plain(&issue["path"]),
            plain(&issue["reason"])
        )
    }
}
fn check_path(path: &Path, ext: &str, cli: &Cli) -> Result<()> {
    ensure!(
        path.extension().is_some_and(|e| e == ext) && !path.is_symlink(),
        "Select a separate .{ext} report path"
    );
    if path.exists() {
        ensure!(path.is_file(), "Report destination must be a file");
        let out = path.canonicalize()?;
        for input in cli
            .coverage
            .iter()
            .chain(&cli.baseline)
            .chain([&cli.target])
        {
            ensure!(
                out != input.canonicalize()?,
                "Report would overwrite an input"
            );
        }
        let mut buf = Vec::new();
        fs::File::open(path)?.take(100).read_to_end(&mut buf)?;
        // The embedded HTML template can have CRLF endings on Windows checkouts.
        let header = String::from_utf8_lossy(&buf).replace("\r\n", "\n");
        ensure!(
            header.is_empty()
                || header.starts_with("<!doctype html>\n<!-- AIR for Code / offline report -->")
                || header.starts_with("{\n  \"schema\": 1,\n  \"project\":"),
            "Refusing to overwrite unrelated file {}",
            path.display()
        );
    }
    Ok(())
}
fn write(path: &Path, content: String) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?
    }
    fs::write(path, content).with_context(|| format!("Cannot write {}", path.display()))
}
fn status(report: &Value, gate: Option<Gate>) -> u8 {
    let s = &report["summary"];
    if s["score"].is_null()
        || report["issues"]
            .as_array()
            .is_some_and(|issues| !issues.is_empty())
    {
        return 2;
    }
    let high = s["counts"]["High"] != 0;
    u8::from(match gate {
        Some(Gate::High) => high,
        Some(Gate::Guided) => high || s["counts"]["Guided"] != 0,
        Some(Gate::Regression) => report["comparison"]["regressions"]
            .as_array()
            .is_some_and(|items| !items.is_empty()),
        None => false,
    })
}
fn run(cli: Cli) -> Result<u8> {
    ensure!(
        !matches!(cli.fail_on, Some(Gate::Regression)) || cli.baseline.is_some(),
        "--fail-on regression requires --baseline"
    );
    if let Some(path) = &cli.html {
        check_path(path, "html", &cli)?
    }
    let stdout = cli.json.as_deref() == Some(Path::new("-"));
    if let Some(path) = cli.json.as_ref().filter(|_| !stdout) {
        check_path(path, "json", &cli)?
    }
    let mut options = scan::Options {
        languages: cli.language,
        exclude: cli.exclude,
        coverage: cli.coverage,
        baseline: None,
    };
    if let Some(path) = cli.baseline {
        options.load_baseline(&path, cli.baseline_scope)?;
    }
    let mut report = scan::run(&cli.target, &options)?;
    if let Some(name) = cli.project_name {
        report["project"] = Value::String(name);
    }
    if let Some(path) = &cli.html {
        write(path, html(&report))?
    }
    if let Some(path) = cli.json {
        let body = serde_json::to_string_pretty(&report)? + "\n";
        if stdout {
            print!("{body}")
        } else {
            write(&path, body)?
        }
    }
    if !stdout {
        terminal(&report);
        if let Some(path) = cli.html {
            println!("\nInteractive report: {}", path.display())
        }
    }
    Ok(status(&report, cli.fail_on))
}
fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            eprintln!("airforcode: {err:#}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn partial_results_take_precedence_over_priority_gates() {
        let mut report =
            serde_json::json!({"summary":{"score":50,"counts":{"High":1}},"issues":[]});
        assert_eq!(status(&report, Some(Gate::High)), 1);
        assert_eq!(status(&report, None), 0);
        report["issues"] = serde_json::json!([{"path":"ignored.js"}]);
        assert_eq!(status(&report, Some(Gate::High)), 2);
    }
}
