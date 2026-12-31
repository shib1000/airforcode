# AIR for Code

**See how ready your codebase is for AI assistants, coding agents and human contributors.**

AIR for Code **0.1.0** is a Rust CLI that measures code structure, AI readiness and human readiness. It checks **Python, JavaScript, TypeScript, Go and Rust** locally and shows the code locations, possible tests and dependencies behind each recommendation.

[Open-source baselines](baselines/README.md) · [Interactive comparison](baselines/index.html) · [Mixed-language report](reports/order-tracker.html) · [Scoring rules](docs/scoring.md) · [Study guide](docs/study.md)

## Quick start

From this checkout run the following command with a directory or source file.

```sh
./airforcode /path/to/project --html report.html --json report.json
```

For a fresh checkout, use current stable Rust (the locked dependencies require at least 1.90), a C compiler and Make. Run `make setup` or `cargo build --release --locked`. The launcher builds in the scanner directory. `make bundle` creates a standalone `dist/airforcode` for the current platform. You can copy that executable into a directory on your PATH and run `airforcode .` without Cargo or Python.

Open the HTML file locally. Select any readiness dimension to see its evidence, weight and recommended action. Select a language, then a file to inspect findings, source locations and proposed checks. **Review context** shows test candidates, effects, imports and dependents. **Open scan** loads a saved JSON report. **Export JSON** saves all languages.

## Reading the scores

A complete directory scan reports three scores out of 100. Higher scores indicate fewer detected structural problems or stronger evidence of support for a change.

| Score | What it tells you | JSON field |
|---|---|---|
| **AI readiness** | How well the repository guides an agent through an edit. Checks include the reach of agent instructions, verification commands and how much code the agent needs to follow. | `readiness.ai.score` |
| **Human readiness** | How well the repository helps a new contributor get started, run tests and submit a change for review. It gives documentation extra weight. | `readiness.human.score` |
| **Code Structure Score** | How simple the code is to follow. Each file starts at 100 and loses points for structural findings such as nested logic, repeated functions and import cycles. The score averages all scored files equally. | `summary.score` |

**Code structure supplies 25% of each readiness score.** Both also use testability, documentation, context efficiency and development setup. Agent instructions supply up to 15 points for AI readiness. Contributor guidance supplies up to 15 points for human readiness. An improved guide can raise readiness while code structure stays the same.

