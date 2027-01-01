"""Policy data for the CI rubric export. The Rust scanner applies these rules."""

from dataclasses import asdict, dataclass

HIGH_BELOW = 70
ROUTINE_FROM = 90
COVERAGE_MIN = 80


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


RUBRIC = {
    "rules": {name: asdict(rule) for name, rule in RULES.items()},
    "highBelow": HIGH_BELOW,
    "routineFrom": ROUTINE_FROM,
    "coverageMin": COVERAGE_MIN,
}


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
    # Rust regular expressions for text hints only.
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
