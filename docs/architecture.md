# Implementation

The production command is a native Rust executable. It embeds the grammars, scoring policy and offline viewer. Build with `make setup` and copy `dist/airforcode` after `make bundle` to machines with a compatible OS and CPU. The command needs no Python interpreter, target-language toolchains or network access to scan. The first build needs Cargo, a C compiler for the embedded grammars and access to the locked crates or a populated Cargo cache.

## Data flow

1. [The CLI](../src/main.rs) validates options and protects input files. [Scan orchestration](../src/scan.rs) selects paths and [discovery](../src/discovery.rs) reads source and guides without traversing symlinks, executing code or reading repository instructions as commands. It records scan filters in JSON.
2. [Tree-sitter parsing](../src/tree.rs) selects the grammar, handles syntax recovery and hashes duplicate bodies. [Analysis](../src/syntax.rs) measures control flow within each function scope. [Observations](../src/observations.rs) record import references, possible tests, effects and language-specific review notes. Parsers are reused across files.
3. [Linking](../src/links.rs) resolves local edges, links possible tests and passes resolved imports to an [iterative graph traversal](../src/graph.rs) for dependency cycles. JavaScript and TypeScript share a graph. Go cycles use packages within scanned modules. Rust import linking is approximate.
4. [Coverage readers](../src/coverage.rs) attach externally supplied statement counts. [Scoring](../src/model.rs) applies the [embedded rubric](../src/rubric.json). The scan aggregates file scores and optionally compares relative paths to a previous JSON report.
5. [Project readiness](../src/readiness.rs) combines the structural summary with test evidence, source sizes, local imports, setup paths and checks on eligible guides. Discovery collects text matches and guide scopes without retaining the text. The versioned `readiness` object is independent of file-level regression checks.
6. In [change review](change-review.md) or [task guidance](task-guidance.md) mode, [symbol extraction](../src/symbols.rs) indexes functions, calls and test names during parsing. [Local Git reads](../src/review/git.rs) supply base blobs and optional history. The [review](../src/review/mod.rs) compares function definitions, suggests checks and [attaches external results](../src/review/results.rs) after scoring. The [resolution check](../src/review/resolution.rs) carries previous failures across edits. The [compact agent view](../src/terminal/agent.rs) prioritizes failed assertions and the JSON retains the complete evidence.
7. Opt-in [guidance](../src/review/guidance/mod.rs) uses [syntax evidence](../src/evidence.rs) from the same parsed snapshot to rank task matches, trace callers, extract assertions and suggest regression checks. Pre-edit guidance is experimental. The [repair controller](../tests/phase_benchmark/repair.md) used in the experiments is benchmark tooling outside the product. The scanner never invokes it.
8. [Repository analysis](../src/review/repository.rs) links indexed types, functions, tests and resolved imports. [API comparisons](../src/review/api.rs) use [signature fingerprints](../src/interface.rs). Optional [history](../src/review/history.rs) groups potential corrections by file. The [adaptive renderer](../src/review/guidance/adaptive.rs) selects a context limit after ranking.
9. The [stdio server and event hook](../src/agent/mod.rs) use the same scan entry point with a fixed root. The separate [CI adapter](../scripts/ci_review.py) maps native test logs to a saved plan and renders a Markdown summary without source excerpts.
10. [Report assets](../readiness/web) are embedded at compile time. The dashboard filters the scan evidence used by the [terminal](../src/terminal.rs). JSON exports include all files even when the page is filtered.

## Verification

Rust implements the scanner for all five languages. `make test` runs the [native tests](../tests/native.rs) against both example projects and compares their JSON with the saved reports. It checks the engine against the Cargo version and ignores the capture timestamp. The comparison covers file evidence, language summaries, readiness dimensions and the scoring policy.

`make tooling-test` uses the Python standard library to test CI and release scripts and run the Python example tests. The public scan workflow uses [a Python script](../scripts/public_scan.py) to validate the request, download a snapshot and invoke the pinned Rust executable. These files appear in the repository’s self-scan alongside the Rust source and viewer.

The policy source is [readiness/rules.py](../readiness/rules.py). After an intentional change run `python3 -B scripts/export_rules.py` and update [scoring.md](scoring.md) and tests. `make lint` checks the snapshot. Rust builds read only the committed JSON and do not invoke the exporter.

## Reproducibility

[Baseline tooling](../scripts/baselines.py) is a separate maintainer utility using Python's standard library and curl. It verifies SHA-256 archives, extracts regular files in temporary directories, and calls the Rust binary with the filters in [projects.json](../baselines/projects.json). It refuses to save partial scans. `--check-index` compares the stored index and dashboards with saved reports offline. `make verify-baselines` also reacquires or reads every snapshot and repeats the scans. For identical results the original capture timestamp is retained. See the [baseline guide](../baselines/README.md).
