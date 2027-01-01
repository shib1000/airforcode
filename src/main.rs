mod coverage;
mod discovery;
mod graph;
mod install;
mod links;
mod model;
mod observations;
mod readiness;
mod scan;
mod syntax;
mod terminal;
mod tree;

use anyhow::{ensure, Context, Result};
use clap::{Parser, ValueEnum};
use glob::Pattern;
use model::Language;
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
    /// Ask for a local project path on standard input
    #[arg(long, conflicts_with = "target")]
    prompt: bool,
    /// Keep a copy of this executable in DIR without replacing another command
    #[arg(long, value_name = "DIR")]
    install_dir: Option<PathBuf>,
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
        .replace("<!--VIEWER-->", include_str!("../readiness/web/viewer.js"))
        .replace("<!--DATA-->", &report.to_string().replace('<', "\\u003c"))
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
fn output(report: &Value, html_path: Option<&Path>, json_path: Option<&Path>) -> Result<()> {
    if let Some(path) = html_path {
        write(path, html(report))?;
    }
    if let Some(path) = json_path {
        let body = serde_json::to_string_pretty(report)? + "\n";
        if path == Path::new("-") {
            print!("{body}");
            return Ok(());
        }
        write(path, body)?;
    }
    terminal::print(report);
    if let Some(path) = html_path {
        println!("\nInteractive report: {}", path.display())
    }
    Ok(())
}

fn run(mut cli: Cli) -> Result<u8> {
    ensure!(
        !matches!(cli.fail_on, Some(Gate::Regression)) || cli.baseline.is_some(),
        "--fail-on regression requires --baseline"
    );
    if cli.prompt {
        eprint!("Project path: ");
        let mut project = String::new();
        std::io::stdin().read_line(&mut project)?;
        ensure!(!project.trim().is_empty(), "Provide a local project path");
        cli.target = PathBuf::from(project.trim_end_matches(['\r', '\n']));
    }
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
    if let Some(directory) = &cli.install_dir {
        install::current(directory)?;
    }
    if let Some(name) = cli.project_name {
        report["project"] = Value::String(name);
    }
    output(&report, cli.html.as_deref(), cli.json.as_deref())?;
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
