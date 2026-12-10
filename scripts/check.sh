#!/usr/bin/env bash
# Verify the whole back end against the real data: `make check`.
#
# Prints PASS/FAIL per check and a total; exits 1 if anything failed.
# Rebuilds data/market.sqlite (the previous one is kept as
# data/market.sqlite.prev). Keeps data/raw.sqlite (postcode cache).
# Network: only postcodes.io (the cached rebuild should make 0 requests).
# Never prints whole data files; only counts and a few search results.

set -u
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"

# ===================== Expected values =====================
# Update these when the data changes (e.g. when FCA data arrives).
SEED=data/gtm-firms-firm-only.json
DB=data/market.sqlite
RAW=data/raw.sqlite

# Loader. Only current seed firms offering advisory, retirement planning
# or investment (any one; build::in_scope) are loaded (no closed,
# cancelling or status-less ones); network stubs are all kept. Every seed
# firm lists INVESTMENT, so the scope rule removes none: only the status
# rule does.
EXP_SCOPE_REMOVED=0
EXP_SEED_FIRMS=4005
# Advice focus of the loaded seed firms: pure unless the services include
# accountancy, legal or software. Pure + non-pure = EXP_SEED_FIRMS.
EXP_PURE=3684
EXP_NON_PURE=321
EXP_ALL_FIRMS=4111
# status|count for seed firms
EXP_STATUSES="Authorised|2422
Appointed Representative|1583"
# Seed statuses that are never loaded (nor a missing status).
REMOVED_STATUSES="'No longer authorised', 'No longer registered as an Appointed Representative', 'Authorised - applied to cancel'"
EXP_TYPES="Appointed Representative|1583
Directly authorised|2373
Network|155"
EXP_STUBS=106
EXP_LINK_SEED_FRN=1511
EXP_LINK_NAME_INFERRED=41
EXP_MEMBERS="195351=836 440703=101 461598=103 408285=64 465124=61 197107=56"
EXP_CLIENT_FACING_FILLED=0

# Postcodes / geocoding
EXP_PLACED=3879
EXP_UNPLACED=232
MAX_FIRMS_PER_SHARED_COORD=10
EXP_ISSUES="invalid_postcode|7
multiple_postcodes|361
network_name_unlinked|6
network_self_reference|4
postcodes_far_apart|81
seed_location_over_1km|1622
status_network_conflict|4"
# seed vs postcodes.io distance bands: 0-1, 1-5, 5-20, 20-100, >100 km
EXP_BANDS="2257 1027 346 162 87"
# The seed's catch-all "Other" service: kept in the database (and exports),
# hidden in the app (not a Service option or count; service=OTHER ignored).
EXP_OTHER_FIRMS=1393
# Multiple-postcode spot checks: FRNs with / without postcodes_far_apart,
# and a firm placed at its second listed postcode (first not found).
FAR_APART_FRNS="1005889"
NOT_FAR_APART_FRNS="554295 795169 831039"
REPICKED_FRN=987338
REPICKED_POSTCODE="NG31 6TA"

# Search: query -> FRN expected first
SEARCH_FRN=656882
SEARCH_FRN_QUERIES=("656882" "121 fs ltd" "121fs" "bn214px" "BN21 4PX")
SEARCH_TOWN_QUERY="chester"
SEARCH_TOWN="Chester"
SEARCH_NONE="zzzzqqq"
SEARCH_AMP_NAME="A & K Financial Management"
SEARCH_AMP_FRN=694946

# Collector
COLLECT_MIN_PLANNED=40

# Serve (counts: search / overview / export, then map)
SERVE_PORT=3917
# Every loaded firm (all are active, or network stubs).
EXP_DEFAULT="4111 4111 4111 3879"
NETWORK_FRN=195351
EXP_NETWORK="836 836 836 832"
EXP_NETWORK_MEMBERS=836
# Best prospects: directly authorised, pure advice, a phone number (plus 2+
# advisers once the FCA Register has adviser counts; the real data has none).
# Was 1187 while the rule also needed 2+ staff by the seed's headcount.
# Best prospects: ARs and DAs (not networks); 1,442 DA + 1,108 AR.
EXP_PROSPECTS=3032
EXP_PROSPECTS_DA=1913
EXP_PROSPECTS_AR=1119
# A firm with both a seed headcount and a year founded stored (seed_extra),
# neither of which the API may return.
SEED_EXTRA_FRN=1000611
SELF_REF_FRN=652592
SELF_REF_LABEL="Network unknown (data issue)"
MAX_REQUEST_SECONDS=1
# ===========================================================

BIN=target/debug/fca-map
PASSES=0
FAILS=0
TMP=$(mktemp -d)
SERVER_PID=""

cleanup() {
    if [ -n "$SERVER_PID" ]; then
        kill "$SERVER_PID" 2>/dev/null
        wait "$SERVER_PID" 2>/dev/null
    fi
    rm -rf "$TMP"
}
trap cleanup EXIT

pass() { PASSES=$((PASSES + 1)); printf 'PASS  %s\n' "$1"; }
fail() { FAILS=$((FAILS + 1)); printf 'FAIL  %s\n' "$1"; }
section() { printf '\n== %s\n' "$1"; }

# check "description" expected actual
check() {
    if [ "$2" == "$3" ]; then
        pass "$1 = $(echo "$3" | tr '\n' ' ' | sed 's/ $//')"
    else
        fail "$1: expected [$(echo "$2" | tr '\n' ' ' | sed 's/ $//')] got [$(echo "$3" | tr '\n' ' ' | sed 's/ $//')]"
    fi
}

# ok "description" command...: PASS if the command succeeds
ok() {
    local desc=$1
    shift
    if "$@" >"$TMP/out" 2>&1; then
        pass "$desc"
    else
        fail "$desc"
        tail -20 "$TMP/out" | sed 's/^/      /'
    fi
}

q() { sqlite3 "$DB" "$1"; }

# ---------- 1. fmt, clippy, tests ----------
section "1. fmt, clippy, tests"
ok "cargo fmt --check" cargo fmt --check
ok "cargo clippy --all-targets -- -D warnings" cargo clippy --all-targets -- -D warnings
if cargo test >"$TMP/test.out" 2>&1; then
    pass "cargo test ($(grep -E '^test result' "$TMP/test.out" | sed -E 's/.*ok\. ([0-9]+) passed.*/\1 passed/'))"
else
    fail "cargo test"
    grep -E '^test .*FAILED|^test result' "$TMP/test.out" | sed 's/^/      /'
fi
cargo build -q 2>/dev/null || { fail "cargo build"; }

# ---------- 2. fresh build ----------
section "2. Fresh build (offline, from the postcode cache)"
if [ -f "$DB" ]; then
    mv "$DB" "$DB.prev"
fi
if "$BIN" build --seed "$SEED" --out "$DB" --raw "$RAW" --offline >"$TMP/build1.out" 2>&1; then
    pass "fca-map build --offline"
else
    fail "fca-map build --offline"
    tail -20 "$TMP/build1.out" | sed 's/^/      /'
    if [ -f "$DB.prev" ] && [ ! -f "$DB" ]; then mv "$DB.prev" "$DB"; fi
    echo "Cannot continue without a database."
    printf '\nTOTAL: %d passed, %d failed\n' "$PASSES" "$FAILS"
    exit 1
fi
check "fresh $DB exists" "yes" "$([ -f "$DB" ] && echo yes || echo no)"
check "no .tmp file left" "0" "$(ls data/*.tmp 2>/dev/null | wc -l | tr -d ' ')"
check "offline build: postcodes not in cache" "0" \
    "$(sed -nE 's/.*Geocoding \(offline.*, ([0-9]+) not in cache;.*/\1/p' "$TMP/build1.out")"