Choose **Compare scores** in a report to see how each dimension contributed to the [weighted totals](docs/scoring.md#project-readiness). CLI language and exclusion options define the scan. The HTML language filter updates the displayed Code Structure Score and file breakdown. Both readiness scores stay fixed for the full scan. Single-file, empty or incomplete scans leave those two scores unavailable.

## Open-source baselines

The [baseline explorer](baselines/index.html) contains ten pinned releases, two for each language. Sort by AI readiness, human readiness or Code Structure Score. The [guide](baselines/README.md) links to source commits, complete JSON reports and the scope used for each project. Open HTML files in a browser after downloading the project. GitHub's file view shows HTML source.

Compare a local checkout of the same project with a saved release. This example reuses the language and exclusion filters recorded for Gin.

```sh
./airforcode /path/to/gin --baseline baselines/gin.json --baseline-scope \
  --html gin-changes.html --fail-on regression
```

## Language support

| Language | Recognized files | Extra context |
|---|---|---|
| Python | .py | Tree-sitter decisions, annotations, local imports and test candidates |
| JavaScript | .js, .jsx, .mjs, .cjs | Relative imports, CommonJS, async callbacks and promise handling |
| TypeScript | .ts, .tsx, .mts, .cts | Same web checks, TSX and explicit signature annotations |
| Go | .go | Methods, grouped parameters, goroutines, discarded call results and package cycles under go.mod |
| Rust | .rs | Functions and closures, match arms, unsafe blocks, inline tests and local use paths |

The scanner parses source without executing target modules, builds, scripts or test commands. It needs no model, API key or project dependencies for analysis. Test execution is a separate verification step. Reports include paths, names, line numbers and diagnostics. Review these details before sharing.

## Try the examples

```sh
./airforcode examples/order-tracker --coverage reports/order-tracker-go.coverprofile --html mixed.html
./airforcode examples/order-tracker --language javascript --language typescript
./airforcode examples/order-tracker --language go
./airforcode examples/parcel-service --html python.html
```

The [order tracker](reports/order-tracker.html) scores **59.8 for AI readiness** and **57.3 for human readiness**. The seven files average **93.7 for structure**. Four have test evidence and neither agent instructions nor contributor guidance was detected. Its TypeScript pricing function needs high-priority review. The Go worker scores 100 for structure but starts a goroutine, discards a call result and has no exercised statements in the supplied profile. Those signals warrant guided review. Visit the JavaScript filter to see how an async callback passed to forEach can return before the work completes.

The [Python example](reports/parcel-service.html) has a Code Structure Score of 89/100. Two of eight files need high-priority review. Changing `<=` to `<` at the weight limit in [carrier selection](examples/parcel-service/parcel/routing.py) leaves the structural score unchanged but breaks an existing test.

All three scores are experimental heuristics. They do not reproduce CodeScene CodeHealth or estimate a probability of agent success. The supplied study evaluated Python contest programs. The cross-language thresholds are uncalibrated extensions. Keep tests and human review in the workflow.

## Compare an edit

1. Establish a passing test suite. Save a baseline with a stable scan root.
2. Make one focused change, run the same tests again and inspect the diff.
3. Compare scans with the same scanner version, languages, exclusions and kind of coverage data.

```sh
./airforcode /path/to/project --json before.json
# Make the change and run the target project's tests.
./airforcode /path/to/project --baseline before.json --html after.html --fail-on regression
```

Regressions include a lower file score, a higher review priority or a new high-priority file. Matching uses relative paths. Renames look like additions and removals. Only matched files are directly comparable. The [self-assessment](reports/self.html) shows the current scanner and dashboard. Run `make self` to refresh it.

## Coverage and options

Supply existing reports separately for each ecosystem. For example, if your tools already produced the following files in a checkout, run this from the scanner directory.

```sh
./airforcode /path/to/project --html report.html \
  --coverage /path/to/project/coverage.json \
  --coverage /path/to/project/coverage/coverage-final.json \
  --coverage /path/to/project/coverage.out
```

| Option | Behavior |
|---|---|
| `--project-name NAME` | Override the report label without changing the scan root or file matching. |
| `--language NAME` | Restrict analysis to python, javascript, typescript, go or rust. Repeat to include several. The default includes all five. |
| `--json FILE` | Write evidence and the rubric as JSON. Use `-` for standard output. |
| `--html FILE` | Write a standalone offline HTML report. |
| `--coverage FILE` | Repeat for coverage.py JSON, Jest or Vitest Istanbul statement JSON, or a Go coverprofile. |
| `--baseline FILE` | Compare against a complete earlier JSON scan with the same rules. |
| `--baseline-scope` | Reuse a native baseline’s language and exclusion filters. Supply new coverage separately if needed. |
| `--exclude GLOB` | Skip file or directory names or relative paths. Repeat as needed. Git ignore files are not interpreted. |
| `--fail-on high` | Flag any high-priority file. |
| `--fail-on guided` | Flag any high or guided file. |
| `--fail-on regression` | Flag any regression against the required baseline. |

A completed scan returns **0**. Gate violations return **1**. Input errors, incomplete scans or no scorable code return **2**, taking precedence over gates. Without a gate, high priority is advisory.

## Verify or extend

```sh
make test       # Rust integration tests
make lint       # formatting, Clippy and policy sync
make demo       # rebuild both example reports
make self       # assess the current project without a baseline
make bundle     # build dist/airforcode
make verify-baselines  # rescan the ten pinned archives
```

The [order tracker guide](examples/order-tracker/README.md) includes separate commands for its JS, TS and Go tests. To refresh the example Go profile, run `go -C examples/order-tracker/api test -coverprofile="$PWD/reports/order-tracker-go.coverprofile" ./...` before `make demo`.

The Python reference API checks the Rust scanner’s results for Python, JavaScript, TypeScript and Go. To run it in a fresh environment, use `python3 -m venv .venv`, `.venv/bin/python -m pip install -r requirements.txt`, then `make reference-test`. See [architecture and trade-offs](docs/architecture.md) for the native implementation and parser differences.

## License

AIR for Code is released under the [MIT License](LICENSE). Third-party dependencies retain their own licenses.
