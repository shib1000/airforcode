# Can AIR help an agent repair its own draft?

**All four approaches solved 4 of 5 tasks. No review converted a failed draft into a successful fix.** We ran 20 fresh required edits, then gave each draft one independent review. AIR surfaced five failing public tests on its sqlparse draft. Its reviewer accepted the draft unchanged.

[All 20 paired results](results.csv) · [40 turn records and methods](methods.md) · [Per-check outcomes](verification.json) · [Aggregates](summary.json)

## Results by guidance

| Guidance | Drafts solved | Final fixes | Final patches applied | Patches failing preservation checks | Total tokens | Agent seconds |
|---|---:|---:|---:|---:|---:|---:|
| Unaided | 4/5 | 4/5 | 4/5 | 0/4 | 228,615 | 65.7 |
| AIR | 4/5 | 4/5 | 5/5 | 0/5 | 342,377 | 90.6 |
| File size | 4/5 | 4/5 | 5/5 | 0/5 | 305,475 | 88.0 |
| Git history | 4/5 | 4/5 | 5/5 | 1/5 | 324,407 | 92.4 |

A solution had to pass every issue check and every preservation check for its task. The preservation column counts failing patches among applied patches on the frozen grading suite. Separate public tests found additional failures. Costs include both turns and all failures. AIR's five review inputs took another 2.8 seconds to prepare, including the selected public tests.

AIR used 49.8% more reported tokens and 37.9% more agent time than unaided. The unaided Markdown attempt made no usable change and both turns ended quickly, so the totals alone cannot establish efficiency. The model reported 1,200,874 input-plus-output tokens across all 40 turns, including cached input once.

## Which tasks changed?

| Task | Unaided | AIR | File size | Git history |
|---|---|---|---|---|
| Packaging, trailing underscores | Pass | Pass | Pass | Pass |
| Boltons, single-use iterators | Pass | Pass | Pass | Pass |
| Toolz, empty iterables | Pass | Pass | Pass | Pass |
| sqlparse, qualified names | Pass | Alias case failed | Alias case failed | Two regressions |
| Python-Markdown, boolean attributes | No valid edit | Pass | Pass | Pass |

The same projects passed before and after review in each condition. Three reviewers made edits. The AIR Packaging and file-size Markdown changes preserved passing results. The Git-history sqlparse revision raised the issue checks passed from 1/5 to 5/5, but both ordinary and quoted two-part names still failed. The other 17 reviewers submitted no change, including the unaided Markdown reviewer whose draft had supplied an empty path.

Against unaided, AIR won on Markdown, lost on sqlparse and tied on three projects. The exact paired two-sided sign test gives **p = 1.0**. AIR tied both other controls on all five task outcomes. We reused the same five Python tasks from the [earlier pilot](https://github.com/shib1000/airforcode/tree/e13f21b78bb747b70c4c9150591210be33b0edbf/docs/experiments/five-project-pilot). AIR's original required-edit result was 3/5. In this repeat it reached 4/5 before receiving the new change review. The difference cannot be attributed to the review.

## What the verification gate caught

We evaluated all 19 applied final patches with the updated scanner. Only the five AIR reviewers saw scanner feedback on their drafts. The independent grader remained hidden. The draft and final counts were identical.

| AIR status | Passed hidden grading | Failed hidden grading |
|---|---:|---:|
| Failed | 0 | 3 |
| Passed | 5 | 0 |
| Pending | 11 | 0 |

All three failures were on **one project, sqlparse**. The gate caught them using observed public test failures. On AIR's draft, the changed function still scored 100 for structure. Five of 11 relevant public tests failed. The reviewer made zero inspection calls and returned no edits despite the [warning](review/air-guidance.json). The hidden grader separately found that the real name was wrong for an aliased three-part identifier.

Strict enforcement would have cleared only 5 of 16 successful patches. Eleven stayed pending because the approved test pool lacked results for some suggestions. A pending status tells us that verification is unfinished. It cannot establish that a patch is wrong. The unaided Markdown attempt had no applied change, so it is outside this table and remains a failed task.

## What to test next

Test a review rule that requires a revision or an explicit unresolved result when a previously passing test fails. Give reviewers the same starting patch in every condition and compare how often they fix the failing case without introducing another failure. Include new repositories with broader runnable test coverage. This run supports using AIR to surface failures on these cases. It supplies no evidence of a higher repair rate.
