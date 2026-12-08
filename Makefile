SHELL := /bin/bash
export PATH := $(HOME)/.cargo/bin:$(PATH)

.PHONY: setup collect build dev test check

setup:
	cargo fetch
	cd web && npm install
	@test -f .env || cp .env.example .env

collect:
	cargo run --release -- collect --frns $(or $(FRNS),data/frns.txt) $(ARGS)

build:
	cargo run -- build --seed data/gtm-firms-firm-only.json

# API on :3000, Vite on :5173 (proxies /api to :3000). Ctrl-C stops both.
dev:
	cargo build
	@trap 'kill 0' EXIT; \
	cargo run -- serve & \
	(cd web && npm run dev) & \
	wait

test:
	cargo fmt --check
	cargo clippy --all-targets -- -D warnings
	cargo test

# Verify the whole back end against the real data (rebuilds data/market.sqlite).
check:
	./scripts/check.sh
