# Does AIR improve a repair when the agent can already see the code?

**AIR produced five correct first drafts. Test feedback alone produced two.** After a second turn, five AIR patches and four feedback patches passed every check. Two AIR reviewers submitted identical before and after text on already correct drafts. Under the planned requirement for a valid review decision, AIR finished with **3/5 valid successes versus 4/5**. Both results matter when deciding whether to automate reviews.

[All 20 turns](results/attempts.csv) · [Decisions and edits](results/turns.json) · [Per-check results](results/checks.json) · [Totals](results/summary.json) · [Frozen inputs](frozen.json) · [Study plan](../../../tests/phase_benchmark/protocol.md) · [Runner](../../../tests/phase_benchmark/run.py)

## Matched outcomes

| Project | AIR draft | Feedback draft | AIR final decision | Feedback final decision |
|---|---|---|---|---|
| more-itertools | Pass | Missed `n=None` | Accepted, pass | Missed `n=None` |
| humanize | Pass | Missed two precision cases | Identical replacement, code passed | Repaired, pass |
| python-semver | Pass | Incremented the wrong digit run | Accepted, pass | Repaired, pass |
| schedule | Pass | Pass | Identical replacement, code passed | Revised, pass |
| simplejson | Pass | Pass | Accepted, pass | Revised, pass |

| Measure | AIR | Test feedback |
|---|---:|---:|
| First drafts passing all eight checks | 5/5 | 2/5 |
| Final success with valid decision | 3/5 | 4/5 |
| Final source passing all checks, ignoring decision validity | 5/5 | 4/5 |
| Failed drafts rescued | No failed drafts | 2/3 |
| Final patches failing preservation checks | 0/5 | 0/5 |
| Total input and output tokens over ten turns | 95,187 | 90,688 |
| Agent seconds | 43.354 | 51.579 |
| Additional time for AIR guidance in seconds | 2.990 | 0 |

The first-draft paired result was three AIR wins and two ties (exact two-sided sign test p = 0.25). The final decision result was one win, two losses and two ties (p = 1). The separate final-code comparison was one win, zero losses and four ties (p = 1). Five previously used tasks cannot establish a general advantage. AIR used 5.0% more tokens and 15.9% less agent time in this run. The time columns exclude common fixture and test work. Input includes cached tokens once.

## What failed

- **Invalid review actions** occurred on schedule and humanize. Both AIR reviewers chose repair but returned identical before and after text. The grader treats a repair with no net edit as invalid. The resulting source hashes match the passing drafts. We retained both failures in the decision metric. Final code correctness is a separate descriptive measure.
- **A visible pass can miss a bug.** The feedback-only humanize draft passed the public assertion and AIR's public verification gate. Independent tests found two incorrect precision results. The second turn fixed both. The more-itertools feedback draft and review both raised TypeError when the chunk size was None.
- **No command calls** were made in any of the 20 sessions. Providing the current function inline allowed all ten first edits to apply. The previous [matched review](../matched-review/README.md) had 19 unresolved decisions. The prompt and delivery of source changed, so that difference cannot be attributed to AIR.

## Method and limits

This repeat used the [same five deliberately introduced regressions](../../../tests/review_benchmark/cases.py) on pinned public Python packages. They are artificial faults. Each initial pair received the same proposed source, issue, function excerpt, visible assertion, expected value and actual result. Only AIR's supplemental review and up to 2,048 bytes of static guidance differed. AIR compared against the clean base and could infer risk categories from removed tokens. The agents had no base tree or hidden tests. The [prompt](../../../tests/phase_benchmark/prompt.txt) supplied the function to both groups, so this comparison cannot measure AIR's ability to locate a defect unaided.

We alternated order and ran 20 independent signed-in Codex sessions using CLI 0.179.0-alpha.5.1, GPT-6-Luna, low effort, 120 seconds, 12 read commands, four literal replacements and 5,000 replacement characters per turn. Each second turn saw its own draft and fresh public observation, even if that draft passed. Effort, time, tool and edit caps were matched. Actual token use was measured without a fixed token cap. All sessions completed.

After generation, the grader checked the public assertion, three hidden issue cases and four preservation cases on every revision. Tests ran on disposable copies under the macOS sandbox with a dedicated CPython 3.12 interpreter. All ten original and broken controls reproduced. An audit checked distinct session IDs, usage, source fingerprints, prompt hashes and edits. Replaying the published proposals independently reproduced all 20 rows, test outcomes and aggregate results. The [grader](../../../tests/phase_benchmark/analysis/grade.py) implements the prewritten success criteria and was written separately from the frozen generation inputs.

## Separate checks

- [Controller replay](controller.json) exercised the [repair workflow](../../../tests/phase_benchmark/repair.md) end to end with trusted adapters and saved edits. Five saved AIR repairs went from a fresh failure to a pass. The two saved feedback edits on python-semver exercised a failed retry followed by a successful retry. All six final snapshots passed the seven hidden checks. These are deterministic integration checks, not additional model attempts. The main experiment always provided a second turn, whereas the controller stops after verification.
- [Task retrieval](localization.json) used the five earlier [draft issues](../five-project-repeat/tasks.json) without a diff. On four of five, at least one production file touched by the maintainer appeared in the first two targets and in the default context. AIR missed the packaging tokenizer. These examples were used during development and are unsuitable as a held-out accuracy estimate.
- The saved [draft and review](../five-project-repeat/README.md) replay reproduced 40 historical turn outcomes and 112 public observations. The [previous matched run](../matched-review/README.md) reproduced all 20 decisions. These historical replays consume no new model sessions.

## Replay without model usage

Use a fresh external folder containing copies of `frozen.json` and `results/`, a local scanner at `bin/current` and the bare histories described in the [matched suite instructions](../../../tests/review_benchmark/README.md). Set `RUNNER` to the absolute path of `tests/phase_benchmark` and `PYTHON_FOR_REPLAY` to a dedicated standalone interpreter on macOS. Both commands probe isolation before running any target checks.

```sh
python3 -B "$RUNNER/analysis/grade.py" --replay "$PYTHON_FOR_REPLAY"
python3 -B "$RUNNER/analysis/controller.py" "$PYTHON_FOR_REPLAY"
```

For a separate authorized trial, use another clean folder with `bin/current` and `history/`. Run `run.py --freeze` and then `run.py --run` with the interpreter path as the final argument. Only `--run` starts paid model sessions. Run `analysis/grade.py --grade` with the same interpreter path after all sessions finish. Keep the original generation inputs unchanged. To repeat the earlier localization check from the repository root, run `python3 -B tests/phase_benchmark/analysis/localization.py dist/airforcode /path/to/earlier/history /tmp/localization.json`.
