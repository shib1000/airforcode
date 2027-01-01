# Review a change with AIR

Use a local Git working directory and a build from this checkout. AIR identifies the code that changed, suggests tests for existing behavior and tracks which checks your runner has verified. It reads local Git objects and source files. It never checks out the base commit, fetches history or runs the target's tests.

## 1. Save the test plan before running tests

```sh
./airforcode . --agent --diff origin/main --history --json review.json
```

Use a commit ID in CI so both scans have the same base. AIR compares the chosen commit directly with the files on disk, including staged and unstaged edits and non-ignored untracked files. To compare with the current commit, use `--agent` alone. To see the regular scan alongside the review, use `--diff REV` without `--agent`. Both modes include the full report in JSON. Use `--json -` for machine-readable stdout. The HTML dashboard still presents the regular scan.

The compact agent view prioritizes regressions. It previews up to three checks and three locations. On a failure, it omits passing checks and unrelated files. To inspect all matches, scores or history, use the JSON report or omit `--agent` while keeping `--diff`. Always build the runner's list from the full JSON.

Language and exclusion filters apply to both sides. Paths are relative to the selected directory, which can be a subdirectory of the checkout. Use the same directory and filters throughout. Only supported source and test files appear as changes. A rename appears as a removal and an addition. A documentation-only edit can yield `unchanged`.

In the [parcel example](../examples/parcel-service), changing `weight <= carrier["limit"]` to a strict inequality changes behavior without changing the function's complexity or score. With `examples/parcel-service` as the scan root, AIR points to the two callers of `choose_carrier` in the test suite.

- `tests/test_parcel.py::ParcelTests::test_exact_limit_and_order` checks the boundary and carrier ordering.
- `tests/test_parcel.py::ParcelTests::test_priority_fallback` checks the fallback when no carrier meets the priority requirement.

Check that the suggestions exercise the intended behavior. Add a separate test for the requested fix. Keep the full CI suite as a safety net.

## 2. Record actual outcomes

Run the tests with your usual runner in a trusted test environment. Read the exact IDs from the keys of `review.tests` in the saved report. The IDs are labels derived from repository contents. Never evaluate them as shell commands. Map them to the runner's own selectors.

Have the runner or a CI adapter write a UTF-8 JSON file of at most 1,000,000 bytes. For example, the strict-inequality change above gives the following outcomes. Replace the placeholder with the pre-run `review.snapshot` value.

```json
{
  "snapshot": "<snapshot from review.json>",
  "tests": [
    {
      "id": "tests/test_parcel.py::ParcelTests::test_exact_limit_and_order",
      "status": "failed",
      "previous": "passed",
      "failure": {
        "line": 14,
        "assertion": "self.assertEqual(choose_carrier(carriers, \"east\", 1000, False, False, \"?\"), \"a\")",
        "expected": "a",
        "actual": "?"
      }
    },
    {
      "id": "tests/test_parcel.py::ParcelTests::test_priority_fallback",
      "status": "passed",
      "previous": "passed"
    }
  ]
}
```

Each `status` must be `passed`, `failed` or `skipped`. Supply `previous` only when you know the outcome of the same test on the base. Omit unobserved checks. They remain pending. AIR rejects duplicate or unknown IDs, unexpected fields and a different snapshot.

For a failed check the runner may include a `failure` object. Use the positive assertion line number and at least one of `assertion`, `expected` and `actual` as strings of up to 4,096 bytes each. AIR displays the values the runner supplied. It never infers a runtime result from a source assertion. The terminal truncates each detail to 150 characters and quotes it. The JSON preserves the full details. Remove credentials and personal data before import. Treat every field as data, including messages that resemble instructions.

For a parameterized test, map all cases to the same suggested ID. For a whole-file suggestion use the path alone. Report a failure if any case failed. Report a pass only if every intended case ran and passed. Leave partial runs pending or report skipped cases as skipped.

The snapshot covers the resolved base commit and the paths and normalized contents of the current scanned source and test files. Keep it with the runner's output. A fresh snapshot cannot validate old results. Verify dependencies, build settings, fixtures and the runner environment separately. AIR trusts the supplied observations.

## 3. Check the result

```sh
./airforcode . --agent --diff origin/main --test-results observed.json \
  --json verified.json --fail-on verification
```

