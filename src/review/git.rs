//! Read commit objects directly. A worktree diff can invoke target-defined
//! clean filters, diff drivers or text converters, even for a read-only scan.
use crate::{discovery, model::Language};
use anyhow::{ensure, Context, Result};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
};

fn git(root: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(root)
        .args([
            "--no-pager",
            "--no-replace-objects",
            "-c",
            "core.fsmonitor=false",
        ])
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null());
    for key in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    ] {
        cmd.env_remove(key);
    }
    cmd
}

fn read(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let out = git(root)
        .args(args)
        .output()
        .context("Git is required for change review")?;
    ensure!(
        out.status.success(),
        "Git {} failed. Check the local working tree and base revision",
        args[0]
    );
    Ok(out.stdout)
}

pub fn resolve(root: &Path, rev: &str) -> Result<String> {
    ensure!(
        !rev.is_empty() && !rev.starts_with('-') && !rev.chars().any(char::is_control),
        "Invalid base revision"
    );
    let out = read(
        root,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{rev}^{{commit}}"),
        ],
    )?;
    let oid = std::str::from_utf8(&out)?.trim();
    ensure!(
        oid.bytes().all(|b| b.is_ascii_hexdigit()) && matches!(oid.len(), 40 | 64),
        "Invalid Git commit"
    );
    Ok(oid.into())
}

pub fn visible(root: &Path) -> Result<BTreeSet<String>> {
    let out = read(
        root,
        &[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            ".",
        ],
    )?;
    let mut paths = BTreeSet::new();
    for path in std::str::from_utf8(&out)?.split_terminator('\0') {
        paths.insert(path.to_owned());
        paths.extend(path.match_indices('/').map(|(i, _)| path[..i].to_owned()));
    }
    Ok(paths)
}

pub fn blobs(
    root: &Path,
    base: &str,
    include: &dyn Fn(&str) -> bool,
) -> Result<BTreeMap<String, String>> {
    let out = read(root, &["ls-tree", "-rz", base, "--", "."])?;
    let mut files = BTreeMap::new();
    for record in std::str::from_utf8(&out)?.split_terminator('\0') {
        let (header, name) = record.split_once('\t').context("Invalid Git tree")?;
        let mut parts = header.split_whitespace();
        if matches!(parts.next(), Some("100644" | "100755")) && include(name) {
            files.insert(
                name.into(),
                parts.last().context("Missing Git object")?.into(),
            );
        }
    }
    Ok(files)
}

/// One persistent reader, with the same per-blob limit as filesystem scans.
pub struct Reader {
    child: Child,
    output: BufReader<ChildStdout>,
}

impl Reader {
    pub fn new(root: &Path) -> Result<Self> {
        let mut child = git(root)
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let output = BufReader::new(child.stdout.take().unwrap());
        Ok(Self { child, output })
    }

    pub fn source(&mut self, oid: &str, lang: Language) -> Result<String> {
        writeln!(self.child.stdin.as_mut().unwrap(), "{oid}")?;
        let mut header = String::new();
        self.output.read_line(&mut header)?;
        let mut fields = header.split_whitespace();
        ensure!(
            fields.next() == Some(oid) && fields.next() == Some("blob"),
            "Unavailable Git blob"
        );
        let size = fields
            .next()
            .context("Missing blob length")?
            .parse::<u64>()?;
        ensure!(size <= discovery::LIMIT, "Base exceeds the 1 MB file limit");
        let mut bytes = vec![0; size as usize + 1];
        self.output.read_exact(&mut bytes)?;
        ensure!(bytes.pop() == Some(b'\n'), "Truncated Git blob");
        discovery::decode(&bytes, lang == Language::Python)
    }
}
impl Drop for Reader {
    fn drop(&mut self) {
        self.child.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// NUL-delimited paths also support spaces, tabs and embedded newlines.
pub fn history(root: &Path, base: &str) -> Result<Vec<u8>> {
    read(
        root,
        &[
            "log",
            "--no-merges",
            "--no-show-signature",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--relative",
            "--max-count=100",
            "--name-only",
            "-z",
            "--format=%x00%H%x00%s",
            base,
            "--",
            ".",
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revisions_cannot_select_options_or_multiple_objects() {
        for name in ["", "--help", "main\nHEAD", "branch\0"] {
            let err = resolve(Path::new("."), name).unwrap_err();
            assert_eq!(err.to_string(), "Invalid base revision");
        }
    }
}
