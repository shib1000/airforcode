"""Human-readable summaries and portable HTML reports."""

import json
from importlib.resources import files

from .rules import RULES


def as_json(report):
    return json.dumps(report, ensure_ascii=True, allow_nan=False, indent=2) + "\n"


def as_html(report):
    assets = files("readiness") / "web"
    page = (assets / "index.html").read_text(encoding="utf-8")
    for tag, name in (("STYLE", "report.css"), ("SCRIPT", "report.js"), ("VIEWER", "viewer.js")):
        page = page.replace(f"<!--{tag}-->", (assets / name).read_text(encoding="utf-8"))
    # Do this last so repository names and paths never become HTML or template tokens.
    payload = json.dumps(report, ensure_ascii=True, allow_nan=False).replace("<", "\\u003c")
    return page.replace("<!--DATA-->", payload)


def change_note(file):
    change = file.get("change")
    if not change:
        return ""
    if change["new"]:
        return " (new file)"
    return f" ({change['delta']:+d}, previously {change['previous']})"


def file_count(n):
    return f"{n} file" if n == 1 else f"{n} files"


def file_details(file):
    yield f"\n{file['priority']:<8} {file['score']:>3}  {file['path']}{change_note(file)}"
    if file["reasons"]:
        yield "  " + " · ".join(file["reasons"])
    if file["tests"]:
        yield "  Test candidate: " + file["tests"][0]
    for test in file.get("indirectTests", []):
        yield "  Indirect test candidate (unscored): " + test
    for note in file["checks"]:
        yield f"  L{note['line']} {note['title']} · {note['action']}"
    for item in file["findings"]:
        rule = RULES[item["rule"]]
        yield (f"  L{item['line']} {item['scope']}  {rule.title} "
               f"({item['value']} {rule.unit}, -{item['points']})")
        yield "    " + item.get("action", rule.action)
        if item["peer"]:
            yield "    Related file: " + item["peer"]


def readiness_summary(assessment, guide):
    if "message" in assessment:
        yield "AI and human readiness unavailable. " + assessment["message"]
        return
    yield "Each readiness score combines six dimensions. Code structure supplies 25% of each."
    for key in ("ai", "human"):
        profile = assessment[key]
        yield f"\n{guide[key]['label']}  {profile['score']:.1f}/100"
        yield guide[key]["description"]
        dimensions = profile["dimensions"]
        for item in dimensions:
            yield f"  {item['label']:<23} {item['score']:>5.1f} / 100   weight {item['weight']:>2}%"
        gap = max(reversed(dimensions), key=lambda d: round(1000 - d["score"] * 10) * d["weight"])
        if gap["score"] < 100:
            yield "  Next step · " + gap["action"]


def summary(report):
    guide = report["scoreGuide"]
    stats = report["summary"]
    score = stats["score"]
    files = report["files"]

    yield f"AIR for Code  /  {report['project']}"
    if score is None:
        yield "Inconclusive. No non-empty supported application files were analyzed."
    else:
        yield f"{guide['structure']['label']} {score:g}/100  |  {file_count(len(files))}  |  {stats['sloc']} source lines"
        yield guide["structure"]["description"]
        for name, group in report["languages"].items():
            yield f"  {name}  {file_count(group['files'])} · {group['score']:g}/100"
        yield "  ".join(f"{name} {count}" for name, count in stats["counts"].items())
        yield f"Test evidence {stats['supported']}/{len(files)} files. No tests were executed."
    yield from readiness_summary(report["readiness"], guide)
    for file in files:
        yield from file_details(file)
    if "comparison" in report:
        result = report["comparison"]
        yield (f"\n{result['matched']} matched, {result['added']} added, "
               f"{len(result['removed'])} missing, {len(result['regressions'])} regressions")
        yield from (f"  Regression: {path}" for path in result["regressions"])
    for issue in report["issues"]:
        yield f"Skipped {issue['path']} — {issue['reason']}"


def terminal(report):
    def printable(line):
        prefix = "\n" if line.startswith("\n") else ""
        return prefix + "".join(c if c.isprintable() else "?" for c in line[len(prefix):])

    return "\n".join(map(printable, summary(report)))
