# Open-source baselines

[Open the comparison dashboard locally](index.html) · [Summary data](summary.json) · [Commits, SHA-256 hashes and filters](projects.json) · [Scoring method](../docs/scoring.md)

These are fixed reference points for future changes to each project. The sample contains two projects per language. It was selected for recognizability, different layouts and successful parsing within the chosen scope. It cannot establish an industry average or a probability of successful agent edits.

![AI readiness, human readiness and code structure by release. The table below lists all three scores and links to the underlying evidence.](../docs/images/open-source-baselines.svg)

<!-- BEGIN RESULTS -->
Across 10 releases, the scanner scored **366 files** containing **67,203 source lines**. **70 files** reached high priority.

| Language | Source release | AI readiness | Human readiness | Code Structure Score | Files | High | Guided | Routine | Test links | Evidence |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| Python | [psf/requests v2.34.2](https://github.com/psf/requests/tree/6e83187b8feb273ed4c6cdab5efd8d54901dfab3) | 59.2 | 65.3 | 70.5 | 19 | 6 | 8 | 5 | 14 | [Report](requests.html) · [JSON](requests.json) |
| Python | [pallets/flask 3.1.3](https://github.com/pallets/flask/tree/22d924701a6ae2e4cd01e9a15bbaf3946094af65) | 65.2 | 73.4 | 69.6 | 24 | 9 | 12 | 3 | 15 | [Report](flask.html) · [JSON](flask.json) |
| JavaScript | [expressjs/express v5.3.0](https://github.com/expressjs/express/tree/cf6722bf89a86905281d9160b6482e08166b5ef0) | 59.2 | 70.8 | 89.7 | 7 | 1 | 5 | 1 | 1 | [Report](express.html) · [JSON](express.json) |
| JavaScript | [axios/axios v1.23.0](https://github.com/axios/axios/tree/18688132587885a6e376057b1cf7daaffdeae9d0) | 85.6 | 86.0 | 84.4 | 76 | 14 | 34 | 28 | 50 | [Report](axios.html) · [JSON](axios.json) |
| TypeScript | [reduxjs/redux v5.0.1](https://github.com/reduxjs/redux/tree/50b010210df25c470386f7e39a9389a4a77b3842) | 70.2 | 85.4 | 94.9 | 17 | 1 | 9 | 7 | 8 | [Report](redux.html) · [JSON](redux.json) |
| TypeScript | [sindresorhus/ky v2.3.0](https://github.com/sindresorhus/ky/tree/253f2974a1c8e61f885a62206471e4e3972518b5) | 72.5 | 61.6 | 80.6 | 31 | 5 | 23 | 3 | 11 | [Report](ky.html) · [JSON](ky.json) |
| Go | [gin-gonic/gin v1.11.0](https://github.com/gin-gonic/gin/tree/6ad6205e9c94a4b8a320219e28c37c29d22a7a2c) | 72.5 | 80.4 | 94.0 | 55 | 5 | 33 | 17 | 28 | [Report](gin.html) · [JSON](gin.json) |
| Go | [spf13/cobra v1.10.2](https://github.com/spf13/cobra/tree/88b30ab89da2d0d0abb153818746c5a2d30eccec) | 68.5 | 79.8 | 81.7 | 19 | 3 | 15 | 1 | 15 | [Report](cobra.html) · [JSON](cobra.json) |
| Rust | [serde-rs/json v1.0.158](https://github.com/serde-rs/json/tree/82d8261fa536e6a7866d4dd524dd1b92545f4495) | 56.0 | 66.7 | 90.6 | 37 | 3 | 29 | 5 | 8 | [Report](json.html) · [JSON](json.json) |
| Rust | [BurntSushi/ripgrep 16.0.0](https://github.com/BurntSushi/ripgrep/tree/669cb4c755db20b26c3af3d923c042ae224c7496) | 63.6 | 68.2 | 78.0 | 81 | 23 | 48 | 10 | 37 | [Report](ripgrep.html) · [JSON](ripgrep.json) |
<!-- END RESULTS -->

## Scope and interpretation

Each row uses only the named language at the linked commit. The scanner counts nonempty application files within that scope. It excludes conventional test files from the mean and uses them as possible evidence. Rust tests within a production file can supply evidence for that file. Test links count files with at least one candidate. We supplied no coverage data, installed no target dependencies and ran no target code or test suites.

Every project uses the [same exclusion list](projects.json) in addition to the [built-in filters](../src/scan.rs). The list skips common examples, docs, generated bundles, fixtures, benchmarks and tooling by name. Unusual names or layouts can leave helper code in the results or hide real code. Type declarations outside `*.d.ts` can count as scored TypeScript files. Static dependency cycles include type imports and may be intentional.

**AI readiness** measures support for coding agents, including file-specific editing rules and verification commands. **Human readiness** measures support for new contributors, including README instructions and the review process. The Code Structure Score accounts for 25% of each. The other dimensions measure test evidence, setup, documentation, context efficiency and guidance for the relevant audience.

Select **Compare scores** in any report for the [weights and evidence](../docs/scoring.md#project-readiness). Guide checks use English patterns. Scan filters, non-English guidance or unconventional file locations can hide useful information.

The **Code Structure Score** averages file scores after deductions for complexity, duplication and import cycles. Files below 70 receive high review priority. The score can hit zero when a single file contains many functions with findings. Small modules can raise a project average. Inspect the individual reports before deciding how much oversight a change needs.

[Excluded snapshot diagnostics](limitations.json) records the paths and parser errors encountered on five additional snapshots. These include Gin v1.13.0, which used Go syntax that this grammar rejected in two tests. Gin v1.11.0 parsed within the common scope. The other snapshots with parser failures were Hono, Anyhow, Immer and date-fns. No individual failing source files were silently removed to complete a baseline.

## Compare a local checkout

Run the following from the scanner root. Supply the repository root for a checkout or fork of the same project. No checkout is required to browse the saved reports.

```sh
./airforcode /path/to/express --baseline baselines/express.json --baseline-scope \
  --html changes.html --json changes.json --fail-on regression
```

The Rust binary reads the saved language and exclusions. This reproduces selection only. It does not download a repository or verify that your local checkout is the same revision. Files match by relative path. A lower score, higher priority or new high-priority file returns status 1. Missing files are reported separately. An incomplete scan or no shared paths returns 2.

## Rebuild or verify

The maintainer helper uses Python 3.9+ and curl. A normal scan and a baseline comparison require only the native executable.

```sh
python3 -B scripts/baselines.py --check-index  # check saved reports and pages offline
make verify-baselines                         # fetch pinned archives and compare every report
make verify-baselines ARCHIVES=tmp/archives   # reuse cached archives, fetch missing ones
make baselines ARCHIVES=tmp/archives          # explicitly refresh saved reports and pages
```

A cache uses filenames such as `express.tar.gz` and `gin.tar.gz`. The verifier checks each archive hash before extracting regular files in a temporary directory. It retains the original scan timestamp on identical results. A changed upstream archive can fail verification even if its Git commit is unchanged. Investigate the archive contents and provenance before updating a checksum. Keep the original artifacts when comparing different scanner versions.