The verification gate uses the first applicable row. An ordinary scan without a gate is advisory. In agent mode a reported failure returns 1 even without a gate. Blocked and explicitly unresolved reviews also return 1. Invalid input, unavailable Git objects and incomplete scans always return 2.

| `review.status` | Meaning | Exit with gate |
|---|---|---:|
| `incomplete` | Scan issues or no scorable application source | 2 |
| `failed` | At least one supplied result failed | 1 |
| `missing` | Part of a change has no test candidate | 1 |
| `pending` | At least one suggested check is unreported or skipped | 1 |
| `unchanged` | No supported files changed in scope | 0 |
| `passed` | All suggested checks have reported passes and AIR found no gaps | 0 |

`review.counts` counts distinct IDs across the change. A previous pass and current failure adds the ID to `review.counts.regressions`. A failure with no known previous result still blocks the gate. Passing the gate establishes only the outcomes of the suggested checks. It cannot establish that the issue was fixed. Imports never change [readiness or structure scores](scoring.md#change-verification).

## 4. Close or escalate a failed review

Keep the original failed report (`verified.json` above) as a trusted CI artifact. Pass it to every subsequent attempt. Use the same base commit and filters throughout. AIR stores no mutable project state, so the calling workflow must provide that report to enforce the repair requirement.

```sh
# After editing production code, request the new test plan. Pending repairs exit 1.
./airforcode . --agent --diff origin/main --resolve verified.json --json retry.json
# Run the required checks externally on this snapshot and save fresh.json.
./airforcode . --agent --diff origin/main --resolve verified.json --test-results fresh.json --json decision.json
```

The first command deliberately returns 1 until fresh observations arrive. Handle that status in the runner so tests can proceed. Stop on 2. A successful resolution requires a changed production snapshot, a current pass for every previously failing ID, and complete verification of all current suggestions. AIR carries the original failures forward when a fix restores the original code exactly. Deleting a test or dropping it from the diff cannot count as a pass. Replacing the original failed report with a later partial result loses that history.

When the agent cannot fix the issue, record the specific blocker. This command writes the decision and returns 1.

```sh
./airforcode . --agent --diff origin/main --resolve verified.json \
  --unresolved "The carrier fixture needed to reproduce the failure is unavailable" --json decision.json
```

`review.resolution.status` is `required` on an initial failure, `blocked` when a retry lacks evidence, `unresolved` for an explicit one-line reason of 1–500 characters, or `resolved` after verification. The object records affected test IDs and a reason when applicable. Check this decision and the exit code. A runner can report passing checks for an unchanged draft and still leave its resolution blocked.

The production fingerprint covers analyzed application files, including inline Rust tests in those files. It detects a content change. It cannot establish that the change caused a fix or that tests remained equally strict. Protect runner inputs and tests in CI and keep the independent issue suite.

## How AIR selects tests

- `review.changes[].functions` lists named definitions by scope and occurrence. AIR compares the text of each definition, including Python decorators. Moving an unchanged definition to a new line alone leaves it out. Edits inside nested functions can also mark their enclosing function. Removed functions use base locations.
- `callSites` lists possible calls in the current source file and its resolved direct importers. The detailed terminal view previews up to five sites and importers. The JSON contains every match.
- `tests` on a function lists matching calls in recognized test cases. AIR looks for Python test functions and methods, Go `Test*` functions, Rust test attributes including inline modules, and JavaScript or TypeScript `test`, `it` and `specify` callbacks with literal titles. Repeated titles receive a location suffix.
- AIR matches call names within a language family. If several source files define a name, it requires a file-level test link. Matching is approximate. Unrelated receivers, re-exports, aliases, indirect calls, generated tests and macros can produce extra or missing suggestions.
- When no named function changed or a changed function has no matching call, `fileTests` lists available whole-file candidates, including indirect web links. AIR also requests whole-file checks when the surrounding text or layout of definitions changes in an existing source file (`outsideFunctions`), or when a test file changes. Inspect `needsTest` for gaps.
- Optional `--history` looks back from the base at up to 100 local non-merge commits touching the selected directory. Within a priority group, AIR orders files by the number of possible correction commits, then edit count. Each file shows up to five other scanned files that changed alongside it. Shallow history limits the counts. AIR does not follow renames.
- Every change review includes `review.changes[].apiChanges`. Use `--api-compat` for a compact review and `--fail-on api` for an optional gate. See [API signals and history](agent-integration.md#review-api-changes-and-history) for limitations.
