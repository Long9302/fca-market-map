#!/usr/bin/env bash
# Download the ONS boundaries the map draws, once, and simplify them into
# small GeoJSON files in web/public/boundaries/:
#   regions.geojson          ITL1 regions (UK), properties {code, name}
#   regions-labels.geojson   one label point per region
#   districts.geojson        Local Authority Districts (UK), {code, name}
#   districts-labels.geojson one label point per district
# Region names are mapped to the names postcodes.io gives (as stored in
# firm.region); district codes match firm.district_code.
#
# Source: ONS Open Geography Portal, generalised (20 m) clipped boundaries.
# Licence: Open Government Licence v3.0. Attribution:
#   Contains National Statistics data © Crown copyright and database right
#   Contains OS data © Crown copyright and database right
#
# Usage: scripts/fetch_boundaries.sh [--force]   (re-downloads with --force)
set -euo pipefail
cd "$(dirname "$0")/.."

OUT=web/public/boundaries
BASE="https://services1.arcgis.com/ESMARspQHYMw9BZ9/arcgis/rest/services"
REGIONS_SVC="ITL1_JAN_2025_UK_BGC"
DISTRICTS_SVC="Local_Authority_Districts_DEC_2025_Boundaries_UK_BGC"
MAPSHAPER="mapshaper@0.8.21"
query() { echo "$BASE/$1/FeatureServer/0/query?where=1%3D1&outFields=$2&outSR=4326&f=geojson"; }
REGIONS_URL=$(query "$REGIONS_SVC" "ITL125CD,ITL125NM")
DISTRICTS_URL=$(query "$DISTRICTS_SVC" "LAD25CD,LAD25NM")

echo "Sources (ONS Open Geography Portal):"
echo "  ITL1 regions, January 2025, UK, BGC:"
echo "    $REGIONS_URL"
echo "  Local Authority Districts, December 2025, UK, BGC:"
echo "    $DISTRICTS_URL"
echo "Licence: Open Government Licence v3.0"
echo "  https://www.nationalarchives.gov.uk/doc/open-government-licence/version/3/"
echo "Attribution:"
echo "  Contains National Statistics data © Crown copyright and database right"
echo "  Contains OS data © Crown copyright and database right"
echo

files=(regions districts regions-labels districts-labels)
if [[ "${1:-}" != "--force" ]]; then
    missing=0
    for f in "${files[@]}"; do [[ -s "$OUT/$f.geojson" ]] || missing=1; done
    if [[ $missing == 0 ]]; then
        echo "Already downloaded ($OUT); use --force to fetch again."
        exit 0
    fi
fi

# Downloads go in their own empty directory.
RAW=$(mktemp -d)
trap 'rm -rf "$RAW"' EXIT
fetch() {
    echo "Downloading $1…"
    curl -fsS --retry 3 --max-time 300 -o "$RAW/$1.geojson" "$2"
    # The query must return every feature in one response.
    python3 - "$RAW/$1.geojson" "$3" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
n = len(d.get("features", []))
if d.get("properties", {}).get("exceededTransferLimit") or d.get("exceededTransferLimit"):
    sys.exit(f"{sys.argv[1]}: response truncated ({n} features)")
if n != int(sys.argv[2]):
    sys.exit(f"{sys.argv[1]}: expected {sys.argv[2]} features, got {n}")
print(f"  {n} features")
PY
}
fetch regions "$REGIONS_URL" 12
fetch districts "$DISTRICTS_URL" 361

# postcodes.io region names (England's regions without "(England)"; "East of
# England" for ITL1 "East (England)").
REGION_NAMES='{"TLC":"North East","TLD":"North West","TLE":"Yorkshire and The Humber","TLF":"East Midlands","TLG":"West Midlands","TLH":"East of England","TLI":"London","TLJ":"South East","TLK":"South West","TLL":"Wales","TLM":"Scotland","TLN":"Northern Ireland"}'

ms() { npx --yes --package="$MAPSHAPER" -- mapshaper "$@"; }
mkdir -p "$OUT"
echo "Simplifying…"
ms -i "$RAW/regions.geojson" \
    -each "code = ITL125CD, name = ($REGION_NAMES)[ITL125CD] || ITL125NM" \
    -filter-fields code,name \
    -simplify 3% keep-shapes \
    -o "$OUT/regions.geojson" precision=0.0001 format=geojson
ms -i "$OUT/regions.geojson" -points inner -o "$OUT/regions-labels.geojson" precision=0.0001 format=geojson
ms -i "$RAW/districts.geojson" \
    -each "code = LAD25CD, name = LAD25NM" \
    -filter-fields code,name \
    -simplify 12% keep-shapes \
    -o "$OUT/districts.geojson" precision=0.0001 format=geojson
ms -i "$OUT/districts.geojson" -points inner -o "$OUT/districts-labels.geojson" precision=0.0001 format=geojson

echo
for f in "${files[@]}"; do
    printf '  %-26s %6s KB\n' "$f.geojson" "$(( $(wc -c <"$OUT/$f.geojson") / 1024 ))"
done
regions_kb=$(( $(wc -c <"$OUT/regions.geojson") / 1024 ))
districts_kb=$(( $(wc -c <"$OUT/districts.geojson") / 1024 ))
(( regions_kb < 300 )) || { echo "regions.geojson is over 300 KB" >&2; exit 1; }
(( districts_kb < 2048 )) || { echo "districts.geojson is over 2 MB" >&2; exit 1; }
echo "Saved to $OUT"
