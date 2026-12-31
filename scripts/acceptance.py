"""Test the packaged CLI in a clean directory before a release is approved."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile
import zipfile

from . import baselines, release

ROOT = Path(__file__).resolve().parents[1]


def install(archive, folder):
    """Read only the two expected files, without extracting arbitrary paths or links."""
    if archive.suffix == ".zip":
        name = "airforcode.exe"
        with zipfile.ZipFile(archive) as package:
            if sorted(package.namelist()) != ["LICENSE", name]:
                raise ValueError("Unexpected ZIP contents")
            contents, license_text = package.read(name), package.read("LICENSE")
    else:
        name = "airforcode"
        with tarfile.open(archive, "r:gz") as package:
            if sorted(package.getnames()) != ["LICENSE", name] or not all(m.isfile() for m in package):
                raise ValueError("Unexpected tar contents")
            if not package.getmember(name).mode & 0o100:
                raise ValueError("The packaged CLI is not executable")
            contents = package.extractfile(name).read()
            license_text = package.extractfile("LICENSE").read()
    if license_text != (ROOT / "LICENSE").read_bytes():
        raise ValueError("Incorrect license")
    (folder / "LICENSE").write_bytes(license_text)
    binary = folder / name
    binary.write_bytes(contents)
    binary.chmod(0o755)
    return binary


def invoke(command, work):
    # The test harness uses Python. The CLI must run without build tools on PATH.
    env = {key: os.environ[key] for key in ("SYSTEMROOT", "WINDIR", "TEMP", "TMP") if key in os.environ}
    env.update(PATH=str(work), HOME=str(work), USERPROFILE=str(work))
    return subprocess.check_output(command, cwd=work, env=env, timeout=90)


def check_html(page, report):
    web = ROOT / "readiness/web"
    template = (web / "index.html").read_text(encoding="utf-8")
    for placeholder, filename in (("STYLE", "report.css"), ("SCRIPT", "report.js"), ("VIEWER", "viewer.js")):
        template = template.replace(f"<!--{placeholder}-->", (web / filename).read_text(encoding="utf-8"))
    start, end = template.split("<!--DATA-->")
    if not page.startswith(start) or not page.endswith(end):
        raise ValueError("HTML template or offline assets differ")
    payload = page[len(start):-len(end)]
    if "<" in payload or json.loads(payload) != report:
        raise ValueError("HTML data is unsafe or does not match JSON")


def compare(report, expected, version):
    if report["engine"] != f"rust/{version}" or report["readiness"]["status"] != "complete":
        raise ValueError("Unexpected engine version or incomplete assessment")
    # Archive provenance is added by the baseline recorder, not by the CLI.
    expected = dict(expected, engine=report["engine"], created=report["created"])
    expected.pop("source", None)
    changed = sorted(k for k in expected.keys() | report.keys()
                     if k not in report or k not in expected or expected[k] != report[k])
    if changed:
        raise ValueError(f"{expected['project']} differs from its saved scan in {', '.join(changed)}")


def check_project(command, expected_path, version, work):
    with tempfile.TemporaryDirectory(dir=work) as folder:
        output = Path(folder) / "report.json"
        html = output.with_suffix(".html")
        invoke([*command, "--json", output, "--html", html], work)
        report = json.loads(output.read_bytes())
        compare(report, json.loads(expected_path.read_bytes()), version)
        check_html(html.read_text(encoding="utf-8"), report)
    scores = report["readiness"]
    print(f"| {report['project']} | {scores['ai']['score']} | {scores['human']['score']} | "
          f"{report['summary']['score']} |", flush=True)


def check_baselines(binary, version, work, cache):
    entries = baselines.MANIFEST["projects"]
    if len(entries) != 10 or len({baselines.slug(entry) for entry in entries}) != 10:
        raise ValueError("Expected ten distinct pinned projects")
    for entry in entries:
        name = baselines.slug(entry)
        with tempfile.TemporaryDirectory(dir=work) as folder:
            project = Path(folder) / name
            baselines.sources(entry, (cache or Path(folder)) / (name + ".tar.gz"), project)
            command = baselines.scan_args(entry, project, binary)
            check_project(command, baselines.OUT / (name + ".json"), version, work)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("version")
    parser.add_argument("archive", type=Path)
    parser.add_argument("--baselines", action="store_true", help="Also rescan the pinned projects")
    parser.add_argument("--archives", type=Path, help="Reuse a local cache of pinned source archives")
    args = parser.parse_args()
    release.parts(args.version)
    with tempfile.TemporaryDirectory(prefix="AIR for Code ") as directory:
        work = Path(directory).resolve()
        binary = install(args.archive, work)
        if invoke([binary, "--version"], work).decode().strip() != f"airforcode {args.version}":
            raise ValueError("Installed version does not match the release request")
        print(f"## Packaged CLI checks for {args.archive.name}\n")
        print("Each row passed the saved scan and offline HTML checks.\n")
        print("| Project | AI readiness | Human readiness | Code structure |")
        print("|---|---:|---:|---:|")
        for name in ("parcel-service", "order-tracker"):
            command = [binary, ROOT / "examples" / name]
            if name == "order-tracker":
                command.extend(["--coverage", ROOT / "reports/order-tracker-go.coverprofile"])
            check_project(command, ROOT / f"reports/{name}.json", args.version, work)
        if args.baselines:
            if args.archives:
                args.archives.mkdir(parents=True, exist_ok=True)
            check_baselines(binary, args.version, work, args.archives)


if __name__ == "__main__":
    main()
