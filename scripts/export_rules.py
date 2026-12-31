"""Freeze the shared rubric for Rust builds. Does not run when cargo builds."""
import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from readiness.rules import READINESS, SCORE_GUIDE, language_limits, rubric


def sync(out, check):
    policy = {"rubric": rubric(), "languageLimits": language_limits(), "readiness": READINESS, "scoreGuide": SCORE_GUIDE}
    content = json.dumps(policy, indent=2, ensure_ascii=False) + "\n"
    if check:
        if out.read_text(encoding="utf-8") != content:
            sys.exit("Run python3 scripts/export_rules.py to sync the scanner policy")
    else:
        out.write_text(content, encoding="utf-8")


if __name__ == "__main__":
    sync(ROOT / "src" / "rubric.json", "--check" in sys.argv)
