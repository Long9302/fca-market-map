#!/usr/bin/env bash
# Collect the mock FCA Register into data/raw-mock.sqlite: `make collect-mock`.
#
# Starts `fca-map mock-serve` on 127.0.0.1:$MOCK_PORT (default 4010) for the
# run and stops it afterwards, prints `collect --plan`, then collects.
# MOCK_DIR picks the generated mock (default data/mock-fca, the 10 Nov 2026
# snapshot; data/mock-fca-2026-12 is the next month), e.g.
# MOCK_DIR=data/mock-fca-2026-12 ./scripts/collect_mock.sh --snapshot 2026-12-10 --new-ars
# Extra arguments go to `collect` (e.g. --limit 100, --extras, --raw FILE).
# The real data/raw.sqlite is never touched: the collector refuses to write
# mock replies to a file named raw.sqlite.

set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"

PORT=${MOCK_PORT:-4010}
DIR=${MOCK_DIR:-data/mock-fca}
export FCA_BASE_URL="http://127.0.0.1:$PORT/services/V0.1/"
BIN=target/debug/fca-map

if [ ! -f "$DIR/manifest.json" ]; then
    echo "$DIR not found: run \`make mock-data\` (or \`make mock-data-snapshots\`) first" >&2
    exit 1
fi
if lsof -nP -iTCP:"$PORT" -sTCP:LISTEN >/dev/null 2>&1; then
    echo "Port $PORT is in use: stop whatever is listening there, or set MOCK_PORT" >&2
    exit 1
fi

cargo build -q
"$BIN" mock-serve --dir "$DIR" --port "$PORT" >/dev/null 2>&1 &
SERVER=$!
trap 'kill "$SERVER" 2>/dev/null; wait "$SERVER" 2>/dev/null || true' EXIT
for _ in $(seq 100); do
    curl -s -o /dev/null "${FCA_BASE_URL}Firm/000000" && break
    sleep 0.1
done

"$BIN" collect --plan "$@"
echo
"$BIN" collect "$@"
