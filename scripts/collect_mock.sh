#!/usr/bin/env bash
# Collect the mock FCA Register into data/raw-mock.sqlite: `make collect-mock`.
#
# Starts `fca-map mock-serve` on 127.0.0.1:$MOCK_PORT (default 4010) for the
# run and stops it afterwards, prints `collect --plan`, then collects.
# Extra arguments go to `collect` (e.g. --limit 100, --extras, --raw FILE).
# The real data/raw.sqlite is never touched: the collector refuses to write
# mock replies to a file named raw.sqlite.

set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"

PORT=${MOCK_PORT:-4010}
export FCA_BASE_URL="http://127.0.0.1:$PORT/services/V0.1/"
BIN=target/debug/fca-map

if [ ! -f data/mock-fca/manifest.json ]; then
    echo "data/mock-fca not found: run \`make mock-data\` first" >&2
    exit 1
fi
if lsof -nP -iTCP:"$PORT" -sTCP:LISTEN >/dev/null 2>&1; then
    echo "Port $PORT is in use: stop whatever is listening there, or set MOCK_PORT" >&2
    exit 1
fi

cargo build -q
"$BIN" mock-serve --port "$PORT" >/dev/null 2>&1 &
SERVER=$!
trap 'kill "$SERVER" 2>/dev/null; wait "$SERVER" 2>/dev/null || true' EXIT
for _ in $(seq 100); do
    curl -s -o /dev/null "${FCA_BASE_URL}Firm/000000" && break
    sleep 0.1
done

"$BIN" collect --plan "$@"
echo
"$BIN" collect "$@"
