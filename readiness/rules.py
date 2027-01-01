"""All local scoring choices live here. These are not calibrated probabilities."""

from dataclasses import asdict, dataclass

SCHEMA = 1
HIGH_BELOW = 70
ROUTINE_FROM = 90
COVERAGE_MIN = 80
PRIORITIES = ("High", "Guided", "Routine")


@dataclass(frozen=True)
class Rule:
    title: str
    unit: str
    threshold: int
    points: int
    severe: int
    severe_points: int
    action: str


RULES = {
    "branches": Rule(
        "Complex control flow", "path complexity", 10, 12, 16, 24,
        "Test each decision outcome, then separate independent cases into named functions.",
    ),
    "depth": Rule(
        "Deep nesting", "nested levels", 4, 12, 6, 24,
        "Cover the innermost branch and early exits. Use guard clauses to flatten the path.",
    ),
    "regions": Rule(
        "Repeated nested logic", "nested regions", 2, 8, 4, 16,
        "Identify the input and output of each region. Extract one stage at a time.",
    ),
    "condition": Rule(
        "Complex condition", "Boolean terms", 4, 6, 7, 12,
        "Write a truth table for boundary cases. Name the predicates and preserve short-circuit order.",
    ),
    "parameters": Rule(
        "Long parameter list", "parameters", 6, 6, 9, 12,
        "Check all callers before grouping related inputs or introducing keyword-only arguments.",
    ),
    "length": Rule(
        "Long function", "source lines", 60, 8, 100, 16,
        "Pin the current output with a test. Extract a cohesive calculation with explicit inputs.",
    ),
    "duplicate": Rule(
        "Duplicate function body", "body lines", 8, 10, 25, 18,
        "Compare the two contracts before sharing an implementation. Test both entry points.",
    ),
    "cycle": Rule(
        "Circular imports", "modules in cycle", 2, 10, 5, 20,
        "Check import order in isolation. Move shared types or constants to an independent module.",
    ),
}


# Uncalibrated starting points. Front-end functions often use short callbacks.
# In Go, idiomatic early error returns add branches without adding much nesting.
WEB_LIMITS = {"parameters": (5, 8), "length": (50, 90)}
LANGUAGE_LIMITS = {
    "JavaScript": WEB_LIMITS, "TypeScript": WEB_LIMITS,
    "Go": {"branches": (12, 20), "length": (80, 130)},
}


def language_limits():
    return {lang: {key: list(pair) for key, pair in limits.items()}
            for lang, limits in LANGUAGE_LIMITS.items()}


def rubric():
    return {
        "rules": {name: asdict(rule) for name, rule in RULES.items()},
        "highBelow": HIGH_BELOW,
        "routineFrom": ROUTINE_FROM,
        "coverageMin": COVERAGE_MIN,
    }


def record(file, rule, measurement, scope, peer=None):
    """Use the same (value, line) pair for peak measurements and point findings."""
    value, line = measurement
    definition = RULES[rule]
    limits = LANGUAGE_LIMITS.get(file.get("language"), {})
    threshold, severe = limits.get(rule, (definition.threshold, definition.severe))
    if value < threshold:
        return
    points = definition.severe_points if value >= severe else definition.points
    finding = dict(rule=rule, value=value, line=line, scope=scope, points=points,
                   peer=peer, threshold=threshold)
    if rule == "parameters" and file.get("language") in LANGUAGE_LIMITS:
        finding["action"] = ("Check call sites and zero values before grouping inputs into a struct."
                             if file["language"] == "Go" else
                             "Check all callers and default values before grouping inputs into an options object.")
    file["findings"].append(finding)


def test_signal(file):
    coverage = file["coverage"]
    if coverage is None:
        return bool(file["tests"])
    return bool(coverage["total"] and
                coverage["covered"] * 100 >= COVERAGE_MIN * coverage["total"])


def assess(file):
    file["findings"].sort(key=lambda item: (-item["points"], item["line"], item["rule"]))
    file["score"] = max(0, 100 - sum(item["points"] for item in file["findings"]))
    file["reasons"] = review_reasons(file)
    file["priority"] = "High" if file["score"] < HIGH_BELOW else "Guided" if file["reasons"] else "Routine"


def review_reasons(file):
    reasons = []
    if file["score"] < ROUTINE_FROM:
        reasons.append("Structural score below %d" % ROUTINE_FROM)
    if not test_signal(file):
        if file["coverage"] is not None:
            reasons.append("Low or missing statement coverage")
        elif file.get("indirectTests"):
            reasons.append("Only indirect test candidates found")
        else:
            reasons.append("No linked test found")
    if file["effects"]:
        reasons.append("Possible external effects")
    reasons.extend(dict.fromkeys(note["title"] for note in file.get("checks", [])))
    if any(item["rule"] == "cycle" for item in file["findings"]):
        reasons.append("Import cycle")
    return reasons


