#!/usr/bin/env bash
# Download, once, a small file of UK cities and towns for the map's offline
# fallback (used when the CARTO base map, which has its own place labels,
# fails to load): web/public/places/places.geojson.
#
# Each feature is a Point with properties
#   name  place name
#   kind  "city" (population 200,000+ or a capital) or "town"
#   pop   Natural Earth's pop_max
# sorted by population, largest first (the map gives larger places priority).
#
# Source: Natural Earth 1:10m Populated Places (simple), v5.
# Licence: public domain (https://www.naturalearthdata.com/about/terms-of-use/).
#
# Usage: scripts/fetch_places.sh [--force]   (re-downloads with --force)
set -euo pipefail
cd "$(dirname "$0")/.."

OUT=web/public/places/places.geojson
URL="https://raw.githubusercontent.com/nvkelso/natural-earth-vector/v5.1.2/geojson/ne_10m_populated_places_simple.geojson"

echo "Source: Natural Earth 1:10m Populated Places (simple), v5.1.2"
echo "  $URL"
echo "Licence: public domain (Natural Earth terms of use)"
echo "  https://www.naturalearthdata.com/about/terms-of-use/"
echo

if [[ "${1:-}" != "--force" && -s "$OUT" ]]; then
    echo "Already downloaded ($OUT); use --force to fetch again."
    exit 0
fi

# The download goes in its own empty directory.
RAW=$(mktemp -d)
trap 'rm -rf "$RAW"' EXIT
echo "Downloading…"
curl -fsS --retry 3 --max-time 300 -o "$RAW/places.geojson" "$URL"

mkdir -p "$(dirname "$OUT")"
python3 -I - "$RAW/places.geojson" "$OUT" <<'PY'
import json, sys

CITY_POP = 200_000
src, out = sys.argv[1], sys.argv[2]
features = []
for f in json.load(open(src))["features"]:
    p = f["properties"]
    if p.get("adm0_a3") != "GBR" or not p.get("name"):
        continue
    pop = int(p.get("pop_max") or 0)
    capital = "capital" in (p.get("featurecla") or "").lower()
    features.append({
        "type": "Feature",
        "geometry": {
            "type": "Point",
            "coordinates": [round(p["longitude"], 4), round(p["latitude"], 4)],
        },
        "properties": {
            "name": p["name"],
            "kind": "city" if pop >= CITY_POP or capital else "town",
            "pop": pop,
        },
    })
features.sort(key=lambda f: (-f["properties"]["pop"], f["properties"]["name"]))
with open(out, "w") as fh:
    json.dump({"type": "FeatureCollection", "features": features}, fh, separators=(",", ":"))
cities = sum(1 for f in features if f["properties"]["kind"] == "city")
print(f"  {len(features)} UK places ({cities} cities, {len(features) - cities} towns)")
PY
echo "  $(( $(wc -c <"$OUT") / 1024 )) KB"
echo "Saved to $OUT"
