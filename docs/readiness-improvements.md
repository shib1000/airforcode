# How the AIR for Code scores changed

The [original public scan](https://github.com/shib1000/airforcode/actions/runs/53054455797) analyzed `d3229b2`, including the two teaching projects. The same AIR v0.1.0 scanner scored each revision below. No scoring thresholds, weights or example files changed. No statement coverage data was supplied.

## Same scope at every step

| Revision | AI readiness | Human readiness | Structure | Files with test evidence | Findings |
|---|---:|---:|---:|---:|---:|
| Original scan · `d3229b2` | 81.0 | 66.3 | 84.5 | 13/44 | 68 |
| Contributor guide · `9475f9f` | 81.0 | 81.3 | 84.5 | 13/44 | 68 |
| Focused tests · `786250c` | 89.2 | 89.5 | 84.5 | 31/44 | 68 |
| Rust refactor · `5e922a6` | 92.5 | 92.6 | 92.8 | 35/48 | 34 |
| Python and tooling · `47f7e8c` | 94.5 | 94.5 | 96.8 | 37/48 | 17 |
| Viewer and workflow · `75df0f8` | **94.8** | **94.8** | **97.3** | **38/49** | **15** |

The [contributor guide](../CONTRIBUTING.md) added 15 points to human readiness. It describes the review process, style, setup and verification commands. AI readiness already received full credit for the separate agent instructions.

The biggest shared gain came from test evidence. New Rust tests cover parser recovery, graph traversal, coverage merging and the CLI. Python tests exercise reference behavior and baseline validation. JavaScript tests check the viewer's filters, export and import validation. The first test commit alone added 18 linked files and 8.2 points to each audience. These links indicate where tests might help. They cannot tell us what fraction of statements ran.

## What changed in the code?

| Original file | Structure before → after | Change |
|---|---:|---|
| [syntax.rs](../src/syntax.rs) | 0 → 100 | Move node operations and grammar recovery into [tree.rs](../src/tree.rs) so observations and analysis can share them without a cycle. |
| [links.rs](../src/links.rs) | 10 → 100 | Separate import resolution from the two passes that identify [graph cycles](../src/graph.rs). |
| [observations.rs](../src/observations.rs) | 38 → 100 | Split language-specific checks from call handling and effect detection. |
| [baselines.py](../scripts/baselines.py) | 46 → 100 | Validate scope and evidence separately from summary totals and identify the failing field. |
| [main.rs](../src/main.rs) | 52 → 100 | Separate terminal rendering from CLI options, output checks and exit codes. |

The full scan kept all 44 original paths and added five modules. Averaging just the 44 matched paths gives **97.0** for structure. Including all five added modules gives **97.3**. No matched file lost points or moved to a higher review priority.

## Where the extra points came from

| Dimension | Before → after | AI points gained | Human points gained |
|---|---:|---:|---:|
| Testability | 29.5 → 77.6 | 9.62 | 9.62 |
| Code structure | 84.5 → 97.3 | 3.20 | 3.20 |
| Context efficiency | 93.2 → 100 | 1.02 | 0.68 |
| Contributor guidance | 0 → 100 | — | 15.00 |
| **Change in displayed score** | | **13.8** | **28.5** |

Multiply the change in a dimension by its [weight](scoring.md#project-readiness). For example, testability rose 48.1 points and has a 20% weight for each audience, so it contributed 9.62 points. AIR rounds each total to one decimal. Setup, documentation and agent instructions stayed at 100.

## What if the examples are excluded?

| Scope | AI readiness | Human readiness | Structure | High priority | Structural findings |
|---|---:|---:|---:|---:|---:|
| Entire repository | 81.0 → 94.8 | 66.3 → 94.8 | 84.5 → 97.3 | 8 → 3 | 68 → 15 |
| Exclude `examples` in both scans | 79.9 → 100 | 65.4 → 100 | 81.0 → 100 | 5 → 0 | 53 → 0 |

The examples still have all 15 original structural findings and three review warnings. Removing examples actually lowered the original structure score because most of the example files were small. An exclusion changes the question being measured. Only the changes within each row describe an improvement.

At `75df0f8`, all 34 scored files in the self-scan had a candidate test link and none triggered a structural deduction. Ten remained **Guided** because of potential external effects such as file access and subprocess calls. The [current self-report](../reports/self.html) covers the Rust scanner, viewer and CI tooling after removal of the Python scanner. A score of 100 means these particular checks reached their maximum. Review and runtime tests still matter.

## Reproduce the comparison

From the project checkout with these commits available, use the same [AIR v0.1.0 binary](https://github.com/shib1000/airforcode/releases/tag/v0.1.0) for both scans. Set `AIR` to its path. Extracting the Git trees keeps local build products and temporary files out of both scans.

```sh
work=$(mktemp -d)
mkdir "$work/before" "$work/after"
git archive d3229b2 | tar -x -C "$work/before"
git archive 75df0f8 | tar -x -C "$work/after"
"$AIR" "$work/before" --json "$work/before.json"
"$AIR" "$work/after" --baseline "$work/before.json" --baseline-scope \
  --html "$work/changes.html" --fail-on regression
```

For the second row, repeat the two scans with `--exclude examples` on the first command. The second command reuses that scope. On [GitHub Actions](public-scan.md#exclude-sample-folders), enter `examples` in the optional folder field.
