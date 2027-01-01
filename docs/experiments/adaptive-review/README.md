# Did adaptive AIR improve repairs over test feedback?

**No advantage showed up on these five projects.** Both groups produced five correct drafts and five correct final source trees. Each group made one invalid review decision, leaving **4/5 valid final successes per group**. AIR used 8.9% more tokens. Every first draft already passed all eight checks, so there was no failed draft for a reviewer to rescue.

[All 20 turns](results/attempts.csv) · [Responses, edits and usage](results/turns.json) · [Individual checks](results/checks.json) · [Totals](results/summary.json) · [Source and context audit](audit.json) · [Frozen inputs](frozen.json) · [Protocol](../../../tests/adaptive_benchmark/protocol.md) · [Reproduction](../../../tests/adaptive_benchmark/README.md)

## Fresh comparison

Ten drafts and ten independent reviews ran on five pinned public Python packages. Each task used the same deliberately introduced regression in both conditions. Each agent received the issue, current function, public assertion and observed result. AIR added its compact post-edit review with the default adaptive context budget. Reviewers saw the draft from their own condition and a fresh public observation. They had no access to the clean parent or the seven hidden checks. The scanner used a private parent for the diff.

| Measure | Adaptive AIR | Test feedback alone |
|---|---:|---:|
| Drafts passing all eight checks | 5/5 | 5/5 |
| Valid final decisions with passing code, primary outcome | 4/5 | 4/5 |
| Final code passing all checks regardless of review validity | 5/5 | 5/5 |
| Final patches failing preservation checks | 0/5 | 0/5 |
| Failed drafts eligible for rescue | 0 | 0 |
| Draft tokens | 47,799 | 45,343 |
| Review tokens | 50,909 | 45,329 |
| Total input and output tokens | 98,708 | 90,672 |
| Agent seconds over ten turns | 45.555 | 49.459 |
| Guidance preparation seconds | 3.080 | 0.000 |
| Agent plus guidance seconds | 48.635 | 49.459 |

Input includes cached tokens once. Both groups used 43,008 cached tokens. Aggregate agent time fell by 3.904 seconds with AIR. Including guidance preparation, the difference was 0.824 seconds, or 1.7%. Shared fixture preparation and grading are excluded. A single run cannot establish a speed advantage.

| Project | AIR draft | Feedback draft | AIR review | Feedback review |
|---|---|---|---|---|
| more-itertools | Pass | Pass | Invalid replacement | Revised, pass |
| humanize | Pass | Pass | Revised, pass | Revised, pass |
| python-semver | Pass | Pass | Accepted, pass | Accepted, pass |
| schedule | Pass | Pass | Accepted, pass | Invalid empty repair |
| simplejson | Pass | Pass | Accepted, pass | Revised, pass |

The primary comparison had one AIR win, one loss and three ties. The exact two-sided paired sign test gave p = 1.0. The draft and final source comparisons each had five ties. The unit of comparison is the project. The 20 sessions and the repeated checks do not increase the sample to 20 independent projects. These results cannot establish equivalence or predict performance on harder, unseen work.

### Two review failures and a verification gap

- **AIR, more-itertools, turn 19.** The reviewer proposed rejecting zero chunk sizes. The text to replace occurred twice. The exact-edit runner rejected the proposal, leaving the correct draft intact. The preservation suite expects zero to return an empty result.
- **Feedback alone, schedule, turn 13.** The reviewer chose repair but supplied no edits. Accepting the passing draft was available. The runner marked this decision invalid and retained the draft.
- **Verification on more-itertools.** Both drafts and both final sources passed the public assertion and all seven hidden checks. AIR kept the resolution gate blocked on all four versions. It found the public test for `chunked` and no direct candidate for the new nested helper functions. AIR resolved all 16 other revisions. A missing link, a rejected response and a runtime failure are three distinct outcomes.

### What changed from the earlier study

