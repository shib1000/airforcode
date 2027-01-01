# Bounded repair controller

This controller exists to run AIR's repair experiments. It is not part of the AIR product or its releases. AIR reports evidence and leaves repairs to coding agents. The [published studies](../../docs/experiments/phase-review/README.md) do not establish that AIR improves repair rates.

The separate Python 3.9+ controller [repair.py](repair.py) starts with a proposed change in a **disposable Git checkout**. It requires a trusted test adapter and an agent adapter supplied by the caller. Run from a trusted directory outside the target. The controller does not sandbox the adapters. Configure isolation, protected tests and allowed edit paths in those adapters. Only use executables you control. The Rust scanner stays read-only.

```sh
python3 -I tests/phase_benchmark/repair.py /absolute/path/to/disposable-checkout \
  --air "$PWD/dist/airforcode" --base HEAD --task "Repair carrier limits" \
  --agent-adapter /absolute/path/to/trusted-editor \
  --test-adapter /absolute/path/to/isolated-runner --retries 2
```

Both adapters must reside outside the disposable checkout. Each receives one JSON object on standard input, writes a single JSON object to standard output and exits zero. No shell interpolation is used. The per-process timeout defaults to 120 seconds. The retry limit is 1–5.

1. The runner receives `checkout`, `snapshot` and an array of `tests` IDs. Map IDs to trusted selectors and return the [observation format](../../docs/change-review.md#2-record-actual-outcomes) for the same snapshot. Never execute an ID as a command.
2. When checks fail, the editor receives `checkout`, `task`, `snapshot`, bounded `context` text and the `failures` map. Apply a production edit and return `{"decision":"edited"}`. To stop, return `{"decision":"unresolved","reason":"Missing a required fixture"}`.
3. The controller retains the initial failed report, checks for changed production source and requests new observations after each edit. It tracks every failure seen in the loop. A missing check, unchanged production code, exhausted retries or explicit blocker returns an unresolved decision. An invalid result, timeout, incomplete scan or empty initial test plan stops with exit 2.

The top-level JSON records the controller decision, attempt history, required IDs and last verification review. Use the controller's top-level status and exit code. A fully verified initial change or resolved retry returns 0. Unresolved returns 1. A pass only covers supplied checks. The controller never rolls back edits, commits or pushes.
