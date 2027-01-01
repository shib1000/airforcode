# How a scan reaches a decision

The scanner measures structural obstacles to refactoring Python, JavaScript, TypeScript, Go and Rust and assigns a review priority. Use the file list to decide where to start. An average can hide one very difficult module.

Rust applies the [embedded scoring policy](../src/rubric.json) for every language. CI checks it against the [policy definitions](../readiness/rules.py). Removing the Python scanner left all weights and thresholds unchanged.

## How the three scores relate

The **Code Structure Score** (`summary.score`) averages individual file scores. It measures structural obstacles such as deeply nested branches, duplicates and circular dependencies. Documentation, tests and setup files have no effect on this average.

**AI readiness** (`readiness.ai.score`) measures the support a coding agent has for finding relevant code, following edit boundaries and verifying a change. **Human readiness** (`readiness.human.score`) measures support for a contributor learning the project, setting it up and submitting work for review. Both use the same Code Structure Score for 25 of their 100 possible points. The other 75 points come from the evidence below.

## Project readiness

AIR for Code 0.3.0 generates a pair of experimental readiness scores for a complete directory scan. Each uses six dimensions. The weights reflect design choices that have yet to be calibrated against real tasks. They describe observable project features. They cannot predict how well a person or agent will perform.

![Both scores give 25% to code structure, 20% to testability and 10% to setup. AI gives more weight to context, humans to documentation, and each has a separate 15% guidance dimension.](images/score-weights.svg)

| Dimension | AI weight | Human weight | How the dimension earns points |
|---|---:|---:|---|
| Code structure | 25% | 25% | The full-scan Code Structure Score. Each scored file has the same weight. |
| Testability | 20% | 20% | Percentage of scored files with candidate tests, using the 80% statement threshold instead when coverage is supplied for a file. |
| Documentation | 15% | 20% | Four equal README checks for at least 20 words, setup, usage or examples, and an architecture or layout description. |
| Agent instructions | 15% | — | For each scored file, four equal checks for applicable guides with at least 20 words, a verification command, editing boundaries and coding conventions. |
| Contributor guidance | — | 15% | Four equal checks for at least 20 words, a contribution or review process, a verification command and style guidance. |
| Context efficiency | 15% | 10% | Average of two percentages, files with at most 300 source lines and files with at most eight direct local imports. |
| Development setup | 10% | 10% | Four equal filename checks for a dependency manifest, CI configuration, lock or checksum file, and task or build file. |

Each dimension is out of 100. Round ratios to the nearest tenth, with half points rounded up. The Code Structure Score uses ties to even. Multiply each displayed score by its percentage weight, sum and round half up to one decimal. The CLI suggests the action with the largest weighted gap from 100. For example, missing agent guidance costs up to 15 AI points. A guide meeting all four criteria for half the files earns 50/100 for that dimension and adds 7.5 AI points.

### Why the three numbers can differ

In the [order tracker report](../reports/order-tracker.html), the seven scored files average **93.7 for code structure**. That supplies 23.425 points to each readiness score. Four files have test evidence, setup earns one of four checks, and the scanner finds no qualifying agent or contributor guidance. The result is **59.8 for AI readiness** and **57.3 for human readiness**.

Documentation scores 50 and context efficiency scores 100. AI readiness moves five percentage points of weight from documentation to context efficiency compared with human readiness. That explains the difference of 2.5 points, even though both guidance dimensions scored zero. Select **Compare scores** to see each contribution for your own scan.

### Reproduce the three scans

The same seven source files and the same Go coverage profile produced these results. The only changes were two short guides in the root of a temporary copy of the project.

![AI readiness rises from 59.8 to 74.8 with AGENTS.md. Human readiness rises from 57.3 to 72.3 with CONTRIBUTING.md. Structure stays at 93.7.](images/guide-impact.svg)

From the AIR for Code repository root, run the following commands in a shell. Each scan prints the three scores and a breakdown by dimension.

