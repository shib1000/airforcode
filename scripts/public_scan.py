"""Approved, read-only scans of a single public GitHub repository."""
import gzip
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
from urllib.error import HTTPError, URLError
from urllib.parse import quote
from urllib.request import build_opener, HTTPRedirectHandler, Request

MIB = 1024 * 1024
MAX_DOWNLOAD = 32 * MIB
MAX_EXPANDED = 160 * MIB
MAX_ENTRIES = 20000
REPO = r"[a-zA-Z0-9][a-zA-Z0-9-]{0,38}/[a-zA-Z0-9_.-]{1,100}"
# OSI-approved identifiers from SPDX license-list-data v3.29.0, json/licenses.json.
LICENSES = set(Path(__file__).with_name("osi-licenses.txt").read_text().splitlines())


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None


def repository(url):
    name = url.removeprefix("https://github.com/").removesuffix("/").removesuffix(".git")
    if not url.startswith("https://github.com/") or not re.fullmatch(REPO, name):
        raise ValueError("Provide a root URL such as https://github.com/owner/repo")
    if name.split("/")[1] in {".", ".."}:
        raise ValueError("Invalid project name")
    return name


def exclusions(raw):
    """Use literal names or relative paths. Keep globs and shell syntax out of the public form."""
    if not raw.strip():
        return []
    if len(raw) > 1024:
        raise ValueError("Folder exclusions exceed 1024 characters")
    paths = []
    for item in raw.split(","):
        path = item.strip().removesuffix("/").removeprefix("./")
        if not re.fullmatch(r"[\w.][\w. /-]*", path):
            raise ValueError("Use comma-separated folder names or relative paths")
        if any(part in {"", ".", ".."} for part in path.split("/")):
            raise ValueError("Invalid folder path")
        if path not in paths:
            paths.append(path)
    return paths


def fetch(url, limit=2 * MIB, accept="application/vnd.github+json"):
    # No token, checkout credentials or redirects are used for the target.
    request = Request(url, headers={"Accept": accept, "User-Agent": "AIR-for-Code-public-scan"})
    with build_opener(NoRedirect).open(request, timeout=45) as response:
        data = response.read(limit + 1)
    if len(data) > limit:
        raise ValueError("GitHub response exceeds the scan size limit")
    return data


def license_at(api, commit):
    try:
        info = json.loads(fetch(f"{api}/license?ref={commit}"))
    except HTTPError as error:
        if error.code == 404:
            raise ValueError("No license detected at the selected commit") from error
        raise
    license_id = (info.get("license") or {}).get("spdx_id")
    if license_id not in LICENSES:
        raise ValueError("No recognized OSI-approved license at the selected commit")
    return license_id


def resolve(url):
    name = repository(url)
    api = f"https://api.github.com/repos/{name}"
    meta = json.loads(fetch(api))
    if meta.get("private") is not False or meta.get("visibility") != "public" or meta.get("disabled") is not False:
        raise ValueError("Only enabled public GitHub repositories are eligible")
    if meta["full_name"].lower() != name.lower():
        raise ValueError("Repository name changed. Use its canonical GitHub URL.")
    branch = meta["default_branch"]
    ref = quote(branch, safe="")
    commit = fetch(f"{api}/commits/{ref}", accept="application/vnd.github.sha").decode().strip()
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise ValueError("GitHub did not resolve a default-branch commit")
    return dict(repo=name, commit=commit, branch=branch, license=license_at(api, commit))


def safe_path(name):
    path = PurePosixPath(name)
    if not path.parts or path.is_absolute():
        raise ValueError("Expected a relative archive path")
    if ".." in path.parts or "\\" in name:
        raise ValueError("Unsafe archive path")
    return path


def copy_file(archive, member, relative, target):
    if member.size < 0 or member.issparse() or len(relative.parts) < 2:
        raise ValueError("Invalid archive entry")
    dest = target.joinpath(*relative.parts[1:])
    dest.parent.mkdir(parents=True, exist_ok=True)
    with archive.extractfile(member) as source, dest.open("xb") as output:
        shutil.copyfileobj(source, output)


def extract(archive, target):
    total = 0
    prefix = None
    for index, member in enumerate(archive, 1):
        if index > MAX_ENTRIES:
            raise ValueError("Too many archive entries")
        path = safe_path(member.name)
        prefix = prefix or path.parts[0]
        if path.parts[0] != prefix:
            raise ValueError("Unexpected archive root")
        if not member.isfile():
            continue
        total += member.size
        if total > MAX_EXPANDED:
            raise ValueError("Source files exceed the scan size limit")
        copy_file(archive, member, path, target)


def download(source, target):
    url = f"https://codeload.github.com/{source['repo']}/tar.gz/{source['commit']}"
    data = fetch(url, MAX_DOWNLOAD, "application/octet-stream")
    source["sha256"] = hashlib.sha256(data).hexdigest()
    packed = target.parent / "source.tar.gz"
    packed.write_bytes(data)
    # Bound decompression before tarfile can process long headers or sparse data.
    with gzip.open(packed, "rb") as compressed, tempfile.TemporaryFile() as raw:
        size = 0
        while chunk := compressed.read(MIB):
            size += len(chunk)
            if size > MAX_EXPANDED:
                raise ValueError("Expanded source archive exceeds the scan size limit")
            raw.write(chunk)
        raw.seek(0)
        with tarfile.open(fileobj=raw, mode="r:") as archive:
            extract(archive, target)


