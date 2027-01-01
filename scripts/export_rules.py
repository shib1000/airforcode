"""Export the CI policy as the JSON embedded by the Rust scanner."""
import json
from pathlib import Path
import runpy
import sys

ROOT = Path(__file__).resolve().parents[1]


def sync(out, check):
    rules = runpy.run_path(str(ROOT / "readiness/rules.py"))
    policy = {"rubric": rules["RUBRIC"], "languageLimits": rules["LANGUAGE_LIMITS"],
              "readiness": rules["READINESS"], "scoreGuide": rules["SCORE_GUIDE"]}
    content = json.dumps(policy, indent=2, ensure_ascii=False) + "\n"
    if check:
        if out.read_text(encoding="utf-8") != content:
            sys.exit("Run python3 scripts/export_rules.py to sync the scanner policy")
    else:
        out.write_text(content, encoding="utf-8")


if __name__ == "__main__":
    sync(ROOT / "src" / "rubric.json", "--check" in sys.argv)
