#!/usr/bin/env python3
"""Compare seed records with what the API serves for them.

Picks one random seed firm per category, reads only those records from the
seed file, fetches /api/firms/{frn} from a running `fca-map serve`, and marks
each field SAME, CHANGED ON PURPOSE (a known, deliberate transformation) or
DIFFERENT (anything else). A category with no eligible firms (e.g. closed
firms, which aren't loaded) is skipped and listed as skipped.

Usage (with `fca-map serve` running):
  python3 -I scripts/compare_seed_api.py [--base URL] [--seed N]
      [--exclude FRN,...] [--counts] [--pair SEED_FRN:API_FRN]

  --seed N        reproducible random choice (printed on every run)
  --exclude ...   FRNs never to pick (e.g. a previous sample)
  --counts        one line of SAME / CHANGED / DIFFERENT counts per firm
  --pair A:B      compare firm A's seed record with firm B's API record
                  (a control: every field should come out DIFFERENT)

Prints only the chosen firms' fields; never the whole data file.
"""
import argparse
import json
import random
import re
import sqlite3
import urllib.request
from pathlib import Path

SAME, CHANGED, DIFFERENT = "SAME", "CHANGED ON PURPOSE", "DIFFERENT"

CATEGORIES = [
    ("Active AR, network linked by FRN",
     """SELECT f.frn FROM firm f JOIN network_member m ON m.member_frn = f.frn
        WHERE f.source = 'gtm_seed' AND f.type = 'Appointed Representative'
          AND f.is_active = 1 AND m.link_source = 'seed_frn'"""),
    ("Directly authorised",
     "SELECT frn FROM firm WHERE source = 'gtm_seed' AND type = 'Directly authorised'"),
    ("Closed (is_active = 0)",
     "SELECT frn FROM firm WHERE source = 'gtm_seed' AND is_active = 0"),
    ("multiple_postcodes",
     "SELECT frn FROM data_issue WHERE issue = 'multiple_postcodes'"),
    ("Network link seed_name_inferred",
     "SELECT member_frn FROM network_member WHERE link_source = 'seed_name_inferred'"),
]


def norm_pc(raw):
    """Same rule as the build: uppercase, no spaces, one space before the
    last 3 characters."""
    c = re.sub(r"\s", "", raw).upper()
    if not c:
        return None
    return c if len(c) < 5 or not c.isascii() else f"{c[:-3]} {c[-3:]}"


def plausible(pc):
    c = pc.replace(" ", "")
    n = len(c)
    return (5 <= n <= 7 and c.isalnum() and c[0].isalpha()
            and c[n - 3].isdigit() and c[n - 2:].isalpha())


def listed(raw):
    return [p for p in (norm_pc(x) for x in re.split(r"[;/,]", raw)) if p and plausible(p)]


def text(v):
    return None if v is None else (v if isinstance(v, str) else str(v))


def verdict(field, sv, av, api):
    """(verdict, reason) for one field: seed value `sv`, API value `av`."""
    if sv == av:
        return SAME, ""
    if sv is not None and sv.strip() == "" and av is None:
        return CHANGED, "empty string shown as null"
    if field == "postcode" and sv is not None and av is not None:
        parts = listed(sv)
        if len(parts) >= 2 and av in parts:
            if av == parts[0]:
                return CHANGED, f"several postcodes listed; first ({av}) used, normalised"
            return CHANGED, f"first found postcode used ({parts[0]} not found)"
        if norm_pc(sv) == av:
            return CHANGED, f"postcode normalised ({sv!r} -> {av!r})"
    net = api.get("network") or {}
    if field == "network name" and sv is not None and net.get("frn") is not None \
            and av == f"{sv} ({net['frn']})":
        return CHANGED, f"several networks share the name {sv!r}; FRN added to tell them apart"
    if field == "network FRN" and sv is None and net.get("link_source") == "seed_name_inferred":
        return CHANGED, f"network inferred from name ({net.get('label')})"
    if sv is not None and av is not None and sv.strip() == av:
        return DIFFERENT, "surrounding whitespace trimmed by the loader"
    return DIFFERENT, f"seed {sv!r} vs API {av!r}"


