# Scan a public repository on GitHub Actions

## Request a report

1. With write access to AIR for Code, open [Scan a public GitHub repository](https://github.com/shib1000/airforcode/actions/workflows/public-scan.yml). Choose **Run workflow** and keep `main` selected.
2. Enter one repository URL, for example `https://github.com/shib1000/airforcode`. A trailing slash or `.git` is fine. Omit credentials, branch names, query strings and fragments. **Treat every workflow input as public. Never paste a token.**
3. Leave **exclude_folders** blank to skip `examples` and `tmp` for `shib1000/airforcode`, matching `make self`. To scan the full project, clear **use_air_defaults** too. Other repositories have no default exclusions. A custom folder list replaces the defaults.
4. Choose **Run workflow** to request approval. The title identifies the request number and requester. The owner should confirm the target and exclusions with the requester before approval and reject unfamiliar requests. For a known target, the owner opens **Review deployments**, selects **public-scan** and chooses **Approve and deploy** or **Reject**. This approval only starts a scan. The workflow never publishes a release or writes to the target.
5. Once the run finishes, open its **Summary** for AI readiness, human readiness and code structure. Download the artifact under **Artifacts**, unzip it and open `report.html` locally. Keep `report.json` for later comparisons.

Only `shib1000` can approve scans in this repository, including requests they started. The [public-scan environment](https://github.com/shib1000/airforcode/settings/environments) allows only `main` and disables administrator bypass. No scan worker starts before approval. The job verifies the owner's approval again before fetching any code. To retry, start a **new** workflow request. Re-runs of existing requests are skipped so that old approvals cannot authorize another scan.

## Exclude sample folders

Enter comma-separated names or relative paths such as `examples, packages/web/demo`. A single name matches anywhere in the tree. A path containing a slash is relative to the repository root. Matches are case sensitive and skip files as well as directories with that exact name. The public form accepts letters, digits, spaces, periods, underscores and hyphens. Use the local CLI for glob patterns.

The job applies these filters when it scans the downloaded archive. License and archive size checks still cover the whole repository. Review the exclusions in the run summary, the HTML report title or `scope.exclude` in JSON. Compare scores only across the same scope.

```sh
./airforcode . --exclude examples --exclude packages/web/demo --json before.json
# After editing the project, reuse the recorded filters.
./airforcode . --baseline before.json --baseline-scope --html changes.html
```

## Which repositories qualify?

After approval, the worker uses anonymous GitHub requests to check that the project is public, enabled and available at the supplied address. It resolves the default branch at that time and uses the same commit for the [GitHub license lookup](https://docs.github.com/en/rest/licenses/licenses#get-the-license-for-a-repository) and source archive.

The license must have a GitHub-detected SPDX identifier on the [allowlist](../scripts/osi-licenses.txt). This list contains identifiers marked `isOsiApproved` in [SPDX License List 3.29.0](https://github.com/spdx/license-list-data/blob/v3.29.0/json/licenses.json). Missing, unknown and unlisted licenses stop the job before it downloads source. GitHub can miss custom or multiple licenses. This check cannot establish the licensing of every file. Review the project's terms before approving.

## What runs and what is retained?

One Ubuntu worker runs at a time, with a 12-minute job limit and a 3-minute scanner limit. The [scan script](../scripts/public_scan.py) accepts at most 32 MiB of compressed data, 160 MiB of expanded archive data and 20,000 entries. It blocks redirects and unsafe paths and copies only ordinary files into a temporary directory. It skips links and never fetches submodules, installs project dependencies, or runs target code, tests or build commands.

The workflow reads the submitted URL and exclusions from the GitHub event file and validates them before making target requests. The scanner receives only an isolated home directory and an empty executable search path. [Gitleaks](https://github.com/gitleaks/gitleaks) checks both reports and the summary before publication. A detection or a failed check withholds all three.

Only the two reports are uploaded. Treat the run summary and artifacts as public. Reports contain paths, names, line numbers and findings. Artifacts expire after seven days. This retention period does not remove the run summary or logs.

Both reports include the same metadata.

| Field | What it records |
|---|---|
| `scanner.version`, `scanner.commit` | AIR release version and its full source commit |
| `scanner.archiveSha256`, `scanner.workflowCommit` | Linux release archive digest and workflow revision |
| `source.repo`, `source.branch`, `source.commit` | Target repository, default branch and exact commit scanned |
| `source.license`, `source.sha256` | Detected license and downloaded source archive digest |

The [workflow](../.github/workflows/public-scan.yml) pins the Linux x86-64 release, verifies the tag's commit and archive checksum, and checks the CLI version and report engine. To change scanners, update `AIR_VERSION`, `AIR_COMMIT` and `AIR_ARCHIVE_SHA256` together using a reviewed [release](https://github.com/shib1000/airforcode/releases).

If GitHub cannot verify eligibility or a limit is exceeded, the job stops. If AIR writes an incomplete report, the job fails and retains the diagnostics without presenting partial scores in the summary. Check the [supported languages](../README.md#language-support) and [scoring rules](scoring.md) when interpreting results.
