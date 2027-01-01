mod agent;
mod coverage;
mod discovery;
mod evidence;
mod graph;
mod install;
mod interface;
mod links;
mod model;
mod observations;
mod readiness;
mod review;
mod scan;
mod symbols;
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
    Verification,
    Api,
}

#[derive(Parser)]
#[command(
    group = clap::ArgGroup::new("review_mode").args(["diff","agent","impact","regression_risk","api_compat","post_edit"]).multiple(true),
    group = clap::ArgGroup::new("guidance").args(["task","contracts","impact","regression_risk","post_edit"]).multiple(true),
    args_conflicts_with_subcommands=true,
    name = "airforcode",
    version,
    about = "AIR for Code checks code structure, AI readiness and human readiness without running the target"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<agent::Command>,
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
    /// Compare a directory with a local Git commit, including working tree edits
    #[arg(long, value_name = "REV")]
    diff: Option<String>,
    /// Print just the change review for a coding agent (defaults to --diff HEAD)
    #[arg(long)]
    agent: bool,
    /// Experimental: find relevant functions, assertions and callers for a task (includes source)
    #[arg(long, visible_alias = "pre-edit", value_name = "DESCRIPTION")]
    task: Option<String>,
    /// Show candidate behavioral contracts from tests and calls (includes source)
    #[arg(long)]
    contracts: bool,
    /// Trace changed functions through possible callers (defaults to --diff HEAD)
    #[arg(long)]
    impact: bool,
    /// Suggest checks for behavioral changes (defaults to --diff HEAD)
    #[arg(long)]
    regression_risk: bool,
    /// Build the static file, type, function and test graph
    #[arg(long)]
    graph: bool,
    /// Identify naming conventions and reused functions
    #[arg(long)]
    patterns: bool,
    /// Review possible API incompatibilities (defaults to --diff HEAD)
    #[arg(long)]
    api_compat: bool,
    /// Review changed code, API risks, callers and test evidence after editing
    #[arg(long)]
    post_edit: bool,
    /// Maximum UTF-8 bytes of supplemental guidance, a conservative token bound
    #[arg(long, value_name="BYTES", value_parser=clap::value_parser!(u32).range(1..=65536), requires="guidance")]
    context_budget: Option<u32>,
    /// Include possible fixes, edit counts and co-edited files from recent local commits
    #[arg(long, requires = "review_mode")]
    history: bool,
    /// Import external verification results tied to this review snapshot
    #[arg(long, value_name = "JSON", requires = "review_mode")]
    test_results: Option<PathBuf>,
    /// Require a production edit and fresh passes for a previous failed review
    #[arg(long, value_name = "FAILED_REPORT", requires = "review_mode")]
    resolve: Option<PathBuf>,
    /// Explicitly leave the failures unresolved with a reason (still exits 1)
    #[arg(long, value_name = "REASON", requires = "review_mode")]
    unresolved: Option<String>,
    /// Compare with an earlier JSON report
    #[arg(long)]
    baseline: Option<PathBuf>,
    /// Apply the baseline's recorded language and exclusion filters
    #[arg(long, requires = "baseline", conflicts_with_all = ["language", "exclude"])]
    baseline_scope: bool,
    /// Exit 1 for priority, baseline regression, verification or compatibility findings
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
            .chain(&cli.test_results)
            .chain(&cli.resolve)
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
    if matches!(
        report["review"]["resolution"]["status"].as_str(),
        Some("blocked" | "unresolved")
    ) {
        return 1;
    }
    gate_status(report, gate)
}

fn gate_status(report: &Value, gate: Option<Gate>) -> u8 {
    let s = &report["summary"];
    let high = s["counts"]["High"] != 0;
    u8::from(match gate {
        Some(Gate::Api) => report["review"]["changes"]
            .as_array()
            .is_some_and(|changes| {
                changes
                    .iter()
                    .any(|c| c["apiChanges"].as_array().is_some_and(|a| !a.is_empty()))
            }),
        Some(Gate::High) => high,
        Some(Gate::Guided) => high || s["counts"]["Guided"] != 0,
        Some(Gate::Verification) => !matches!(
            report["review"]["status"].as_str(),
            Some("passed" | "unchanged")
        ),
        Some(Gate::Regression) => report["comparison"]["regressions"]
            .as_array()
            .is_some_and(|items| !items.is_empty()),
        None => false,
    })
}
fn output(
    report: &Value,
    html_path: Option<&Path>,
    json_path: Option<&Path>,
    agent: bool,
) -> Result<()> {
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
    terminal::print(report, agent);
    if let Some(path) = html_path {
        println!("\nInteractive report: {}", path.display())
    }
    Ok(())
}