def main():
    root = Path(__file__).resolve().parent.parent
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--project", default=str(root), help="project folder (default: repo root)")
    ap.add_argument("--base", default="http://127.0.0.1:3000", help="running serve's URL")
    ap.add_argument("--seed", type=int, default=None)
    ap.add_argument("--exclude", default="")
    ap.add_argument("--counts", action="store_true")
    ap.add_argument("--pair", default=None, metavar="SEED_FRN:API_FRN")
    args = ap.parse_args()
    project = Path(args.project)

    rand_seed = args.seed if args.seed is not None else random.randrange(1_000_000)
    rng = random.Random(rand_seed)
    db = sqlite3.connect(f"file:{project / 'data/market.sqlite'}?mode=ro", uri=True)

    excluded = {x.strip() for x in args.exclude.split(",") if x.strip()}
    picked, used, skipped = [], set(), []
    if args.pair:
        seed_frn, api_frn = (x.strip() for x in args.pair.split(":"))
        picked.append((f"seed {seed_frn} vs API {api_frn}", seed_frn, api_frn))
        used.add(seed_frn)
    else:
        for label, sql in CATEGORIES:
            frns = sorted({r[0] for r in db.execute(sql)} - used - excluded)
            if not frns:
                # e.g. closed firms, which the loader no longer keeps
                skipped.append(label)
                continue
            frn = rng.choice(frns)
            used.add(frn)
            picked.append((label, frn, frn))

    seed = {}
    with open(project / "data/gtm-firms-firm-only.json") as fh:
        for row in json.load(fh):
            frn = str(row.get("regulatoryNumber"))
            if frn in used and frn not in seed:  # first row wins, as in the loader
                seed[frn] = row

    if not args.pair:
        print(f"random seed {rand_seed}")
        for label in skipped:
            print(f"skipped: {label} (no eligible firms)")
    totals = {SAME: 0, CHANGED: 0, DIFFERENT: 0}
    for label, frn, api_frn in picked:
        rec = seed[frn]
        with urllib.request.urlopen(f"{args.base}/api/firms/{api_frn}") as resp:
            api = json.load(resp)
        contact = (api.get("contacts") or [{}])[0]
        net = api.get("network") or {}
        seed_net = rec.get("network") or {}
        fields = [
            ("name", text(rec.get("name")), api.get("name")),
            ("regulatoryStatus", text(rec.get("regulatoryStatus")), api.get("status")),
            ("postcode", text(rec.get("postcode")), api.get("postcode")),
            ("city", text(rec.get("city")), contact.get("town")),
            ("phone", text(rec.get("phone")), contact.get("phone")),
            ("website", text(rec.get("website")), contact.get("website")),
            ("network name", text(seed_net.get("name")), net.get("name")),
            ("network FRN", text(seed_net.get("regulatoryNumber")), net.get("frn")),
            ("fcaUrl", text(rec.get("fcaUrl")), api.get("fca_url")),
        ]
        rows, notes = [], []
        for field, sv, av in fields:
            v, why = verdict(field, sv, av, api)
            totals[v] += 1
            rows.append((field, sv, av, v))
            if why:
                notes.append(f"- {field}: {v}: {why}")
        if args.counts:
            print(f"{frn} ({label}): " + ", ".join(
                f"{k} {sum(1 for r in rows if r[3] == k)}" for k in totals))
            continue
        print(f"\n### {frn} | {label}")
        print("| field | seed | API | verdict |")
        print("|---|---|---|---|")

        def show(x):
            return "null" if x is None else ('""' if x == "" else x.replace("|", "\\|"))

        for field, sv, av, v in rows:
            print(f"| {field} | {show(sv)} | {show(av)} | {v} |")
        print("\n".join(notes))
    print("TOTAL: " + ", ".join(f"{k} {n}" for k, n in totals.items()))


if __name__ == "__main__":
    main()
