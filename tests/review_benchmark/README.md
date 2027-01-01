# Matched review runner

The [study plan](protocol.md) fixes the treatments, limits and grading rules. [Cases](cases.py) defines every upstream commit, mutation and check. Keep all inputs, model transcripts, working trees and binaries in a separate local study directory. The scanner never invokes this runner.

## Audit the saved evidence

From the AIR checkout, use Python 3.9+ to check the public results without running models or target code.

```sh
cd docs/experiments/matched-review
python3 -B ../../../tests/review_benchmark/audit.py ../../../tests/review_benchmark
```

## Replay decisions in isolation

The original run used macOS arm64 with sandbox-exec and standalone CPython 3.12.16. Use a dedicated interpreter prefix as the sandbox permits reads under that directory. Keep the isolation profile enabled and run the probe before any target checks. Use a disposable copy of the evidence directory as the working directory.

Place bare repositories in `history/<case name>.git` with the commits from cases.py. The Python sources are read as Git blobs. The runner excludes links, tests, examples, benchmarks and docs. It generates one visible assertion per case and a version stub for humanize, which normally generates that module during installation. The public result comes from evaluating the same expression with the same setup and expected value. The hidden cases use a separate isolated process.

Set `RUNNER` to this runner directory, `PYTHON_FOR_REPLAY` to the absolute path of the dedicated interpreter, and copy the updated standalone scanner to `bin/current`. From the disposable evidence directory run the following.

```sh
python3 -B "$RUNNER/isolate.py" "$PYTHON_FOR_REPLAY" &&
python3 -B "$RUNNER/audit.py" "$RUNNER" "$PYTHON_FOR_REPLAY"
```

The second command rechecks parent and broken controls, verifies exact restorations and unchanged failures, and replays each saved decision with fresh checks. It does not call a model. It verifies the fingerprinted study files and the actual prompts using the saved guidance. Report hashes identify the two scanner builds used in this run. Build differences can affect the executable hash.

## Prepare a separate trial

Use a new working directory and the same history layout. Install the previous scanner in `bin/previous` and the candidate in `bin/current`. After the isolation probe succeeds, run `python3 -B "$RUNNER/fixtures.py" "$PYTHON_FOR_REPLAY"`, followed by `python3 -B "$RUNNER/trial.py" --freeze`. The generated manifest freezes every input prompt and checks that the four snapshots and evidence files per project are identical.

Only `trial.py --run` starts the 20 signed-in model sessions. It consumes usage and needs explicit authorization. The launch script refuses to reuse existing run directories. Use `python3 -B "$RUNNER/score.py" "$PYTHON_FOR_REPLAY"` after all reviews finish. Keep the raw sessions private. The published report contains the proposed edits, individual test outcomes and aggregate results.
