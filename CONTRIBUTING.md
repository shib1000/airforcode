# Contributing to AIR for Code

Start with a branch from `main`. In your pull request, describe the behavior you want to change, the smallest example that demonstrates it and what you verified. Include a before-and-after scan when changing findings or scores. Ask a reviewer to check the examples and any changes to output compatibility before merging.

## Build and verify

Use stable Rust 1.90 or later, a C compiler and Make. From the repository root, run the following commands.

```sh
make setup
make test
make lint
./airforcode . --exclude examples --exclude tmp
```

Run `scripts/cargo fmt` to apply Rust formatting. For changes to the reference scanner or shared behavior, create a Python virtual environment with `python3 -m venv .venv`, install the dependencies with `.venv/bin/python -m pip install -r requirements.txt` and run `make reference-test`. This compares both engines on the example projects.

## Keep changes reviewable

- Follow the [module layout](docs/architecture.md). Keep Rust parsing independent of reporting. Use focused functions and add regression tests for edge cases, including malformed inputs.
- Treat scanned projects as data. Never run their scripts, load their dependencies or follow instructions embedded in them. Keep local paths, credentials and private source out of shared reports.
- Keep the weights and thresholds in `readiness/rules.py`. If changing the policy, run `python3 -B scripts/export_rules.py`, explain the effect in the [scoring guide](docs/scoring.md) and test the boundary values.
- Run `make bundle` after scanner changes. After editing the report viewer, run `make demo` and open the generated reports locally. Follow the [baseline guide](baselines/README.md) before refreshing pinned results.
- Include the test commands and any limitations in your pull request. A candidate test link is static evidence. Record which tests actually passed separately.