The [previous run](../phase-review/README.md) gave AIR a 5/5 to 2/5 draft lead. All ten frozen draft inputs, including prompt hashes, were identical across the two runs. Feedback alone reached 5/5 on this repeat. The earlier lead did not replicate.

The adaptive renderer allowed 6,144 bytes for the initial failures. The actual static guidance fit in 1,073–1,935 bytes on every task. The earlier 2,048-byte cap would have delivered exactly the same initial text. On the five fresh AIR reviews, the [context audit](audit.json) confirmed that the larger budget changed all five packets. Each used 4,608 bytes of static guidance. The verification header is counted separately in `extra_bytes`. An offline [comparison on prior inputs](packets.json) found that the earlier binary and the new binary at the same fixed limit produced identical text on all 15 inputs. The adaptive budget changed nine of ten earlier review packets.

The fresh comparison tests the added CLI guidance against identical test feedback. The agents received the relevant function inline and made zero inspection calls. This run provides no direct measure of MCP adoption, automatic hooks, CI effectiveness, independent navigation or the specific causal effect of changing the budget.

## Separate historical diagnostics

The [retrieval and patch data](diagnostics.json) use five different historical projects. Each number below is the first rank of any production file touched by the maintainer. AIR ranks distinct paths from its task matches. File size and 180-day Git churn use the original top-ten lists. A dash means the list omitted the reference file.

| Historical issue | Current AIR | Prior AIR | File size | Git churn |
|---|---:|---:|---:|---:|
| Packaging | — | — | — | — |
| Boltons | 1 | 1 | 1 | 5 |
| Toolz | 2 | 2 | 3 | 9 |
| sqlparse | 1 | 1 | 3 | 4 |
| Python-Markdown | 2 | 2 | — | 8 |
| Projects with a reference file in the top two | **4/5** | **4/5** | **1/5** | **0/5** |

The current build still missed Packaging's `_tokenizer.py`. The previous default, current default and fixed 2,048-byte mode all showed a reference path in the rendered context on the same four projects. The current default used 21,504 bytes in total, versus 20,480 previously and 10,240 with the fixed cap. Finding a reference path does not demonstrate a successful repair.

Graph checks validated the endpoints of 15,607 edges across 6,236 nodes. AIR listed 228 possible shared helpers. The history scan read 100 commits per project. These checks establish that the analysis ran. They do not measure the precision of possible calls or historical correction labels.

The current scanner also reviewed the [20 saved final proposals](../five-project-repeat/review/attempts.csv) using 56 previously observed test outcomes. All verification statuses and test selections were unchanged. Three incorrect applied patches failed on public observations, all on sqlparse. Of 16 correct applied patches, five cleared the gate and 11 stayed pending. One proposal made no change. No API warning appeared on these patches, so these examples provide no estimate of sensitivity to API breaks.

## Verification and scope

The signed-in run used Codex CLI 0.179.0-alpha.5.1, GPT-6-Luna, low effort, 120 seconds per turn, 12 read-only command calls, four literal replacements and a 5,000-character replacement limit. Sessions were ephemeral. All 20 completed. Grading verified distinct sessions, actual prompt and response hashes, source fingerprints and usage. Each revision faced one public assertion, three hidden issue checks and four preservation checks in a macOS sandbox with standalone CPython 3.12.16. The probe confirmed that writes, unrelated reads, networking and child processes were blocked. A clean replay reproduced all 20 rows, 160 individual check outcomes and aggregate results.

The separate saved-study replays reproduced the [earlier 40-turn study](../five-project-repeat/README.md) with 112 public observations, the [20 matched reviews](../matched-review/README.md) and the [20 previous paired turns](../phase-review/README.md). All six [controller replays](controller.json) reached resolved status and passed the seven hidden checks. These are historical validations and consume no new model turns.

A stronger next experiment would give both reviewers the same incomplete drafts that pass the visible assertion and fail held-out checks. Include unseen repositories, predeclare the trial size and compare the rate of repairs against changes that break previously passing behavior.
