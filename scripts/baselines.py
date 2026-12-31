"""Rebuild pinned static scans without installing or running upstream code."""
import argparse
import hashlib
from html import escape
import json
from pathlib import Path, PurePosixPath
import re
import shutil
import subprocess
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "baselines"
MANIFEST = json.loads((OUT / "projects.json").read_text(encoding="utf-8"))
BINARY = ROOT / "target/release/airforcode"
POLICY = json.loads((ROOT / "src/rubric.json").read_bytes())


def slug(entry):
    repo = entry["repo"]
    if not re.fullmatch(r"[\w.-]+/[\w.-]+", repo) or not re.fullmatch("[0-9a-f]{40}", entry["commit"]):
        raise ValueError("Invalid GitHub pin")
    return repo.split("/")[1]


def archive_path(name):
    path = PurePosixPath(name)
    if path.is_absolute() or len(path.parts) < 2:
        raise ValueError("Unexpected archive path")
    if ".." in path.parts or "\\" in name:
        raise ValueError("Unexpected archive path")
    return path.parts[1:]


def sources(entry, archive, folder):
    if not archive.is_file():
        url = f"https://codeload.github.com/{entry['repo']}/tar.gz/{entry['commit']}"
        subprocess.run(["curl", "-fsSL", "--proto", "=https", "--retry", "2",
                        "--max-time", "120", url, "-o", str(archive)], check=True)
    if hashlib.sha256(archive.read_bytes()).hexdigest() != entry["sha256"]:
        raise ValueError(f"Archive checksum mismatch for {entry['repo']}. Verify the upstream snapshot.")
    with tarfile.open(archive, "r:gz") as tar:
        for member in tar:
            if not member.isfile():
                continue
            target = folder.joinpath(*archive_path(member.name))
            target.parent.mkdir(parents=True, exist_ok=True)
            with tar.extractfile(member) as content, target.open("xb") as dest:
                shutil.copyfileobj(content, dest)


def scan_args(entry, folder, binary=BINARY):
    command = [str(binary), str(folder.resolve()), "--language", entry["language"]]
    for pattern in MANIFEST["exclude"]:
        command.extend(["--exclude", pattern])
    return command


def run(entry, folder):
    result = subprocess.run(scan_args(entry, folder) + ["--json", "-"], stdout=subprocess.PIPE)
    if result.returncode:
        if result.stdout:
            print(json.loads(result.stdout)["issues"][:8])
        raise RuntimeError(f"Refusing to record partial scan of {entry['repo']}")
    report = json.loads(result.stdout)
    report["source"] = entry
    return report


def valid_profile(profile, weights):
    dims = profile["dimensions"]
    if len(dims) != len(weights) or {d["id"]: d["weight"] for d in dims} != weights:
        return False
    if any(not 0 <= d["score"] <= 100 or not d["evidence"] for d in dims):
        return False
    total = sum(round(d["score"] * 10) * d["weight"] for d in dims)
    return sum(weights.values()) == 100 and (total + 50) // 100 / 10 == profile["score"]


def valid_profiles(report):
    policy = POLICY["readiness"]
    result = report["readiness"]
    if report.get("scoreGuide") != POLICY["scoreGuide"]:
        return False
    if result["status"] != "complete" or result["version"] != policy["version"]:
        return False
    for audience in ("ai", "human"):
        weights = {k: item[audience] for k, item in policy["dimensions"].items() if item[audience]}
        if not valid_profile(result[audience], weights):
            return False
    return True


def validate(entry, report):
    def require(condition, reason):
        if not condition:
            raise ValueError(f"Inconsistent baseline for {entry['repo']} ({reason})")

    files = report["files"]
    require(files and not report["issues"], "empty or incomplete scan")
    require(valid_profiles(report), "readiness profile")
    require(report["source"] == entry and report["project"] == slug(entry), "source")
    require(report["scope"] == dict(languages=[entry["language"]], exclude=MANIFEST["exclude"]), "scope")
    require(all(f["language"] == entry["language"] and f["coverage"] is None for f in files), "file scope")

    for key, value in expected_summary(files).items():
        require(report["summary"][key] == value, key)


def expected_summary(files):
    counts = {p: sum(f["priority"] == p for f in files) for p in ("High", "Guided", "Routine")}
    if sum(counts.values()) != len(files):
        raise ValueError("Inconsistent baseline priorities")
    return dict(files=len(files), counts=counts, sloc=sum(f["sloc"] for f in files),
                score=round(10 * sum(f["score"] for f in files) / len(files)) / 10,
                supported=sum(bool(f["tests"]) for f in files))


def encode(obj):
    return json.dumps(obj, indent=2, ensure_ascii=False) + "\n"


