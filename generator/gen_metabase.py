#!/usr/bin/env python3
"""Generate the mock Metabase "Onboarded firms by FRN" list (made-up test data).

    python3 generator/gen_metabase.py [--seed-file F] [--out DIR] [--random-seed S]

Writes DIR/onboarded-firms.json (the reply of
POST /api/card/{id}/query/json: a JSON array, one object per FRN, exactly
the real question's five fields) and DIR/mock-manifest.json ("mock": true,
the seed and the counts). Default DIR: data/metabase-mock/out/metabase
(never committed).

Never a real customer list: every FRN is picked at random (fixed seed) from
the seed's firms, or made up. Rows are picked from the firms the build loads
(current status, any scope service), so the only rows that match no firm
are the deliberate ones:

- 10 CUSTOMER rows with made-up FRNs (9800001 up, beyond any real FRN);
- 3 network FRNs (195351 and two other seed networks with 20+ members);
- appointed representatives whose network is a customer while they aren't
  (all of a customer network's other members);
- 2 rows whose FRN has spaces around it, to test the trimmed join.

Anniversaries: 25 of the customers matched to a loaded firm signed up in
2025 (the rest from March 2026), spread around ANNIVERSARY_AS_OF (10 Dec
2026, the mock register's latest snapshot): 8 reached their first year in
the 30 days before it, 8 reach it in the 30 days after (all still in 2025),
9 earlier in 2025. They come from their own random stream, so every other
field and row is as before.

The same seed and arguments give byte-for-byte the same files.
"""

import argparse
import collections
import datetime
import hashlib
import json
import os
import random
import sys

GENERATOR_VERSION = "3"
DEFAULT_RANDOM_SEED = 20251201
# Sign-up dates run from here to AS_AT (fixed, so reruns are identical).
FIRST_DATE = datetime.date(2026, 3, 1)
AS_AT = datetime.date(2026, 11, 30)

COUNTS = {"CUSTOMER": 155, "SIGNING_UP": 12, "FORMER": 3}
UNKNOWN_FRNS = 10
UNKNOWN_FRN_START = 9800001
FIXED_NETWORK = "195351"  # St. James's Place, named in the README
NETWORK_ROWS = 3
NETWORK_MIN_MEMBERS = 20
MULTI_FIRM_ROWS = 5
PADDED_FRNS = 2
# Customers with a first anniversary near ANNIVERSARY_AS_OF: (how many,
# first and last sign-up date). 1-28 days before it, 1-21 days after (to
# 31 Dec 2025), and earlier in 2025 (40+ days before it).
ANNIVERSARY_AS_OF = datetime.date(2026, 12, 10)
ANNIVERSARY_GROUPS = [
    ("recent", 8, datetime.date(2025, 11, 12), datetime.date(2025, 12, 9)),
    ("upcoming", 8, datetime.date(2025, 12, 11), datetime.date(2025, 12, 31)),
    ("older", 9, datetime.date(2025, 1, 1), datetime.date(2025, 10, 31)),
]

# Same rules as src/build/mod.rs (in_scope, is_current).
# Mirrors build::in_scope (src/build/mod.rs): any one of these.
SCOPE_SERVICES = {"ADVISORY", "RETIREMENT_PLANNING", "INVESTMENT"}
REMOVED_STATUSES = {
    "no longer authorised",
    "no longer registered as an appointed representative",
    "authorised - applied to cancel",
}


def frn_of(value):
    s = str(value if value is not None else "").strip()
    return s if s.isdigit() else None


def loaded(firm):
    status = (firm.get("regulatoryStatus") or "").strip()
    return (
        bool(status)
        and status.lower() not in REMOVED_STATUSES
        and bool(SCOPE_SERVICES & set(firm.get("services") or []))
    )


def date_between(rng, first, last):
    return (first + datetime.timedelta(days=rng.randint(0, (last - first).days))).isoformat()


def advisers(rng):
    # Mostly 1-4, sometimes up to 15.
    return rng.randint(1, 4) if rng.random() < 0.8 else rng.randint(5, 15)