```sh
(
  set -e
  demo=$(mktemp -d)
  cp -R examples/order-tracker "$demo/"
  project="$demo/order-tracker"
  profile=reports/order-tracker-go.coverprofile
  ./airforcode "$project" --coverage "$profile"

  cat > "$project/AGENTS.md" <<'GUIDE'
Run `npm test`, `python3 -m unittest discover -s tools` and `(cd api && go test ./...)`.
Do not change the public API without a migration plan. Match the existing style and run gofmt on Go files.
GUIDE
  ./airforcode "$project" --coverage "$profile"

  cat > "$project/CONTRIBUTING.md" <<'GUIDE'
Open a pull request with a failing test and a short explanation of the fix.
Follow the existing style, run `npm test` and use `go test ./...` from the api directory before review.
GUIDE
  ./airforcode "$project" --coverage "$profile"
)
```

Each guide meets all four checks for its audience. The agent instructions apply to every scored file, so the second scan earns the full 15 AI points. The third earns all 15 contributor guidance points. The scanner checks for evidence in the text. It cannot tell whether the commands work or whether a contributor finds the guide helpful.

### Scope and limitations

- The scanner checks the root README and CONTRIBUTING files with no extension, `.md` or `.rst`, plus `.github/README.md` and `.github/CONTRIBUTING.md`. A Markdown section such as `## Contributing` in the README also counts as contributor guidance up to the next heading at the same or higher level.
- `AGENTS.md` and `CLAUDE.md` apply in their own directories and descendants. `.github/copilot-instructions.md` applies across the scan. Each criterion counts once per file if any applicable guide matches. For example, a nested guide can supply the test command missing from a root guide.
- Names are matched case-insensitively. Checks use the [English patterns and filenames in the policy](../readiness/rules.py). A word is a whitespace-separated token with a letter or digit. Missing documentation, alternative layouts and non-English guidance can score alike. Matches can be incidental or obsolete. The scanner neither executes instructions nor verifies setup, tests or prose quality.
- CLI filters define the file set. Setup checks and guide discovery use all included paths across languages. HTML filters leave project totals fixed. Use the same filters, coverage inputs and readiness policy when comparing results.
- The JSON `scoreGuide` lists each label, description and field path. JSON includes `readiness.version` (policy 1), `readiness.status` and the `ai` and `human` profiles. Each has a `score` and a `dimensions` list with scores, weights, evidence and suggested actions. An empty, incomplete or single-file scan returns null project scores, empty lists and a message. More than 64 guides or an unreadable guide, including one over 1,000,000 bytes or outside UTF-8, also makes project scores unavailable. Guide limits alone leave the structural exit status unchanged.
- Regression checks compare file scores and priorities. Use a complete report with matching structural rules and language thresholds for `--baseline`. The two project readiness scores do not affect regression checks.

## File scores and the Code Structure Score

A file starts at 100. Each applicable check deducts the points in the table. Only the higher applicable penalty is taken for a given check and scope. Different scopes can each contribute. Clamp the file score at zero. The Code Structure Score is the unweighted arithmetic mean of scored files, rounded to one decimal. With no eligible files it is unavailable.

| Check | Measurement | First deduction | Higher deduction |
|---|---|---|---|
| Complex control flow | Path complexity | 10+ costs 12 | 16+ costs 24 |
| Deep nesting | Maximum control depth | 4+ costs 12 | 6+ costs 24 |
| Repeated nested logic | Outer regions containing nested controls | 2+ costs 8 | 4+ costs 16 |
| Complex condition | Boolean terms in the largest condition | 4+ costs 6 | 7+ costs 12 |
| Long parameter list | Parameters on a function | 6+ costs 6 | 9+ costs 12 |
| Long function | Source lines from definition through body | 60+ costs 8 | 100+ costs 16 |
| Duplicate function body | Source lines in a repeated body | 8+ costs 10 | 25+ costs 18 |
| Circular imports | Modules in a strongly connected component | 2+ costs 10 | 5+ costs 20 |

The first five checks approximate smells in §4.1 of the [paper](study.md). The other three extend the analysis. Thresholds and point values are deliberately visible in [rules.py](../readiness/rules.py). They prioritize complex paths and deep nesting over wide signatures. No dataset was used to fit the weights. Overlapping findings and many functions in one file can compound deductions. Splitting files can change the mean even when work remains equally difficult.