# ---------- 3. values ----------
section "3a. Loader"
check "seed firms" "$EXP_SEED_FIRMS" "$(q "SELECT COUNT(*) FROM firm WHERE source = 'gtm_seed'")"
check "seed statuses" "$EXP_STATUSES" \
    "$(q "SELECT COALESCE(status, ''), COUNT(*) FROM firm WHERE source = 'gtm_seed' GROUP BY 1 ORDER BY 2 DESC, 1")"
check "types (all firms)" "$EXP_TYPES" "$(q "SELECT type, COUNT(*) FROM firm GROUP BY 1 ORDER BY 1")"
check "no loaded firm is closed, cancelling or without a status (stubs excepted)" "0" \
    "$(q "SELECT COUNT(*) FROM firm WHERE source <> 'gtm_seed_network'
          AND (status IS NULL OR TRIM(status) = '' OR status IN ($REMOVED_STATUSES) OR COALESCE(is_active, 0) <> 1)")"
check "statuses in the database: current ones and the stubs' unknown one only" \
    "Appointed Representative,Authorised,Unknown (not in seed)" \
    "$(q "SELECT group_concat(s, ',') FROM (SELECT DISTINCT COALESCE(status, CASE WHEN source = 'gtm_seed_network'
          THEN 'Unknown (not in seed)' END) AS s FROM firm ORDER BY 1)")"
check "network stubs" "$EXP_STUBS" "$(q "SELECT COUNT(*) FROM firm WHERE source = 'gtm_seed_network'")"
check "every loaded seed firm lists ADVISORY, RETIREMENT_PLANNING or INVESTMENT" "0" \
    "$(q "SELECT COUNT(*) FROM firm f WHERE f.source = 'gtm_seed' AND NOT EXISTS (SELECT 1 FROM firm_service s
          WHERE s.frn = f.frn AND s.service IN ('ADVISORY', 'RETIREMENT_PLANNING', 'INVESTMENT'))")"
check "seed firms the scope rule removes (none of the three services)" "$EXP_SCOPE_REMOVED" \
    "$(python3 -I -c "import json,sys; S=set(['ADVISORY','RETIREMENT_PLANNING','INVESTMENT']); print(sum(1 for f in json.load(open(sys.argv[1])) if not S & set(f.get('services') or [])))" "$SEED")"
check "loaded seed firms = current seed firms with a scope service (counted from the seed)" "$EXP_SEED_FIRMS" \
    "$(python3 -I -c "
import json, sys
S = set(['ADVISORY', 'RETIREMENT_PLANNING', 'INVESTMENT'])
R = set(['no longer authorised', 'no longer registered as an appointed representative', 'authorised - applied to cancel'])
st = lambda f: (f.get('regulatoryStatus') or '').strip()
print(sum(1 for f in json.load(open(sys.argv[1])) if S & set(f.get('services') or []) and st(f) and st(f).lower() not in R))" "$SEED")"
check "all $EXP_STUBS network stubs present (networks, unknown status, no services)" "$EXP_STUBS" \
    "$(q "SELECT COUNT(*) FROM firm f WHERE f.source = 'gtm_seed_network' AND f.is_network = 1 AND f.type = 'Network'
          AND f.is_active IS NULL AND NOT EXISTS (SELECT 1 FROM firm_service s WHERE s.frn = f.frn)")"
check "nothing recorded about excluded firms (no in_scope column, no out_of_scope_services issues)" "0 0" \
    "$(q "SELECT (SELECT COUNT(*) FROM pragma_table_info('firm') WHERE name = 'in_scope'),
                 (SELECT COUNT(*) FROM data_issue WHERE issue LIKE 'out_of_scope%')" | tr '|' ' ')"
# Advice focus: pure unless accountancy, legal or software; stubs have none.
check "advice focus: pure, non-pure, total = loaded seed firms" "$EXP_PURE $EXP_NON_PURE $EXP_SEED_FIRMS" \
    "$(q "SELECT SUM(advice_focus = 'pure'), SUM(advice_focus = 'mixed'), COUNT(advice_focus) FROM firm WHERE source = 'gtm_seed'" | tr '|' ' ')"
check "pure + non-pure = loaded seed firms" "$EXP_SEED_FIRMS" "$((EXP_PURE + EXP_NON_PURE))"
check "network stubs have no advice focus" "0" \
    "$(q "SELECT COUNT(*) FROM firm WHERE source <> 'gtm_seed' AND (advice_focus IS NOT NULL OR advice_label IS NOT NULL)")"
check "non-pure = lists accountancy, legal or software (corporate advisory doesn't count)" "0" \
    "$(q "SELECT COUNT(*) FROM firm f WHERE f.source = 'gtm_seed' AND (f.advice_focus = 'mixed') <> EXISTS (
          SELECT 1 FROM firm_service s WHERE s.frn = f.frn AND s.service IN ('ACCOUNTANT', 'LEGAL', 'SOFTWARE'))")"
check "labels: Pure advice for pure, Advice + ... for the rest" "0 0" \
    "$(q "SELECT SUM(advice_focus = 'pure' AND advice_label <> 'Pure advice'),
                 SUM(advice_focus = 'mixed' AND advice_label NOT LIKE 'Advice + %') FROM firm WHERE source = 'gtm_seed'" | tr '|' ' ')"
check "an accountancy-and-legal firm reads \"Advice + accountancy and legal\"" "0" \
    "$(q "SELECT COUNT(*) FROM firm f WHERE f.source = 'gtm_seed'
          AND EXISTS (SELECT 1 FROM firm_service s WHERE s.frn = f.frn AND s.service = 'ACCOUNTANT')
          AND EXISTS (SELECT 1 FROM firm_service s WHERE s.frn = f.frn AND s.service = 'LEGAL')
          AND NOT EXISTS (SELECT 1 FROM firm_service s WHERE s.frn = f.frn AND s.service = 'SOFTWARE')
          AND f.advice_label <> 'Advice + accountancy and legal'")"
check "build summary prints pure / non-pure" "$EXP_PURE $EXP_NON_PURE" \
    "$(sed -nE 's/^ +([0-9]+)  pure$/\1/p; s/^ +([0-9]+)  non-pure$/\1/p' "$TMP/build1.out" | paste -sd' ' -)"
check "no other_services column in firm" "0" \
    "$(q "SELECT COUNT(*) FROM pragma_table_info('firm') WHERE name = 'other_services'")"
check "services still kept (accountancy, legal, software, corporate advisory listed)" "yes" \
    "$(q "SELECT CASE WHEN COUNT(DISTINCT service) = 4 THEN 'yes' ELSE 'no' END FROM firm_service
          WHERE service IN ('ACCOUNTANT', 'LEGAL', 'SOFTWARE', 'CORPORATE_ADVISORY')")"
check "snapshots (real database: none until people data and a clean collection)" "0" "$(q "SELECT COUNT(*) FROM snapshot")"
check "stubs with is_active NULL" "$EXP_STUBS" \
    "$(q "SELECT COUNT(*) FROM firm WHERE source = 'gtm_seed_network' AND is_active IS NULL")"
check "links seed_frn" "$EXP_LINK_SEED_FRN" \
    "$(q "SELECT COUNT(*) FROM network_member WHERE link_source = 'seed_frn'")"
check "links seed_name_inferred" "$EXP_LINK_NAME_INFERRED" \
    "$(q "SELECT COUNT(*) FROM network_member WHERE link_source = 'seed_name_inferred'")"
for pair in $EXP_MEMBERS; do
    frn=${pair%=*}
    check "members of $frn" "${pair#*=}" "$(q "SELECT COUNT(*) FROM network_member WHERE network_frn = '$frn'")"
done
check "client_facing_count filled" "$EXP_CLIENT_FACING_FILLED" \
    "$(q "SELECT COUNT(*) FROM firm WHERE client_facing_count IS NOT NULL")"
