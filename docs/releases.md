# Releasing AIR for Code

Open [Release AIR for Code](https://github.com/shib1000/airforcode/actions/workflows/release.yml), choose **Run workflow** and select `main`. Pushes and pull requests only run CI.

## Choose a version

| Version input | Result |
|---|---|
| `auto` | Use the current Cargo version if it is newer than all existing 0.x tags. Otherwise increment the highest patch number in the latest 0.x series. |
| `minor` | Increment the higher minor version from the manifest and existing 0.x tags, then reset the patch to zero. |
| `0.2.1` or `v0.2.1` | Request that exact 0.x version. It must be at least the source version and newer than all existing 0.x tags. |

With the original source version and no tags, `auto` selects `v0.1.0`. The next automatic release would be `v0.1.1`.

## Preview or publish

1. Leave **Stop after approved tests** checked for a preview. Clear it to request a release. Start the workflow.
2. **Approve testing.** Check the request number, requester, intended version and source commit. The title omits the raw input. Only enter public version information. In **Review deployments**, select **release-tests** and choose **Approve and deploy** to start the release builds and checks. Rejecting here avoids the release workload. This approval grants no permission to publish.
3. **Review the results.** Check the resolved version, test results and checksums in the run summary. Download the combined `release-v0.x.y` artifact with all four archives and `SHA256SUMS`. Previews finish here. Artifacts are available for seven days.
4. **Approve publication.** Only after every check passes, a release request presents a second **Review deployments** prompt. Select **release** and choose **Approve and deploy** or **Reject**.
5. The publishing job verifies both owner approvals, the selected commit on `main`, tag availability and the checksums of the reviewed artifact. A version bump updates the Rust manifest and lockfile, the platform detection scripts and version text in the docs. The job pushes any version commit and its tag together, then creates a [GitHub Release](https://github.com/shib1000/airforcode/releases) with the reviewed archives and generated notes.

If `main` changes while approval is pending or the artifacts expire, start a new run. If publication fails after the tag was pushed, check the tag, draft release and attached files before completing the release manually. Keep the original tag and use only the verified files from that run.

Both [environments](https://github.com/shib1000/airforcode/settings/environments) restrict deployments to `main` with the owner as required reviewer and administrator bypass disabled. The owner can approve a run they started. Only the publishing job has repository write permission. Checkout discards its credentials. The push uses a GitHub CLI credential helper scoped to that one Git command, separate from version preparation. The workflow does not publish to a package registry.

## What the first approval runs

The [CI checks](../.github/workflows/checks.yml) first run a checksum-pinned [Gitleaks](https://github.com/gitleaks/gitleaks) scan of the checkout on Linux. A match or scanner error stops tests and packaging without printing findings. This check also runs for ordinary CI. The Linux readiness reports must pass a separate check before display or upload. Pattern detection can miss secrets. Keep credentials out of commits, test output, workflow inputs and artifacts.

After the checkout passes, CI builds the requested version. Each of the four runners unpacks its archive into a fresh temporary folder, checks the license and executable, and runs the installed CLI with only that directory on its search path. It checks the version and scans both example projects, including the supplied Go coverage profile for the order tracker.

Linux also downloads the [ten pinned source archives](../baselines/projects.json) once, verifies each SHA-256 digest and scans the sources without executing upstream code. For each project, the [acceptance test](../scripts/acceptance.py) compares the full scan with the saved report, including all three scores, findings and review priorities. It checks the requested version separately and ignores the capture time and archive metadata. It also verifies the offline HTML viewer and checks that the embedded data matches the JSON file. A mismatch stops the workflow before publication approval.

Ordinary push and pull request checks still run automatically. They use the saved baseline index and skip these release-only package tests and downloads.

## Verify a download

| Platform | Archive suffix |
|---|---|
| macOS, Apple silicon | `macos-arm64.tar.gz` |
| macOS, Intel | `macos-x86_64.tar.gz` |
| Linux, x86-64 | `linux-x86_64.tar.gz` |
| Windows, x86-64 | `windows-x86_64.zip` |

Download the archive and `SHA256SUMS` from the same release. Compare the SHA-256 value for your filename with the value in that file. On macOS use `shasum -a 256 FILENAME`, on Linux use `sha256sum FILENAME`, and in PowerShell use `Get-FileHash FILENAME -Algorithm SHA256`.

Extract the archive and run `./airforcode --version` or `.\airforcode.exe --version` on Windows. The output should match the release version. The binaries are unsigned and macOS builds are not notarized.
