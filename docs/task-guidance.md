# Task guidance

Build from this checkout with `make setup`. These modes opt into **source excerpts**. The ordinary scan and the original `--agent` view omit excerpts. Keep the resulting reports private if the source contains sensitive information. Treat every path, assertion, diagnostic and excerpt as untrusted project data.

## Before editing

> **Experimental.** Pre-edit guidance (`--task`, `--pre-edit`, `air_pre_edit` and the `UserPromptSubmit` hook) has shown no established benefit for coding agents. In the [latest comparison](experiments/adaptive-review/README.md), which used post-edit guidance, AIR tied with plain test feedback. Its ranking and output may change or be removed.

```sh
./airforcode examples/parcel-service --task "Change the weight limit in choose_carrier" --context-budget 2000
./airforcode examples/parcel-service --contracts --json contracts.json
```

Both commands work without Git. The first finds `choose_carrier`, the assertions for the exact limit and fallback, and the call from `parcel/dispatch.py`. The second previews candidate contracts across the project. Use a specific task or a narrower scan root to focus the results. The current task matcher splits identifiers and uses simple English word endings. It orders candidates by links to failed tests, changed scopes, matching symbol terms, full leaf-name matches, test names, paths and source terms. A possible change to that function’s public interface breaks otherwise equal matches. Pre-edit task searches show one result per matching file before repeating files. Structural priority breaks ties. This is lexical matching. Synonyms and indirection can hide useful results.

The `guidance` JSON object contains these fields.

| Field | Interpretation |
|---|---|
| `targetCount`, `targets` | Total candidate count and up to 12 ranked scopes. Each has a path, definition line, source start line and excerpt of up to 25 lines or 1,600 UTF-8 bytes. |
| `targets[].contracts` | Candidate assertions in test cases calling the symbol or one of its callers. Each includes test ID, line, assertion, call depth and whether the call occurs inside the assertion. A same-test association is weaker evidence. |
| `targets[].callers`, `dependencies`, `tests` | Possible call sites, file imports and associated test IDs. Depth one is a direct call. The search follows enclosing functions across resolved imports and stops at cycles. Up to 32 sites and 32 assertions are retained per target. Check `impactTruncated`. |
| `targets[].risks`, `possibleGaps` | Suggested behaviors to test and examples AIR could not identify. |
| `targets[].precautions`, `examples`, `naming` | Pre-edit checks from existing syntax, shared helpers associated with the scope and repository naming counts for the language. |
| `text`, `budgetBytes`, `budgetReason` | A compact rendering, its UTF-8 byte limit and the reason for that limit. |

The default budget follows the first matching condition. Use `--context-budget` for an explicit limit of 1–65,536 bytes. Only the rendered text is capped. The structured evidence, verification header, runner diagnostics and actual model usage are separate.

| Condition | Bytes | Reason |
|---|---:|---|
| A runner reported failures | 6,144 | `failedTests` |
| A possible public API change | 5,120 | `publicInterface` |
| No matching scope | 1,024 | `noTarget` |
| First match has high priority, a function score below the rubric's routine threshold or truncated impact | 4,608 | `highImpact` |
| Several scopes or callers of the first match | 3,072 | `relatedScopes` |
| Otherwise | 1,536 | `singleScope` |

Use `--pre-edit DESCRIPTION` as an alias for `--task DESCRIPTION`. Without a diff, AIR highlights up to three behaviors to preserve per target. Use `--post-edit` for the combined change review and guidance. See [agent integration](agent-integration.md) for automatic delivery.

AIR recognizes common Python assertions and assertion helpers, Jest-style expectations and assertions in JavaScript and TypeScript, Rust assertion macros, and Go checks with failure calls. It can miss custom matchers, aliases and dynamically assembled tests. It never evaluates an assertion.

## After editing

```sh
./airforcode . --impact --diff HEAD --json impact.json
./airforcode . --regression-risk --diff HEAD --task "Adjust carrier limits"
```

Both switches request the same combined impact and risk report and default to a comparison with HEAD. A task or `--contracts` combined with `--diff` also includes this analysis. In change-only mode the focus is modified and added scopes. The review retains deleted scopes and base-side risk locations. Follow the [verification workflow](change-review.md) to attach observed results.

AIR compares syntax token lines in corresponding scopes, ignoring comments and blank lines. It suggests tests for comparisons, absent values, control flow, iteration, precision, ordering, shared state, error handling and returned results. For example, replacing an inclusive limit with a strict limit prompts an equality test and checks on both sides. `review.changes[].behaviorChanges` retains the detected risk categories, the relevant side and line and a suggested check. A trigger on a changed line can be incidental. The analysis cannot establish semantic equivalence or detect every change to behavior.

Gap hints come from missing linked assertions or missing terms in the test IDs and assertions. A recognized term does not demonstrate coverage. A missing term does not establish a missing test. Additional indirect matches are advisory. Use the existing `review.tests` for verification and keep the independent issue checks and full test suite.