impl Cli {
    fn review_mode(&self) -> bool {
        self.agent || self.impact || self.regression_risk || self.api_compat || self.post_edit
    }
    fn guidance_mode(&self) -> bool {
        self.task.is_some()
            || self.contracts
            || self.impact
            || self.regression_risk
            || self.post_edit
    }
}
fn validate(cli: &Cli) -> Result<()> {
    ensure!(
        !matches!(cli.fail_on, Some(Gate::Api)) || cli.diff.is_some() || cli.review_mode(),
        "--fail-on api requires a change review"
    );
    if let Some(task) = &cli.task {
        ensure!(
            !task.trim().is_empty() && task.len() <= 8192,
            "Provide a task of 1 to 8192 bytes"
        );
    }
    ensure!(
        !matches!(cli.fail_on, Some(Gate::Regression)) || cli.baseline.is_some(),
        "--fail-on regression requires --baseline"
    );
    ensure!(
        !matches!(cli.fail_on, Some(Gate::Verification)) || cli.diff.is_some() || cli.review_mode(),
        "--fail-on verification requires --diff or --agent"
    );
    Ok(())
}

fn paths(cli: &mut Cli) -> Result<()> {
    if cli.prompt {
        eprint!("Project path: ");
        let mut project = String::new();
        std::io::stdin().read_line(&mut project)?;
        ensure!(!project.trim().is_empty(), "Provide a local project path");
        cli.target = PathBuf::from(project.trim_end_matches(['\r', '\n']));
    }
    if let Some(path) = &cli.html {
        check_path(path, "html", cli)?
    }
    let stdout = cli.json.as_deref() == Some(Path::new("-"));
    if let Some(path) = cli.json.as_ref().filter(|_| !stdout) {
        check_path(path, "json", cli)?
    }
    Ok(())
}

fn run(mut cli: Cli) -> Result<u8> {
    validate(&cli)?;
    let review = cli.review_mode();
    let guidance = cli.guidance_mode();
    paths(&mut cli)?;
    let mut options = scan::Options {
        languages: cli.language,
        exclude: cli.exclude,
        coverage: cli.coverage,
        baseline: None,
        diff: cli.diff.or_else(|| review.then(|| "HEAD".into())),
        history: cli.history,
        graph: cli.graph,
        patterns: cli.patterns,
        git_scope: false,
        guidance: guidance.then_some(review::guidance::Options {
            task: cli.task,
            budget: cli.context_budget.map(|v| v as usize),
        }),
        test_results: cli.test_results,
        prior: cli
            .resolve
            .as_deref()
            .map(review::resolution::load)
            .transpose()?,
    };
    if let Some(path) = cli.baseline {
        options.load_baseline(&path, cli.baseline_scope)?;
    }
    let mut report = scan::run(&cli.target, &options)?;
    if report.get("review").is_some() {
        review::resolution::assess(
            &mut report,
            options.prior.as_ref(),
            cli.unresolved.as_deref(),
        )?;
    }
    if let Some(directory) = &cli.install_dir {
        install::current(directory)?;
    }
    if let Some(name) = cli.project_name {
        report["project"] = Value::String(name);
    }
    output(
        &report,
        cli.html.as_deref(),
        cli.json.as_deref(),
        cli.agent || guidance || cli.api_compat,
    )?;
    let code = status(&report, cli.fail_on);
    let failed = (cli.agent || guidance) && report["review"]["status"] == "failed";
    Ok(code.max(u8::from(failed)))
}
// Argument errors normally exit 2, which an editor would treat as a block.
fn usage(err: clap::Error) -> ExitCode {
    let hook = std::env::args_os().nth(1).is_some_and(|arg| arg == "hook");
    if !hook || !err.use_stderr() {
        err.exit();
    }
    let _ = err.print();
    ExitCode::from(agent::HOOK_ERROR)
}

fn main() -> ExitCode {
    let mut cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => return usage(err),
    };
    let result = match cli.command.take() {
        Some(cmd) => cmd.serve(),
        None => run(cli),
    };
    match result {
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
