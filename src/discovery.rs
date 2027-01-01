//! Decode source and collect repository signals without retaining guide contents.
use crate::model::{readiness_limit, readiness_policy, File};
use anyhow::{ensure, Context, Result};
use regex::{Regex, RegexBuilder};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File as Input,
    io::Read,
    path::Path,
    sync::LazyLock,
};

type Hits = BTreeSet<String>;
static PATTERNS: LazyLock<BTreeMap<String, Regex>> = LazyLock::new(|| {
    readiness_policy()["patterns"]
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

fn matches_in(text: &str) -> Hits {
    let mut found: Hits = PATTERNS
        .iter()
        .filter(|(_, re)| re.is_match(text))
        .map(|(key, _)| key.clone())
        .collect();
    if text
        .split_whitespace()
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .take(readiness_limit("minGuideWords"))
        .count()
        == readiness_limit("minGuideWords")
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

fn is_agent(path: &str) -> bool {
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
fn is_guide(path: &str) -> bool {
    is_readme(path) || is_contributor(path)
}

#[derive(Default)]
pub struct Guides {
    docs: Hits,
    contributors: Hits,
    agents: BTreeMap<String, Hits>,
    pub count: usize,
    pub unreadable: Option<String>,
}

impl Guides {
    // Read only paths already selected by discovery. Never save text or run commands.
    pub fn inspect(&mut self, path: &Path, name: &str) {
        let lower = name.to_ascii_lowercase();
        if !is_guide(&lower) && !is_agent(&lower) {
            return;
        }
        self.count += 1;
        if self.count > readiness_limit("maxGuides") || self.unreadable.is_some() {
            return;
        }
        let Ok(text) = read(path, false) else {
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

    pub fn covers(&self, file: &File, key: &str) -> bool {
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

    pub fn found(&self, id: &str, key: &str) -> bool {
        let hits = if id == "documentation" {
            &self.docs
        } else {
            &self.contributors
        };
        hits.contains(key)
    }
}

pub const IGNORE: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    ".tox",
    ".venv",
    ".env",
    "venv",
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

// A directory named env may be application code. Inspect marker metadata only.
pub fn environment(path: &Path) -> bool {
    ["pyvenv.cfg", "conda-meta"].iter().any(|marker| {
        path.join(marker)
            .symlink_metadata()
            .is_ok_and(|meta| !meta.is_symlink())
    })
}

pub const LIMIT: u64 = 1_000_000;
pub fn read(path: &Path, python_encoding: bool) -> Result<String> {
    let mut data = Vec::new();
    Input::open(path)?.take(LIMIT + 1).read_to_end(&mut data)?;
    decode(&data, python_encoding)
}

pub fn decode(data: &[u8], python_encoding: bool) -> Result<String> {
    ensure!(data.len() <= LIMIT as usize, "Exceeds the 1 MB file limit");
    let data = data.strip_prefix(&[239, 187, 191]).unwrap_or(data);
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
pub fn signals(paths: &[String]) -> Vec<Value> {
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
        signal("Project guide", paths, is_guide),
        signal("Agent instructions", paths, is_agent),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_guide_only_covers_its_subtree() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("AGENTS.md");
        std::fs::write(&path, "Read this guide before starting any task in this project. Run the full verification suite after each change to the scanner.").unwrap();
        let mut guides = Guides::default();
        guides.inspect(&path, "src/AGENTS.md");
        let mut file = File {
            path: "src/inner/model.rs".into(),
            ..File::default()
        };
        assert!(guides.covers(&file, "words"));
        file.path = "src2/model.rs".into();
        assert!(!guides.covers(&file, "words"));
    }
}
