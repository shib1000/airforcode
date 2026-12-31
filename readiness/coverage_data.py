"""Read existing statement counts. Never run test tools on a scanned project."""

from collections import defaultdict
import json
from pathlib import Path
import re

from .project_links import go_name

BLOCK = re.compile(r"^(.+):(\d+\.\d+,\d+\.\d+)\s+(\d+)\s+(\d+)$")


def counts(total, covered):
    if type(total) is not int or type(covered) is not int or not 0 <= covered <= total:
        raise ValueError("Invalid statement counts.")
    return dict(total=total, covered=covered)


def go_profile(lines):
    blocks = defaultdict(dict)
    if lines[0].strip() not in ("mode: set", "mode: count", "mode: atomic"):
        raise ValueError("Unknown Go coverage mode.")
    for row in lines[1:]:
        if not row.strip():
            continue
        match = BLOCK.fullmatch(row.strip())
        if not match:
            raise ValueError("Malformed Go coverage block.")
        path, span, n, hits = match.groups()
        previous = blocks[path].get(span)
        if previous and previous[0] != int(n):
            raise ValueError("Conflicting Go coverage blocks.")
        blocks[path][span] = int(n), bool(int(hits) or (previous and previous[1]))
    for path, entries in blocks.items():
        total = sum(n for n, _ in entries.values())
        covered = sum(n for n, hit in entries.values() if hit)
        yield path, counts(total, covered)


def istanbul(entry):
    if not isinstance(entry, dict):
        raise ValueError("Invalid Istanbul coverage entry.")
    if "statements" in entry:
        summary = entry["statements"]
        return counts(summary["total"], summary["covered"])
    values = list(entry["s"].values())
    if any(type(n) is not int or n < 0 for n in values):
        raise ValueError("Invalid Istanbul statement hits.")
    return counts(len(values), sum(n > 0 for n in values))


def read_report(path):
    raw = Path(path).read_text(encoding="utf-8-sig").strip()
    if raw.startswith("mode:"):
        yield from go_profile(raw.splitlines())
        return
    data = json.loads(raw)
    if not isinstance(data, dict):
        raise ValueError("Expected coverage JSON or a Go coverprofile.")
    try:
        if "files" in data:
            for name, item in data["files"].items():
                summary = item["summary"]
                yield name, counts(summary["num_statements"], summary["covered_lines"])
        else:
            for name, item in data.items():
                if name != "total":
                    yield name, istanbul(item)
    except (KeyError, TypeError, AttributeError):
        raise ValueError(f"Malformed coverage data in {path}") from None


def coverage_target(name, root, packages):
    name = name.replace("\\", "/")
    if name in packages:
        return packages[name]
    try:
        return (root / name).resolve().relative_to(root).as_posix()
    except ValueError:
        return None


def attach_coverage(files, root, paths, modules):
    packages = {go_name(path, modules): path for path in files if path.endswith(".go")}
    for path in paths if isinstance(paths, (list, tuple)) else [paths]:
        matched = False
        for name, entry in read_report(path):
            target = coverage_target(name, root, packages)
            if target not in files:
                continue
            if files[target]["coverage"] is not None:
                raise ValueError(f"Overlapping coverage for {target}. Supply one result per file.")
            files[target]["coverage"] = entry
            matched = True
        if not matched:
            raise ValueError(f"No matching paths in {path}. Check the scan root and Go module name.")
