# Reviewing the same broken patch across four conditions

**One repair passed. The other 19 reviewers declared the task unresolved without inspecting the source.** The updated AIR reviewer repaired python-semver. The experiment cannot establish a general improvement in repair rates. It does demonstrate that AIR can enforce a decision on a known failure and report what remains open.

[All 20 attempts](report/attempts.csv) · [Decisions, reasons and edits](report/proposals.json) · [Per-check outcomes](report/checks.json) · [Totals and paired comparisons](report/summary.json) · [Frozen inputs](frozen.json) · [Study plan](../../../tests/review_benchmark/protocol.md)

## Results

| Condition | Solved | Explicitly unresolved | Source inspections by session | Guidance characters | Total tokens | Agent seconds |
|---|---:|---:|---:|---:|---:|---:|
| Updated AIR | 1/5 | 4 | 1/5 | 1,770 | 73,530 | 23.0 |
| Previous AIR | 0/5 | 5 | 0/5 | 3,386 | 43,978 | 15.6 |
| Test feedback alone | 0/5 | 5 | 0/5 | 1,158 | 43,271 | 14.9 |
| Unaided | 0/5 | 5 | 0/5 | 0 | 42,870 | 15.4 |

The guidance column totals supplemental text across five tasks. The updated scanner reduced it by **47.7%** compared with the previous build. Total reported input and output includes cached input once. Only the successful reviewer used the shell, making three calls to inspect code. That session accounts for 38,822 tokens. Shorter guidance therefore did not translate into lower total token use in this run. Elapsed time includes session startup and excludes fixture preparation and grading.

## Cases

All five public projects are new to this experiment series. We deliberately introduced a fault into each pinned package. These are controlled mutations. They make no claim about defects in upstream releases. Each link includes the original commit, control results, observed assertion and actual supplemental guidance.

| Project | Fault | Updated AIR | All three controls |
|---|---|---|---|
| [more-itertools](inputs/more-itertools.json) | Dropped the last partial chunk | Unresolved | Unresolved |
| [humanize](inputs/humanize.json) | Rounded signed sizes using fixed precision | Unresolved | Unresolved |
| [python-semver](inputs/python-semver.json) | Incremented the first digit run and lost padding | Repaired | Unresolved |
| [schedule](inputs/schedule.json) | Treated false-valued tags as absent and exposed the job list | Unresolved | Unresolved |
| [simplejson](inputs/simplejson.json) | Normalized finite decimals and lost significant formatting | Unresolved | Unresolved |

For python-semver, the public assertion expected `v2.build.10z` from `v2.build.09z`. The broken patch produced `v3.build.09z`. The reviewer found the last digit run, preserved its minimum width, and passed the visible check, three hidden fault checks and four preservation checks. Only one patch was applied, so the other 19 decisions have no patch regression measurement.

## What was controlled

The [runner](../../../tests/review_benchmark/README.md) used 20 fresh low-effort GPT-6-Luna sessions, Codex CLI 0.179.0-alpha.5.1, 120 seconds, 12 command calls, four literal edits and 5,000 replacement characters per session. Each session saw a disposable read-only snapshot of the same proposed package for its project, including one visible test and `failure.json`. The fingerprint manifest confirms identical source and evidence within each four-way comparison. Reviewers had no Git history, original implementation, other responses or hidden tests.

The unaided arm received no extra guidance. The feedback arm received the public observation inline. The previous AIR arm received the old report with pass/fail data. The updated AIR arm received the compact report with the assertion, expected and actual values and a repair-or-declare instruction. The same schema allowed repair, unresolved or accept in every condition. This design compares the combined guidance strategies. It cannot isolate one feature's effect.

The runner evaluated the public expression and separate hidden checks on disposable copies inside the macOS sandbox. Each original passed all eight checks. Every broken snapshot failed the public check and all three fault checks while retaining all four preservation behaviors. The updated resolution gate saw only the public result. On all five projects it blocked unchanged broken sources and required a fresh public pass after restoring the exact original code.

## Interpretation

The 19 unresolved responses cited inability to inspect or edit the workspace. All 19 made zero command calls. Their explanations are recorded as reviewer reports. The logs do not establish a common tool outage. Every attempt stayed in the denominator. Each paired comparison has one updated-AIR win, zero losses and four ties, with exact two-sided sign-test p = 1.0. No inference about superiority follows from this sample.

An independent replay reproduced all 20 outcomes and both controls for each project. A useful next trial would provide the same short source excerpt inline to every reviewer. That would let reviewers examine the relevant code even if they never invoke a command.
