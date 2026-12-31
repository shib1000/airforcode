use crate::{
    coverage,
    links::{self, Modules},
    model::*,
    readiness::{self, Guides},
    syntax::Parsers,
};
use anyhow::{anyhow, bail, ensure, Context, Result};
use glob::Pattern;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs::{self, File as Input},
    io::Read,
    path::{Path, PathBuf},
    sync::LazyLock,
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use walkdir::WalkDir;

const IGNORE: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    ".tox",
    ".venv",
    ".env",
    "venv",
    "env",
    ".nox",
    ".toolchain",
    ".eggs",
    "site-packages",
    "node_modules",
    "vendor",
    "build",
    "dist",
    "target",
    "__pycache__",
    ".cache",
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
    ".next",
    ".nuxt",
    "coverage",
    ".turbo",
    ".yarn",
    ".svelte-kit",
];
const LIMIT: u64 = 1_000_000;

#[derive(Default)]
pub struct Options {
    pub languages: Vec<Language>,
    pub exclude: Vec<Pattern>,
    pub coverage: Vec<PathBuf>,
    pub baseline: Option<Value>,
}

impl Options {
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

fn read(path: &Path, python_encoding: bool) -> Result<String> {
    let mut data = Vec::new();
    Input::open(path)?.take(LIMIT + 1).read_to_end(&mut data)?;
    ensure!(data.len() <= LIMIT as usize, "Exceeds the 1 MB file limit");
    let data = data.strip_prefix(&[239, 187, 191]).unwrap_or(&data);
    let mut encoding = encoding_rs::UTF_8;
    if python_encoding {
        static COOKIE: LazyLock<regex::Regex> =
            LazyLock::new(|| regex::Regex::new(r"^\s*#.*?coding[:=]\s*([-\w.]+)").unwrap());
        for line in data.split(|b| *b == b'\n').take(2) {
            if let Some(m) = COOKIE.captures(&String::from_utf8_lossy(line)) {
                encoding = encoding_rs::Encoding::for_label(m[1].as_bytes())
                    .context("Unsupported Python encoding")?;
                break;
            }
        }
    }
    let source = encoding
        .decode_without_bom_handling_and_without_replacement(data)
        .context("Invalid source encoding")?;
    ensure!(!source.contains('\0'), "Unexpected NUL in source");
    Ok(source.replace("\r\n", "\n").replace('\r', "\n"))
}
fn signal(label: &str, paths: &[String], accept: impl Fn(&str) -> bool) -> Value {
    let matches: Vec<_> = paths
        .iter()
        .filter(|p| accept(&p.to_ascii_lowercase()))
        .collect();
    json!({"label":label,"paths":matches})
}
fn signals(paths: &[String]) -> Vec<Value> {
    vec![
        signal("Setup manifest", paths, |s| {
            matches!(
                s,
                "requirements.txt" | "setup.py" | "pipfile" | "setup.cfg" | "environment.yml"
            ) || matches!(
                s.rsplit('/').next(),
                Some("go.mod" | "go.work" | "package.json" | "pyproject.toml" | "cargo.toml")
            )
        }),
        signal("CI configuration", paths, |s| {
            matches!(
                s,
                ".gitlab-ci.yml"
                    | "jenkinsfile"
                    | ".circleci/config.yml"
                    | "azure-pipelines.yml"
                    | ".travis.yml"
            ) || s.starts_with(".github/workflows/")
                && (s.ends_with(".yml") || s.ends_with(".yaml"))
        }),
        signal("Project guide", paths, readiness::is_guide),
        signal("Agent instructions", paths, readiness::is_agent),
    ]
}

#[derive(Default)]
struct Scan {
    guides: Guides,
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
        let parsed = self
            .parsers
            .parse(name, lang, &read(path, lang == Language::Python)?)?;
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
    fn collect(&mut self, root: &Path, target: &Path, opts: &Options) {
        let entries = WalkDir::new(target)
            .sort_by_file_name()
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                if e.depth() == 0 {
                    return true;
                }
                let name = e.file_name().to_string_lossy();
                !IGNORE.contains(&name.as_ref())
                    && !name.ends_with(".egg-info")
                    && !opts
                        .exclude
                        .iter()
                        .any(|p| p.matches(&name) || p.matches(&relative(root, e.path())))
            });
        for item in entries {
            match item {
                Ok(entry) if entry.file_type().is_file() => {
                    let path = entry.path();
                    let name = relative(root, path);
                    self.guides.inspect(path, &name, |p| read(p, false));
                    if let Err(err) = self.add(path, &name, opts) {
                        self.issues
                            .push(json!({"path": name, "reason": err.to_string()}))
                    }
                    self.paths.push(name)
                }
                Err(err) => {
                    let path = err.path().map(|p| relative(root, p)).unwrap_or_default();
                    self.issues
                        .push(json!({"path": path, "reason": err.to_string()}))
                }
                _ => {}
            }
        }
    }

    fn finish(mut self, root: &Path, project: &str, opts: &Options) -> Result<Value> {
        links::connect(
            &mut self.files,
            &self.refs,
            &self.tests,
            project,
            &self.modules,
        );
        links::duplicates(&mut self.files, self.bodies);
        coverage::attach(&mut self.files, root, &self.modules, &opts.coverage)?;
        let mut files: Vec<_> = self.files.into_values().collect();
        for f in &mut files {
            f.assess()
        }
        files.sort_by(|a, b| {
            (rank(a.priority), a.score, &a.path).cmp(&(rank(b.priority), b.score, &b.path))
        });
        let mut languages = BTreeMap::new();
        for f in &files {
            languages
                .entry(f.language)
                .or_insert_with(|| summary(files.iter().filter(|x| x.language == f.language)));
        }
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
    scan.collect(root, &target, opts);
    scan.finish(root, project, opts)
}

fn compare(files: &mut [File], base: &Value) -> Result<Value> {
    ensure!(
        base["schema"] == 1
            && base["rubric"] == POLICY["rubric"]
            && base["languageLimits"] == POLICY["languageLimits"],
        "Baseline has incompatible scoring rules"
    );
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

#[cfg(test)]
mod unit_tests {
    use super::*;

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