def embed(obj):
    return json.dumps(obj, ensure_ascii=False, separators=(",", ":")).replace("<", r"\u003c")


def guide(rows):
    before, rest = (OUT / "README.md").read_text(encoding="utf-8").split("<!-- BEGIN RESULTS -->")
    _, after = rest.split("<!-- END RESULTS -->")
    files = sum(row["files"] for row in rows)
    lines = sum(row["sloc"] for row in rows)
    high = sum(row["counts"]["High"] for row in rows)
    table = [
        f"Across {len(rows)} releases, the scanner scored **{files:,} files** "
        f"containing **{lines:,} source lines**. **{high} files** reached high priority.",
        "",
        "| Language | Source release | AI readiness | Human readiness | Code Structure Score | Files | High | Guided | Routine | Test links | Evidence |",
        "|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|",
    ]
    for row in rows:
        name = row["repo"].split("/")[1]
        counts = row["counts"]
        source = f"https://github.com/{row['repo']}/tree/{row['commit']}"
        table.append(f"| {row['language']} | [{row['repo']} {row['tag']}]({source}) "
                     f"| {row['aiScore']:.1f} | {row['humanScore']:.1f} "
                     f"| {row['score']:.1f} | {row['files']} | {counts['High']} | {counts['Guided']} "
                     f"| {counts['Routine']} | {row['supported']} | [Report]({name}.html) · [JSON]({name}.json) |")
    return before + "<!-- BEGIN RESULTS -->\n" + "\n".join(table) + "\n<!-- END RESULTS -->" + after


def save(reports, check):
    assets = ROOT / "readiness/web"
    read = lambda filename: (assets / filename).read_text(encoding="utf-8")
    page = read("index.html")
    for tag, name in (("STYLE", "report.css"), ("SCRIPT", "report.js"), ("VIEWER", "viewer.js")):
        page = page.replace(f"<!--{tag}-->", read(name))
    index = (ROOT / "scripts/benchmark.html").read_text(encoding="utf-8")
    rows, outputs = [], {}
    for name, report in reports.items():
        source = report["source"]
        stats = report["summary"]
        first = report["files"][0]
        rows.append(dict(repo=source["repo"], language=source["language"], tag=source["tag"],
                         commit=source["commit"], engine=report["engine"], tests=report["tests"],
                         aiScore=report["readiness"]["ai"]["score"], humanScore=report["readiness"]["human"]["score"],
                         firstReview=first["path"], **stats))
        outputs[name + ".json"] = encode(report)
        outputs[name + ".html"] = page.replace("<!--DATA-->", embed(report))
    outputs["summary.json"] = encode(rows)
    descriptions = "".join(
        f"<div><dt>{escape(item['label'])}</dt><dd>{escape(item['description'])}</dd></div>"
        for item in POLICY["scoreGuide"].values())
    outputs["index.html"] = index.replace("<!--GUIDE-->", descriptions).replace("<!--BASELINES-->", embed(rows))
    outputs["README.md"] = guide(rows)
    for name, content in outputs.items():
        path = OUT / name
        if check:
            if not path.exists() or path.read_text(encoding="utf-8") != content:
                raise SystemExit(f"Baseline differs at {path}. Inspect changes before refreshing.")
        else:
            path.write_text(content, encoding="utf-8")
    print("Verified" if check else "Wrote", len(rows), "complete project reports and index.")


def capture(entry, folder, cache, prior):
    sources(entry, cache / (folder.name + ".tar.gz"), folder)
    report = run(entry, folder)
    if prior.is_file():
        # An identical rescan keeps the original capture time.
        old = json.loads(prior.read_bytes())
        if dict(report, created=old["created"]) == old:
            return old
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archives", type=Path, help="Use a local archive cache")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="Rescan all snapshots without updating")
    mode.add_argument("--check-index", action="store_true", help="Verify saved artifacts offline")
    args = parser.parse_args()
    reports = {}
    with tempfile.TemporaryDirectory() as temp:
        for entry in MANIFEST["projects"]:
            name = slug(entry)
            if name in reports:
                raise ValueError(f"Repeated project slug {name}")
            prior = OUT / (name + ".json")
            if args.check_index:
                report = json.loads(prior.read_bytes())
            else:
                folder = Path(temp) / name
                cache = args.archives or Path(temp)
                cache.mkdir(exist_ok=True, parents=True)
                report = capture(entry, Path(temp) / name, cache, prior)
            validate(entry, report)
            reports[name] = report
            print(f"{entry['repo']:<22} {report['summary']['score']:5.1f}  "
                  f"{len(report['files']):4} files", flush=True)
    save(reports, args.check or args.check_index)


if __name__ == "__main__":
    main()
