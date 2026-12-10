#!/usr/bin/env bash
# Verify the demo database: `make check-demo`.
#
# Rebuilds data/demo.sqlite from tests/fixtures/demo (invented firms and
# people; no network calls), checks its contents, then serves it briefly on
# 127.0.0.1:$PORT to check the movement endpoints. Prints PASS/FAIL per
# check and a total; exits 1 if anything failed.

set -u
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"

# ===================== expected values =====================
DB=data/demo.sqlite
PORT=3918
EXP_FIRMS=42
EXP_NETWORKS=2
# About 201 people (201 plus the one with the 116-day gap).
EXP_PEOPLE_MIN=195
EXP_PEOPLE_MAX=210
EXP_SNAPSHOTS=2
# moved / joined / left: 15 / 5+1 / 5+1, the +1s being one adviser who left
# a firm and joined another 116 days later.
EXP_MOVEMENTS="moved|15
joined|6
left|6"
GAP_FROM=DEMO-F010
GAP_TO=DEMO-F020
STAFF_FIRM=DEMO-F007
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
check() {
    if [ "$2" == "$3" ]; then
        pass "$1 = $(echo "$3" | tr '\n' ' ' | sed 's/ $//')"
    else
        fail "$1: expected [$(echo "$2" | tr '\n' ' ' | sed 's/ $//')] got [$(echo "$3" | tr '\n' ' ' | sed 's/ $//')]"
    fi
}
q() { sqlite3 "$DB" "$1"; }
json() { python3 -c "import json,sys; d=json.load(open(sys.argv[1])); print($2)" "$1"; }

section "1. Build"
if cargo build -q 2>"$TMP/cargo.out" && "$BIN" build --demo --out "$DB" >"$TMP/build.out" 2>&1; then
    pass "fca-map build --demo"
else
    fail "fca-map build --demo"
    tail -20 "$TMP/cargo.out" "$TMP/build.out" | sed 's/^/      /'
    printf '\nTOTAL: %d passed, %d failed\n' "$PASSES" "$FAILS"
    exit 1
fi
check "flagged as demo (build_stat.is_demo)" "1" "$(q "SELECT value FROM build_stat WHERE key = 'is_demo'")"

section "2. Contents"
check "firms" "$EXP_FIRMS" "$(q "SELECT COUNT(*) FROM firm")"
check "networks" "$EXP_NETWORKS" "$(q "SELECT COUNT(*) FROM firm WHERE is_network = 1")"
people=$(q "SELECT COUNT(*) FROM person")
check "people (about 201)" "yes" \
    "$([ "$people" -ge $EXP_PEOPLE_MIN ] && [ "$people" -le $EXP_PEOPLE_MAX ] && echo yes || echo "no ($people)")"
echo "      ($people people)"
check "snapshots" "$EXP_SNAPSHOTS" "$(q "SELECT COUNT(*) FROM snapshot")"
check "no demo ID is numeric (firms, networks, links, roles, movements)" "0" \
    "$(q "SELECT COUNT(*) FROM (
            SELECT frn AS id FROM firm UNION ALL SELECT network_frn FROM network_member
            UNION ALL SELECT member_frn FROM network_member UNION ALL SELECT frn FROM person_role
            UNION ALL SELECT frn FROM role_snapshot UNION ALL SELECT from_frn FROM movement
            UNION ALL SELECT to_frn FROM movement UNION ALL SELECT irn FROM person)
          WHERE id IS NOT NULL AND (id NOT GLOB '*[^0-9]*' OR id NOT LIKE 'DEMO%')")"
if [ -f data/market.sqlite ]; then
    check "no demo firm ID or IRN in the real database" "0" \
        "$(sqlite3 "$DB" "ATTACH 'data/market.sqlite' AS r;
            SELECT (SELECT COUNT(*) FROM firm d JOIN r.firm x ON x.frn = d.frn)
                 + (SELECT COUNT(*) FROM person d JOIN r.person x ON x.irn = d.irn)")"
fi

section "3. Movements"
check "movements by type" "$EXP_MOVEMENTS" \
    "$(q "SELECT type, COUNT(*) FROM movement GROUP BY 1
          ORDER BY CASE type WHEN 'moved' THEN 0 WHEN 'joined' THEN 1 ELSE 2 END")"
check "left and joined 100+ days apart: left + joined, not moved ($GAP_FROM -> $GAP_TO)" \
    "joined||$GAP_TO|2026-11-03
