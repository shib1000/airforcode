"""Check the shared four-language fixtures against the Python reference API."""
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from readiness import scan

FIELDS = ("rubric", "languageLimits", "summary", "languages", "files", "tests", "issues", "readiness", "scoreGuide")


def check_results(project, rust, reference):
    for key in FIELDS:
        if rust[key] != reference[key]:
            sys.exit(f"{project} differs from Python reference in {key}")


def check_project(project):
    target = ROOT / "examples" / project
    command = [str(ROOT / "target/release/airforcode"), str(target), "--json", "-"]
    profiles = []
    if project == "order-tracker":
        profiles.append(ROOT / "reports/order-tracker-go.coverprofile")
        command.extend(["--coverage", str(profiles[0])])
    rust = json.loads(subprocess.check_output(command))
    reference = scan(target, coverage=profiles)
    check_results(project, rust, reference)
    print(f"{project} matches the reference for all {len(rust['files'])} files.")


if __name__ == "__main__":
    for project in ("parcel-service", "order-tracker"):
        check_project(project)
