# AIR for Code

[![AIR for Code checks](https://github.com/shib1000/airforcode/actions/workflows/checks.yml/badge.svg?branch=main)](https://github.com/shib1000/airforcode/actions/workflows/checks.yml)

**Where would a coding agent or a new contributor need help making a change?**

AIR for Code **0.3.0** is a Rust CLI that scans **Python, JavaScript, TypeScript, Go and Rust** locally. It scores code structure, AI readiness and human readiness, then points to the files, tests and dependencies worth reviewing.

[**Download the latest release**](https://github.com/shib1000/airforcode/releases/latest) · [All releases](https://github.com/shib1000/airforcode/releases)

![AIR for Code scans your repository locally and produces a readiness report.](docs/images/local-scan.png)

[Quick start](#quick-start) · [Reading the scores](#reading-the-scores) · [Open-source baselines](#open-source-baselines) · [Example review](#why-a-file-can-score-100-and-still-need-review) · [Scoring rules](docs/scoring.md) · [Study guide](docs/study.md)

## Quick start

### Find the right download

Open the [latest release](https://github.com/shib1000/airforcode/releases/latest) or use the [shell](scripts/detect_air.sh) or [PowerShell](scripts/detect_air.ps1) detector to print the download URL for your OS and processor. Both scripts work offline. They leave downloading and running AIR to you.

| Platform | Use the version in this checkout | Select a specific release |
|---|---|---|
| macOS or Linux | `sh scripts/detect_air.sh` | `sh scripts/detect_air.sh --version 0.1.0` |
| Windows PowerShell | `.\scripts\detect_air.ps1` | `.\scripts\detect_air.ps1 -Version 0.1.0` |

Open the printed URL to download the archive. A saved detector keeps the version it shipped with. It cannot check whether a requested release exists.

### Run the standalone binary

You can also choose the archive directly under **Assets** on the release page. The standalone executable runs without Rust or Python.

| Platform | Filename ends in |
|---|---|
| Mac with Apple silicon | `macos-arm64.tar.gz` |
| Mac with Intel | `macos-x86_64.tar.gz` |
| Linux x86-64 | `linux-x86_64.tar.gz` |
| Windows x86-64 | `windows-x86_64.zip` |

Download `SHA256SUMS` from the same release and [verify the archive](docs/releases.md#verify-a-download). Extract it and open a terminal in the extracted folder. Replace `/path/to/project` with the directory you want to scan. In Windows PowerShell, use `.\airforcode.exe` in place of `./airforcode`.

```sh
./airforcode --version
./airforcode /path/to/project --html report.html --json report.json
```

To skip sample projects and temporary files, repeat `--exclude` for each folder.

```sh
./airforcode /path/to/project --exclude examples --exclude tmp --html report.html --json report.json
```

Open `report.html` locally. Choose a dimension to see the evidence behind its score, or select a file to see specific lines to review. The scanner reads source files without running the project. It needs no model, API key or target dependencies.

### Optional prompt and installation

In a build from this checkout, AIR itself can ask for a project path and keep a copy of the executable in a directory of your choice. These options are new since the published v0.2.0 binaries.

```sh
./airforcode --prompt --install-dir "$HOME/.local/bin" --html report.html
```

```powershell
.\airforcode.exe --prompt --install-dir "$HOME\.local\bin" --html report.html
```

Both options are independent. Omit `--install-dir` for a one-off scan. Choose a directory already on your `PATH` to run `airforcode` from other folders. AIR leaves your shell settings alone and refuses to replace a different executable.

<details>
<summary>Preview the interactive report for the order tracker</summary>

![Order tracker report showing 59.8 AI readiness, 57.3 human readiness, 93.7 for structure and one high-priority file.](docs/images/order-tracker-report.png)

Open the [saved HTML report](reports/order-tracker.html) locally to explore it. **Review context** shows test candidates, effects, imports and dependents. **Open scan** loads saved JSON. **Export JSON** saves all languages.

</details>

### Build from source

For a fresh checkout, use current stable Rust (the locked dependencies require at least 1.90), a C compiler and Make. Run `make setup` or `cargo build --release --locked`. The launcher builds in the scanner directory. `make bundle` creates a standalone `dist/airforcode` for the current platform. You can copy that executable into a directory on your PATH and run `airforcode .` without Cargo or Python.

### Scan a public GitHub repository

With write access to this repository, open [Scan a public GitHub repository](https://github.com/shib1000/airforcode/actions/workflows/public-scan.yml), choose **Run workflow** on `main` and paste a URL such as `https://github.com/shib1000/airforcode`. For this project only, a blank folder list skips `examples` and `tmp` by default. Enter a custom list to replace those defaults or uncheck **use_air_defaults** for a full scan. Each request waits for the owner's approval before a Linux worker starts. The job checks the license, then scans one commit without executing the project.

The run summary shows the scores, AIR version and commit IDs. Download the HTML and JSON reports from **Artifacts** within seven days. [Read the eligibility rules and approval steps](docs/public-scan.md).

## Reading the scores

A complete directory scan reports three scores out of 100. **Code structure accounts for 25% of each readiness score.** The other 75% depends on the support available to the person or agent making the change.

| Score | What it tells you | JSON field |
|---|---|---|
| **AI readiness** | Can an agent find the relevant code, follow editing instructions and verify its work? | `readiness.ai.score` |
| **Human readiness** | Can a contributor set up the project, run tests and submit a change for review? | `readiness.human.score` |
| **Code Structure Score** | How easy is the code to follow? Each file starts at 100 and loses points for problems such as nested logic, duplication and import cycles. All scored files count equally. | `summary.score` |

### What changes when you add a guide?

We scanned the same seven files in the [order tracker](examples/order-tracker) three times. Adding editing rules and verification commands to `AGENTS.md` raised AI readiness from **59.8 to 74.8**. Adding a review process and test instructions to `CONTRIBUTING.md` raised human readiness from **57.3 to 72.3**.

![Adding AGENTS.md raised AI readiness from 59.8 to 74.8. Adding CONTRIBUTING.md then raised human readiness from 57.3 to 72.3. Code structure stayed at 93.7.](docs/images/guide-impact.svg)

Code structure stayed at **93.7**. Each guide earned all 15 points available for its audience in this example. [Reproduce the three scans](docs/scoring.md#reproduce-the-three-scans) or [compare the weights](docs/scoring.md#project-readiness) to see why the scores differ.

Choose **Compare scores** in a report to inspect each contribution. CLI filters set the scan scope. Filtering by language in the report updates the displayed structure score and file list. Both readiness scores stay fixed for the full scan. Single-file, empty or incomplete scans leave those two scores unavailable.

## Open-source baselines

The ten pinned releases include two projects per language. Redux and Gin both score at least 94 for structure and less than 73 for AI readiness.

![Three scores for ten pinned releases across five languages. Redux scores 70.2 for AI, 85.4 for humans and 94.9 for structure. Gin scores 72.5, 80.4 and 94.0 respectively.](docs/images/open-source-baselines.svg)

Use the [baseline guide](baselines/README.md) for the numbers, source commits and scan scope. Open the [interactive comparison](baselines/index.html) locally to sort by any score. Each baseline describes a specific release and set of files.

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

Run the project's tests separately to verify behavior. Reports include paths, names, line numbers and diagnostics. Review these details before sharing.

## Try the examples

```sh
./airforcode examples/order-tracker --coverage reports/order-tracker-go.coverprofile --html mixed.html
./airforcode examples/order-tracker --language javascript --language typescript
./airforcode examples/order-tracker --language go
./airforcode examples/parcel-service --html python.html
```

### Why a file can score 100 and still need review

The [Go worker](examples/order-tracker/api/worker.go#L5-L8) is short and has no structural deductions. The [order tracker report](reports/order-tracker.html) still recommends **Guided** review. Two lines raise questions about error handling and shutdown, and the supplied profile shows no coverage for either statement.

![Line 6 discards the error from json.Marshal. Line 7 launches a goroutine to send the result. The supplied Go coverage profile covers zero of two statements.](docs/images/worker-review.svg)

Select **TypeScript** to inspect the high-priority pricing function or **JavaScript** to see why an async callback passed to `forEach` can let the caller return before the work completes.

The [Python example](reports/parcel-service.html) has a Code Structure Score of 89/100. Two of eight files need high-priority review. Changing `<=` to `<` at the weight limit in [carrier selection](examples/parcel-service/parcel/routing.py) leaves the structural score unchanged but breaks an existing test.

All three scores are experimental heuristics. They do not reproduce CodeScene CodeHealth or estimate a probability of agent success. The supplied study evaluated Python contest programs. The cross-language thresholds are uncalibrated extensions. Keep tests and human review in the workflow.

## Find task context before editing (experimental)

Build from this checkout to use [task guidance](docs/task-guidance.md). Pre-edit guidance is experimental. Our studies have not established that it helps coding agents, and it may change or be removed. These modes include source excerpts. Keep the reports private when reviewing sensitive code.

```sh
./airforcode examples/parcel-service --task "Change the weight limit in choose_carrier" --context-budget 2000
./airforcode . --impact --diff HEAD --exclude examples --exclude tmp
```

The first command finds relevant functions, calls and candidate assertions without a Git requirement. The second suggests regression checks for edits in a Git working tree. Only an external runner can establish test outcomes.

## Connect AIR to an editor or CI

Build with `make bundle`. Use [repository analysis and agent integrations](docs/agent-integration.md) to inspect possible callers, find shared helpers, review API changes or supply guidance to a coding agent.

```sh
dist/airforcode . --graph --patterns --exclude examples --exclude tmp --json repository.json
dist/airforcode . --pre-edit "Change the coverage threshold" --exclude examples --exclude tmp
dist/airforcode . --post-edit --history --exclude examples --exclude tmp
```

The [setup guide](docs/agent-integration.md#connect-an-mcp-client) includes examples for Codex, Claude Code and Cursor. The MCP server and hooks are opt-in and read-only. Configure them only for projects whose excerpts you can share with your agent.

## Review a Git change

Build from this checkout and run the following commands in a local Git working tree. For uncommitted edits, use `--agent` alone. To include commits on your branch, choose a local base such as `origin/main`.

```sh
./airforcode . --agent --diff origin/main --history --json review.json
```

The agent view shows changed locations and up to three checks to address first. The JSON keeps all candidates, callers and history. For example, changing the parcel weight limit points to both the exact-limit test and the priority fallback test. These checks start **pending**. Run tests separately, then import the [observed results](docs/change-review.md) from your runner.

```sh
./airforcode . --agent --diff origin/main --test-results observed.json --fail-on verification --json checked.json
```

A reported failure stops the agent view with exit 1. For a repair, use [`--resolve checked.json`](docs/change-review.md#4-close-or-escalate-a-failed-review) to require a production edit and fresh passes. An agent that cannot repair the failure must give an explicit `--unresolved` reason. This keeps the gate closed.

The gate checks the suggested tests for this snapshot. Keep your issue-specific tests and normal CI suite in place. AIR leaves the three scoring formulas unchanged. See the [five-project repair and review results](docs/experiments/five-project-repeat/README.md) and the [matched review benchmark](docs/experiments/matched-review/README.md) for observed outcomes and limitations. The [task guidance repeat](docs/experiments/phase-review/README.md) compares AIR with identical inline code and test feedback across five projects. The [adaptive guidance rerun](docs/experiments/adaptive-review/README.md) tied at 4/5 valid final decisions per group. Both groups produced passing code on all five tasks.

## Compare an edit

1. Establish a passing test suite. Save a baseline with a stable scan root.
2. Make one focused change, run the same tests again and inspect the diff.
3. Compare scans with the same scanner version, languages, exclusions and kind of coverage data.

```sh
./airforcode /path/to/project --json before.json
# Make the change and run the target project's tests.
./airforcode /path/to/project --baseline before.json --html after.html --fail-on regression
```

Regressions include a lower file score, a higher review priority or a new high-priority file. Matching uses relative paths. Renames look like additions and removals. Only matched files are directly comparable. The [self-assessment](reports/self.html) shows the current scanner and dashboard. Run `make self` to refresh it. [See how the scores changed one commit at a time](docs/readiness-improvements.md), including a comparison with and without the teaching examples.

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
| `--prompt` | Ask for the project path on standard input. Omit the positional path when using this option. |
| `--install-dir DIR` | Keep a copy of the running executable in the chosen directory. Existing commands are protected. |
| `--project-name NAME` | Override the report label without changing the scan root or file matching. |
| `--language NAME` | Restrict analysis to python, javascript, typescript, go or rust. Repeat to include several. The default includes all five. |
| `--json FILE` | Write evidence and the rubric as JSON. Use `-` for standard output. |
| `--html FILE` | Write a standalone offline HTML report. |
| `--coverage FILE` | Repeat for coverage.py JSON, Jest or Vitest Istanbul statement JSON, or a Go coverprofile. |
| `--diff REV` | Compare supported files in a working directory with a local Git commit. Add a `review` section to the terminal and JSON output. |
| `--graph`, `--patterns` | Export the static relationship graph or naming and reuse evidence in JSON. |
| `--task DESCRIPTION`, `--pre-edit DESCRIPTION` | Experimental. Rank functions and show relevant excerpts, precautions, assertions and callers. |
| `--post-edit` | Review behavior, API risks, callers and verification. Defaults to `--diff HEAD`. |
| `--api-compat` | Review possible changes to public signatures, types and return values. Defaults to `--diff HEAD`. |
| `mcp --root DIR`, `hook --root DIR` | Run a local stdio server or process one editor event. |
| `--contracts` | Preview static behavioral evidence from the selected source. |
| `--impact`, `--regression-risk` | Show a combined caller and risk analysis. Default to HEAD. |
| `--context-budget BYTES` | Override the adaptive context limit with 1–65,536 UTF-8 bytes. |
| `--agent` | Show the most relevant checks, failures first. Defaults to `--diff HEAD`. Failed observations return 1. |
| `--history` | Add possible fix patterns, edit counts and co-edited files to a change review using up to 100 local non-merge commits. |
| `--test-results JSON` | Import external outcomes for the suggested checks in the same [review snapshot](docs/change-review.md). |
| `--resolve FAILED_REPORT` | Recheck the failures in a saved AIR JSON report against a revised snapshot with the same base and filters. |
| `--unresolved REASON` | Record why a failure remains open. Exits 1. |
| `--baseline FILE` | Compare against a complete earlier JSON scan with the same rules. |
| `--baseline-scope` | Reuse a native baseline’s language and exclusion filters. Supply new coverage separately if needed. |
| `--exclude GLOB` | Skip file or directory names or relative paths. Repeat as needed. Change reviews, MCP and hooks also skip Git-ignored untracked paths. |
| `--fail-on high` | Flag any high-priority file. |
| `--fail-on guided` | Flag any high or guided file. |
| `--fail-on regression` | Flag any regression against the required baseline. |
| `--fail-on api` | Flag possible API incompatibilities in a change review. |
| `--fail-on verification` | Flag failed, missing, skipped or pending checks in a change review. |

A completed scan returns **0**. Gate violations return **1**. Input errors, incomplete scans or no scorable code return **2**, taking precedence over gates. Without a gate, high priority is advisory.

## Verify or extend

The [CI workflow](.github/workflows/checks.yml) runs on pushes, pull requests and manual runs. It builds and tests the Rust CLI on Linux, macOS and Windows, comparing both example scans with their saved reports. Linux also checks formatting, Clippy, the scoring policy, release tools, example tests and the ten saved baselines.

Open the [Actions run](https://github.com/shib1000/airforcode/actions/workflows/checks.yml) to see all three scores. Download `airforcode-readiness` within seven days for the HTML and JSON reports.

For pull requests, CI scans the base commit and proposed merge with the same binary, excluding `examples` and `tmp`. The check fails on a lower file score, a higher review priority or a new high-priority file. Changes to AI and human readiness appear in the summary and do not trigger the regression check. The Linux job also [summarizes possible API and behavior changes](docs/agent-integration.md#pull-request-verification) and the suggested checks it could match to this run of the native tests.

```sh
make test       # Rust unit and integration tests
make lint       # formatting, Clippy and policy sync
make tooling-test  # CI and release tools and Python example tests
make demo       # rebuild both example reports
make self       # assess the current project without a baseline
make bundle     # build dist/airforcode
make verify-baselines  # rescan the ten pinned archives
```

The [order tracker guide](examples/order-tracker/README.md) includes separate commands for its JS, TS and Go tests. To refresh the example Go profile, run `go -C examples/order-tracker/api test -coverprofile="$PWD/reports/order-tracker-go.coverprofile" ./...` before `make demo`.

Rust handles all five languages, including Python. The former Python package and `python -m readiness` command have been removed. Use `./airforcode PATH --json -` for structured output. The [CI and release tools](docs/architecture.md#verification) and Python example tests use the Python 3.9+ standard library.

## Releases

The [release workflow](https://github.com/shib1000/airforcode/actions/workflows/release.yml) builds standalone binaries for macOS (Apple silicon and Intel), Linux x86-64 and Windows x86-64. The [latest release](https://github.com/shib1000/airforcode/releases/latest) includes a license in each archive and a `SHA256SUMS` file. The binaries are unsigned.

Releases from `main` require two owner approvals. **release-tests** starts the builds and tests the packaged executables on the sample projects. Linux also rescans all ten open-source baselines. After those checks pass, **release** authorizes the tag and publication. Previews stop after testing. See the [release guide](docs/releases.md) for version selection, approval and verification.

## License

AIR for Code is released under the [MIT License](LICENSE). Third-party dependencies retain their own licenses.