def execute(binary, target, source, version, excluded):
    work = target.parent
    env = {"HOME": str(work), "PATH": ""}
    actual = subprocess.check_output([binary, "--version"], env=env, cwd=work, timeout=10,
                                     stderr=subprocess.DEVNULL).decode().strip()
    if actual != f"airforcode {version}":
        raise ValueError("CLI version differs from the pinned release")
    name = f"{source['repo']} @ {source['commit'][:12]} · AIR v{version}"
    if excluded:
        name += " · Excluding " + ", ".join(excluded)
    command = [binary, target, "--project-name", name, "--html", "report.html", "--json", "report.json"]
    command.extend(f"--exclude={path}" for path in excluded)
    result = subprocess.run(command, env=env, cwd=work, timeout=180,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if result.returncode not in (0, 2) or not (work / "report.json").exists():
        raise ValueError("AIR could not generate a report")
    report = json.loads((work / "report.json").read_bytes())
    if report["engine"] != f"rust/{version}":
        raise ValueError("Unexpected report engine")
    if report["scope"]["exclude"] != excluded:
        raise ValueError("Report exclusions differ from the requested scope")
    return report, result.returncode


def write_reports(work, output, report, source, scanner):
    page = (work / "report.html").read_text(encoding="utf-8")
    opening = '<script type="application/json" id="report">'
    start, rest = page.split(opening)
    body, end = rest.split("</script>", 1)
    if json.loads(body) != report:
        raise ValueError("HTML and JSON report data differ")
    report.update(source=source, scanner=scanner)
    payload = json.dumps(report, ensure_ascii=True, separators=(",", ":")).replace("<", r"\u003c")
    output.mkdir()
    (output / "report.html").write_text(start + opening + payload + "</script>" + end, encoding="utf-8")
    (output / "report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


def summary(report, complete):
    source, scanner = report["source"], report["scanner"]
    name, commit = source["repo"], source["commit"]
    lines = [f"## [{name}](https://github.com/{name}/tree/{commit})", "",
             f"Target commit `{commit}` · License `{source['license']}`",
             f"\nAIR for Code **v{scanner['version']}** · Scanner commit `{scanner['commit']}`", ""]
    excluded = report["scope"]["exclude"]
    lines.extend(["Excluded paths · " + (", ".join(f"`{path}`" for path in excluded) or "None requested"), ""])
    if complete:
        scores = report["readiness"]
        lines += ["| AI readiness | Human readiness | Code structure | Files |", "|---:|---:|---:|---:|",
                  f"| {scores['ai']['score']} | {scores['human']['score']} | "
                  f"{report['summary']['score']} | {report['summary']['files']} |"]
    else:
        lines.append("**Inconclusive scan.** See the report for skipped files or unavailable scores.")
    lines.append("\nStatic analysis only. No target commands or tests ran. Download the HTML and JSON artifact below.")
    return "\n".join(lines)


def main(binary, output):
    # Raw dispatch inputs must stay out of run titles, step environments and logs.
    inputs = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_bytes())["inputs"]
    excluded = exclusions(inputs.get("exclude_folders", ""))
    source = resolve(inputs["repository_url"])
    use_air_defaults = inputs.get("use_air_defaults", "true") in ("true", True)
    if use_air_defaults and not excluded and source["repo"].lower() == "shib1000/airforcode":
        excluded = ["examples", "tmp"]
    scanner = dict(version=os.environ["AIR_VERSION"], commit=os.environ["AIR_COMMIT"],
                   archiveSha256=os.environ["AIR_ARCHIVE_SHA256"], workflowCommit=os.environ["GITHUB_SHA"])
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory).resolve()
        target = work / "repository"
        target.mkdir()
        download(source, target)
        report, status = execute(binary.resolve(), target, source, scanner["version"], excluded)
        write_reports(work, output, report, source, scanner)
    complete = status == 0 and report["readiness"]["status"] == "complete"
    Path(os.environ["GITHUB_STEP_SUMMARY"]).write_text(summary(report, complete), encoding="utf-8")
    Path(os.environ["GITHUB_OUTPUT"]).write_text("report_ready=true\n", encoding="utf-8")
    return 0 if complete else 2


if __name__ == "__main__":
    try:
        sys.exit(main(Path(sys.argv[1]), Path(sys.argv[2])))
    except HTTPError as error:
        sys.exit(f"GitHub returned HTTP {error.code}. Check public access, URL and rate limits.")
    except (OSError, URLError, tarfile.TarError, subprocess.SubprocessError) as error:
        sys.exit(f"Scan stopped while reading or analyzing the snapshot ({type(error).__name__}).")
    except ValueError as error:
        sys.exit(str(error))
