# Experiment and evidence

The benchmark used [five pinned Python tasks](tasks.json). A fresh build of AIR from the local change-review branch reproduced the original [project guides](guides.json) byte for byte. The 20 first turns repeated the original required-edit protocol, including its order. The second stage used an independent reviewer for each draft, rotating the order with the pilot's other schedule. We fixed the review rules before examining the drafts or grading them. The first-stage protocol was already frozen in the pilot.

| Stage | Plan | Prompt | Schema | Schedule | All attempts | Hidden checks | Patches |
|---|---|---|---|---|---|---|---|
| Draft | [Original plan](draft/protocol.md) | [Required edit](draft/prompt.txt) | [JSON](draft/schema.json) | [Order](draft/schedule.json) | [CSV](draft/attempts.csv) | [JSON](draft/checks.json) | [JSON](draft/edits.json) |
| Review | [New plan](review/protocol.md) | [Review](review/prompt.txt) | [JSON](review/schema.json) | [Order](review/schedule.json) | [CSV](review/attempts.csv) | [JSON](review/checks.json) | [Final patches](review/edits.json) |

Join the two stages by project and guidance or use the draft and review sequence numbers in [results.csv](results.csv). The review CSV records the final patch outcome with review-only usage. Each edits file is relative to the pinned parent, using zero-based line offsets. Apply the spans in descending order and compare the file hashes. The verification records use review sequence numbers. An empty review accepts the supplied draft. An unchanged tree cannot solve the original bug.

## Controls and isolation

The [hidden controls](controls.json) reproduced 31 issue failures on parent revisions, 31 issue passes on published fixes, and 40 preservation passes on each. Hidden checks ran on candidate changes only after all reviews ended. The [public controls](public-controls.json) separately confirmed the 14 [eligible existing test functions](allow.json) on both versions. Each runtime check used a disposable source copy and CPython 3.12.16 on macOS arm64 with a deny-by-default sandbox. The probe verified that writes, unrelated file reads, networking and child processes were denied. No upstream install or full suite was run.

Each turn used a separate ephemeral Codex CLI 0.179.0-alpha.5.1 session with GPT-6-Luna at low effort. Time was capped at 120 seconds per turn. The protocol allowed 12 command calls, four literal edits and 5,000 replacement characters per turn. A command call could contain several reads. Token usage was measured without a fixed ceiling. Elapsed time covers CLI startup through exit. All 40 sessions finished. The 76 command calls involved source inspection. One draft and ten reviewers made no command calls despite the instruction to inspect the code. These turns remain in every applicable denominator. No completed turn was retried.

The read-only agent snapshots contained only the selected Python package and its pre-existing tests. Examples, fixtures, benchmarks, documentation, test data, Git metadata and the maintainer changes were excluded. Every review received the applied draft and its diff or a rejected-draft indication. No review saw hidden scores or other submissions.

## Conditions

- Unaided sessions received the issue and no supplemental project guide.
- File-size sessions received up to ten modules by source lines. History sessions received up to ten by non-merge commits during the 180 days ending at the parent.
- AIR drafts received the scanner's first ten files with priority, structure score, importer count and a linked test where present. For review, AIR received the [actual change guidance](review/air-guidance.json), including up to 100 local non-merge commits and selected test observations.

An external runner evaluated the intersection of AIR's recommendations and the 14 eligible functions. It imported the outcomes for the matching review snapshot. Only AIR reviewers saw this feedback. Comparisons therefore cover the full workflow, including its extra information and preparation time. Different arms reviewed different drafts. This design cannot isolate the effect of a particular AIR rule.

The same assessment was run for measurement on all applied drafts and final patches, with results withheld from control reviewers. [Verification evidence](verification.json) lists suggestions, observed outcomes and elapsed preparation time. Each stage had 56 observed outcomes across 67 suggestions. The two stages reused tests and often the same code. Packaging and Markdown had no eligible functions. Boltons had two eligible functions and one additional whole-file suggestion. The strict gate leaves missing observations pending.

## Verification and limits

The audit matched all prompt and response hashes, token counts and patch records to distinct sessions. A second execution reconstructed both sets of patches, checked every modified-file hash and reproduced all ten grading controls, all 40 grading outcomes and 112 public observations across the two stages. [Input hashes](frozen.json) identify the scanner binary and study materials. [Review hashes](inputs.json) identify the 20 draft records, feedback packets and actual prompts. Raw session logs and source archives stay outside this report.

The [summary](summary.json) reports the exact two-sided sign test for each paired comparison. The unit is one task per project. There are five pairs, with repeated stages on the same tasks. Even five wins and zero losses would give p = 0.0625. The projects and checks are a small, previously used sample. Prior model exposure is unknown.
