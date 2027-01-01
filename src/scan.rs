use crate::{
    coverage,
    discovery::{environment, read, signals, Guides, IGNORE},
    graph,
    links::{self, Modules},
    model::*,
    readiness, review,
    syntax::Parsers,
};
use anyhow::{bail, ensure, Context, Result};
use glob::Pattern;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use walkdir::WalkDir;

#[derive(Default)]
pub struct Options {
    pub languages: Vec<Language>,
    pub exclude: Vec<Pattern>,
    pub coverage: Vec<PathBuf>,
    pub baseline: Option<Value>,
    pub diff: Option<String>,
    pub history: bool,
    pub graph: bool,
    pub patterns: bool,
    pub git_scope: bool,
    pub guidance: Option<review::guidance::Options>,
    pub test_results: Option<PathBuf>,
    pub prior: Option<Value>,
}

impl Options {
    fn facts(&self) -> Option<crate::symbols::Facts> {
        let context = self.guidance.is_some();
        (self.diff.is_some() || context || self.graph || self.patterns)
            .then(|| crate::symbols::Facts::new(context))
    }

    fn augment(&self, report: &mut Value, index: &review::Index, files: &[File]) {
        let patterns = self.patterns || self.guidance.is_some();
        if !self.graph && !patterns {
            return;
        }
        let mut repo = review::repository::build(index, files, self.graph, patterns);
        if let Some(g) = &self.guidance {
            report["guidance"] =
                review::guidance::build(g, index, files, &report["review"], &repo["patterns"]);
        }
        if !self.patterns {
            repo.as_object_mut().unwrap().remove("patterns");
        }
        if self.graph || self.patterns {
            report["repository"] = repo;
        }
    }

    fn excluded(&self, name: &str, path: &str) -> bool {
        IGNORE.contains(&name)
            || name.ends_with(".egg-info")
            || self
                .exclude
                .iter()
                .any(|p| p.matches(name) || p.matches(path))
    }

    fn includes_source(&self, path: &str) -> bool {
        Language::from_path(path).is_some_and(|lang| selected(self, lang))
            && Path::new(path).ancestors().all(|p| {
                p.file_name().is_none_or(|name| {
                    !self.excluded(&name.to_string_lossy(), &p.to_string_lossy())
                })
            })
    }

    pub fn load_baseline(&mut self, path: &Path, reuse_scope: bool) -> Result<()> {
        let base: Value =
            serde_json::from_slice(&fs::read(path)?).context("Invalid baseline JSON")?;
        ensure!(
            !base["issues"]
                .as_array()
                .is_some_and(|items| !items.is_empty()),
            "Cannot compare against an incomplete scan"
        );
        if reuse_scope {
            let scope = base.get("scope").context(
                "Missing baseline scope. Supply the language and exclusions explicitly.",
            )?;
            self.languages = serde_json::from_value(scope["languages"].clone())?;
            let patterns: Vec<String> = serde_json::from_value(scope["exclude"].clone())?;
            self.exclude = patterns
                .iter()
                .map(|s| Pattern::new(s))
                .collect::<Result<_, _>>()?;
        }
        self.baseline = Some(base);
        Ok(())
    }
}

#[derive(Default)]
struct Scan {
    guides: Guides,
    review: review::Index,
    skipped: BTreeSet<String>,
    single: bool,
    parsers: Parsers,
    files: Files,
    refs: Graph,
    tests: Graph,
    inline_tests: usize,
    bodies: BTreeMap<[u8; 32], Vec<(String, Body)>>,
    modules: Modules,
    paths: Vec<String>,
    issues: Vec<Value>,
    empty: usize,
}
fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}
fn selected(opts: &Options, lang: Language) -> bool {
    opts.languages.is_empty() || opts.languages.contains(&lang)
}
fn skipped_path(skipped: &BTreeSet<String>, name: &str) -> bool {
    Path::new(name)
        .ancestors()
        .any(|p| skipped.contains(p.to_str().unwrap()))
}