### Language-specific thresholds

Each pair below gives the starting value for the first and higher deductions, respectively. The point costs in the preceding table apply to all five languages.

| Language | Path complexity | Parameters | Function source lines |
|---|---|---|---|
| Python and Rust | 10 / 16 | 6 / 9 | 60 / 100 |
| JavaScript and TypeScript | 10 / 16 | 5 / 8 | 50 / 90 |
| Go | 12 / 20 | 6 / 9 | 80 / 130 |

The earlier web thresholds highlight wide callback signatures and long functions. The Go defaults allow extra space for explicit error checks. These are product choices that should be calibrated on real team outcomes. The paper did not test these thresholds or languages beyond Python.

### Python measurements

- Each module, class body and named function has its own control counts. A nested function's decisions belong to its own scope. Physical length includes text within nested definitions. Lambdas and comprehensions count in their surrounding scope.
- Path complexity starts at one. Add one per conditional branch, conditional expression, loop, exception handler, Boolean connector, comprehension generator or filter, and each guarded or non-default match case. This is a cyclomatic complexity approximation.
- Depth counts nested if, loop, try, with and match blocks, including asynchronous variants. An elif at the same indentation stays at the same depth. A region is an outer control block reaching at least depth two.
- Condition size counts operands of and/or recursively in if, while, conditional expressions, assertions and comprehension filters. A chained comparison by itself counts as one operand.
- Parameters include positional, keyword-only and variadic arguments. A leading positional self or cls is skipped. A fully annotated function has type hints on all counted inputs and a return annotation.
- Source lines count physical lines with code tokens, excluding comments, blank lines and standalone string literals such as docstrings. Multiline tokens span their physical lines. Length starts at the definition and excludes decorators.
- The native scanner matches token types and text in Python function bodies. It ignores comments, standalone strings, whitespace between tokens and source positions. Different spellings of equivalent expressions can prevent a match. Each qualifying copy gets one finding and a peer location.
- Static imports resolve against module paths from the scan root, including a conventional src layout and relative imports. Import cycles include at least two modules. Conditional imports and type-only imports can create false positives. Dynamic imports, aliases, custom module search paths and ambiguous names can hide relationships.

### JavaScript, TypeScript and Go measurements

Tree-sitter parses the selected grammar, including JSX and TSX. For a rejected TypeScript tree, one retry inserts an implicit separator in indentation before a generic overload. Every inserted separator must sit between call signatures in a type body, with the tree free of syntax errors. The original files and line positions stay unchanged. A syntax error or missing parser marks the file as skipped. Parsing cannot verify types, imports at runtime, Go builds, or whether a call returns an error.

- Module code, function declarations, methods, callbacks and function literals have separate control counts. Path complexity starts at one. Add one per if, loop, ternary, catch, non-default case and Boolean AND or OR connector. An else-if chain stays at the same depth. Control nesting includes try blocks, switches and Go selects.
- Formal parameters include destructured and variadic parameters. Each name in a grouped Go declaration counts separately. Receivers are excluded. TypeScript counts explicit annotations, while JavaScript annotations are unassessed and Go signatures are typed by the language.
- Source lines count physical lines spanned by non-comment tokens, including braces. Duplicates require matching token types and text within the same language, ignoring comments and token positions.
- The web module graph resolves relative static imports, re-exports, literal require and dynamic import calls, extensionless files, index modules and common TypeScript substitutions. Package aliases, path mappings, computed paths, package exports and bundler-specific rules can evade resolution. Type-only imports still count.
- The Go graph uses the nearest scanned go.mod and literal import paths. All files in an imported package appear as possible dependencies. A cycle counts packages and flags the files supplying its edges. Build tags, replacements, workspaces, generated code and symbol-level relationships are not resolved.

### Rust measurements