# Keep display text separate from the rules used to match structural baselines.
SCORE_GUIDE = {
    "ai": {
        "label": "AI readiness", "field": "readiness.ai.score",
        "description": "Can a coding agent find the relevant code, follow editing rules and verify a change?",
    },
    "human": {
        "label": "Human readiness", "field": "readiness.human.score",
        "description": "Can a new contributor set up the project, run tests and submit a change for review?",
    },
    "structure": {
        "label": "Code Structure Score", "field": "summary.score",
        "description": "Average file score after deductions for complexity, duplication and import cycles.",
    },
}


# This policy is versioned independently of the original structural rubric.
# Zero weight means a dimension is omitted for that audience.
GUIDE_MIN_WORDS = 20
READINESS = {
    "version": 1,
    "maxLines": 300,
    "maxImports": 8,
    "minGuideWords": GUIDE_MIN_WORDS,
    "maxGuides": 64,
    "dimensions": {
        "structure": {
            "label": "Code structure", "ai": 25, "human": 25,
            "action": "Start with the lowest-scoring files. Cover their existing behavior before simplifying them.",
        },
        "tests": {
            "label": "Testability", "ai": 20, "human": 20,
            "action": "Check unmatched files for indirect tests. Add focused tests or supply a statement coverage report.",
        },
        "documentation": {
            "label": "Documentation", "ai": 15, "human": 20,
            "action": "Give the README a setup path, a working example and a short map of the codebase.",
        },
        "instructions": {
            "label": "Agent instructions", "ai": 15, "human": 0,
            "action": "Document verification commands, edit boundaries and coding conventions in AGENTS.md for the relevant directories.",
        },
        "contributing": {
            "label": "Contributor guidance", "ai": 0, "human": 15,
            "action": "Explain the review process, style rules and how to test a change in CONTRIBUTING.md or a README contribution section.",
        },
        "context": {
            "label": "Context efficiency", "ai": 15, "human": 10,
            "action": "Review long files and modules with many dependencies. Separate responsibilities where that makes changes easier to follow.",
        },
        "setup": {
            "label": "Development setup", "ai": 10, "human": 10,
            "action": "Provide a dependency manifest, lockfile or checksums, repeatable tasks and a CI configuration.",
        },
    },
    # Shared Rust and Python regex subset. These are text hints only.
    "patterns": {
        "install": r"\b(install(ation|ing)?|set[ -]?up|prerequisites?|getting started|quick[ -]?start|pip install|npm ci|cargo build|go get)\b",
        "usage": r"\b(usage|examples?|how to use|tutorial|quick[ -]?start|running the|try it)\b",
        "map": r"\b(architecture|directory (layout|structure)|repository (layout|structure)|project (layout|structure)|modules?|codebase|data flow|source tree)\b",
        "verify": r"\b((cargo|go|make|just|npm|pnpm|yarn|bun|gradle|mvn|uv run) (run )?(test|check|verify)\b|pytest|unittest discover|node --test|vitest|jest|tox)\b",
        "boundary": r"\b(do not|don.t|never|avoid|only (edit|change)|must not|read.only|off.limits|generated files?|boundaries|out of scope)\b",
        "style": r"\b(conventions?|style|format(ting|ter)?|lint(ing|er)?|clippy|gofmt|rustfmt|eslint|prettier|ruff|black|naming)\b",
        "review": r"\b(pull requests?|merge requests?|code review|review process|submit(ting)? (a )?(patch|change|pr)|open (a |an )?(pr|issue)|fork the|PRs)\b",
        "contribute": r"(?m)^[ \t]*#{1,6}[ \t]+(how to )?(contribut(e|ing|ions?)|development workflow)\b",
    },
    "docChecks": {
        "documentation": {"words": f"README with {GUIDE_MIN_WORDS}+ words", "install": "Setup guidance",
                          "usage": "Usage or examples", "map": "Architecture or project layout"},
        "instructions": {"words": f"Guide with {GUIDE_MIN_WORDS}+ words", "verify": "Verification command",
                         "boundary": "Editing boundaries", "style": "Coding conventions"},
        "contributing": {"words": f"Guide with {GUIDE_MIN_WORDS}+ words", "review": "Review or contribution workflow",
                         "verify": "Verification command", "style": "Style guidance"},
    },
    "setupFiles": {
        "Lock or checksum file": ["cargo.lock", "go.sum", "package-lock.json",
            "npm-shrinkwrap.json", "pnpm-lock.yaml", "yarn.lock", "bun.lock", "bun.lockb",
            "uv.lock", "poetry.lock", "pdm.lock", "pipfile.lock"],
        "Task or build file": ["makefile", "justfile", "taskfile.yml", "taskfile.yaml",
            "tox.ini", "noxfile.py", "build.gradle", "build.gradle.kts", "pom.xml"],
    },
}
