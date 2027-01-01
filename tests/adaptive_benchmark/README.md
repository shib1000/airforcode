# Reproduce the adaptive guidance benchmark

The [protocol](protocol.md) reuses the frozen [two-stage runner](../phase_benchmark/run.py) and [grader](../phase_benchmark/analysis/grade.py). The adapter in [study.py](study.py) substitutes the [renderer](packets.py) in memory so the original study remains reproducible. The scanner has no dependency on this harness.

Use a disposable directory outside the published evidence with a current standalone AIR binary at `bin/current` and the five pinned bare repositories at `history/<case>.git` from the [matched study](../review_benchmark/README.md). Set `RUNNER` to the absolute path to this directory of scripts and `PYTHON_FOR_REPLAY` to a dedicated standalone CPython 3.12 interpreter on macOS. The isolation probe checks read, write, child process and network restrictions before any target execution. Keep the profile enabled.

## Replay the published proposals without new inference

Copy `frozen.json` and `results/` from the [adaptive report](../../docs/experiments/adaptive-review) into the disposable directory and run these commands there.

```sh
python3 -B "$RUNNER/study.py" --replay "$PYTHON_FOR_REPLAY"
python3 -B "$RUNNER/audit.py"
```

Replay verifies the fixture controls, source snapshots, decisions, test outcomes, timings and totals. The independent audit reconstructs source fingerprints, computes the source-only comparison and re-renders the adaptive and fixed contexts. It writes `audit.json` and requires the exact scanner build from the study. The comparison against prior prompts relies on the saved Phase 1–2 report in the checkout.

## Optional diagnostics

The following commands never invoke a model or execute target code. Use the Phase 1–2 scanner matching the earlier frozen binary digest for `PRIOR`. Point `EARLY_HISTORY` at the five earlier bare histories for packaging, boltons, toolz, sqlparse and markdown. Keep separate from the five synthetic repair tasks.

```sh
python3 -B "$RUNNER/packets.py" bin/current "$PRIOR" packets.json
python3 -B "$RUNNER/diagnostics.py" bin/current "$PRIOR" "$EARLY_HISTORY" diagnostics.json
```

The packet comparison uses five original broken snapshots and the ten previously saved first drafts. It compares digests of the actual CLI guidance. The diagnostics script extracts the prior study's exact Python scope and checks tree and edit fingerprints. It ranks distinct files against the production paths in the maintainer change. The file-size, Git churn and original AIR rankings come from the original frozen top-ten guides. Correction rankings use local history through the base. The script reimports the published public results on matching patches and scans their API and behavior signals. No reference file paths enter the guidance prompt.

## Separate authorized experiment

Start in another clean directory with just the binary and history folders. Only the `--run` step uses a signed-in Codex account. It starts 20 independent turns and refuses to overwrite existing run directories. Keep raw logs and local project copies private.

```sh
python3 -B "$RUNNER/study.py" --freeze "$PYTHON_FOR_REPLAY"
python3 -B "$RUNNER/study.py" --run "$PYTHON_FOR_REPLAY"
python3 -B "$RUNNER/study.py" --grade "$PYTHON_FOR_REPLAY"
python3 -B "$RUNNER/audit.py"
```

Grading checks the scanner hash, paired inputs, unique session IDs, prompt and response hashes, token usage and inspection counts. Fresh model turns are stochastic. The replay commands verify saved outcomes without assuming new responses will be identical.
