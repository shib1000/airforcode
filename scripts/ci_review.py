"""Match this project's Rust tests and publish a bounded, excerpt-free PR summary."""
from collections import Counter
import json
from pathlib import Path
import re
import sys


def matches_totals(line, cases):
    totals = re.match(r"test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; "
                      r"(\d+) ignored; 0 measured; 0 filtered out;", line)
    counts = Counter(cases.values())
    expected = (counts["passed"], counts["failed"], counts["skipped"])
    return (totals and cases and tuple(map(int, totals.groups()[1:])) == expected
            and (totals[1] == "FAILED") == bool(counts["failed"]))


def read_cases(block):
    cases = {}
    for line in block:
        if line.startswith("test result:"):
            return cases if matches_totals(line, cases) else None
        if line.startswith("test "):
            case = re.fullmatch(r"test ([\w:]+) \.\.\. (ok|FAILED|ignored)(?:, .*)?", line)
            if not case or case[1] in cases:
                return None
            cases[case[1]] = {"ok": "passed", "FAILED": "failed", "ignored": "skipped"}[case[2]]
    return None


def completed_runs(log):
    """Accept only a complete libtest block with consistent totals, once per binary."""
    blocks = {}
    block = None
    for raw in log:
        line = raw.rstrip()
        if line.lstrip().startswith("Running "):
            header = re.fullmatch(r"\s*Running (unittests src/main\.rs|tests/\w+\.rs) \(.+\)", line)
            block = None
            if header:
                block = [] if header[1] not in blocks else None
                blocks[header[1]] = block
        elif block is not None:
            block.append(line)
    return {key: cases for key, block in blocks.items() if (cases := read_cases(block or ()))}


def unit_selector(path, name):
    modules = path[4:-3].split("/")
    if modules[-1] == "mod" or path == "src/main.rs":
        modules.pop()
    return "::".join(modules + [name])


def observed_status(test, runs):
    path, name = test["path"], test["name"]
    if path.startswith("src/") and path.endswith(".rs") and name:
        return runs.get("unittests src/main.rs", {}).get(unit_selector(path, name))
    cases = runs.get(path)
    if not cases:
        return None
    if name:
        return cases.get(name)
    return next(status for status in ("failed", "skipped", "passed") if status in cases.values())


def observations(report, log):
    review = report["review"]
    runs = completed_runs(log)
    tests = []
    for key, test in review["tests"].items():
        status = observed_status(test, runs)
        if status:
            tests.append({"id": key, "status": status})
    return {"snapshot": review["snapshot"], "tests": tests}


def label(text):
    # Paths, test names and symbols are untrusted. Keep them on one line,
    # inside an inline code span, with no embedded delimiters or raw HTML.
    return "`" + re.sub(r"[^\w ,.:+/()#-]", "?", str(text))[:160] + "`"


def details(item):
    risks = sorted({signal["kind"] for signal in item.get("behaviorChanges", [])})
    api = [label(change['symbol']) + " " + label(", ".join(change["reasons"]))
           for change in item["apiChanges"][:3]]
    if item["needsTest"]:
        risks.append("test gap")
    history = item.get("history", {}).get("correctionCommits")
    return " | ".join([
        label(item["path"]),
        ", ".join(api) or "—",
        label(", ".join(risks)) if risks else "—",
        str(int(history)) if history is not None else "—"
    ])


def add_findings(lines, changes):
    if changes:
        lines.extend(["", "### Static findings", "",
                      "| File | API to review | Behaviors to check | Possible fix commits |",
                      "|---|---|---|---:|"])
        ordered = sorted(changes, key=lambda c: (not c["apiChanges"], not c["needsTest"]))
        lines.extend("| " + details(c) + " |" for c in ordered[:20])
        if len(ordered) > 20:
            lines.append(f"\n{len(ordered)-20} additional changes omitted.")


def regression_count(review):
    """Without a base observation, zero confirmed regressions can be misleading."""
    confirmed = len(review["counts"]["regressions"])
    if confirmed:
        return str(confirmed)
    compared = any(t.get("previous") == "passed" and t["status"] in {"passed", "failed"}
                   for t in review["tests"].values())
    return "0" if compared else "No base comparison"


def summarize(report):
    review = report["review"]
    counts = review["counts"]
    changes = review["changes"]
    if report["issues"] or review["status"] == "incomplete":
        raise ValueError("Incomplete scan")
    api = sum(len(c["apiChanges"]) for c in changes)
    lines = ["## AIR change review", "",
             f"**Verification** {label(review['status'])} · {len(changes)} changed files · {api} possible API changes",
             "", "Only imported runner observations count as passes or failures.", "",
             "| Passed | Failed | Pending | Skipped | Previously passing tests now failing |",
             "|---:|---:|---:|---:|---:|",
             "| " + " | ".join(str(int(counts[k])) for k in ("passed", "failed", "pending", "skipped"))
             + f" | {regression_count(review)} |"]
    add_findings(lines, changes)
    checks = sorted(review["tests"].items(),
                    key=lambda pair: {"failed": 0, None: 1, "skipped": 2, "passed": 3}[pair[1]["status"]])
    if checks:
        lines.extend(["", "### Checks to review", ""])
        lines.extend(f"- {label(t['status'] or 'pending')} {label(name)}" for name, t in checks[:12])
    lines.extend(["", "Review affected callers and preserve existing behavior. Run the suggested checks and the full CI suite."])
    return "\n".join(lines) + "\n"


def main(args):
    if len(args) == 4 and args[1] == "--observations":
        with Path(args[3]).open(encoding="utf-8", errors="replace") as stream:
            print(json.dumps(observations(json.loads(Path(args[2]).read_bytes()), stream)))
    elif len(args) == 2:
        sys.stdout.write(summarize(json.loads(Path(args[1]).read_bytes())))
    else:
        sys.exit("Usage: ci_review.py REPORT or ci_review.py --observations PLAN CARGO_LOG")


if __name__ == "__main__":
    try:
        main(sys.argv)
    except (ValueError, TypeError, KeyError, OSError):
        sys.exit("Unable to summarize AIR change review")
