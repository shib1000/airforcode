"""Read-only, project-level readiness measurements for the reference scanner."""
from pathlib import PurePosixPath
import re

from .discovery import read_source
from .rules import COVERAGE_MIN, READINESS, test_signal

PATTERNS = {key: re.compile(pattern, re.I) for key, pattern in READINESS["patterns"].items()}
README = {"readme", "readme.md", "readme.rst", ".github/readme.md"}
CONTRIBUTOR = {"contributing", "contributing.md", "contributing.rst", ".github/contributing.md"}


def hits(text):
    matched = {key for key, pattern in PATTERNS.items() if pattern.search(text)}
    if sum(any(c.isalnum() for c in word) for word in text.split()) >= READINESS["minGuideWords"]:
        matched.add("words")
    return matched


def contributor_section(text):
    start = PATTERNS["contribute"].search(text)
    if not start:
        return ""
    lines = text[start.start():].splitlines()
    depth = len(lines[0].lstrip().split()[0])
    for index, line in enumerate(lines[1:], 1):
        level = len(line.lstrip()) - len(line.lstrip().lstrip("#"))
        if 0 < level <= depth:
            return "\n".join(lines[:index])
    return "\n".join(lines)


def read_guides(root, signals):
    docs, contributors, agents = set(), set(), {}
    paths = signals[2]["paths"] + signals[3]["paths"]
    maximum = READINESS["maxGuides"]
    if len(paths) > maximum:
        raise ValueError(f"More than {maximum} guides found. Narrow the scan scope.")
    for path in paths:
        try:
            text = read_source(root / path)
            if "\0" in text:
                raise ValueError("Unexpected NUL")
        except (OSError, ValueError):
            raise ValueError(f"Cannot read {path} as a UTF-8 guide within the 1 MB limit.") from None
        lower = path.lower()
        if lower in README:
            docs.update(hits(text))
            contributors.update(hits(contributor_section(text)))
        elif lower in CONTRIBUTOR:
            contributors.update(hits(text))
        else:
            parent = "." if lower == ".github/copilot-instructions.md" else str(PurePosixPath(path).parent)
            agents.setdefault(parent, set()).update(hits(text))
    return docs, contributors, agents


def check_line(label, found):
    return ("Found" if found else "Missing") + " · " + label


def ratio(matched, possible, evidence):
    return (matched * 1000 + possible // 2) // possible, evidence


def guide_values(files, docs, contributors, agents):
    result = {}
    for key, criteria in READINESS["docChecks"].items():
        if key == "instructions":
            counts = [sum(any(k in agents.get(str(parent), ()) for parent in PurePosixPath(f["path"]).parents)
                          for f in files) for k in criteria]
            evidence = [f"{label} · {count}/{len(files)} files in scope"
                        for label, count in zip(criteria.values(), counts)]
            result[key] = ratio(sum(counts), len(criteria)*len(files), evidence)
        else:
            present = docs if key == "documentation" else contributors
            evidence = [check_line(label, k in present) for k, label in criteria.items()]
            result[key] = ratio(len(present.intersection(criteria)), len(criteria), evidence)
    return result


def setup(paths, signals):
    checks = {s["label"]: next(iter(s["paths"]), None) for s in signals[:2]}
    names = {PurePosixPath(p).name.lower(): p for p in sorted(paths)}
    for label, options in READINESS["setupFiles"].items():
        checks[label] = next((names[n] for n in options if n in names), None)
    return ratio(sum(bool(p) for p in checks.values()), len(checks), [
        f"{label} · {path}" if path else check_line(label, False) for label, path in checks.items()])


def context(files):
    lines, imports = READINESS["maxLines"], READINESS["maxImports"]
    small = sum(f["sloc"] <= lines for f in files)
    local = sum(len(f["imports"]) <= imports for f in files)
    n = len(files)
    return ratio(small + local, 2*n, [
        f"{small}/{n} files have at most {lines} source lines",
        f"{local}/{n} files have at most {imports} direct local imports"])


def tests(files):
    supplied = sum(f["coverage"] is not None for f in files)
    covered = sum(bool(f["coverage"] is not None and test_signal(f)) for f in files)
    linked = sum(f["coverage"] is None and bool(f["tests"]) for f in files)
    evidence = []
    if supplied < len(files):
        evidence.append(f"{linked} of {len(files)-supplied} files without coverage have a candidate test link")
    if supplied:
        evidence.append(f"{covered} of {supplied} files with coverage meet the {COVERAGE_MIN}% statement threshold")
    else:
        evidence.append("No statement coverage was supplied.")
    evidence.append("This measures static test evidence. Tests were not run.")
    return ratio(covered + linked, len(files), evidence)


def profile(audience, values):
    dimensions, total = [], 0
    for key, rule in READINESS["dimensions"].items():
        weight = rule[audience]
        if weight:
            tenths, evidence = values[key]
            total += tenths * weight
            dimensions.append(dict(id=key, label=rule["label"], weight=weight, score=tenths / 10,
                                   evidence=evidence, action=rule["action"]))
    return dict(score=((total + 50) // 100) / 10, dimensions=dimensions)


def unavailable(status, message):
    return dict(version=READINESS["version"], status=status, message=message,
                ai=dict(score=None, dimensions=[]), human=dict(score=None, dimensions=[]))


def assess_project(report, root, paths, single):
    files, stats = report["files"], report["summary"]
    if not files:
        return unavailable("empty", "No application files could be scored.")
    if report["issues"]:
        return unavailable("partial", "Readiness needs a complete scan. Check skipped files.")
    if single:
        return unavailable("single-file", "Scan a directory to assess project readiness.")
    try:
        guides = read_guides(root, report["signals"])
    except ValueError as exc:
        return unavailable("partial", str(exc))
    values = guide_values(files, *guides)
    values["structure"] = round(stats["score"] * 10), [
        f"File scores averaged · {len(files)}", f"{stats['findings']} structural findings"]
    values.update(tests=tests(files), setup=setup(paths, report["signals"]), context=context(files))
    return dict(version=READINESS["version"], status="complete",
                ai=profile("ai", values), human=profile("human", values))
