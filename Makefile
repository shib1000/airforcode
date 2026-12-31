.PHONY: setup test lint demo self bundle reference-test baselines verify-baselines
CARGO := scripts/cargo
NATIVE := target/release/airforcode
PYTHON ?= $(if $(wildcard .venv/bin/python),$(CURDIR)/.venv/bin/python,python3)
ARCHIVES ?=

setup:
	$(CARGO) build --release --locked --target-dir target

test:
	$(CARGO) test --locked

lint:
	$(CARGO) fmt --check
	$(CARGO) clippy --all-targets --locked -- -D warnings
	$(PYTHON) -B scripts/export_rules.py --check

reference-test: setup
	$(PYTHON) -B -m unittest discover -s tests
	cd examples/parcel-service && $(PYTHON) -B -m unittest discover -s tests
	cd examples/order-tracker && $(PYTHON) -B -m unittest discover -s tools
	$(PYTHON) -B scripts/check_parity.py

demo: setup
	$(NATIVE) examples/parcel-service --html reports/parcel-service.html --json reports/parcel-service.json
	$(NATIVE) examples/order-tracker --coverage reports/order-tracker-go.coverprofile --html reports/order-tracker.html --json reports/order-tracker.json

self: setup
	$(NATIVE) . --project-name 'AIR for Code' --exclude examples --exclude tmp --html reports/self.html --json reports/self.json

bundle: setup
	mkdir -p dist
	cp $(NATIVE) dist/airforcode

baselines: setup
	$(PYTHON) -B scripts/baselines.py $(if $(ARCHIVES),--archives "$(ARCHIVES)")

verify-baselines: setup
	$(PYTHON) -B scripts/baselines.py --check $(if $(ARCHIVES),--archives "$(ARCHIVES)")