left|$GAP_FROM||2026-07-10" \
    "$(q "SELECT m.type, COALESCE(m.from_frn, ''), COALESCE(m.to_frn, ''), m.effective_date
          FROM movement m
          WHERE m.irn IN (SELECT irn FROM person_role WHERE frn = '$GAP_FROM' AND effective_to IS NOT NULL
                          INTERSECT SELECT irn FROM person_role WHERE frn = '$GAP_TO')
            AND (m.from_frn = '$GAP_FROM' OR m.to_frn = '$GAP_TO')
          ORDER BY m.type")"
check "the gap is over 100 days" "116" \
    "$(q "SELECT CAST(julianday('2026-11-03') - julianday('2026-07-10') AS INTEGER)")"

section "4. Advisers"
check "90-staff firm ($STAFF_FIRM): staff (seed, kept for reference), client-facing count, source" \
    "90|1|counted_from_roles" \
    "$(q "SELECT e.employee_count_estimate, f.client_facing_count, f.client_facing_source
          FROM firm f JOIN seed_extra e ON e.frn = f.frn WHERE f.frn = '$STAFF_FIRM'")"
check "no other_services column in the demo firm table" "0" \
    "$(q "SELECT COUNT(*) FROM pragma_table_info('firm') WHERE name = 'other_services'")"

section "5. Serve on 127.0.0.1:$PORT"
if lsof -nP -iTCP:"$PORT" -sTCP:LISTEN >/dev/null 2>&1; then
    fail "port $PORT is already in use"
else
    MOVEMENT_ENABLED=false "$BIN" serve --db "$DB" --port "$PORT" --web /nonexistent >"$TMP/serve.out" 2>&1 &
    SERVER_PID=$!
    B="http://127.0.0.1:$PORT"
    for _ in $(seq 1 50); do
        curl -s "$B/api/health" >/dev/null 2>&1 && break
        sleep 0.1
    done
    curl -s -o "$TMP/m.json" "$B/api/movements?page_size=200"
    curl -s -o "$TMP/s.json" "$B/api/movements/summary"
    check "/api/movements enabled (demo, even with MOVEMENT_ENABLED=false)" "True None" \
        "$(json "$TMP/m.json" "d['enabled'], d['reason']" | tr -d "(),'")"
    check "/api/movements total" "27" "$(json "$TMP/m.json" "d['total']")"
    check "/api/movements/summary enabled, by type" "True 15 6 6" \
        "$(json "$TMP/s.json" "d['enabled'], d['by_type']['moved'], d['by_type']['joined'], d['by_type']['left']" | tr -d "(),")"
    check "/api/meta is_demo" "True" \
        "$(curl -s -o "$TMP/meta.json" "$B/api/meta"; json "$TMP/meta.json" "d['is_demo']")"
    check "/api/firms/$STAFF_FIRM advisers (no other lines of business)" "1 False" \
        "$(curl -s -o "$TMP/f.json" "$B/api/firms/$STAFF_FIRM"; json "$TMP/f.json" "d['advisers']['count'], 'other_services' in d" | tr -d "(),'")"

    # Sorting by advisers: most first (or fewest), no count last, ties by
    # name; pages join up; the export follows the sort.
    check "sort=advisers_desc: first firm is the largest" \
        "$(q "SELECT frn FROM firm WHERE (CASE WHEN is_network = 1 THEN (SELECT COUNT(*) FROM current_network_member m WHERE m.network_frn = firm.frn) ELSE client_facing_count END) IS NOT NULL ORDER BY (CASE WHEN is_network = 1 THEN (SELECT COUNT(*) FROM current_network_member m WHERE m.network_frn = firm.frn) ELSE client_facing_count END) DESC, LOWER(TRIM(name)), frn LIMIT 1")" \
        "$(curl -s -o "$TMP/sd.json" "$B/api/search?sort=advisers_desc&page_size=200"; json "$TMP/sd.json" "d['results'][0]['frn']")"
    for sort in advisers_desc advisers_asc; do
        curl -s -o "$TMP/so.json" "$B/api/search?sort=$sort&page_size=200"
        check "sort=$sort: order = database by size (networks by member firms, firms by advisers; none last, ties by name)" \
            "$(q "SELECT frn FROM firm ORDER BY (CASE WHEN is_network = 1 THEN (SELECT COUNT(*) FROM current_network_member m WHERE m.network_frn = firm.frn) ELSE client_facing_count END) IS NULL, (CASE WHEN is_network = 1 THEN (SELECT COUNT(*) FROM current_network_member m WHERE m.network_frn = firm.frn) ELSE client_facing_count END) $( [ $sort = advisers_desc ] && echo DESC || echo ASC), LOWER(TRIM(name)), frn" | paste -sd, -)" \
            "$(json "$TMP/so.json" "','.join(r['frn'] for r in d['results'])")"
        check "sort=$sort: firms without a count are last" "$(q "SELECT COUNT(*) FROM firm WHERE (CASE WHEN is_network = 1 THEN (SELECT COUNT(*) FROM current_network_member m WHERE m.network_frn = firm.frn) ELSE client_facing_count END) IS NULL")" \
            "$(json "$TMP/so.json" "len(d['results']) - next((i for i, r in enumerate(d['results']) if r['size']['kind'] == 'firm' and r['advisers'] is None), len(d['results']))")"
        walked=""
        for page in 1 2 3 4 5; do
            curl -s -o "$TMP/sp.json" "$B/api/search?sort=$sort&page=$page&page_size=10"
            walked="$walked$(json "$TMP/sp.json" "''.join(r['frn'] + ',' for r in d['results'])")"
        done
        check "sort=$sort: pages of 10 join up (no duplicates or gaps)" \
            "$(json "$TMP/so.json" "','.join(r['frn'] for r in d['results'])")" "${walked%,}"
        check "sort=$sort: the CSV export follows the sort" \
            "$(json "$TMP/so.json" "','.join(r['frn'] for r in d['results'])")" \
            "$(curl -s "$B/api/export.csv?sort=$sort" | python3 -c "import csv,sys; print(','.join(r[0] for r in list(csv.reader(sys.stdin))[1:]))")"
    done
    kill "$SERVER_PID" 2>/dev/null
    wait "$SERVER_PID" 2>/dev/null
    SERVER_PID=""
fi

printf '\nTOTAL: %d passed, %d failed\n' "$PASSES" "$FAILS"
[ "$FAILS" -eq 0 ]
