"""Public scan API and like-for-like comparisons."""

import ast
from collections import Counter, defaultdict
from datetime import datetime, timezone
from pathlib import Path

from . import __version__, parsers, polyglot
from .profiles import assess_project
from .coverage_data import attach_coverage
from .discovery import LANGUAGES, inventory, language_of, project_signals, read_json, read_source
from .links import has_cases, references, test_module
from .project_links import connect_all, module_definition
from .rules import PRIORITIES, SCHEMA, SCORE_GUIDE, assess, language_limits, rubric, test_signal
from .structure import find_duplicates, inspect_tree


def summarize(files):
    scores = [file["score"] for file in files]
    counts = Counter(file["priority"] for file in files)
    return dict(
        score=round(sum(scores) / len(scores), 1) if scores else None,
        sloc=sum(file["sloc"] for file in files),
        files=len(files),
        checks=sum(len(file["checks"]) for file in files),
        findings=sum(len(file["findings"]) for file in files),
        supported=sum(test_signal(file) for file in files),
        counts={name: counts[name] for name in PRIORITIES},
    )


def baseline_files(previous):
    if previous.get("schema") != SCHEMA or previous.get("rubric") != rubric():
        raise ValueError("Baseline must use the same readiness schema and scoring rules.")
    if previous.get("languageLimits") != language_limits():
        raise ValueError("Baseline has different language-specific thresholds.")
    try:
        old = {item["path"]: item for item in previous["files"]}
        if not old or any(type(item["score"]) is not int or not 0 <= item["score"] <= 100
                          or item["priority"] not in PRIORITIES for item in old.values()):
            raise ValueError
    except (KeyError, TypeError, ValueError):
        raise ValueError("Invalid or empty baseline file list.") from None
    return old


def change(file, before):
    if before is None:
        file["change"] = {"new": True}
        return file["priority"] == "High"
    delta = file["score"] - before["score"]
    file["change"] = dict(new=False, delta=delta, previous=before["priority"])
    return delta < 0 or PRIORITIES.index(file["priority"]) < PRIORITIES.index(before["priority"])


def compare(report, previous):
    old = baseline_files(previous)
    matched = 0
    regressions = []
    for file in report["files"]:
        path = file["path"]
        before = old.pop(path, None)
        matched += int(before is not None)
        if change(file, before):
            regressions.append(path)
    if not matched:
        raise ValueError("No shared paths with baseline. Compare the same project and scan root.")
    report["comparison"] = dict(matched=matched, removed=sorted(old), regressions=regressions,
                                added=len(report["files"]) - matched)


class Analysis:
    def __init__(self, project):
        self.project = project
        self.issues = []
        self.files = {}
        self.tests = {}
        self.imports = {}
        self.bodies = defaultdict(list)
        self.empty = 0
        self.modules = {}

    def read(self, path, item):
        try:
            if item.name == "go.mod":
                self.modules[path.rpartition("/")[0]] = module_definition(item)
            else:
                self.add(path, read_source(item))
        except (OSError, ValueError, SyntaxError, RecursionError, LookupError, OverflowError) as error:
            reason = getattr(error, "msg", None) or getattr(error, "strerror", None) or str(error)
            line = getattr(error, "lineno", None)
            self.issues.append(dict(path=path, reason=f"Line {line}: {reason}" if line else reason))

    def python(self, path, source, local):
        tree = ast.parse(source, filename=path)
        # Compilation catches out-of-scope return, break and nonlocal statements.
        # The resulting code object is discarded, never executed.
        compile(tree, path, "exec", dont_inherit=True)
        refs = references(path, tree)
        if test_module(path):
            if has_cases(tree):
                self.tests[path] = refs
            return
        return inspect_tree(path, tree, source, local), refs

    def native(self, path, source, local):
        root = parsers.parse(path, source)
        refs = parsers.module_refs(root)
        if parsers.test_path(path):
            if parsers.has_tests(root):
                self.tests[path] = refs
            return
        return polyglot.inspect_tree(path, language_of(path), root, local), refs

    def add(self, path, source):
        local = defaultdict(list)
        analyzer = self.python if language_of(path) == "Python" else self.native
        parsed = analyzer(path, source, local)
        if parsed is None:
            return
        file, refs = parsed
        file.setdefault("language", language_of(path))
        file.setdefault("checks", [])
        if not file["sloc"]:
            self.empty += 1
            return
        self.files[path] = file
        self.imports[path] = refs
        for key, entries in local.items():
            self.bodies[key].extend(entries)

    def finish(self, paths):
        connect_all(self.files, self.imports, self.tests, self.project, self.modules)
        find_duplicates(self.bodies)
        for file in self.files.values():
            assess(file)
        files = sorted(self.files.values(), key=lambda item: (
            PRIORITIES.index(item["priority"]), item["score"], item["path"]))
        return dict(
            schema=SCHEMA, project=self.project, created=datetime.now(timezone.utc).isoformat(),
            rubric=rubric(), languageLimits=language_limits(), summary=summarize(files),
            scoreGuide={key: dict(value) for key, value in SCORE_GUIDE.items()},
            languages={lang: summarize([f for f in files if f["language"] == lang])
                       for lang in sorted({f["language"] for f in files})},
            files=files, issues=self.issues,
            tests=len(self.tests), empty=self.empty, signals=project_signals(paths),
        )


def selected_languages(languages):
    if isinstance(languages, str):
        languages = [languages]
    selected = {name.lower() for name in (languages or LANGUAGES)}
    if not selected.issubset({name.lower() for name in LANGUAGES}):
        raise ValueError("Unsupported language. Choose Python, JavaScript, TypeScript or Go.")
    return selected


def collect(result, target, root, exclude, selected):
    paths = []
    for item in inventory(target, exclude, result.issues):
        path = item.relative_to(root).as_posix()
        paths.append(path)
        language = language_of(item)
        if item.name == "go.mod" and "go" in selected:
            result.read(path, item)
        elif language and language.lower() in selected:
            result.read(path, item)
    return paths


def scan(target=".", *, exclude=(), coverage=None, baseline=None, languages=None):
    """Read a source file or directory, returning JSON-compatible evidence and scores."""
    target = Path(target).expanduser()
    if target.is_symlink():
        raise ValueError("Pass the real project path instead of a symbolic link.")
    target = target.resolve()
    root = target.parent if target.is_file() else target
    result = Analysis(target.name or str(target))
    paths = collect(result, target, root, exclude, selected_languages(languages))
    if coverage:
        attach_coverage(result.files, root, coverage, result.modules)
    report = result.finish(paths)
    report["engine"] = f"python/{__version__}"
    report["readiness"] = assess_project(report, root, paths, target.is_file())
    if baseline:
        compare(report, read_json(baseline))
    return report