def build(seed, random_seed):
    rng = random.Random(f"{random_seed}:metabase")
    networks = collections.Counter()
    pool = []
    for f in seed:
        frn = frn_of(f.get("regulatoryNumber"))
        net = frn_of((f.get("network") or {}).get("regulatoryNumber"))
        if net:
            networks[net] += 1
        if frn and loaded(f):
            pool.append((frn, net))
    network_frns = set(networks)
    pool = sorted({p for p in pool if p[0] not in network_frns})

    big = sorted(n for n, c in networks.items() if c >= NETWORK_MIN_MEMBERS and n != FIXED_NETWORK)
    chosen_networks = [FIXED_NETWORK] + rng.sample(big, NETWORK_ROWS - 1)

    rows = []
    def row(frn, status, firm_count=1, active=0):
        rows.append({
            "frn": frn,
            "obsidian_status": status,
            "firm_count": firm_count,
            "active_adviser_count": active if status == "CUSTOMER" else 0,
            "first_signed_up": date_between(rng, FIRST_DATE, AS_AT),
        })

    for n in chosen_networks:
        row(n, "CUSTOMER", 1, advisers(rng))
    for i in range(UNKNOWN_FRNS):
        row(str(UNKNOWN_FRN_START + i), "CUSTOMER", 1, advisers(rng))
    regular = COUNTS["CUSTOMER"] - NETWORK_ROWS - UNKNOWN_FRNS
    picks = rng.sample(pool, regular + COUNTS["SIGNING_UP"] + COUNTS["FORMER"])
    customers, rest = picks[:regular], picks[regular:]
    multi = set(rng.sample(range(regular), MULTI_FIRM_ROWS))
    for i, (frn, _) in enumerate(customers):
        row(frn, "CUSTOMER", rng.randint(2, 3) if i in multi else 1, advisers(rng))
    for frn, _ in rest[: COUNTS["SIGNING_UP"]]:
        row(frn, "SIGNING_UP")
    for frn, _ in rest[COUNTS["SIGNING_UP"]:]:
        row(frn, "FORMER")

    # Customers a year in: their own stream, so nothing else moves.
    arng = random.Random(f"{random_seed}:anniversaries")
    matched = sorted(r["frn"] for r in rows if r["obsidian_status"] == "CUSTOMER" and r["frn"] in dict(pool))
    picked = arng.sample(matched, sum(n for _, n, _, _ in ANNIVERSARY_GROUPS))
    by_frn = {r["frn"]: r for r in rows}
    anniversaries = {}
    at = 0
    for name, n, first, last in ANNIVERSARY_GROUPS:
        for frn in sorted(picked[at:at + n]):
            by_frn[frn]["first_signed_up"] = date_between(arng, first, last)
        anniversaries[name] = n
        at += n

    rows.sort(key=lambda r: (len(r["frn"]), r["frn"]))
    # A couple of FRNs with spaces around them: the join must trim.
    for i in sorted(rng.sample(range(len(rows)), PADDED_FRNS)):
        rows[i]["frn"] = f" {rows[i]['frn']} "

    customer_frns = {r["frn"].strip() for r in rows if r["obsidian_status"] == "CUSTOMER"}
    ars_network_customer = sum(1 for frn, net in pool if net in customer_frns)
    ars_network_customer_not_self = sum(1 for frn, net in pool if net in customer_frns and frn not in customer_frns)
    counts = collections.Counter(r["obsidian_status"] for r in rows)
    manifest = {
        "mock": True,
        "note": "Made-up test data shaped like the Metabase question 'Onboarded firms by FRN'. "
                "Random picks from the seed, not a customer list. Do not commit.",
        "generator": "generator/gen_metabase.py",
        "generator_version": GENERATOR_VERSION,
        "random_seed": random_seed,
        "as_at": AS_AT.isoformat(),
        "rows": len(rows),
        "by_status": {s: counts[s] for s in COUNTS},
        "unknown_frns": [str(UNKNOWN_FRN_START + i) for i in range(UNKNOWN_FRNS)],
        "network_frns": sorted(chosen_networks),
        "multi_firm_rows": sum(1 for r in rows if r["firm_count"] > 1),
        "padded_frns": PADDED_FRNS,
        "seed_firms_in_pool": len(pool),
        "ars_whose_network_is_customer": ars_network_customer,
        "ars_whose_network_is_customer_not_themselves": ars_network_customer_not_self,
        "anniversaries_as_of": ANNIVERSARY_AS_OF.isoformat(),
        "customers_signed_up_2025": anniversaries,
    }
    return rows, manifest


def write_json(path, value):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(value, indent=2, ensure_ascii=False) + "\n")


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--seed-file", default="data/gtm-firms-firm-only.json")
    ap.add_argument("--out", default="data/metabase-mock/out/metabase")
    ap.add_argument("--random-seed", type=int, default=DEFAULT_RANDOM_SEED)
    args = ap.parse_args(argv)
    raw = open(args.seed_file, "rb").read()
    rows, manifest = build(json.loads(raw), args.random_seed)
    manifest["seed_file"] = os.path.basename(args.seed_file)
    manifest["seed_sha256"] = hashlib.sha256(raw).hexdigest()
    os.makedirs(args.out, exist_ok=True)
    write_json(os.path.join(args.out, "onboarded-firms.json"), rows)
    write_json(os.path.join(args.out, "mock-manifest.json"), manifest)
    print(f"{args.out}: {manifest['rows']} rows {manifest['by_status']}, "
          f"{len(manifest['unknown_frns'])} unknown FRNs, networks {manifest['network_frns']}")


if __name__ == "__main__":
    sys.exit(main())
