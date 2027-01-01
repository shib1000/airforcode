"""Bounded file reads for local source analysis and optional coverage evidence."""

import json
import os
from fnmatch import fnmatchcase
from pathlib import Path, PurePosixPath
from tokenize import detect_encoding
from io import BytesIO

IGNORED = {".toolchain", "target", ".git", ".hg", ".svn", ".tox", ".venv", ".env", "venv", ".nox",
           ".eggs", "site-packages", "node_modules", "vendor", "build", "dist",
           "__pycache__", ".cache", ".mypy_cache", ".pytest_cache", ".ruff_cache", ".next", ".nuxt", "coverage", ".turbo", ".yarn", ".svelte-kit"}
LIMIT = 1_000_000
EXTENSIONS = {
    ".py": "Python", ".js": "JavaScript", ".jsx": "JavaScript",
    ".mjs": "JavaScript", ".cjs": "JavaScript", ".ts": "TypeScript",
    ".tsx": "TypeScript", ".mts": "TypeScript", ".cts": "TypeScript", ".go": "Go",
}
LANGUAGES = tuple(dict.fromkeys(EXTENSIONS.values()))


def language_of(path):
    return EXTENSIONS.get(PurePosixPath(path).suffix.lower())



def ignored(path, patterns):
    return any(part in IGNORED or part.endswith(".egg-info")
               for part in PurePosixPath(path).parts) or any(
        fnmatchcase(path, pat) or fnmatchcase(PurePosixPath(path).name, pat)
        for pat in patterns
    )


def inventory(target, patterns, issues):
    if target.is_file() and not language_of(target):
        raise ValueError("Pass a Python, JavaScript, TypeScript or Go file, or a directory.")
    if target.is_file():
        yield target
        return
    if not target.is_dir():
        raise ValueError("No such directory or file: %s" % target)

    yield from walk_tree(target, patterns, issues)


def environment(path):
    return path.name == "env" and any(
        not marker.is_symlink() and marker.exists()
        for marker in (path / "pyvenv.cfg", path / "conda-meta")
    )


def walk_tree(target, patterns, issues):
    def inaccessible(error):
        path = Path(error.filename).relative_to(target).as_posix()
        issues.append(dict(path=path, reason=error.strerror))

    def include(path):
        return not ignored(path.relative_to(target).as_posix(), patterns) and not path.is_symlink()

    for directory, dirs, names in os.walk(target, onerror=inaccessible):
        parent = Path(directory)
        dirs[:] = sorted(name for name in dirs if include(parent / name) and not environment(parent / name))
        for name in sorted(names):
            path = parent / name
            if include(path) and path.is_file():
                yield path


def read_source(path):
    with path.open("rb") as handle:
        data = handle.read(LIMIT + 1)
    if len(data) > LIMIT:
        raise ValueError("Exceeds the 1 MB file limit")
    encoding = "utf-8-sig"
    if language_of(path) == "Python":
        encoding, _ = detect_encoding(BytesIO(data).readline)
    return data.decode(encoding).replace("\r\n", "\n").replace("\r", "\n")


def signal_groups(paths):
    groups = [
        ("Setup manifest", {"pyproject.toml", "requirements.txt", "setup.py",
                            "pipfile", "setup.cfg", "environment.yml"}),
        ("CI configuration", {".gitlab-ci.yml", "jenkinsfile", ".circleci/config.yml",
                              "azure-pipelines.yml", ".travis.yml"}),
        ("Project guide", {"readme.md", "readme", "readme.rst", ".github/readme.md",
                           "contributing.md", "contributing.rst", "contributing", ".github/contributing.md"}),
        ("Agent instructions", {"agents.md", "claude.md", ".github/copilot-instructions.md"}),
    ]
    manifests, workflows, _, agents = (names for _, names in groups)
    for path in paths:
        name = path.lower()
        base = PurePosixPath(name).name
        if base in {"package.json", "go.mod", "go.work", "pyproject.toml", "cargo.toml"}:
            manifests.add(name)
        if base in {"agents.md", "claude.md"}:
            agents.add(name)
        if name.startswith(".github/workflows/") and name.endswith((".yml", ".yaml")):
            workflows.add(name)
    return groups


def project_signals(paths):
    return [dict(label=label, paths=sorted(p for p in paths if p.lower() in candidates))
            for label, candidates in signal_groups(paths)]


def read_json(path):
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        raise ValueError("Expected a JSON object in %s" % path)
    return data
