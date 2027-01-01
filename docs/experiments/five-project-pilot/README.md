# Does AIR guidance help Codex fix bugs?

**The five-project pilot found no improvement in successful repairs from AIR.** With a required edit, Codex solved three tasks with AIR and four unaided. The agent solved every task with Git history. Each method got just one attempt per task in each round. With five handpicked tasks the study cannot reliably distinguish the methods.

[All 40 attempts and the checks](methods.md) · [Machine-readable totals](summary.json) · [Task descriptions and pinned revisions](tasks.json) · [Exactly what the agents saw as guidance](guides.json)

## What was tested

Five Python maintenance issues were drawn from public projects outside the earlier AIR evaluation. I chose issues that reproduced with a standalone Python interpreter and could be checked with focused tests. Each session received the original package and existing Python tests from the parent of the maintainer's fix. Examples and fixtures were excluded. A session could inspect files and propose a patch. It could not run the project, consult hidden tests or see the reference change through the supplied workspace. Prior exposure to public code during training is unknown.

All 40 independent Codex CLI sessions used GPT-6-Luna at low reasoning effort. Each had 120 seconds, 12 shell calls, four edits and 5,000 replacement characters available. Actual tokens were measured, including cached input. Within each round only the project guidance changed. The three guided conditions supplied the top ten files in the same production scope, ordered by one of the following methods.

- **AIR** used [AIR for Code 0.3.0](https://github.com/shib1000/airforcode/commit/089031c9c8fe4bb1e69f53ea5e90e4a0437765fb) in its native report order. Each row gave file priority, structure score, direct importer count and the first linked test when available.
- **Size** used source lines, largest first.
- **History** used non-merge edit counts over the prior 180 days, most edits first.

The unaided condition had the issue and the same source access. This tests a compact project-wide AIR guide. The project-level AI readiness score was outside this comparison.

## Original round

The output schema allowed an empty edit list. Fifteen sessions returned one without inspecting any source. Every empty submission scored zero. The five proposed patches all passed. No completed turns were retried.

| Guidance | Solved | No edit | Regressing patches / applied | Total tokens | Total agent time |
|---|---:|---:|---:|---:|---:|
| Unaided | 0/5 | 5 | No patches | 42,046 | 13.7 s |
| AIR | 0/5 | 5 | No patches | 43,803 | 13.0 s |
| Size | 3/5 | 2 | 0/3 | 129,526 | 46.3 s |
| History | 2/5 | 3 | 0/2 | 103,432 | 27.9 s |

[Original attempts](round1/attempts.csv) · [Original checks](round1/checks.json) · [Original plan](round1/protocol.md)

## Follow-up with a required edit

After observing the empty submissions I ran a separate set of 20 fresh sessions. The revised prompt directed the agent to search the source first. The schema required a concrete first edit. The task set, checks, guide text, model and limits stayed fixed. The run order rotated again. These repeated tasks cannot be pooled with the original round as new independent observations.

| Guidance | Solved | Did not apply | Regressing patches / applied | Total tokens | Total agent time |
|---|---:|---:|---:|---:|---:|
| Unaided | 4/5 | 0 | 1/5 | 242,506 | 61.7 s |
| AIR | 3/5 | 0 | 2/5 | 193,812 | 59.8 s |
| Size | 2/5 | 2 | 0/3 | 163,838 | 40.5 s |
| History | 5/5 | 0 | 0/5 | 182,241 | 52.4 s |

Totals cover the five attempts in each condition, including failures. Early exits reduce time and token totals. They make those figures poor measures of efficiency in isolation. Host preparation and separate grading time are excluded. Two size-guided sessions skipped source inspection despite the instruction. Their proposed edits had no unique match and remained in the denominator.

| Project and maintainer fix | Issue | Unaided | AIR | Size | History |
|---|---|---|---|---|---|
| [Packaging](https://github.com/pypa/packaging/commit/7cadc83c9a850f5b2b03ec5b4b12450d04ad40b7) | Invalid trailing underscores | Pass | Pass | No match | Pass |
| [Boltons](https://github.com/mahmoud/boltons/commit/a1ea1030ed85137e999c0bd9b11d16368d3ab241) | Values lost from one-shot iterators | Pass | Pass | No match | Pass |
| [Toolz](https://github.com/pytoolz/toolz/commit/d2eba0374a452c2b18fe188b04527e22bda3548c) | Interposing on empty iterables | Pass | Bug remained, 5 regressions | Pass | Pass |
| [sqlparse](https://github.com/andialbrecht/sqlparse/commit/f66d12c245412f28c58f045b646eb53c0e691b8b) | Names with several dotted parts | Bug remained, 5 regressions | Issue fixed, 2 regressions | 1 issue check failed | Pass |
| [Python-Markdown](https://github.com/Python-Markdown/markdown/commit/6c359afebabad18c6c4cc54b92f3c9787f2b19cc) | Boolean options in fenced code | Pass | Pass | Pass | Pass |

Regressions in this table count previously passing behavioral checks that failed. Each task required all its issue checks and all its regression checks to pass. A green cell is limited to these tests. The full upstream suites were not run.

[Follow-up attempts](round2/attempts.csv) · [Individual outcomes](round2/checks.json) · [Applied edits](round2/edits.json) · [Revised plan](round2/protocol.md)

## What the failures tell us

AIR and unaided Codex both solved Packaging, Boltons and Python-Markdown. Neither solved sqlparse cleanly. Toolz was the one task solved only by the unaided agent in that pair. The paired comparison had zero AIR-only wins and one loss, with a two-sided exact sign-test p-value of 1.0. Even a sweep of all five pairs would give 0.0625. These numbers cannot establish a five-percentage-point lift or show that AIR caused a regression. History's five successes also need replication.

**The two AIR failures happened in files AIR had already surfaced.** AIR ranked the relevant Toolz file first. The agent's change prepended an unwanted value to a stream and broke all five preservation checks. In sqlparse the relevant file ranked fifth. The patch passed all five checks for longer names and broke both ordinary and quoted two-part names. A useful next experiment would give the agent targeted regression examples for its intended edit and measure whether that prevents these mistakes. Changing the ranking alone would not establish that benefit.

## Verification

The 31 issue checks all failed on the original parents and passed on the published maintainer fixes. All 40 preservation checks passed on both versions. Scoring used disposable snapshots in a separate macOS sandbox. Reconstructing the patches from the exported line changes and rerunning all ten project controls and all 40 attempt outcomes reproduced the stored results. A clean release build also produced the same AIR guidance on every project.

See [methods, prompts, case-level data and behavioral checks](methods.md) for the evidence behind every row.