- Functions, methods and closures have separate scopes. Decisions include if expressions, loops, non-default match arms and Boolean connectors. The scanner skips a method receiver when counting parameters. Rust currently uses the default thresholds pending calibration.
- The scanner recognizes ordinary and grouped `use crate::` and `use super::` paths, checking local module files and conventional crate roots. A detected dependency cycle is a review cue. It can be valid Rust. Inline modules, re-exports, macros, custom paths and feature flags can change the real graph. The scanner does not expand macros or run Cargo on a target.
- A literal `#[test]` on a function provides candidate evidence. Inline tests link their own source file. Functions and modules marked `#[cfg(test)]` and functions marked `#[test]` are omitted from production metrics. Separate Rust test files use conventional paths and unique matching stems or imports. Framework-specific attributes, indirect integration tests and other conditional compilation can be missed.

### What changes the review priority

| Priority | Rule | Suggested action |
|---|---|---|
| High | Score below 70 | Add tests for current behavior. Have a maintainer supervise one small change at a time. |
| Routine | Score at least 90, test evidence, no flagged external calls, language-specific review notes or import cycles | Make a focused edit, run the relevant tests and review the diff. |
| Guided | All other scored files | Resolve missing evidence, inspect callers and isolate side effects before delegating. |

AIR lists High, Guided and Routine files in that order, with the lowest structure scores first in each group. For equal scores within a group, files with more direct local importers come first, then paths in alphabetical order. This helps a reviewer start with shared code. An importer is a file with a resolved static dependency. It may never execute the code in question. This ordering leaves the scores, priority labels and CI gates unchanged.

Missing test evidence, project metadata, type annotations and external calls never lower the structure score. Test evidence and possible external calls can change the priority. Review context shows imports, dependents, annotated function count and flagged calls. The external-call list includes common file, process, database and HTTP names. It is a name match and can both miss aliases and flag unrelated methods.

The following issues prompt at least guided review and carry zero structural deductions.

- JavaScript and TypeScript flag inline async callbacks passed to forEach, async Promise executors and standalone .then calls without a second handler. A rejection handler elsewhere may change the interpretation. A complete promise-flow analysis would require additional type and data-flow information.
- Rust flags unsafe blocks for an explicit check of their safety invariants. It also recognizes common file, process and HTTP calls by name.
- Go flags goroutine launches and assignments where the final call result is discarded with a blank identifier. Inspect the actual function signature and cancellation behavior before changing the code. The last result could be something other than an error.

### Test evidence and project signals

Files under test, tests or testing directories and common Python test filenames are separate from the application score. A candidate must contain a function or method starting with test. The scanner links it to an application module by import or a unique matching stem, such as test_price.py and price.py. A placeholder test can still match. Indirect tests and custom layouts may be missed.

Web test candidates use `.test` or `.spec` naming or a conventional `tests`, `test`, `spec` or `__tests__` directory, plus a `test`, `it` or `specify` call. The scanner links resolved local imports. When none resolve, it falls back to a unique matching filename stem. Within each source file's `tests` list, exact stem matches come first, then other links. Each group is sorted by path. For example, `z.spec.ts` comes before `a.test.js` when both import `z.js`. The terminal shows the first candidate. The HTML and JSON reports retain the full list.

**Indirect web tests** appear separately in `indirectTests`. For example, `test/compose.spec.ts` may import `src/index.ts`, which re-exports a function from `src/compose.ts`. AIR suggests the test for `compose.ts` when all of these conditions hold.

- The test imports a local `index` module and the resolved import graph leads from that module to the source file.
- Exactly one scanned JavaScript or TypeScript source file matches the test stem, case sensitively, after removing the extension and optional `.test` or `.spec` suffix. The file contains at least one detected function.
- The test does not already import that file directly.

These suggestions can help locate integration tests. An import path alone cannot show which code runs. Indirect suggestions give no testability credit and cannot make a file Routine. Explicit coverage still takes precedence. Files without indirect suggestions omit the field.

Go requires a Test-prefixed function in a matching name_test.go file beside name.go. Test files cannot confer credit on a different language family.