# Blank strings in every text column of every table.
blank_sql=$(q "SELECT group_concat('SELECT COUNT(*) AS c FROM \"' || m.name || '\" WHERE TRIM(\"' || p.name || '\") = ''''', ' UNION ALL ')
               FROM sqlite_master m JOIN pragma_table_info(m.name) p
               WHERE m.type = 'table' AND m.name NOT LIKE 'firm_search%' AND m.name NOT LIKE 'sqlite_%'")
check "blank strings (all tables)" "0" "$(q "SELECT SUM(c) FROM ($blank_sql)")"
check "FRNs stored as text" "$EXP_ALL_FIRMS" "$(q "SELECT COUNT(*) FROM firm WHERE typeof(frn) = 'text'")"
check "all firms" "$EXP_ALL_FIRMS" "$(q "SELECT COUNT(*) FROM firm")"

section "3b. Postcodes"
check "has_location = 1" "$EXP_PLACED" "$(q "SELECT COUNT(*) FROM firm WHERE has_location = 1")"
check "has_location = 0" "$EXP_UNPLACED" "$(q "SELECT COUNT(*) FROM firm WHERE has_location = 0")"
check "placed with no region" "0" "$(q "SELECT COUNT(*) FROM firm WHERE has_location = 1 AND region IS NULL")"
check "placed with no district (or no district code)" "0" \
    "$(q "SELECT COUNT(*) FROM firm WHERE has_location = 1 AND (district IS NULL OR district_code IS NULL)")"
check "unplaced with a district" "0" \
    "$(q "SELECT COUNT(*) FROM firm WHERE has_location = 0 AND district IS NOT NULL")"
check "district codes in ONS form (E/W/S/N + 8 digits)" "0" \
    "$(q "SELECT COUNT(*) FROM firm WHERE district_code IS NOT NULL AND district_code NOT GLOB '[EWSN][0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9]'")"
check "coordinates shared by >$MAX_FIRMS_PER_SHARED_COORD firms with different postcodes" "0" \
    "$(q "SELECT COUNT(*) FROM (SELECT 1 FROM firm WHERE has_location = 1 GROUP BY latitude, longitude
          HAVING COUNT(*) > $MAX_FIRMS_PER_SHARED_COORD AND COUNT(DISTINCT postcode) > 1)")"
check "stored postcodes not in 'OUTWARD INWARD' form" "0" \
    "$(q "SELECT postcode FROM firm WHERE postcode IS NOT NULL" \
        | grep -Evc '^[A-Z]{1,2}[0-9][A-Z0-9]? [0-9][A-Z]{2}$')"

section "3c. Data issues"
check "data issues" "$EXP_ISSUES" "$(q "SELECT issue, COUNT(*) FROM data_issue GROUP BY 1 ORDER BY 1")"
bands=$(q "SELECT value FROM build_stat WHERE key IN ('seed_dist_0_1km', 'seed_dist_1_5km',
           'seed_dist_5_20km', 'seed_dist_20_100km', 'seed_dist_over_100km')
           ORDER BY CASE key WHEN 'seed_dist_0_1km' THEN 1 WHEN 'seed_dist_1_5km' THEN 2
           WHEN 'seed_dist_5_20km' THEN 3 WHEN 'seed_dist_20_100km' THEN 4 ELSE 5 END" | tr '\n' ' ' | sed 's/ $//')
check "distance bands 0-1/1-5/5-20/20-100/>100 km" "$EXP_BANDS" "$bands"
total=0
for n in $bands; do total=$((total + n)); done
check "distance bands total" "$EXP_PLACED" "$total"
far_apart() { q "SELECT COUNT(*) FROM data_issue WHERE frn = '$1' AND issue = 'postcodes_far_apart'"; }
for frn in $FAR_APART_FRNS; do
    check "$frn has postcodes_far_apart" "1" "$(far_apart "$frn")"
done
for frn in $NOT_FAR_APART_FRNS; do
    check "$frn has no postcodes_far_apart" "0" "$(far_apart "$frn")"
done
check "$REPICKED_FRN placed at (has_location|postcode)" "1|$REPICKED_POSTCODE" \
    "$(q "SELECT has_location, postcode FROM firm WHERE frn = '$REPICKED_FRN'")"

# ---------- 4. cached rebuild ----------
section "4. Second build (online) uses only the cache"
if "$BIN" build --seed "$SEED" --out "$DB" --raw "$RAW" >"$TMP/build2.out" 2>&1; then
    pass "fca-map build (online)"
else
    fail "fca-map build (online)"
    tail -20 "$TMP/build2.out" | sed 's/^/      /'
fi
check "postcodes.io requests" "0" \
    "$(sed -nE 's/.*postcodes\.io requests: .* = ([0-9]+).*/\1/p' "$TMP/build2.out")"
check "placed after rebuild" "$EXP_PLACED" "$(q "SELECT COUNT(*) FROM firm WHERE has_location = 1")"
check "placed with a district after rebuild" "$EXP_PLACED" \
    "$(q "SELECT COUNT(*) FROM firm WHERE has_location = 1 AND district_code IS NOT NULL")"
check "no .tmp file left" "0" "$(ls data/*.tmp 2>/dev/null | wc -l | tr -d ' ')"

# ---------- 5. search ----------
section "5. Search"
first_frn() { "$BIN" search "$1" --db "$DB" 2>/dev/null | awk 'NR == 2 { print $2 }'; }
for query in "${SEARCH_FRN_QUERIES[@]}"; do
    check "search \"$query\" first" "$SEARCH_FRN" "$(first_frn "$query")"
done
frn=$(first_frn "$SEARCH_TOWN_QUERY")
check "search \"$SEARCH_TOWN_QUERY\" first is in $SEARCH_TOWN" "$SEARCH_TOWN" \
    "$(q "SELECT town FROM firm_contact WHERE frn = '$frn' LIMIT 1")"
check "search \"$SEARCH_NONE\" results" "0" \
    "$("$BIN" search "$SEARCH_NONE" --db "$DB" 2>/dev/null | awk 'NR == 1 { print $1 }')"
check "search \"$SEARCH_AMP_NAME\" first" "$SEARCH_AMP_FRN" "$(first_frn "$SEARCH_AMP_NAME")"
check "search \"${SEARCH_AMP_NAME//&/and}\" first" "$SEARCH_AMP_FRN" "$(first_frn "${SEARCH_AMP_NAME//&/and}")"

# ---------- 6. collector ----------
section "6. Collector (no FCA requests)"
seq 900001 900010 >"$TMP/frns.txt"
ABS_BIN="$PWD/$BIN"
# Run from an empty directory so no .env is loaded. The base URL is a
# non-local host that never resolves (.invalid), so the real-register rules
# apply (credentials needed, 4/s) and no request can be made.
plan_out=$(cd "$TMP" && env -u FCA_AUTH_EMAIL -u FCA_AUTH_KEY "$ABS_BIN" collect \
    --frns "$TMP/frns.txt" --raw "$TMP/raw.sqlite" --db "$PWD/$DB" \
    --base-url http://fca-register.invalid/services/V0.1/ --plan 2>&1)
planned=$(echo "$plan_out" | sed -nE 's/.*Known from saved replies: ([0-9]+) requests.*/\1/p')
check "collect --plan planned >= $COLLECT_MIN_PLANNED" "yes" \
    "$([ "${planned:-0}" -ge "$COLLECT_MIN_PLANNED" ] && echo yes || echo "no ($planned)")"
check "collect --plan saved nothing" "0" "$(sqlite3 "$TMP/raw.sqlite" "SELECT COUNT(*) FROM raw_response")"
check "collect --plan recorded no run" "0" "$(sqlite3 "$TMP/raw.sqlite" "SELECT COUNT(*) FROM collection_run")"
nocred_out=$(cd "$TMP" && env -u FCA_AUTH_EMAIL -u FCA_AUTH_KEY "$ABS_BIN" collect \
    --frns "$TMP/frns.txt" --raw "$TMP/raw.sqlite" --base-url http://fca-register.invalid/services/V0.1/ 2>&1)
code=$?
check "collect without credentials exit code" "2" "$code"
check "collect without credentials message" "yes" \
    "$(echo "$nocred_out" | grep -q 'Missing FCA API credentials: FCA_AUTH_EMAIL and FCA_AUTH_KEY not set' && echo yes || echo no)"

# ---------- 7. serve ----------
section "7. Serve on 127.0.0.1:$SERVE_PORT"
if lsof -nP -iTCP:"$SERVE_PORT" -sTCP:LISTEN >/dev/null 2>&1; then
    fail "port $SERVE_PORT is already in use"
else
    "$BIN" serve --db "$DB" --port "$SERVE_PORT" >"$TMP/serve.out" 2>&1 &
    SERVER_PID=$!
    B="http://127.0.0.1:$SERVE_PORT"
    for _ in $(seq 1 50); do
        curl -s "$B/api/health" >/dev/null 2>&1 && break
        sleep 0.1
    done
    check "listening address" "127.0.0.1:$SERVE_PORT" \
        "$(lsof -nP -a -p "$SERVER_PID" -iTCP -sTCP:LISTEN 2>/dev/null | awk 'NR > 1 { print $9 }')"

    # fetch path outfile: GET, log the time, print the HTTP status. (It runs
    # in subshells, so times go to a file rather than a variable.)
    : >"$TMP/times"
    fetch() {
        local out
        out=$(curl -s -o "$2" -w '%{http_code} %{time_total}' "$B$1")
        echo "${out#* } $1" >>"$TMP/times"
        echo "${out% *}"
    }
    json() { python3 -c "import json, sys; d = json.load(open('$1')); print($2)"; }
    counts() {
        fetch "/api/search?$1" "$TMP/s.json" >/dev/null
        fetch "/api/overview?$1" "$TMP/o.json" >/dev/null
        fetch "/api/export.csv?$1" "$TMP/e.csv" >/dev/null
        fetch "/api/map?$1" "$TMP/m.json" >/dev/null
        echo "$(json "$TMP/s.json" "d['total']") $(json "$TMP/o.json" "d['total']")" \
            "$(python3 -c "import csv; print(sum(1 for _ in csv.reader(open('$TMP/e.csv'))) - 1)")" \
            "$(json "$TMP/m.json" "len(d['features'])")"
    }
    check "default filters: search/overview/export/map" "$EXP_DEFAULT" "$(counts "")"
    check "old links' active_only=false is ignored: search/overview/export/map" "$EXP_DEFAULT" "$(counts "active_only=false")"
    check "filters list no active_only option" "False" \
        "$(fetch "/api/filters" "$TMP/fo0.json" >/dev/null; json "$TMP/fo0.json" "'active_only' in d")"
    # The regulatory status filter is gone; old links' status= is ignored.
    check "no status filter (options, counts)" "False False" \
        "$(json "$TMP/fo0.json" "'status' in d, 'status' in d['counts']" | tr -d "(),")"
    check "old links' status=Authorised is ignored: search/overview/export/map" "$EXP_DEFAULT" "$(counts "status=Authorised")"
    check "network=$NETWORK_FRN: search/overview/export/map" "$EXP_NETWORK" "$(counts "network=$NETWORK_FRN")"
    check "overview placed = map (network=$NETWORK_FRN)" "$(json "$TMP/m.json" "len(d['features'])")" \
        "$(json "$TMP/o.json" "d['placement']['placed']")"
    check "filters' network member count ($NETWORK_FRN)" "$EXP_NETWORK_MEMBERS" \
        "$(fetch "/api/filters" "$TMP/fo.json" >/dev/null; json "$TMP/fo.json" "next(n['members'] for n in d['network'] if n['frn'] == '$NETWORK_FRN')")"
    # Best prospects: the overview's count, the call-list export and the
    # database agree; old links' prospects=headcount mean the same rule.
    check "best prospects: overview = call-list export = old-link export = database" \
        "$EXP_PROSPECTS $EXP_PROSPECTS $EXP_PROSPECTS $EXP_PROSPECTS" \
        "$(fetch "/api/overview" "$TMP/bp.json" >/dev/null; json "$TMP/bp.json" "d['best_prospects']['count']") $(fetch "/api/export.csv?prospects=true" "$TMP/bp.csv" >/dev/null; python3 -c "import csv; print(len(list(csv.reader(open('$TMP/bp.csv')))) - 1)") $(fetch "/api/export.csv?prospects=headcount" "$TMP/bp2.csv" >/dev/null; python3 -c "import csv; print(len(list(csv.reader(open('$TMP/bp2.csv')))) - 1)") $(q "SELECT COUNT(*) FROM firm f
            WHERE f.type IN ('Directly authorised', 'Appointed Representative') AND f.is_network = 0 AND f.advice_focus = 'pure'
              AND EXISTS (SELECT 1 FROM firm_contact c WHERE c.frn = f.frn AND TRIM(COALESCE(c.phone, '')) <> '')")"
    check "best prospects by type: DA, AR (overview counts; DA-only and AR-only lists)" \
        "$EXP_PROSPECTS_DA $EXP_PROSPECTS_AR $EXP_PROSPECTS_DA $EXP_PROSPECTS_AR" \
        "$(json "$TMP/bp.json" "d['best_prospects']['by_type']['da'], d['best_prospects']['by_type']['ar']" | tr -d "(),") $(fetch "/api/prospects?prospect_type=da" "$TMP/pda.json" >/dev/null; json "$TMP/pda.json" "d['count']") $(fetch "/api/prospects?prospect_type=ar" "$TMP/par.json" >/dev/null; json "$TMP/par.json" "d['count']")"
    check "best prospects: only ARs and DAs in the call list; every AR row names its network, no DA row does" "0 yes" \
        "$(python3 -c "import csv; print(sum(1 for r in csv.DictReader(open('$TMP/bp.csv')) if r['type'] not in ('Directly authorised', 'Appointed Representative')))") $(json "$TMP/par.json" "'yes' if all(r['type'] == 'AR' and r['network'] for r in d['top']) and all(r['type'] == 'DA' and not r['network'] for r in json.load(open('$TMP/pda.json'))['top']) else 'no'")"
    check "best prospects: 3 rules, no size rule while there are no adviser counts" \
        "Appointed representative or directly authorised (not a network)|Pure advice: no accountancy, legal or software services|Has a phone number" \
        "$(json "$TMP/bp.json" "'|'.join(d['best_prospects']['rules'])")"
    # Paging (/api/prospects, 20 a page): every page in turn joins up to the
    # call-list export's firms, each once; the last page ends at the total.
    check "best prospects pages: count, pages, walked, unique, last page, = export" \
        "$EXP_PROSPECTS $(( (EXP_PROSPECTS + 19) / 20 )) $EXP_PROSPECTS $EXP_PROSPECTS $(( EXP_PROSPECTS - 20 * ((EXP_PROSPECTS + 19) / 20 - 1) )) same" \
        "$(fetch "/api/prospects" "$TMP/p1.json" >/dev/null
           pages=$(json "$TMP/p1.json" "d['page_count']")
           : > "$TMP/pw.txt"
           for p in $(seq 1 "$pages"); do
               fetch "/api/prospects?page=$p" "$TMP/pp.json" >/dev/null
               json "$TMP/pp.json" "'\n'.join(t['frn'] for t in d['top'])" >> "$TMP/pw.txt"
           done
           python3 -c "
import csv, json
walked = [l for l in open('$TMP/pw.txt').read().split('\n') if l]
last = json.load(open('$TMP/pp.json'))
exported = [r[0] for r in list(csv.reader(open('$TMP/bp.csv')))[1:]]
print(json.load(open('$TMP/p1.json'))['count'], $pages, len(walked), len(set(walked)), len(last['top']),
      'same' if sorted(walked) == sorted(exported) else 'differs')")"
    check "best prospects pages 1 and 2 don't overlap; page 1 = the overview's list" "0 yes" \
        "$(fetch "/api/prospects?page=2" "$TMP/p2.json" >/dev/null; python3 -c "
import json
a, b, o = (json.load(open(f)) for f in ('$TMP/p1.json', '$TMP/p2.json', '$TMP/bp.json'))
fa = [t['frn'] for t in a['top']]; fb = [t['frn'] for t in b['top']]
print(len(set(fa) & set(fb)), 'yes' if fa == [t['frn'] for t in o['best_prospects']['top']] else 'no')")"
    check "best prospects: top 20 listed, each with a phone" "20 0" \
        "$(json "$TMP/bp.json" "len(d['best_prospects']['top'])") $(json "$TMP/bp.json" "sum(1 for p in d['best_prospects']['top'] if not p['phone'])")"
    check "advisers unavailable on the real database: no firm size block yet" "0 {'available': False, 'known': 0}" \
        "$(fetch "/api/meta" "$TMP/meta.json" >/dev/null; json "$TMP/meta.json" "d['firms_with_advisers_counted']") $(json "$TMP/bp.json" "d['firm_size']")"
    # The seed's headcount and year founded stay in the database for
    # reference, but no API response carries them.
    check "seed headcount and year founded still stored for $SEED_EXTRA_FRN" "yes" \
        "$(q "SELECT CASE WHEN employee_count_estimate IS NOT NULL AND year_founded IS NOT NULL THEN 'yes' ELSE 'no' END
              FROM seed_extra WHERE frn = '$SEED_EXTRA_FRN'")"
    for u in "/api/firms/$SEED_EXTRA_FRN" "/api/firms/$NETWORK_FRN" "/api/search?page_size=200" \
        "/api/search?q=financial" "/api/map" "/api/overview" "/api/overview?network=$NETWORK_FRN" \
        "/api/overview?prospects=true" "/api/filters" "/api/areas" "/api/meta" "/api/movements" \
        "/api/movements/summary" "/api/export.csv"; do
        fetch "$u" "$TMP/no_hc.out" >/dev/null
        # JSON keys and column names only: firm and place names such as
        # "Stafford Financial Management" may contain the words.
        check "no headcount or year founded in $u" "0" \
            "$(grep -oiE '"(headcount|year_founded|founded|staff|[a-z_]*_staff|staff_[a-z_]*)" *:|employee_count|year_founded' "$TMP/no_hc.out" | wc -l | tr -d ' ')"
        check "no other_services in $u" "0" \
            "$(grep -oiE '"other_services" *:|other_services' "$TMP/no_hc.out" | wc -l | tr -d ' ')"
    done
    check "old links: focus=mixed and focus=other are ignored (the filter is business now)" "$EXP_ALL_FIRMS $EXP_ALL_FIRMS $EXP_ALL_FIRMS" \
        "$(for u in "/api/search?focus=mixed" "/api/search?focus=other" "/api/overview?focus=pure"; do fetch "$u" "$TMP/s.json" >/dev/null; json "$TMP/s.json" "d['total']"; done | paste -sd' ' -)"
    # The Business filter: live counts = search totals = database.
    check "business filter: counts = search totals = database (pure, mixed)" \
        "$EXP_PURE $EXP_NON_PURE $EXP_PURE $EXP_NON_PURE $EXP_PURE $EXP_NON_PURE" \
        "$(fetch "/api/filters" "$TMP/fb.json" >/dev/null; json "$TMP/fb.json" "d['counts']['business']['pure'], d['counts']['business']['mixed']" | tr -d '(),') $(for b in pure mixed; do fetch "/api/search?business=$b" "$TMP/s.json" >/dev/null; json "$TMP/s.json" "d['total']"; done | paste -sd' ' -) $EXP_PURE $EXP_NON_PURE"
    check "business filter options" "pure:Pure advice|mixed:Advice + other services" \
        "$(json "$TMP/fb.json" "'|'.join(o['value'] + ':' + o['label'] for o in d['business'])")"
    check "search hits and firm page carry advice_focus and advice_label" "yes yes" \
        "$(json "$TMP/s.json" "'yes' if all(r['advice_focus'] == 'mixed' and r['advice_label'].startswith('Advice + ') for r in d['results']) else 'no'") $(fetch "/api/firms/$SEED_EXTRA_FRN" "$TMP/f.json" >/dev/null; json "$TMP/f.json" "'yes' if d['advice_focus'] in ('pure', 'mixed') and d['advice_label'] else 'no'")"
    check "Other service kept in the database (firms listing it)" "$EXP_OTHER_FIRMS" \
        "$(q "SELECT COUNT(DISTINCT frn) FROM firm_service WHERE service = 'OTHER'")"
    check "Other service hidden: not a Service option, not counted" "no no" \
        "$(json "$TMP/fb.json" "'yes' if 'OTHER' in d['service'] else 'no', 'yes' if 'OTHER' in d['counts']['service'] else 'no'" | tr -d "(),'")"
    check "old links' service=OTHER is ignored: search/overview/export/map" "$EXP_DEFAULT" \
        "$(counts "service=OTHER")"
    check "export business column = the label" "$EXP_NON_PURE 0" \
        "$(fetch "/api/export.csv?business=mixed" "$TMP/b.csv" >/dev/null; python3 -c "
import csv; rows = list(csv.DictReader(open('$TMP/b.csv'))); print(len(rows), sum(1 for r in rows if not r['business'].startswith('Advice + ')))")"
    check "old links: headcount=11-50 is ignored, measure=headcount too" "$EXP_ALL_FIRMS $EXP_ALL_FIRMS" \
        "$(fetch "/api/search?headcount=11-50" "$TMP/s.json" >/dev/null; json "$TMP/s.json" "d['total']") $(fetch "/api/overview?measure=headcount" "$TMP/o.json" >/dev/null; json "$TMP/o.json" "d['total']")"
    check "the scope toggle is gone (include_out_of_scope is an unknown filter)" "400" \
        "$(fetch "/api/search?include_out_of_scope=true" "$TMP/s.json")"
    check "/api/movements: off on the real database, with a reason" "False no people data yet" \
        "$(fetch "/api/movements" "$TMP/mv.json" >/dev/null; json "$TMP/mv.json" "d['enabled'], d['reason']" | tr -d "(),'")"
    check "/api/movements/summary: off on the real database, with a reason" "False no people data yet" \
        "$(fetch "/api/movements/summary" "$TMP/mv.json" >/dev/null; json "$TMP/mv.json" "d['enabled'], d['reason']" | tr -d "(),'")"

    # Overview charts: market structure (firms by type) and firms by region
    # each add up to the filtered firm count, i.e. /api/search's total.
    charts_add_up() {
        fetch "/api/search?$1" "$TMP/s.json" >/dev/null
        fetch "/api/overview?$1" "$TMP/o.json" >/dev/null
        local n
        n=$(json "$TMP/s.json" "d['total']")
        check "overview market structure total = filtered firms (${1:-default})" "$n" \
            "$(json "$TMP/o.json" "sum(t['count'] for t in d['by_type'])")"
        check "overview firms by region total = filtered firms (${1:-default})" "$n" \
            "$(json "$TMP/o.json" "sum(r['count'] for r in d['by_region'])")"
    }
    charts_add_up ""
    charts_add_up "network=$NETWORK_FRN"
    charts_add_up "region=Northern%20Ireland&type=Appointed%20Representative"

    # /api/areas: region and district totals equal the map's point count.
    areas_vs_map() {
        fetch "/api/map?$1" "$TMP/m.json" >/dev/null
        fetch "/api/areas?$1" "$TMP/a.json" >/dev/null
        check "areas regions/districts = map points (${1:-default})" \
            "$(json "$TMP/m.json" "len(d['features'])") $(json "$TMP/m.json" "len(d['features'])")" \
            "$(json "$TMP/a.json" "sum(r['count'] for r in d['regions'])") $(json "$TMP/a.json" "sum(r['count'] for r in d['districts'])")"
    }
    areas_vs_map ""
    areas_vs_map "network=$NETWORK_FRN"
    areas_vs_map "region=Scotland"
    check "areas districts (default filters) = placed firms in the database" \
        "$(q "SELECT COUNT(*) FROM firm WHERE has_location = 1")" \
        "$(fetch "/api/areas" "$TMP/a.json" >/dev/null; json "$TMP/a.json" "sum(r['count'] for r in d['districts'])")"
    check "areas districts (region=Scotland, all firms) = Scotland placed firms in the database" \
        "$(q "SELECT COUNT(*) FROM firm WHERE has_location = 1 AND region = 'Scotland'")" \
        "$(fetch "/api/areas?region=Scotland" "$TMP/a.json" >/dev/null; json "$TMP/a.json" "sum(r['count'] for r in d['districts'])")"

    fetch "/api/firms/$NETWORK_FRN" "$TMP/f1.json" >/dev/null
    check "/api/firms/$NETWORK_FRN members" "$EXP_NETWORK_MEMBERS" "$(json "$TMP/f1.json" "d['members']['count']")"
    fetch "/api/firms/$SELF_REF_FRN" "$TMP/f2.json" >/dev/null
    check "/api/firms/$SELF_REF_FRN network label" "$SELF_REF_LABEL" "$(json "$TMP/f2.json" "d['network']['label']")"
    check "/api/firms/000000 status" "404" "$(fetch "/api/firms/000000" "$TMP/f3.json")"
    # The firm page's District row: placed firms get one from the API.
    for frn in $(q "SELECT frn FROM firm WHERE has_location = 1 ORDER BY frn LIMIT 3") \
               $(q "SELECT frn FROM firm WHERE has_location = 1 ORDER BY frn DESC LIMIT 2"); do
        fetch "/api/firms/$frn" "$TMP/fd.json" >/dev/null
        check "/api/firms/$frn district = database" \
            "$(q "SELECT district || ' ' || district_code FROM firm WHERE frn = '$frn'")" \
            "$(json "$TMP/fd.json" "f\"{d['district']} {d['district_code']}\"")"
    done
    # Search results carry the network (the results table's Type column).
    fetch "/api/search?q=11.2%20Financial" "$TMP/s11.json" >/dev/null
    check "search \"11.2 Financial\": first hit's network" "919991 Sense Network 465124 seed_frn" \
        "$(json "$TMP/s11.json" "' '.join(str(d['results'][0][k]) for k in ['frn', 'network_name', 'network_frn', 'network_link_source'])")"
    # Every optional column has a value for 919991, from the same search hit.
    check "search 919991: region, district, phone, postcode, network" \
        "South West|South Gloucestershire|+44|BS32 4UB|Sense Network" \
        "$(json "$TMP/s11.json" "(lambda r: '|'.join([r['region'], r['district'], r['phone'][:3], r['postcode'], r['network_name']]))(d['results'][0])")"
    # Nearby (call brief): 919991's firms within 10 miles, nearest first,
    # never itself, match an independent great-circle calculation over the
    # database; its network block holds only Sense Network members.
    fetch "/api/firms/919991/nearby" "$TMP/near.json" >/dev/null
    check "nearby 919991: up to 5, nearest first, within 10 miles, not itself, = database" "ok ok ok ok same" \
        "$(python3 - "$TMP/near.json" "$DB" <<'PY'
import json, math, sqlite3, sys
d = json.load(open(sys.argv[1]))
con = sqlite3.connect(f"file:{sys.argv[2]}?mode=ro", uri=True)
lat, lon = con.execute("SELECT latitude, longitude FROM firm WHERE frn = '919991'").fetchone()
def miles(a, b, c, e):
    p1, p2 = math.radians(a), math.radians(c)
    h = math.sin(math.radians(c - a) / 2) ** 2 + math.cos(p1) * math.cos(p2) * math.sin(math.radians(e - b) / 2) ** 2
    return 2 * 6371.0088 * math.asin(math.sqrt(h)) / 1.609344
rows = [(miles(lat, lon, y, x), n or '', f) for f, n, y, x in con.execute(
    "SELECT frn, name, latitude, longitude FROM firm WHERE has_location = 1 AND frn <> '919991'")]
want = [f for m, n, f in sorted(r for r in rows if r[0] <= 10)][:5]
got = [n['frn'] for n in d['nearby']]
dist = [n['distance_miles'] for n in d['nearby']]
print('ok' if len(got) <= 5 else 'too many',
      'ok' if dist == sorted(dist) else 'unsorted',
      'ok' if all(x <= 10 for x in dist) else 'too far',
      'ok' if '919991' not in got else 'itself',
      'same' if got == want else f'differs {got} vs {want}')
PY
)"
    check "nearby 919991: network block is Sense Network, members all in it" "465124 ok" \
        "$(python3 - "$TMP/near.json" "$DB" <<'PY'
import json, sqlite3, sys
d = json.load(open(sys.argv[1]))
con = sqlite3.connect(f"file:{sys.argv[2]}?mode=ro", uri=True)
n = d['network']
members = {r[0] for r in con.execute("SELECT member_frn FROM network_member WHERE network_frn = ?", [n['frn']])}
print(n['frn'], 'ok' if all(m['frn'] in members and m['frn'] != '919991' for m in n['members']) and len(n['members']) <= 5 else 'bad')
PY
)"
    unplaced="$(q "SELECT frn FROM firm WHERE has_location = 0 ORDER BY frn LIMIT 1")"
    fetch "/api/firms/$unplaced/nearby" "$TMP/near0.json" >/dev/null
    check "nearby for a firm without a location ($unplaced): empty" "False 0 None" \
        "$(json "$TMP/near0.json" "f\"{d['has_location']} {len(d['nearby'])} {d['network']}\"")"
    # Each Columns menu option names the API field it shows (columns.ts);
    # the search hit must carry every one, with a value for 919991 (advisers
    # is null until the FCA Register has adviser counts).
    fields="$(sed -n "s/.*field: '\([a-z_]*\)'.*/\1/p" web/src/components/columns.ts | paste -sd, -)"
    check "Columns menu fields all in the search hit for 919991 (${fields})" "ok" \
        "$(json "$TMP/s11.json" "(lambda r, fs: 'ok' if len(fs) >= 5 and all(f in r and (f == 'advisers' or r[f] not in (None, '')) for f in fs) else 'missing: ' + ','.join(f for f in fs if f not in r or (f != 'advisers' and r[f] in (None, ''))))(d['results'][0], '${fields}'.split(','))")"
    # No adviser counts on the real database: the list offers no size
    # sorts (meta says 0 counted). The API still sorts by size: networks by
    # member firms first, then every other firm (no count yet) by name.
    size_order() { # $1 = DESC or ASC, $2 = offset
        q "SELECT frn FROM firm ORDER BY (CASE WHEN is_network = 1 THEN (SELECT COUNT(*) FROM current_network_member m WHERE m.network_frn = firm.frn) ELSE client_facing_count END) IS NULL, (CASE WHEN is_network = 1 THEN (SELECT COUNT(*) FROM current_network_member m WHERE m.network_frn = firm.frn) ELSE client_facing_count END) $1,
             NULLIF(TRIM(name), '') IS NULL, LOWER(TRIM(name)), frn LIMIT 50 OFFSET $2" | paste -sd, -
    }
    check "size sorts on the real database: 0 advisers counted" "0" "$(json "$TMP/meta.json" "d['firms_with_advisers_counted']")"
    for s in advisers_desc advisers_asc; do
        dir=$( [ $s = advisers_desc ] && echo DESC || echo ASC)
        for page in 1 5; do
            fetch "/api/search?sort=$s&page=$page" "$TMP/sa.json" >/dev/null
            check "sort=$s page $page: networks by member firms, then firms by name" \
                "$(size_order $dir $(( (page - 1) * 50 )))" \
                "$(json "$TMP/sa.json" "','.join(r['frn'] for r in d['results'])")"
        done
    done
    check "sort=advisers_desc page 5: firms awaiting the register, none a network" "50 0" \
        "$(json "$TMP/sa.json" "sum(r['size']['kind'] == 'firm' and r['advisers'] is None for r in d['results']), sum(r['size']['kind'] == 'network' for r in d['results'])" | tr -d '(),')"
    # A 50-row page stays small and fast, with and without a query or sort.
    for u in "/api/search" "/api/search?q=financial" \
        "/api/search?q=financial&sort=network" "/api/search?sort=-town" \
        "/api/search?q=london&page=3"; do
        sz=$(curl -s -o "$TMP/sz.json" -w '%{size_download} %{time_total}' "$B$u")
        check "search page size and time: $u (50 rows, < 30 KB, < 1 s)" "yes" \
            "$(json "$TMP/sz.json" "'yes' if len(d['results']) == min(50, d['total'] - 50 * (d['page'] - 1)) and ${sz% *} < 30000 and ${sz#* } < 1 else 'no: ${sz% *} bytes, ${sz#* } s, ' + str(len(d['results'])) + ' rows'")"
        echo "  ${sz% *} bytes  ${sz#* } s  $u"
    done
    check "search results with a network = firms linked to one (no query, all firms)" \
        "$(q "SELECT COUNT(DISTINCT member_frn) FROM network_member")" \
        "$(fetch "/api/search?page_size=200" "$TMP/sa.json" >/dev/null; for p in $(seq 1 $(json "$TMP/sa.json" "d['page_count']")); do fetch "/api/search?page_size=200&page=$p" "$TMP/sp.json" >/dev/null; json "$TMP/sp.json" "sum(1 for r in d['results'] if r['network_frn'])"; done | paste -sd+ - | bc)"
    # An AR's network carries its member count (same as the network's page).
    AR_FRN=$(q "SELECT member_frn FROM network_member WHERE network_frn = '$NETWORK_FRN' AND link_source = 'seed_frn' ORDER BY member_frn LIMIT 1")
    fetch "/api/firms/$AR_FRN" "$TMP/fa.json" >/dev/null
    check "/api/firms/$AR_FRN network member_count = network members" "$EXP_NETWORK_MEMBERS" \
        "$(json "$TMP/fa.json" "d['network']['member_count']")"
    # Facet counts: an option's count in /api/filters equals the search total
    # once that option is selected (counts reflect the other filters).
    # facet_vs_search "base query" facet: picks the facet's largest option.
    facet_vs_search() {
        local base=$1 key=$2 opt n total sep
        fetch "/api/filters?$base" "$TMP/fc.json" >/dev/null
        opt=$(json "$TMP/fc.json" "max(d['counts']['$key'].items(), key=lambda kv: kv[1])[0]")
        n=$(json "$TMP/fc.json" "d['counts']['$key']['$opt']")
        sep=${base:+&}
        fetch "/api/search?$base$sep$key=$(python3 -c "import urllib.parse, sys; print(urllib.parse.quote_plus(sys.argv[1]))" "$opt")" \
            "$TMP/fs.json" >/dev/null
        total=$(json "$TMP/fs.json" "d['total']")
        check "facet $key=$opt count = search total (${base:-no other filters})" "$n" "$total"
    }
    facet_vs_search "region=Scotland" network
    facet_vs_search "" region
    facet_vs_search "q=chester" type
    facet_vs_search "network=$NETWORK_FRN" service
    fetch "/api/filters?region=Scotland" "$TMP/fc.json" >/dev/null
    fetch "/api/search?region=Scotland" "$TMP/fs.json" >/dev/null
    check "/api/filters counts.total = search total (region=Scotland)" \
        "$(json "$TMP/fs.json" "d['total']")" "$(json "$TMP/fc.json" "d['counts']['total']")"

    # Paging: walking every page (200 a page) gives each firm exactly once.
    # walk_pages "query": prints "firms-seen unique-firms total".
    walk_pages() {
        local base=$1 sep=${1:+&} page=1 pages=1 dir="$TMP/pages"
        rm -rf "$dir" && mkdir -p "$dir"
        while [ "$page" -le "$pages" ]; do
            fetch "/api/search?$base${sep}page_size=200&page=$page" "$dir/$page.json" >/dev/null
            pages=$(json "$dir/$page.json" "max(d['page_count'], 1)")
            page=$((page + 1))
        done
        python3 - "$dir" <<'PY'
import glob, json, sys
frns, total = [], 0
for path in glob.glob(sys.argv[1] + "/*.json"):
    d = json.load(open(path))
    frns += [r["frn"] for r in d["results"]]
    total = d["total"]
print(len(frns), len(set(frns)), total)
PY
    }
    for base in "" "q=financial" "q=wealth&region=London"; do
        seen=$(walk_pages "$base")
        read -r _ _ total <<<"$seen"
        check "paging joins up (${base:-default filters}): seen unique total" "$total $total $total" "$seen"
    done

    for path in /api/filters "/api/search?q=chester"; do
        check "GET $path status" "200" "$(fetch "$path" "$TMP/x.json")"
    done
    slowest=$(sort -rn "$TMP/times" | head -1)
    check "every request under ${MAX_REQUEST_SECONDS}s ($(wc -l <"$TMP/times" | tr -d ' ') requests, slowest ${slowest%% *}s ${slowest#* })" \
        "yes" "$(awk -v a="${slowest%% *}" -v m="$MAX_REQUEST_SECONDS" 'BEGIN { print (a < m) ? "yes" : "no" }')"

    # Obsidian customers (whatever ONBOARDED_SOURCE gave this build; with no
    # list every number is 0): never in best prospects, and coverage adds up.
    fetch "/api/meta" "$TMP/meta.json" >/dev/null
    check "Obsidian list state is known" "yes" \
        "$(json "$TMP/meta.json" "'yes' if d['obsidian']['state'] in ('ok', 'stale', 'unknown', 'off') else d['obsidian']")"
    check "customers and firms signing up never in best prospects" "0 0" \
        "$(fetch "/api/search?prospects=true&obsidian=customer&page_size=1" "$TMP/s.json" >/dev/null; json "$TMP/s.json" "d['total']") $(fetch "/api/search?prospects=true&obsidian=signing_up&page_size=1" "$TMP/s.json" >/dev/null; json "$TMP/s.json" "d['total']")"
    fetch "/api/overview" "$TMP/o.json" >/dev/null
    check "overview: no repeated networks list (coverage by network stays)" "False True" \
        "$(json "$TMP/o.json" "'top_networks' in d, 'coverage_by_network' in d['obsidian']" | tr -d "(),")"
    # Notifications: the seed has no FCA Register snapshots, so only
    # account (signup_stalled) and event notifications can appear.
    fetch "/api/notifications" "$TMP/n.json" >/dev/null
    check "notifications on the seed: no snapshots, says why; only signup_stalled / event_nearby" "None yes yes" \
        "$(json "$TMP/n.json" "d['snapshots'], 'yes' if d['reason'].startswith('Notifications need two FCA Register snapshots') else 'no', 'yes' if all(i['type'] in ('signup_stalled', 'event_nearby') for i in d['items']) else 'no'" | tr -d "(),'")"
    # (With no list there are no statuses to count, only coverage of 0.)
    check "Obsidian coverage adds up: firms, by status, by region (firms, customers)" "yes" \
        "$(json "$TMP/o.json" "'yes' if (lambda ob, t: ob['firms'] == t and (sum(x['count'] for x in ob['by_status']) == t or not ob['available']) and sum(r['firms'] for r in ob['coverage_by_region']) == t and sum(r['customers'] for r in ob['coverage_by_region']) == ob['customers'])(d['obsidian'], d['total']) else 'no'")"
    LAN_IP=""
    for ifc in en0 en1 en2; do
        LAN_IP=$(ipconfig getifaddr "$ifc" 2>/dev/null) && [ -n "$LAN_IP" ] && break
    done
    if [ -z "$LAN_IP" ]; then
        fail "no LAN IP found to test (en0/en1/en2)"
    elif curl -s --max-time 3 -o /dev/null "http://$LAN_IP:$SERVE_PORT/api/filters"; then
        fail "server reachable on LAN IP $LAN_IP"
    else
        pass "server not reachable on LAN IP $LAN_IP"
    fi

    kill "$SERVER_PID" 2>/dev/null
    wait "$SERVER_PID" 2>/dev/null
    SERVER_PID=""
    check "server stopped" "free" \
        "$(lsof -nP -iTCP:"$SERVE_PORT" -sTCP:LISTEN >/dev/null 2>&1 && echo "in use" || echo free)"
fi

# ---------- 7b. map boundaries ----------
section "7b. Map boundaries and fallback places (web/public)"
BOUNDS=web/public/boundaries
# geo FILE EXPR: evaluate EXPR over the parsed GeoJSON (d) and its features (fs).
geo() {
    python3 - "$1" "$2" <<'PY'
import json, sys
try:
    d = json.load(open(sys.argv[1]))
except (OSError, ValueError) as e:
    print(f"unreadable: {type(e).__name__}")
    sys.exit()
fs = d.get("features") if isinstance(d, dict) else None
if not (isinstance(d, dict) and d.get("type") == "FeatureCollection" and isinstance(fs, list)):
    print("not a FeatureCollection")
    sys.exit()
print(eval(sys.argv[2]))
PY
}
# Every feature: a (Multi)Polygon or Point with coordinates, and non-empty code and name.
VALID='sum(1 for f in fs if not (f.get("type") == "Feature" and (f.get("geometry") or {}).get("type") in KINDS and (f["geometry"].get("coordinates")) and (f.get("properties") or {}).get("code") and f["properties"].get("name")))'
valid() { geo "$1" "$(echo "$VALID" | sed "s/KINDS/$2/")"; }
kb() { [ -f "$1" ] && echo $(( $(wc -c <"$1") / 1024 )) || echo missing; }
if [ ! -f "$BOUNDS/regions.geojson" ] || [ ! -f "$BOUNDS/districts.geojson" ]; then
    fail "boundary files present (run: make boundaries)"
else
    pass "boundary files present"
    POLY="('Polygon', 'MultiPolygon')"
    check "regions.geojson: invalid features" "0" "$(valid "$BOUNDS/regions.geojson" "$POLY")"
    check "regions.geojson: features" "12" "$(geo "$BOUNDS/regions.geojson" 'len(fs)')"
    check "regions.geojson: 9 English regions + Scotland, Wales, Northern Ireland" \
        "East Midlands|East of England|London|North East|North West|Northern Ireland|Scotland|South East|South West|Wales|West Midlands|Yorkshire and The Humber" \
        "$(geo "$BOUNDS/regions.geojson" '"|".join(sorted(f["properties"]["name"] for f in fs))')"
    check "regions.geojson size < 300 KB" "yes" "$(k=$(kb "$BOUNDS/regions.geojson"); [ "$k" -lt 300 ] && echo yes || echo "no ($k KB)")"
    check "districts.geojson: invalid features" "0" "$(valid "$BOUNDS/districts.geojson" "$POLY")"
    check "districts.geojson: 350-375 features, codes unique" "yes" \
        "$(geo "$BOUNDS/districts.geojson" '"yes" if 350 <= len(fs) <= 375 and len({f["properties"]["code"] for f in fs}) == len(fs) else f"no ({len(fs)})"')"
    check "districts.geojson size < 2 MB" "yes" "$(k=$(kb "$BOUNDS/districts.geojson"); [ "$k" -lt 2048 ] && echo yes || echo "no ($k KB)")"
    for f in regions districts; do
        check "$f-labels.geojson: one valid point per area" "0 $(geo "$BOUNDS/$f.geojson" 'len(fs)')" \
            "$(valid "$BOUNDS/$f-labels.geojson" "('Point',)") $(geo "$BOUNDS/$f-labels.geojson" 'len(fs)')"
    done
    # Hover counts look areas up by region name and district code: they must
    # match the database exactly.
    q "SELECT DISTINCT region FROM firm WHERE region IS NOT NULL" >"$TMP/db_regions"
    q "SELECT DISTINCT district_code FROM firm WHERE district_code IS NOT NULL" >"$TMP/db_districts"
    check "region names: boundary file = database (exact)" "same" \
        "$(geo "$BOUNDS/regions.geojson" '(lambda a, b: "same" if a == b else "file only: " + ", ".join(sorted(a - b)) + "; db only: " + ", ".join(sorted(b - a)))({f["properties"]["name"] for f in fs}, {l.strip() for l in open("'"$TMP/db_regions"'") if l.strip()})')"
    check "database district codes missing from districts.geojson" "0" \
        "$(geo "$BOUNDS/districts.geojson" 'len({l.strip() for l in open("'"$TMP/db_districts"'") if l.strip()} - {f["properties"]["code"] for f in fs})')"
fi

# Fallback place names (Natural Earth), used when the CARTO base map fails.
PLACES=web/public/places/places.geojson
if [ ! -f "$PLACES" ]; then
    fail "places.geojson present (run: make boundaries)"
else
    pass "places.geojson present"
    check "places.geojson: invalid features (Point, name, kind city/town, pop)" "0" \
        "$(geo "$PLACES" 'sum(1 for f in fs if not (f.get("type") == "Feature" and (f.get("geometry") or {}).get("type") == "Point" and len(f["geometry"].get("coordinates") or []) == 2 and (f.get("properties") or {}).get("name") and f["properties"].get("kind") in ("city", "town") and isinstance(f["properties"].get("pop"), int)))')"
    check "places.geojson: all inside the UK and Ireland box" "0" \
        "$(geo "$PLACES" 'sum(1 for f in fs if not (-11 < f["geometry"]["coordinates"][0] < 2.5 and 49.5 < f["geometry"]["coordinates"][1] < 61.5))')"
    check "places.geojson: cities and towns" "yes" \
        "$(geo "$PLACES" '(lambda c, t: "yes" if c >= 20 and t >= 10 else f"no ({c} cities, {t} towns)")(sum(f["properties"]["kind"] == "city" for f in fs), sum(f["properties"]["kind"] == "town" for f in fs))')"
    check "places.geojson: has London, Birmingham, Manchester, Glasgow, Edinburgh, Cardiff, Belfast (as cities)" "none missing" \
        "$(geo "$PLACES" '(lambda m: "missing: " + ", ".join(m) if m else "none missing")([n for n in ["London", "Birmingham", "Manchester", "Glasgow", "Edinburgh", "Cardiff", "Belfast"] if not any(f["properties"]["name"] == n and f["properties"]["kind"] == "city" for f in fs)])')"
    check "places.geojson size < 100 KB" "yes" "$(k=$(kb "$PLACES"); [ "$k" -lt 100 ] && echo yes || echo "no ($k KB)")"
fi

# ---------- 8. git ----------
section "8. git"
check "git status: data/, .env or .sqlite files" "0" \
    "$(git status --porcelain --untracked-files=all | grep -Ec '(^.. data/|\.env$|\.sqlite)')"
check "tracked data/, .env or .sqlite files" "0" \
    "$(git ls-files | grep -Ec '(^data/|(^|/)\.env$|\.sqlite)')"

printf '\nTOTAL: %d passed, %d failed\n' "$PASSES" "$FAILS"
[ "$FAILS" -eq 0 ]
