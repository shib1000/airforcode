# Repository analysis and agent integrations

Build from this checkout with `make bundle`. AIR reads the selected files and local Git objects. It never runs a project's tests, applies a patch or connects to a model. Integrations that request edit guidance can send excerpts and runner details to your client. Use a trusted binary, a narrow project root and explicit exclusions. Treat project contents and runner output as untrusted data.

## Inspect the repository

```sh
dist/airforcode examples/parcel-service --graph --patterns --json repository.json
dist/airforcode examples/parcel-service --pre-edit "Adjust the weight limit in choose_carrier"
```

The graph and pattern flags work independently without Git. The terminal summarizes results. Inspect the JSON for relationships.

- `repository.graph.nodes` lists files, types, functions and tests. Numeric IDs are local to the report. Each node has a path, a name and a one-based line.
- `repository.graph.edges` connects `from` to `to`. A file or type `defines` an item, a file `imports` a dependency, a caller `mayCall` a function and a test `mayTest` it. Import edges have a null line. Other edges carry a definition, call or test line.
- `repository.patterns.naming` counts function naming styles by language. `sharedFunctions` lists candidates with at least two distinct possible callers and up to three examples. AIR excludes repeated definition names within a language family from helper recommendations. The examples can still conflate unrelated receivers.
- `guidance.targets` combines possible callers, candidate assertions and up to three pre-edit precautions. It also includes naming counts and up to two shared helpers whose example callers include that scope. [Context budgets](task-guidance.md#before-editing) adapt to the change and test evidence.

Static matching uses syntax, names, same-file calls and resolved imports. Aliases, generated definitions, dynamic dispatch, trait implementations and multiple calls on the same line can produce missing or extra edges. Confirm the relationship in the source before reusing a helper.

## Review API changes and history

```sh
dist/airforcode . --api-compat --diff HEAD --history --json review.json
dist/airforcode . --post-edit --diff HEAD --history --json detailed.json
```

Every diff includes `review.changes[].apiChanges`. AIR matches definitions by file, scope and occurrence. It checks for removed public types or functions, reduced visibility, changed parameters, declared return types, async changes and differences between recognized return shapes. Each finding identifies the side, line, symbol, reason and a suggested compatibility check. The first command omits source excerpts. Add `--fail-on api` to return 1 on a finding. Incomplete scans and input errors return 2.

Visibility follows common Python naming conventions, direct web exports and some CommonJS assignments, Go capitalization and Rust `pub`. These are candidates for review. Moving a symbol or renaming a parameter can raise a warning even if callers remain compatible. AIR can miss indirect exports, changes to type internals, runtime values, inferred types and overloads. Return shapes describe simple expressions such as literals, sequences and mappings. AIR compares them only when both sides have recognized evidence.

With `--history`, AIR examines up to 100 local non-merge commits through the selected base. English subject words suggest one category per commit, in order of precedence from revert to regression, crash and fix. Each changed file gets counts, co-edited paths and up to five example commit IDs. `review.correctionHistory` lists up to 20 in-scope files ranked by possible correction count. Subjects are omitted. Shallow checkouts, renames, unrelated changes in the same commit and phrasing affect the results. These counts cannot establish a defect or a test failure.

The second command adds [behavioral checks](task-guidance.md#after-editing) and source context. Import [observed outcomes](change-review.md#2-record-actual-outcomes) with `--test-results`. A failed check takes priority. Fix the behavior and rerun the relevant checks, or record a blocker with `--unresolved`. Use the CLI's `--resolve` and verification gate for enforcement.

## Connect an MCP client

Use absolute paths for the executable and the project. For [Codex](https://developers.openai.com/codex/mcp/), add a server entry to your chosen `config.toml`.

```toml
[mcp_servers.airforcode]
command = "/absolute/path/to/dist/airforcode"
args = ["mcp", "--root", "/absolute/path/to/project", "--exclude", "tmp"]
```

For [Claude Code](https://code.claude.com/docs/en/mcp) or [Cursor](https://cursor.com/docs/context/mcp), use the equivalent entry in the client's MCP JSON configuration.

```json
{
  "mcpServers": {
    "airforcode": {
      "command": "/absolute/path/to/dist/airforcode",
      "args": ["mcp", "--root", "/absolute/path/to/project", "--exclude", "tmp"]
    }
  }
}
```

The server speaks [MCP over stdio](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports). It handles [initialization](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle), ping and [tool discovery and calls](https://modelcontextprotocol.io/specification/2025-11-25/server/tools). Each tool returns JSON in a text content block. Requests are newline-delimited and limited to 1,000,000 bytes.

| Tool | Arguments | Result |
|---|---|---|
| `air_pre_edit` | Required `task`, optional `contextBudget` | Experimental. Candidate code, precautions, assertions and callers |
| `air_post_edit` | Optional `task`, `contextBudget` | Diff guidance, next action, verification status, checks, API and history signals |
| `air_graph` | Optional `query` | Up to 24 name or path matches, 48 adjacent edges, their endpoints and a truncation flag |
| `air_patterns` | None | Naming counts and up to ten shared functions |
| `air_history` | None | Commit count and possible corrections by file |

Each call rescans the fixed root. Git worktrees omit ignored untracked files. Set `--base REV` at startup for post-edit and history calls, which require Git and default to HEAD. Repeat `--language` or `--exclude` to narrow scope. These settings and the optional trusted `--test-results FILE` are inaccessible to tool arguments. AIR rejects stale observations. Refresh the file after each edit or omit it for static review. The startup `--context-budget` caps the compact context even if a client requests more. Structured verification data remains separate.

## Deliver context automatically

For [Claude Code hooks](https://code.claude.com/docs/en/hooks), configure these entries in the settings for the intended project. Use fixed, quoted paths. Keep the prompt and tool inputs on stdin. The hook never evaluates them as commands.

```json
{
  "hooks": {
    "UserPromptSubmit": [{
      "hooks": [{"type": "command", "command": "'/absolute/path/to/dist/airforcode' hook --root '/absolute/path/to/project' --exclude tmp"}]
    }],
    "PostToolUse": [{
      "matcher": "Edit|Write|MultiEdit|NotebookEdit",
      "hooks": [{"type": "command", "command": "'/absolute/path/to/dist/airforcode' hook --root '/absolute/path/to/project' --exclude tmp"}]
    }]
  }
}
```

The first event uses the prompt as the task and delivers [experimental](task-guidance.md#before-editing) pre-edit guidance. Omit that entry to receive post-edit reviews only. The second reviews the working tree after a supported edit. Other events produce an empty object. The hook returns `hookSpecificOutput.additionalContext` and leaves editing decisions to the client. For other clients, request `air_pre_edit` before changes and `air_post_edit` after them or call the CLI directly. No settings are installed automatically.

Hook errors never block a prompt or an edit. If AIR cannot analyze the event, it writes the reason to standard error, returns no guidance and exits 1. This covers tasks over 8,192 bytes, incomplete scans such as a syntax error in a scanned file, projects with no supported source and invalid hook options. Claude Code reserves exit 2 for blocking, so the hook never returns it.

## Pull request verification

The [Linux PR job](../.github/workflows/checks.yml) captures a plan against the base SHA before the existing Cargo test run. The [adapter](../scripts/ci_review.py) accepts complete test runs with consistent totals. It maps named Rust unit tests and integration cases by module or test path. A whole integration file passes only when every case passes. Failed cases take precedence over skipped cases. Unmatched checks, including whole-file suggestions for inline unit tests, stay pending.

A second scan verifies the snapshot and imports the observations. The job publishes a bounded [Actions job summary](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-commands#adding-a-job-summary) even after test failures, provided the plan and results can be processed. It includes up to 20 files and 12 checks. Source excerpts, diagnostics and raw review reports stay out of the summary and uploaded readiness artifacts. The workflow retains read-only repository permissions.

The full test suite and structural baseline gate still run as separate checks. This adapter has no base test run, so an observed failure has no known previous result. Only a runner supplying a previous pass can establish a test regression. Other projects can use their own trusted [test adapter](change-review.md#2-record-actual-outcomes) and render the resulting report with `python3 -I scripts/ci_review.py verified.json`.