A supplied statement coverage report overrides test links on matching paths. Supported inputs are coverage.py JSON, Istanbul coverage-final.json (statement hits), coverage-summary.json (statement totals) and Go set, count or atomic coverprofiles. Go blocks are weighted by their statement count. Absolute or scan-root-relative paths are accepted. Go module-qualified paths are resolved via go.mod. Repeat --coverage to combine reports with disjoint files. Overlapping reports are rejected. The threshold requires at least one statement and at least 80% of statements covered. Files omitted from the coverage input fall back to candidate test links. Passing no matching paths is an error. Verify the coverage came from the same revision. Statement coverage cannot establish branch coverage, assertion quality or passing results.

Project signals list matched setup manifests, CI configurations and guide paths. The project readiness dimensions above use these paths and text checks. File scores and review priorities are independent of the presence of guides and setup files.

### Change verification

The optional [change review](change-review.md) gives each changed named function its own structure score. Start at 100 and subtract that function's deductions for path complexity, nesting depth, nested regions, condition size, parameter count and source length. Use the same language thresholds and floor of zero as file scoring. A nested function has its own findings. File-level duplication and cycles stay on the file. A removed function shows its last known score and location.

Function scores help reveal changes even when a file already scores zero. AIR never averages them into the file or project score. Recent edit counts can order the change list within a priority group. They have no weight in the rubric. Test calls suggest verification steps. Only a supplied runner result establishes a pass or failure, and only a reported change from passed to failed counts as a test regression. The verification gate is independent of statement coverage and the baseline regression gate. A failed review can be closed only after a production edit and fresh results when the caller supplies `--resolve`. Runner-provided assertion details, declared blockers and resolution status have no effect on any score.

### Task context and behavioral risk

[Task guidance](task-guidance.md) uses lexical ordering and call relationships. Its syntax-based risk categories and missing-example hints are advisory. They change no rubric weights, thresholds, project scores, mandatory test IDs or observed pass counts. A structural baseline regression, a possible change in behavior and a runner-confirmed test regression are separate findings.

[Repository analysis](agent-integration.md) adds graph links, naming and reuse examples, possible API changes and commit-subject signals. None carries a score penalty. Within a priority group, optional history orders possible corrections ahead of other edits. The API gate is opt-in. Adaptive budgets limit the amount of rendered guidance and leave the scoring rubric unchanged.

### Scan boundaries

Directory scans score non-empty application files in the [supported languages](../README.md#language-support). A single-file scan has little context for tests, dependencies and duplicates. Symlinks, caches, common virtual environments, dependency and build directories are skipped. See [discovery.rs](../src/discovery.rs) for the exact list. Ordinary scans ignore Git settings. Change reviews use tracked files and non-ignored untracked files, so their scan scope can differ. Use repeated `--exclude` patterns to omit additional names or relative paths.

AIR scans application directories named `env`, such as `lib/env` in Axios. It skips a nested `env` directory containing a non-symlink `pyvenv.cfg` or `conda-meta` marker. The names `.env`, `.venv` and `venv` remain excluded. Use `--exclude env` for an unmarked environment or to reproduce the earlier scan scope. Rescan both revisions with the same scanner when comparing releases because newly visible files can affect totals, imports and test links.

Each source file is limited to 1,000,000 bytes. Syntax errors, unsupported syntax for the selected grammar, oversized files and failed reads are reported. An incomplete or empty scan returns exit status 2. If there are valid files their scores still appear. Unsupported languages and non-code assets are outside the assessment. Exclude generated or minified files explicitly where needed.

### Worked example

In [routing.py](../examples/parcel-service/parcel/routing.py), choose_carrier has path complexity 14, five levels of nesting, two nested regions, six arguments and a four-term condition. Its score is **100 − 12 − 12 − 8 − 6 − 6 = 56**. It has candidate tests but remains high priority. Check ordering, equality at the weight limit and the fallback on no match before extracting an eligibility predicate.

By comparison, [storage.py](../examples/parcel-service/parcel/storage.py) scores 100. It writes a file and has no linked test. Its guided priority points to a different first step. Test the expected file contents in a temporary directory before changing the serialization.