impl Scan {
    fn add(&mut self, path: &Path, name: &str, opts: &Options) -> Result<()> {
        if path.file_name().is_some_and(|n| n == "go.mod") && selected(opts, Language::Go) {
            let src = read(path, false)?;
            let module = src
                .lines()
                .find_map(|l| {
                    let mut parts = l.split_whitespace();
                    if parts.next() == Some("module") {
                        parts.next()
                    } else {
                        None
                    }
                })
                .context("Missing module directive in go.mod")?;
            self.modules.insert(
                links::dir(name).into(),
                module.trim_matches('"').to_string(),
            );
        }
        let Some(lang) = Language::from_path(name).filter(|l| selected(opts, *l)) else {
            return Ok(());
        };
        let source = read(path, lang == Language::Python)?;
        let mut facts = opts.facts();
        let parsed = self.parsers.parse(name, lang, &source, facts.as_mut())?;
        if let Some(facts) = facts {
            self.review.insert(name.to_owned(), facts);
        }
        if parsed.is_test {
            if parsed.has_tests {
                self.tests.insert(name.into(), parsed.refs);
            }
        } else if parsed.file.sloc == 0 {
            self.empty += 1
        } else {
            self.inline_tests += usize::from(!parsed.file.tests.is_empty());
            for body in parsed.bodies {
                self.bodies
                    .entry(body.hash)
                    .or_default()
                    .push((name.into(), body));
            }
            self.refs.insert(name.into(), parsed.refs);
            self.files.insert(name.into(), parsed.file);
        }
        Ok(())
    }
    fn collect(
        &mut self,
        root: &Path,
        target: &Path,
        opts: &Options,
        visible: Option<&BTreeSet<String>>,
    ) {
        let mut skipped = BTreeSet::new();
        let entries = WalkDir::new(target)
            .sort_by_file_name()
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                if e.depth() == 0 {
                    return true;
                }
                let name = e.file_name().to_string_lossy();
                let path = relative(root, e.path());
                if opts.excluded(&name, &path)
                    || visible.is_some_and(|paths| !paths.contains(&path))
                {
                    return false;
                }
                if name == "env" && e.file_type().is_dir() && environment(e.path()) {
                    skipped.insert(path);
                    return false;
                }
                true
            });
        for item in entries {
            match item {
                Ok(entry) if entry.file_type().is_file() => {
                    let path = entry.path();
                    let name = relative(root, path);
                    self.guides.inspect(path, &name);
                    if let Err(err) = self.add(path, &name, opts) {
                        self.skipped.insert(name.clone());
                        self.issues
                            .push(json!({"path": name, "reason": err.to_string()}))
                    }
                    self.paths.push(name)
                }
                Err(err) => {
                    let path = err.path().map(|p| relative(root, p)).unwrap_or_default();
                    self.skipped.insert(path.clone());
                    self.issues
                        .push(json!({"path": path, "reason": err.to_string()}))
                }
                _ => {}
            }
        }
        self.skipped.extend(skipped);
    }

    fn connect(&mut self, project: &str) {
        let edges = links::resolve(
            &mut self.files,
            &self.refs,
            &self.tests,
            project,
            &self.modules,
        );
        graph::connect(&mut self.files, edges);
    }

    fn finish(mut self, root: &Path, project: &str, opts: &Options) -> Result<Value> {
        self.connect(project);
        links::duplicates(&mut self.files, self.bodies);
        coverage::attach(&mut self.files, root, &self.modules, &opts.coverage)?;
        let (mut files, languages) = assess_files(self.files);
        let comparison = opts
            .baseline
            .as_ref()
            .map(|p| compare(&mut files, p))
            .transpose()?;
        self.paths.sort();
        let patterns: Vec<_> = opts.exclude.iter().map(Pattern::as_str).collect();
        let mut report = json!({
            "schema": 1,
            "project": project,
            "created": OffsetDateTime::now_utc().format(&Rfc3339)?,
            "engine": concat!("rust/", env!("CARGO_PKG_VERSION")),
            "scope": {"languages": opts.languages, "exclude": patterns},
            "rubric": POLICY["rubric"],
            "languageLimits": POLICY["languageLimits"],
            "scoreGuide": POLICY["scoreGuide"],
            "summary": summary(files.iter()),
            "languages": languages,
            "files": files,
            "issues": self.issues,
            "tests": self.tests.len() + self.inline_tests,
            "empty": self.empty,
            "signals": signals(&self.paths)
        });
        report["readiness"] =
            readiness::assess(&report, &files, &self.paths, &self.guides, self.single);
        if let Some(rev) = &opts.diff {
            let include =
                |name: &str| opts.includes_source(name) && !skipped_path(&self.skipped, name);
            let request = review::Request {
                revision: rev,
                history: opts.history,
                results: opts.test_results.as_deref(),
                prior: opts.prior.as_ref(),
                detailed: opts.guidance.is_some(),
                incomplete: !self.issues.is_empty() || files.is_empty(),
                include: &include,
            };
            report["review"] = review::build(root, request, &self.review, &files)?;
        }
        opts.augment(&mut report, &self.review, &files);
        if let Some(diff) = comparison {
            report["comparison"] = diff
        }
        Ok(report)
    }
}

pub fn run(target: &Path, opts: &Options) -> Result<Value> {
    ensure!(
        !target.is_symlink(),
        "Pass a real path instead of a symbolic link"
    );
    let target = target
        .canonicalize()
        .with_context(|| format!("Cannot open {}", target.display()))?;
    ensure!(
        opts.diff.is_none() || target.is_dir(),
        "Change review requires a Git working directory"
    );
    let root = if target.is_file() {
        ensure!(
            Language::from_path(&target.to_string_lossy()).is_some(),
            "Unsupported source extension"
        );
        target.parent().unwrap()
    } else if target.is_dir() {
        &target
    } else {
        bail!("Use a regular source file or directory")
    };
    let project = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("root");
    let mut scan = Scan {
        single: target.is_file(),
        ..Scan::default()
    };
    let visible = (opts.diff.is_some() || opts.git_scope)
        .then(|| review::visible(root))
        .transpose()?;
    scan.collect(root, &target, opts, visible.as_ref());
    scan.finish(root, project, opts)
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn base_paths_respect_parent_exclusions_and_selected_languages() {
        let opts = Options {
            languages: vec![Language::Rust],
            exclude: vec![Pattern::new("src/samples").unwrap()],
            ..Options::default()
        };
        assert!(opts.includes_source("src/lib.rs"));
        assert!(!opts.includes_source("src/lib.py"));
        assert!(!opts.includes_source("src/samples/lib.rs"));
        assert!(!opts.includes_source("src/target/lib.rs"));
    }
}
