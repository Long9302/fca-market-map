SHELL := /bin/bash
# Find cargo and node/npm even when the shell's PATH lacks them (rustup and
# nvm installs). make 3.81 looks commands up with its original PATH, so the
# tools are called by full path; the exported PATH serves their children
# (npm needs node, check.sh calls cargo).
NODE_BIN := $(patsubst %/node,%,$(lastword $(sort $(wildcard $(HOME)/.nvm/versions/node/*/bin/node))))
export PATH := $(HOME)/.cargo/bin:$(if $(NODE_BIN),$(NODE_BIN):)$(PATH)
CARGO := $(or $(shell PATH="$(PATH)" command -v cargo),cargo)
NPM := $(or $(shell PATH="$(PATH)" command -v npm),npm)

.PHONY: setup collect build demo dev test check check-demo boundaries mock-data mock-serve mock-check metabase-mock-data mock-metabase collect-mock build-mock dev-mock check-mock mock-data-snapshots collect-mock-snapshots

setup:
	$(CARGO) fetch
	cd web && $(NPM) install
	@test -f .env || cp .env.example .env
	./scripts/fetch_boundaries.sh
	./scripts/fetch_places.sh

# Map data, downloaded once and not committed: ONS region and district
# boundaries, and Natural Earth UK places for the offline fallback.
boundaries:
	./scripts/fetch_boundaries.sh $(ARGS)
	./scripts/fetch_places.sh $(ARGS)

collect:
	$(CARGO) run --release -- collect --frns $(or $(FRNS),data/frns.txt) $(ARGS)

build:
	test -f $(EVENTS) || cp tests/fixtures/events/events-sample.csv $(EVENTS)
	EVENTS_FILE=$(EVENTS) $(CARGO) run -- build --seed data/gtm-firms-firm-only.json

# Mock FCA Register (made-up test data) from data/mock-kit: replies, wiremock
# mappings, manifest.json and TODO.md in data/mock-fca (never committed).
# ARGS="--limit 20" for a quick run. Serve it on 127.0.0.1:4010 with
# `make mock-serve`; `make mock-check` runs the kit's checks.
mock-data:
	python3 generator/gen_mock.py $(ARGS)

mock-serve:
	$(CARGO) run -- mock-serve $(ARGS)

mock-check:
	$(CARGO) build
	python3 generator/check_mock.py $(ARGS)

# The full pipeline on the mock: collect (mock-serve is started for the run;
# networks' AR lists, then each firm and its people) into
# data/raw-mock.sqlite, then build data/market-mock.sqlite (flagged
# is_mock; the app shows a banner). Postcodes come from the cache in
# data/raw.sqlite only (--offline), so the real store is never written.
# ARGS go to collect, e.g. ARGS="--limit 100" or ARGS="--extras".
collect-mock:
	./scripts/collect_mock.sh $(ARGS)

build-mock:
	test -f $(MB_LIST) || python3 generator/gen_metabase.py
	test -f $(EVENTS) || cp tests/fixtures/events/events-sample.csv $(EVENTS)
	ONBOARDED_SOURCE=mock EVENTS_FILE=$(EVENTS) $(CARGO) run -- build --fca data/raw-mock.sqlite --out data/market-mock.sqlite --offline

# Two monthly snapshots of the mock register, for change detection
# (Notifications): 10 Nov 2026 (data/mock-fca) and 10 Dec 2026
# (data/mock-fca-2026-12, made-up changes from November; needs the mock
# Metabase list for which firms are customers). Each is collected as its own
# snapshot into data/raw-mock.sqlite; build-mock then loads the latest and
# compares the two.
SNAP_PREV = 2026-11-10
SNAP_LATEST = 2026-12-10
mock-data-snapshots:
	test -f data/mock-fca/manifest.json || python3 generator/gen_mock.py
	test -f $(MB_LIST) || python3 generator/gen_metabase.py
	python3 generator/gen_mock.py --as-of $(SNAP_LATEST)

collect-mock-snapshots: mock-data-snapshots
	MOCK_DIR=data/mock-fca ./scripts/collect_mock.sh --snapshot $(SNAP_PREV) --new-ars
	MOCK_DIR=data/mock-fca-2026-12 ./scripts/collect_mock.sh --snapshot $(SNAP_LATEST) --new-ars

# Sample adviser events (invented) for event_nearby notifications.
EVENTS = data/events-sample.csv

# Mock Metabase "Onboarded firms by FRN" (made-up: random seed picks, never
# a customer list) in data/metabase-mock/out/metabase (never committed).
# `make mock-metabase` serves it on 127.0.0.1:4020 (key mock-metabase-key,
# card 1); ONBOARDED_SOURCE=mock builds start their own copy.
MB_LIST = data/metabase-mock/out/metabase/onboarded-firms.json
metabase-mock-data:
	python3 generator/gen_metabase.py $(ARGS)

mock-metabase:
	$(CARGO) run -- mock-metabase $(ARGS)

# API on :3000 over data/market-mock.sqlite, Vite on :5173.
dev-mock:
	$(MAKE) dev DB=data/market-mock.sqlite

# Key counts of data/raw-mock.sqlite and data/market-mock.sqlite.
check-mock:
	./scripts/check_mock.sh

# data/demo.sqlite: invented firms and people (tests/fixtures/demo) for the
# adviser and movement views until real people data exists. Serve it with
# `make dev DB=data/demo.sqlite`.
demo:
	$(CARGO) run -- build --demo

# API on :3000, Vite on :5173 (proxies /api to :3000). Ctrl-C stops both.
dev:
	$(CARGO) build
	@trap 'kill 0' EXIT; \
	$(CARGO) run -- serve $(if $(DB),--db $(DB)) & \
	(cd web && $(NPM) run dev) & \
	wait

test:
	$(CARGO) fmt --check
	$(CARGO) clippy --all-targets -- -D warnings
	$(CARGO) test

# Verify the whole back end against the real data (rebuilds data/market.sqlite).
check:
	./scripts/check.sh

# Rebuild data/demo.sqlite and verify it (counts, movements, IDs, API flag).
check-demo:
	./scripts/check_demo.sh
