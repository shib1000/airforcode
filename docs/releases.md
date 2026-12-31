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

1. Leave **Build and verify only** checked for a preview. Clear it to request publication. Start the workflow.
2. Review the version and source commit in the run summary. The workflow applies the candidate version to temporary checkouts, runs the [CI checks](../.github/workflows/checks.yml), builds the four native executables and verifies their versions and archive contents.
3. Download the combined `release-v0.x.y` artifact from the run. It contains the four archives and `SHA256SUMS`. The preview ends here. Artifacts are available for seven days.
4. For publication, the repository owner opens **Review deployments**, selects **release**, then chooses **Approve and deploy** or **Reject**. The owner can review a run they started. Only approve a version and commit you have checked.
5. The publishing job verifies the owner approval, the selected commit on `main`, tag availability and the checksums of the reviewed artifact. A version bump updates the Rust manifest and lockfile, the Python reference and version text in the docs. The job pushes any version commit and its tag together, then creates a [GitHub Release](https://github.com/shib1000/airforcode/releases) with the reviewed archives and generated notes.

If `main` changes while approval is pending or the artifacts expire, start a new run. If publication fails after the tag was pushed, check the tag, draft release and attached files before completing the release manually. Keep the original tag and use only the verified files from that run.

The [release environment](https://github.com/shib1000/airforcode/settings/environments) restricts deployments to `main` with the owner as required reviewer and administrator bypass disabled. Only the publishing job has repository write permission. The workflow does not publish to a package registry.

## Verify a download

| Platform | Archive suffix |
|---|---|
| macOS, Apple silicon | `macos-arm64.tar.gz` |
| macOS, Intel | `macos-x86_64.tar.gz` |
| Linux, x86-64 | `linux-x86_64.tar.gz` |
| Windows, x86-64 | `windows-x86_64.zip` |

Download the archive and `SHA256SUMS` from the same release. Compare the SHA-256 value for your filename with the value in that file. On macOS use `shasum -a 256 FILENAME`, on Linux use `sha256sum FILENAME`, and in PowerShell use `Get-FileHash FILENAME -Algorithm SHA256`.

Extract the archive and run `./airforcode --version` or `.\airforcode.exe --version` on Windows. The output should match the release version. The binaries are unsigned and macOS builds are not notarized.
