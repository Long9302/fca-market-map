#!/usr/bin/env python3
"""Generate a mock copy of the FCA Register API (V0.1) from the internal seed.

    python3 generator/gen_mock.py [--seed-file F] [--out DIR] [--limit N] [--random-seed S]
                                  [--as-of YYYY-MM-DD] [--onboarded FILE]

Follows data/mock-kit/README.md: one JSON reply per request under
__files/services/V0.1/..., wiremock stub mappings under mappings/,
manifest.json ("mock": true) and TODO.md. Output is test data, derived from
the internal seed: never commit it.

Deterministic: every random choice comes from a stream seeded by
(--random-seed, what it is for), so two runs give byte-identical output and
`--limit N` gives the same replies for the firms it keeps.

Facts kept from the seed: FRN, name, status, network, address, postcode,
town and website. Everything else is made up and marked so in TODO.md.
Never copied: phone numbers (made up from Ofcom's drama ranges), people
(made up), emails (none anywhere).

Snapshots: the default output is the register as of 10 Nov 2026
(BASE_AS_OF). `--as-of` a later date gives the next month from it (into
data/mock-fca-YYYY-MM): the same firms and people, then a fixed set of
made-up changes (CHANGES), so change detection has something to find.
Customers for those changes come from the mock Metabase list (--onboarded),
itself random picks from the seed.
"""

import argparse
import collections
import datetime
import hashlib
import json
import os
import random
import re
import shutil
import sys

GENERATOR_VERSION = "3"
DEFAULT_RANDOM_SEED = 20251201
BASE = "https://register.fca.org.uk/services/V0.1"
# Fixed so output never depends on the day it ran.
SYSTEM_TIMESTAMP = "01/12/2026 09:00"
# The default output's snapshot date (its manifest's "as_of").
BASE_AS_OF = datetime.date(2026, 11, 10)
DEFAULT_ONBOARDED = "data/metabase-mock/out/metabase/onboarded-firms.json"
# What a later snapshot changes (people moving firm; team moves of
# TEAM_SIZE people; firms joining and leaving networks; ...). Each change
# touches its own firms, so every kind can be counted on its own.
CHANGES = {
    "moves_customer_to_non_customer": 10,
    "moves_non_customer_to_customer": 5,
    "moves_other": 19,
    "team_moves": 2,
    "new_firms": 5,
    "firms_left_network": 4,
    "firms_joined_network": 4,
    "joined_customer_network": 2,
    "new_permissions": 6,
    "customers_losing": 3,
    "customers_gaining": 3,
}
TEAM_SIZE = 3
# Made-up newly authorised firms: FRNs from 9950001 (beyond any real FRN,
# like the made-up previous ARs from 9900001).
NEW_FRN_START = 9950001
# Mirrors build::in_scope (src/build/mod.rs): any one of these.
SCOPE_SERVICES = {"ADVISORY", "RETIREMENT_PLANNING", "INVESTMENT"}
REMOVED_STATUSES = {"no longer authorised", "no longer registered as an appointed representative",
                    "authorised - applied to cancel"}

# Status codes and messages as the samples give them.
OK = "FSR-API-02-01-00"
AR_OK = "FSR-API-05-04-00"

AR_PAGE = 10  # firm-ar-07.json
LIST_PAGE = 20  # firm-individuals-05.json, search-01.json
# Made-up previous appointed representatives get FRNs from 9900001 up:
# beyond any real FRN today, so they never name a real firm's number.
FAKE_FRN_START = 9900001
# Recent network moves are dated up to this day (just before the
# System Timestamp), so "the last 6/12 months" has something in it.
AS_AT = datetime.date(2026, 11, 30)

# Ofcom numbers reserved for drama: area code, local prefix, then 0000-0999.
PHONE_RANGES = [
    ("020", "7946", (51.507, -0.128)),   # London
    ("0113", "496", (53.800, -1.549)),   # Leeds
    ("0161", "496", (53.481, -2.242)),   # Manchester
    ("0131", "496", (55.953, -3.189)),   # Edinburgh
    ("0117", "496", (51.455, -2.588)),   # Bristol
]

FIRST_NAMES = [
    "Oliver", "George", "Harry", "Jack", "Charlie", "Thomas", "James", "William", "Daniel", "Matthew",
    "Joseph", "Samuel", "David", "Andrew", "Michael", "Richard", "Robert", "Peter", "Paul", "Mark",
    "Stephen", "Simon", "Christopher", "Jonathan", "Benjamin", "Edward", "Alexander", "Luke", "Adam", "Ryan",
    "Olivia", "Amelia", "Isla", "Ava", "Emily", "Sophie", "Grace", "Lucy", "Charlotte", "Hannah",
    "Sarah", "Emma", "Laura", "Rebecca", "Rachel", "Claire", "Helen", "Katherine", "Elizabeth", "Victoria",
    "Jessica", "Lauren", "Megan", "Chloe", "Ellie", "Natalie", "Joanne", "Nicola", "Louise", "Fiona",
]
SURNAMES = [
    "Smith", "Jones", "Taylor", "Brown", "Williams", "Wilson", "Johnson", "Davies", "Robinson", "Wright",
    "Thompson", "Evans", "Walker", "White", "Roberts", "Green", "Hall", "Wood", "Jackson", "Clarke",
    "Patel", "Khan", "Lewis", "Harris", "Martin", "Cooper", "Hill", "Ward", "Hughes", "Moore",
    "Clark", "Turner", "Allen", "Baker", "Morris", "King", "Harrison", "Scott", "Watson", "Edwards",
    "Young", "Mitchell", "Phillips", "Campbell", "Carter", "Anderson", "Parker", "Bennett", "Bailey", "Cook",
    "Shaw", "Richardson", "Collins", "Stewart", "Murray", "Graham", "Marshall", "Owen", "Mason", "Fletcher",
]
STREETS = ["Market", "Station", "Church", "Victoria", "Park", "Mill", "Bridge", "Queen", "King", "High"]
STREET_TYPES = ["Street", "Road", "Lane", "Court", "Place"]
BUILDINGS = ["Regent", "Albion", "Kingsway", "Riverside", "Wellington", "Oakfield", "Lancaster", "Beacon"]
TRADING_WORDS = ["Wealth", "Financial Planning", "Wealth Management", "Financial Advice", "Partners"]
PREVIOUS_AR_WORDS = ["Financial Services", "Wealth Ltd", "Financial Planning Ltd", "Associates", "Mortgage Services Ltd"]

PERSON_STATUSES = ["Approved by regulator", "Regulatory approval no longer required"]  # firm-individuals-05.json

# Permission names and structure as firm-permissions-06.json gives them.
INVESTMENT_PERMISSIONS = [
    ("Advising on investments (except on Pension Transfers and Pension Opt Outs)",
     [{"Customer Type": ["Retail", "Professional"]}, {"Investment Type": ["Units", "Life Policy"]}]),
    ("Arranging (bringing about) deals in investments",
     [{"Customer Type": ["Retail", "Professional"]}, {"Investment Type": ["Units", "Life Policy"]}]),
    ("Making arrangements with a view to transactions in investments",
     [{"Customer Type": ["Retail", "Professional"]}, {"Investment Type": ["Units", "Life Policy"]}]),
    ("Agreeing to carry on a regulated activity", [{"Limitation Not Found": ["Valid limitation not present"]}]),
]
MORTGAGE_PERMISSIONS = [
    ("Advising on regulated mortgage contracts", [{"Limitation Not Found": ["Valid limitation not present"]}]),
    ("Arranging (bringing about) regulated mortgage contracts", [{"Limitation Not Found": ["Valid limitation not present"]}]),
    ("Making arrangements with a view to regulated mortgage contracts", [{"Limitation Not Found": ["Valid limitation not present"]}]),
]
INSURANCE_PERMISSIONS = [
    ("Assisting in the administration and performance of a contract of insurance",
     [{"Customer Type": ["Retail", "Professional"]}, {"Investment Type": ["Non-investment insurance contract"]}]),
    ("Dealing in investments as agent",
     [{"Customer Type": ["Retail", "Professional"]}, {"Investment Type": ["Non-investment insurance contract", "Life Policy"]}]),
]

ENDPOINTS = ["Firm", "Address", "Permissions", "Individuals", "AR", "Names", "Regulators", "Requirements",
             "Passports", "Waivers", "Exclusions", "DisciplinaryHistory", "Individual", "Search"]


# ---------- helpers ----------

def rng_for(seed, *what):
    """A random stream for one purpose (string seeds hash with SHA-512, so
    this is stable across runs and Python versions)."""
    return random.Random(f"{seed}:" + ":".join(str(w) for w in what))


def pick(rng, items):
    return items[int(rng.random() * len(items))]


def between(rng, lo, hi):
    """A whole number lo..hi inclusive."""
    return lo + int(rng.random() * (hi - lo + 1))


def date(rng, first_year=2002, last_year=2024):
    return f"{between(rng, 1, 28):02d}/{between(rng, 1, 12):02d}/{between(rng, first_year, last_year)}"


def date_key(d):
    dd, mm, yy = d.split("/")
    return (int(yy), int(mm), int(dd))


def later_date(rng, after):
    """A date after `after` (dd/MM/yyyy), up to 2025."""
    y = date_key(after)[0]
    return date(rng, min(y + 1, 2025), 2025)


def days_before(rng, lo, hi):
    """AS_AT minus lo..hi days, as dd/MM/yyyy."""
    return (AS_AT - datetime.timedelta(days=between(rng, lo, hi))).strftime("%d/%m/%Y")


def days_after(d, n):
    dd, mm, yy = (int(x) for x in d.split("/"))
    return min(datetime.date(yy, mm, dd) + datetime.timedelta(days=n), AS_AT).strftime("%d/%m/%Y")


def reply(data, total, message, page=1, per_page=None, next_url=None, status=OK, ar_order=False):
    info = {}
    if next_url:
        info["Next"] = next_url
    info["page"] = str(page)
    info["per_page"] = str(per_page if per_page is not None else (LIST_PAGE if total else 0))
    info["total_count"] = str(total)
    if ar_order:  # firm-ar-07.json: keys in alphabetical order
        return {"Data": data, "Message": message, "ResultInfo": info, "Status": status}
    return {"Status": status, "ResultInfo": info, "Message": message, "Data": data}


def slug(q):
    return re.sub(r"[^a-z0-9]+", "-", q.lower()).strip("-")


def clean(s):
    return (s or "").strip()


def website(url):
    """As the register shows it (firm-address-04.json): no scheme, no trailing slash."""
    u = clean(url)
    u = re.sub(r"^https?://", "", u, flags=re.I)
    return u.rstrip("/")


def address_lines(firm):
    """Up to four lines from the seed address: the first address when several
    are given, without the town and postcode (they have their own fields)."""
    addr = clean(firm.get("address")).split(";")[0]
    town = clean(firm.get("city")).split(";")[0].split(",")[0].strip().lower()
    pc = clean(firm.get("postcode")).split(";")[0].strip()
    lines = []
    for part in addr.split(","):
        p = part.strip()
        if pc and p.upper().endswith(pc.upper()):
            p = p[: -len(pc)].strip()
        if not p or p.lower() == town or p.lower() in ("uk", "united kingdom", "england", "scotland", "wales"):
            continue
        lines.append(p)
    if len(lines) > 4:
        lines = lines[:3] + [", ".join(lines[3:])]
    return lines + [""] * (4 - len(lines))


def town_of(firm):
    return clean(firm.get("city")).split(";")[0].strip()


def postcode_of(firm):
    return clean(firm.get("postcode")).split(";")[0].strip()


def phone_for(rng, firm):
    """A made-up number in the drama range nearest the firm (Ofcom)."""
    lat, lon = firm.get("latitude"), firm.get("longitude")
    if isinstance(lat, (int, float)) and isinstance(lon, (int, float)):
        area, prefix, _ = min(PHONE_RANGES, key=lambda r: (r[2][0] - lat) ** 2 + (r[2][1] - lon) ** 2)
    else:
        area, prefix, _ = pick(rng, PHONE_RANGES)
    return f"{area} {prefix} {between(rng, 0, 999):04d}"


def status_of(seed_status):
    """Seed statuses are already the register's wording; blank is Authorised."""
    return clean(seed_status) or "Authorised"


CURRENT_STATUSES = {"Authorised", "Appointed Representative", "Authorised - applied to cancel"}


# ---------- the model ----------

def load_firms(seed_file, limit):
    seed = json.load(open(seed_file, encoding="utf-8"))
    by_frn = {clean(str(f["regulatoryNumber"])): f for f in seed}
    chosen = seed[:limit] if limit else seed
    firms = collections.OrderedDict((clean(str(f["regulatoryNumber"])), f) for f in chosen)
    # Network names: the seed's most common name for each network FRN.
    names = collections.defaultdict(collections.Counter)
    for f in seed:
        n = f.get("network") or {}
        if clean(n.get("regulatoryNumber")):
            names[clean(n["regulatoryNumber"])][clean(n.get("name"))] += 1
    networks = []
    for f in list(firms.values()):
        n = f.get("network") or {}
        nfrn = clean(n.get("regulatoryNumber"))
        if nfrn and nfrn not in networks:
            networks.append(nfrn)
    created = []
    for nfrn in networks:
        if nfrn in firms:
            continue
        if nfrn in by_frn:  # in the seed, beyond --limit: bring it in
            firms[nfrn] = by_frn[nfrn]
            continue
        name = sorted(names[nfrn].items(), key=lambda kv: (-kv[1], kv[0]))[0][0] or f"Network {nfrn}"
        firms[nfrn] = {"regulatoryNumber": nfrn, "name": name, "regulatoryStatus": "Authorised",
                       "network": None, "address": "", "city": "", "postcode": "", "website": "",
                       "employeeCount": None, "services": ["INVESTMENT", "RETIREMENT_PLANNING"],
                       "_created_network": True}
        created.append(nfrn)
    return seed, firms, networks, created


def build(args):
    seed_rng = args.random_seed
    seed, firms, networks, created = load_firms(args.seed_file, args.limit)
    files = {}  # path under __files -> reply
    mappings = []
    counts = collections.Counter()

    def put(endpoint, rel, body, url_path, query=None, priority=1):
        files[rel] = body
        counts[endpoint] += 1
        req = {"method": "GET", "urlPath": url_path}
        if query:
            req["queryParameters"] = {k: ({"equalTo": v, "caseInsensitive": True} if k == "q" else {"equalTo": v})
                                      for k, v in query.items()}
        mappings.append({"priority": priority, "request": req,
                         "response": {"status": 200, "bodyFileName": rel,
                                      "headers": {"Content-Type": "application/json"}}})

    def alias(rel, url_path, priority=5):
        """A second route to an existing file (e.g. a paged path without pgnp)."""
        mappings.append({"priority": priority, "request": {"method": "GET", "urlPath": url_path},
                         "response": {"status": 200, "bodyFileName": rel,
                                      "headers": {"Content-Type": "application/json"}}})

    # People first: firms list them, search finds them.
    people = []  # dicts: irn, first, last, status, firms [frn,...]
    staff = collections.OrderedDict((frn, []) for frn in firms)
    for frn, f in firms.items():
        r = rng_for(seed_rng, "people", frn)
        ec = f.get("employeeCount")
        if isinstance(ec, int) and ec > 0:
            n = max(2, min(30, 1 + ec // 2 + between(r, 0, 2)))
        else:
            n = between(r, 12, 30)  # networks made from seed references: larger
        for _ in range(n):
            p = {"irn": f"EXM{len(people) + 1:05d}", "first": pick(r, FIRST_NAMES), "last": pick(r, SURNAMES),
                 "status": PERSON_STATUSES[0] if r.random() < 0.85 else PERSON_STATUSES[1], "firms": [frn]}
            people.append(p)
            staff[frn].append(p)
    # About 5% also work at a second firm (same IRN); no firm lists more
    # than 30 people.
    frn_list = list(firms)
    for p in people:
        r = rng_for(seed_rng, "second-firm", p["irn"])
        if r.random() < 0.05 and len(frn_list) > 1:
            other = pick(r, frn_list)
            if other != p["firms"][0] and len(staff[other]) < 30:
                p["firms"].append(other)
                staff[other].append(p)

    # Network membership from the seed (network.regulatoryNumber only).
    members = collections.defaultdict(lambda: {"current": [], "previous": []})
    for frn, f in firms.items():
        n = f.get("network") or {}
        nfrn = clean(n.get("regulatoryNumber"))
        if nfrn:
            key = "current" if status_of(f.get("regulatoryStatus")) in CURRENT_STATUSES else "previous"
            members[nfrn][key].append(frn)
    name_only = sum(1 for f in firms.values() if (f.get("network") or {}).get("name") and not clean((f.get("network") or {}).get("regulatoryNumber")))

    # Made-up recent moves of current members (their own random streams, so
    # nothing else changes):
    # - about 3% switched: they left another network (Termination Date in
    #   the last 12 months) and joined this one a few days later;
    # - about 2% more joined in the last 6 months, from no network.
    # The other network lists them as previous appointed representatives.
    joined_on = {}  # member FRN -> Effective Date of its current row
    moved_from = collections.defaultdict(list)  # other network -> [(member, eff, term)]
    with_lists = sorted(n for n, m in members.items() if n in firms and (m["current"] or m["previous"]))
    for nfrn in with_lists:
        for a in members[nfrn]["current"]:
            r = rng_for(seed_rng, "move", a)
            x = r.random()
            if x < 0.03 and len(with_lists) > 1:
                other = pick(r, [n for n in with_lists if n != nfrn])
                term = days_before(r, 10, 360)
                moved_from[other].append((a, date(r, 2008, 2020), term))
                joined_on[a] = days_after(term, between(r, 1, 30))
            elif x < 0.05:
                joined_on[a] = days_before(r, 0, 180)

    # A later snapshot: the changes since BASE_AS_OF (no-op for the base).
    later = None
    if args.as_of > BASE_AS_OF:
        later = apply_changes(args, firms, people, staff, members, joined_on)
    timestamp = args.as_of.strftime("%d/%m/%Y 09:00") if later else SYSTEM_TIMESTAMP

    fake_frn = FAKE_FRN_START
    made_up_previous = 0
    for frn, f in firms.items():
        r = rng_for(seed_rng, "firm", frn)
        name = clean(f.get("name"))
        status = status_of(f.get("_status") or f.get("regulatoryStatus"))
        services = set(f.get("services") or []) | set(f.get("_new_services") or [])
        firm_url = f"{BASE}/Firm/{frn}"
        p = f"services/V0.1/Firm/{frn}"
        up = f"/services/V0.1/Firm/{frn}"

        # Firm/{FRN}: fields as firm-details-captured.json (= the spec).
        details = {
            "Name": f"{firm_url}/Names",
            "Individuals": f"{firm_url}/Individuals",
            "Requirements": f"{firm_url}/Requirements",
            "Permission": f"{firm_url}/Permissions",
            "Passport": f"{firm_url}/Passports",
            "Regulators": f"{firm_url}/Regulators",
            "Appointed Representative": f"{firm_url}/AR",
            "Address": f"{firm_url}/Address",
            "Waivers": f"{firm_url}/Waivers",
            "Exclusions": f"{firm_url}/Exclusions",
            "DisciplinaryHistory": f"{firm_url}/DisciplinaryHistory",
            "System Timestamp": timestamp,
            "Exceptional Info Details": [],
            "Status Effective Date": f.get("_authorised_on") or date(r),
            "E-Money Agent Status": "",
            "PSD / EMD Effective Date": "",
            "Client Money Permission": "",
            "Sub Status Effective from": "",
            "Sub-Status": "",
            "Mutual Society Number": "",
            # No source for it, and a made-up one could be a real company's.
            "Companies House Number": "",
            "MLRs Status Effective Date": "",
            "MLRs Status": "",
            "E-Money Agent Effective Date": "",
            "PSD Agent Effective date": "",
            "PSD Agent Status": "",
            "PSD / EMD Status": "",
            "Status": status,
            "Business Type": "Regulated",
            "Organisation Name": name,
            "FRN": frn,
        }
        put("Firm", f"{p}.json", reply([details], 1, "Ok. Firm Found", per_page=1), up)

        # Address: Principal Place of Business (the seed's) and Complaints
        # Contact (the same, or made up for about 20%).
        lines = address_lines(f)
        town, pc = town_of(f), postcode_of(f)
        phone = phone_for(r, f)

        def addr(kind, ls, site, ph):
            return {"Address Type": kind, "Address Line 1": ls[0], "Address Line 2": ls[1],
                    "Address Line 3": ls[2], "Address Line 4": ls[3], "Town": town, "County": "",
                    "Postcode": pc, "Country": "United Kingdom" if (town or pc) else "",
                    "Phone Number": ph, "Website Address": site, "URL": firm_url}
        if r.random() < 0.2:
            complaints_lines = [f"Unit {between(r, 1, 40)}, {pick(r, BUILDINGS)} House",
                                f"{between(r, 1, 199)} {pick(r, STREETS)} {pick(r, STREET_TYPES)}", "", ""]
            complaints_phone = phone_for(r, f)
        else:
            complaints_lines, complaints_phone = lines, phone
        addresses = [addr("Principal Place of Business", lines, website(f.get("website")), phone),
                     addr("Complaints Contact", complaints_lines, "", complaints_phone)]
        put("Address", f"{p}/Address.json", reply(addresses, 2, "Ok. Address found"), f"{up}/Address")

        # Permissions: investment advice for every firm; mortgage and
        # insurance distribution as the seed's services say.
        perms = collections.OrderedDict()
        for k, v in INVESTMENT_PERMISSIONS:
            perms[k] = v
        if "MORTGAGES" in services:
            for k, v in MORTGAGE_PERMISSIONS:
                perms[k] = v
        if "INSURANCE" in services:
            for k, v in INSURANCE_PERMISSIONS:
                perms[k] = v
        put("Permissions", f"{p}/Permissions.json", reply(perms, len(perms), "Ok. Firm permissions found"),
            f"{up}/Permissions")

        # Individuals, 20 a page.
        listed = staff[frn]
        pages = max(1, -(-len(listed) // LIST_PAGE))
        for n in range(1, pages + 1):
            chunk = listed[(n - 1) * LIST_PAGE: n * LIST_PAGE]
            data = [{"URL": f"{BASE}/Individuals/{q['irn']}", "IRN": q["irn"], "Name": f"{q['first']} {q['last']}",
                     "Status": q["status"]} for q in chunk]
            nxt = f"{firm_url}/Individuals?pgnp={n + 1}" if n < pages else None
            put("Individuals", f"{p}/Individuals/page-{n}.json",
                reply(data, len(listed), "Ok. Individuals found", page=n, per_page=LIST_PAGE, next_url=nxt),
                f"{up}/Individuals", {"pgnp": str(n)})
        alias(f"{p}/Individuals/page-1.json", f"{up}/Individuals")

        # AR: the network's seed members, plus a few made-up previous ones.
        m = members.get(frn)
        if m and (m["current"] or m["previous"]):
            def ar_row(afrn, aname, eff, ins, term=None, rr=r):
                row = {"EEA Tied Agent": "false", "Effective Date": eff, "FRN": afrn, "Name": aname,
                       "Principal FRN": frn, "Principal Firm Name": name,
                       "RecordSubType": "Full" if rr.random() < 0.9 else "Introducer"}
                if term:
                    row["Termination Date"] = term
                row["Tied Agent"] = "false"
                row["URL"] = f"{BASE}/Firm/{afrn}"
                row["[NotinUse] Insurance Distribution"] = "true" if ins else "false"
                return row
            current = [ar_row(a, clean(firms[a].get("name")), date(r),
                              "INSURANCE" in set(firms[a].get("services") or []))
                       for a in m["current"]]
            for row in current:  # after the draws above, so they stay the same
                row["Effective Date"] = joined_on.get(row["FRN"], row["Effective Date"])
            left_rows = []
            if later:  # its own stream, so the base rows above don't change
                lr = rng_for(seed_rng, "later-ar", args.as_of, frn)
                gone = later["left"].get(frn, {})
                left_rows = [dict(row, **{"Termination Date": gone[row["FRN"]]}) for row in current
                             if row["FRN"] in gone]
                current = [row for row in current if row["FRN"] not in gone]
                for a, eff in later["joined"].get(frn, []):
                    current.append(ar_row(a, clean(firms[a].get("name")), eff,
                                          "INSURANCE" in set(firms[a].get("services") or []), rr=lr))
            previous = []
            for a in m["previous"]:
                eff = date(r, 2002, 2018)
                previous.append(ar_row(a, clean(firms[a].get("name")), eff,
                                       "INSURANCE" in set(firms[a].get("services") or []), later_date(r, eff)))
            for _ in range(between(r, 1, 3)):
                eff = date(r, 2002, 2016)
                previous.append(ar_row(str(fake_frn), f"{pick(r, SURNAMES)} {pick(r, PREVIOUS_AR_WORDS)}", eff,
                                       r.random() < 0.6, later_date(r, eff)))
                fake_frn += 1
                made_up_previous += 1
            mr = rng_for(seed_rng, "moved-from", frn)
            for a, eff, term in moved_from.get(frn, []):
                previous.append(ar_row(a, clean(firms[a].get("name")), eff,
                                       "INSURANCE" in set(firms[a].get("services") or []), term, rr=mr))
            for row in left_rows:  # keys in the same order as ar_row's
                term = row.pop("Termination Date")
                rebuilt = {}
                for k, v in row.items():
                    rebuilt[k] = v
                    if k == "Effective Date":
                        rebuilt["Termination Date"] = term
                previous.append(rebuilt)
            pages = max(-(-len(current) // AR_PAGE), -(-len(previous) // AR_PAGE), 1)
            for n in range(1, pages + 1):
                cur = current[(n - 1) * AR_PAGE: n * AR_PAGE]
                prev = previous[(n - 1) * AR_PAGE: n * AR_PAGE]
                nxt = f"{firm_url}/AR?pgnp={n + 1}" if n < pages else None
                body = reply({"CurrentAppointedRepresentatives": cur or None,
                              "PreviousAppointedRepresentatives": prev or None},
                             len(current), "Ok. Appointed Representative Found", page=n, per_page=AR_PAGE,
                             next_url=nxt, status=AR_OK, ar_order=True)
                put("AR", f"{p}/AR/page-{n}.json", body, f"{up}/AR", {"pgnp": str(n)})
        else:  # firm-ar-08.json
            body = reply({"CurrentAppointedRepresentatives": None, "PreviousAppointedRepresentatives": None},
                         0, "Ok. Appointed Representative Found", per_page=0, status=AR_OK, ar_order=True)
            put("AR", f"{p}/AR/page-1.json", body, f"{up}/AR", {"pgnp": "1"})
        alias(f"{p}/AR/page-1.json", f"{up}/AR")

        # Names: other names for about 10% of firms.
        if r.random() < 0.1:
            base_name = re.sub(r"\s+(Ltd|Limited|LLP|plc|Plc)\.?$", "", name)
            cur_names = [{"Effective From": date(r), "Status": "Trading", "Name": f"{base_name} {pick(r, TRADING_WORDS)}"}]
            prev_from = date(r, 2002, 2012)
            prev_names = [{"Effective To": later_date(r, prev_from), "Effective From": prev_from, "Status": "Trading",
                           "Name": f"{base_name} {pick(r, TRADING_WORDS)}"}] if r.random() < 0.4 else []
            put("Names", f"{p}/Names.json",
                reply([{"Current Names": cur_names, "Previous Names": prev_names}], 1, "Ok. Firm names found"),
                f"{up}/Names")
        else:
            put("Names", f"{p}/Names.json", reply([], 0, "Ok. Firm names found"), f"{up}/Names")

        regulators = [{"Termination Date": "", "Effective Date": "01/04/2013", "Regulator Name": "Financial Conduct Authority"}]
        put("Regulators", f"{p}/Regulators.json", reply(regulators, 1, "Ok. Regulators found"), f"{up}/Regulators")
        alias(f"{p}/Regulators.json", f"{up}/Regulators/")
        for ep, msg in [("Requirements", "Ok. Requirements found"), ("Passports", "Ok. Passports found"),
                        ("Waivers", "Ok. Waivers found"), ("Exclusions", "Ok. Exclusions found"),
                        ("DisciplinaryHistory", "Ok. Disciplinary history found")]:
            # Empty for every firm: made-up requirements or enforcement would
            # be false statements about real, named firms.
            put(ep, f"{p}/{ep}.json", reply([], 0, msg), f"{up}/{ep}")
        alias(f"{p}/Passports.json", f"{up}/Passports/")

    # Individuals/{IRN}: the spec's Details and Workplace Location 1.
    for q in people:
        home = firms[q["firms"][0]]
        full = f"{q['first']} {q['last']}"
        data = [{"Details": {"Status": q["status"],
                             # Shape unknown (TODO.md): left empty, not invented.
                             "Disciplinary History": "", "Roles & Activities": "",
                             "IRN": q["irn"], "Commonly Used Name": q["first"], "Full Name": full},
                 "Workplace Location 1": {"Firm Name": clean(home.get("name")), "Location 1": town_of(home)}}]
        put("Individual", f"services/V0.1/Individuals/{q['irn']}.json", reply(data, 1, "Ok. Individual found", per_page=1),
            f"/services/V0.1/Individuals/{q['irn']}")

    # Search: a fixed list of queries.
    word_firms = collections.defaultdict(set)
    for frn, f in firms.items():
        for w in set(re.findall(r"[A-Za-z]+", clean(f.get("name")))):
            if len(w) > 3:
                word_firms[w.lower()].add(frn)
    queries = sorted(w for w, s in word_firms.items() if len(s) >= 5)
    network_names = sorted({clean(firms[n].get("name")) for n in networks if n in firms})
    surname_counts = collections.Counter(q["last"] for q in people)
    surnames = [s for s, _ in sorted(surname_counts.items(), key=lambda kv: (-kv[1], kv[0]))[:20]]
    search_counts = collections.Counter()

    def firm_hits(text, whole_word):
        t = text.lower()
        out = []
        for frn, f in firms.items():
            nm = clean(f.get("name"))
            hit = (t in {w.lower() for w in re.findall(r"[A-Za-z]+", nm)}) if whole_word else (t in nm.lower())
            if hit:
                out.append((nm.lower(), frn))
        return [frn for _, frn in sorted(out)]

    def search_reply(kind, q, hits):
        shown = hits[:LIST_PAGE]
        if kind == "firm":
            data = [{"URL": f"{BASE}/Firm/{h}", "Status": status_of(firms[h].get("regulatoryStatus")),
                     "Reference Number": h, "Type of business or Individual": "Firm",
                     "Name": clean(firms[h].get("name"))} for h in shown]
        else:
            data = [{"URL": f"{BASE}/Individuals/{h['irn']}", "Status": h["status"], "Reference Number": h["irn"],
                     "Type of business or Individual": "Individual", "Name": f"{h['first']} {h['last']}"} for h in shown]
        rel = f"services/V0.1/Search/{kind}/{slug(q)}.json"
        if rel in files:
            return
        put("Search", rel, reply(data, len(hits), "Ok. Search successful"), "/services/V0.1/Search",
            {"q": q, "type": kind})
        search_counts[kind] += 1

    for w in queries:
        search_reply("firm", w[0].upper() + w[1:], firm_hits(w, True))
    for nm in network_names:
        hits = firm_hits(nm, False)
        if hits:
            search_reply("firm", nm, hits)
    for s in surnames:
        search_reply("individual", s, [q for q in people if q["last"] == s])

    # Fallbacks (lowest priority): unknown FRN / IRN -> 200 with Data null;
    # any other search -> 404.
    null_body = reply(None, 0, "No data found", per_page=0)
    mappings.append({"priority": 100, "request": {"method": "GET", "urlPathPattern": r"/services/V0\.1/Firm/[^/]+(/.*)?"},
                     "response": {"status": 200, "jsonBody": null_body, "headers": {"Content-Type": "application/json"}}})
    mappings.append({"priority": 100, "request": {"method": "GET", "urlPathPattern": r"/services/V0\.1/Individuals/[^/]+(/.*)?"},
                     "response": {"status": 200, "jsonBody": null_body, "headers": {"Content-Type": "application/json"}}})
    mappings.append({"priority": 100, "request": {"method": "GET", "urlPath": "/services/V0.1/Search"},
                     "response": {"status": 404, "jsonBody": reply(None, 0, "No search result found", per_page=0),
                                  "headers": {"Content-Type": "application/json"}}})

    seed_sha = hashlib.sha256(open(args.seed_file, "rb").read()).hexdigest()
    manifest = collections.OrderedDict([
        ("mock", True),
        ("note", "Made-up test data shaped like the FCA Register API V0.1. Not register data. Do not commit."),
        ("generator", "generator/gen_mock.py"),
        ("generator_version", GENERATOR_VERSION),
        ("random_seed", seed_rng),
        ("seed_file", os.path.basename(args.seed_file)),
        ("seed_sha256", seed_sha),
        ("seed_firms", len(seed)),
        ("limit", args.limit),
        ("firms", len(firms)),
        ("firms_from_seed", len(firms) - len(created)),
        ("networks", len(networks)),
        ("network_records_created", len(created)),
        ("network_links_by_name_only_not_listed", name_only),
        ("appointed_representatives_current", sum(len(m["current"]) for m in members.values())),
        ("appointed_representatives_previous_from_seed", sum(len(m["previous"]) for m in members.values())),
        ("appointed_representatives_previous_made_up", made_up_previous),
        ("appointed_representatives_switched_network", sum(len(v) for v in moved_from.values())),
        ("appointed_representatives_joined_recently", len(joined_on)),
        ("network_moves_as_at", AS_AT.isoformat()),
        ("as_of", args.as_of.isoformat()),
        ("previous_as_of", BASE_AS_OF.isoformat() if later else None),
        ("changes", later["summary"] if later else None),
        ("people", len(people)),
        ("people_at_two_firms", sum(1 for q in people if len(q["firms"]) > 1)),
        ("search_queries", dict(search_counts)),
        ("files_per_endpoint", {e: counts[e] for e in ENDPOINTS}),
        ("files", len(files)),
        ("mappings", len(mappings)),
    ])
    return files, mappings, manifest


# ---------- a later snapshot ----------

def is_loaded(f):
    """As the build decides (build::is_loaded): in scope (any scope service) and current."""
    st = clean(f.get("regulatoryStatus")).lower()
    return bool(SCOPE_SERVICES & set(f.get("services") or [])) and st != "" and st not in REMOVED_STATUSES


def load_onboarded(path):
    """FRN -> Obsidian status from the mock Metabase list."""
    try:
        rows = json.load(open(path, encoding="utf-8"))
    except (OSError, ValueError) as e:
        sys.exit(f"--as-of needs the mock onboarded list {path} (make metabase-mock-data): {e}")
    return {clean(str(r.get("frn"))): clean(r.get("obsidian_status")).upper() for r in rows}


def apply_changes(args, firms, people, staff, members, joined_on):
    """The changes from BASE_AS_OF to args.as_of, made to the model in place
    (people moved, added and removed; firm statuses, services and dates set
    through "_" keys). Returns the network changes for the AR lists and a
    summary for the manifest. Every pick is from its own random stream and
    each firm takes part in at most one change."""
    r = rng_for(args.random_seed, "later", args.as_of)
    period = (args.as_of - BASE_AS_OF).days
    on = lambda: (args.as_of - datetime.timedelta(days=between(r, 0, period - 1))).strftime("%d/%m/%Y")
    onboarded = load_onboarded(args.onboarded)
    networks = {n for n, m in members.items() if n in firms and (m["current"] or m["previous"])}
    in_network = {a for m in members.values() for a in m["current"]}
    loaded = [frn for frn, f in firms.items() if not f.get("_created_network") and frn not in networks and is_loaded(f)]
    customers = sorted(frn for frn in loaded if onboarded.get(frn) == "CUSTOMER")
    others = sorted(frn for frn in loaded if frn not in onboarded)
    used = set()

    def movable(frn):
        """People only at this firm (so it's their workplace), in list order."""
        return [p for p in staff[frn] if p["firms"] == [frn]]

    def take(pool, n, need=0, ok=lambda f: True):
        """n unused firms from pool with at least `need` movable people."""
        choice = [f for f in pool if f not in used and len(movable(f)) >= need and ok(f)]
        r.shuffle(choice)
        if len(choice) < n:
            sys.exit(f"--as-of: only {len(choice)} firms to pick from, need {n}")
        out = sorted(choice[:n])
        used.update(out)
        return out

    def move(p, src, dst):
        staff[src].remove(p)
        p["firms"] = [dst]
        staff[dst].append(p)

    moves = []  # (irn, from, to)

    def single(srcs, dsts):
        for a, b in zip(srcs, dsts):
            p = pick(r, movable(a))
            move(p, a, b)
            moves.append((p["irn"], a, b))

    n = CHANGES["moves_customer_to_non_customer"]
    single(take(customers, n, 2), take(others, n))
    n = CHANGES["moves_non_customer_to_customer"]
    single(take(others, n, 2), take(customers, n))
    n = CHANGES["moves_other"]
    single(take(others, n, 2), take(others, n))
    teams = []
    for src, dst in zip(take(others, CHANGES["team_moves"], TEAM_SIZE + 1), take(others, CHANGES["team_moves"])):
        for p in movable(src)[:TEAM_SIZE]:
            move(p, src, dst)
            moves.append((p["irn"], src, dst))
        teams.append((src, dst))

    # Customers losing advisers (they leave the register) or gaining new ones.
    next_irn = len(people) + 1
    losing, gaining = [], []
    for frn in take(customers, CHANGES["customers_losing"], 6):
        gone = movable(frn)[: between(r, 3, 4)]
        for p in gone:
            staff[frn].remove(p)
            people.remove(p)
        losing.append((frn, len(gone)))

    def hire(frn, k):
        nonlocal next_irn
        for _ in range(k):
            p = {"irn": f"EXM{next_irn:05d}", "first": pick(r, FIRST_NAMES), "last": pick(r, SURNAMES),
                 "status": PERSON_STATUSES[0], "firms": [frn]}
            next_irn += 1
            people.append(p)
            staff[frn].append(p)

    for frn in take(customers, CHANGES["customers_gaining"]):
        k = between(r, 3, 4)
        hire(frn, k)
        gaining.append((frn, k))

    # Network moves, dated in the period (the AR lists' Effective and
    # Termination Dates).
    left = collections.defaultdict(dict)  # network -> {member: termination}
    for frn in take(sorted(in_network & set(loaded)), CHANGES["firms_left_network"]):
        net = next(n for n in sorted(networks) if frn in members[n]["current"])
        left[net][frn] = on()
        firms[frn]["_status"] = "Authorised"
    joined = collections.defaultdict(list)  # network -> [(member, effective)]
    customer_networks = sorted(n for n in networks if onboarded.get(n) == "CUSTOMER")
    # Networks with current ARs already: a collector run with --new-ars only
    # treats an AR as new against a network's earlier (non-empty) list.
    plain_networks = sorted(n for n in networks if n not in onboarded and members[n]["current"])
    das = [f for f in others if f not in in_network and status_of(firms[f].get("regulatoryStatus")) == "Authorised"]
    joiners = take(das, CHANGES["firms_joined_network"])
    for i, frn in enumerate(joiners):
        pool = customer_networks if i < CHANGES["joined_customer_network"] else plain_networks
        net = pick(r, pool)
        joined[net].append((frn, on()))
        firms[frn]["_status"] = "Appointed Representative"

    # New permissions: mortgage advice.
    perms = take(others, CHANGES["new_permissions"], ok=lambda f: "MORTGAGES" not in (firms[f].get("services") or []))
    for frn in perms:
        firms[frn]["_new_services"] = ["MORTGAGES"]

    # Newly authorised firms: appointed representatives of a network, placed
    # at an existing firm's postcode (so the postcode cache has it).
    placed = [f for f in loaded if f not in used and postcode_of(firms[f]) and town_of(firms[f])]
    new_firms = []
    for i in range(CHANGES["new_firms"]):
        frn = str(NEW_FRN_START + i)
        at = firms[pick(r, placed)]
        when = on()
        firms[frn] = {"regulatoryNumber": frn, "name": f"{pick(r, SURNAMES)} {pick(r, TRADING_WORDS)} Ltd",
                      "regulatoryStatus": "Appointed Representative", "network": None,
                      "address": f"{between(r, 1, 199)} {pick(r, STREETS)} {pick(r, STREET_TYPES)}",
                      "city": town_of(at), "postcode": postcode_of(at), "latitude": at.get("latitude"),
                      "longitude": at.get("longitude"), "website": "", "employeeCount": None,
                      "services": sorted(SCOPE_SERVICES), "_authorised_on": when}
        staff[frn] = []
        hire(frn, between(r, 2, 4))
        joined[pick(r, plain_networks)].append((frn, when))
        new_firms.append(frn)

    summary = collections.OrderedDict([
        ("people_moved", len(moves)),
        ("moves_customer_to_non_customer", CHANGES["moves_customer_to_non_customer"]),
        ("moves_non_customer_to_customer", CHANGES["moves_non_customer_to_customer"]),
        ("team_moves", [{"from": a, "to": b, "people": TEAM_SIZE} for a, b in teams]),
        ("customers_losing", [{"frn": f, "advisers": -k} for f, k in losing]),
        ("customers_gaining", [{"frn": f, "advisers": k} for f, k in gaining]),
        ("firms_left_network", sorted(f for d in left.values() for f in d)),
        ("firms_joined_network", sorted(joiners)),
        ("new_permissions", perms),
        ("new_firms", new_firms),
        ("people_added", sum(k for _, k in gaining) + sum(1 for p in people if p["firms"][0] in new_firms)),
        ("people_removed", sum(k for _, k in losing)),
    ])
    return {"left": left, "joined": joined, "summary": summary}


TODO = """# Mock FCA Register: what it leaves out, and why

This folder is **made-up test data** (`manifest.json` says `"mock": true`),
generated by `generator/gen_mock.py` from the internal seed. Firm names, FRNs,
statuses, networks, addresses, towns, postcodes and websites come from the
seed; everything else is invented. Don't commit it.

## Confirm on the live register

- **Client-facing headcount**: confirm on the live register. The spec has no
  field or endpoint for it, so the mock has none (nothing invented). Check
  where the number comes from on ~10 firms once the register is back.
- **A person's roles**: confirm on the live register. No endpoint in the spec
  lists them. `Individuals/{IRN}` keeps the spec's `"Roles & Activities"` key
  but leaves it `""`: its real format is unknown.
- `"Disciplinary History"` inside `Individuals/{IRN}` Details: left `""`
  (format unknown); `Individuals/{IRN}/DisciplinaryHistory` isn't generated.

## Guessed, because no sample shows it

- Replies for an **unknown FRN or IRN**: 200, `"Data": null`, Message
  `"No data found"`, Status `FSR-API-02-01-00`. The real Status code and
  Message for "not found" are unknown.
- **A page past the end** (`?pgnp=` beyond the last page) gets the same
  `"Data": null` reply. Note `src/collect` stops paging on null `Data`, but an
  `/AR` page shaped like `firm-ar-08.json` (an object of nulls) is not empty
  to it: follow `ResultInfo.Next` instead once the live behaviour is known.
- **Empty lists** (`Names`, `Requirements`, `Passports`, `Waivers`,
  `Exclusions`, `DisciplinaryHistory`): `"Data": []`, `per_page` `"0"`,
  `total_count` `"0"` (as `firm-ar-08.json` does for `/AR`).
- **Messages and Status codes** for endpoints without a sample
  (`Ok. Regulators found` etc.) follow the samples' pattern.
- **Search** returns only the first page (up to 20) with the full
  `total_count`; later search pages aren't mocked. Queries are a fixed list
  (`manifest.json` → `search_queries`); anything else is a 404.
- `Address` uses the **spec's 12 fields** (`Phone Number`, `Address Line 1-4`,
  `County`, `Country`, `URL`); `firm-address-04.json` shows only 4 of them.
  `Country` is `"United Kingdom"`, `County` is `""`.
- `Firm/{FRN}` uses the **full field list** of `firm-details-captured.json`
  (identical to the spec); `firm-details-03.json` is a trimmed subset.
- Phone numbers are written like `020 7946 0123` (the real register's format
  may differ).

## Left empty on purpose

- `Companies House Number`: no source in the seed, and a made-up number could
  belong to a real company.
- `DisciplinaryHistory`, `Requirements`, `Waivers`, `Exclusions`, `Passports`
  are empty for **every** firm: made-up enforcement actions or requirements
  would be false statements about real, named firms.

## Not modelled

- Networks named in the seed **without an FRN** (`manifest.json` →
  `network_links_by_name_only_not_listed`) aren't in any `/AR` list.
- **Recent network moves are made up**: about 3% of current members are
  shown as having switched from another network (left in the 12 months to
  `network_moves_as_at`, joined their seed network days later), and about
  2% as having joined in the last 6 months. The seed has no such history;
  these exist only so "recent changes" can be tested.
- Made-up previous appointed representatives use FRNs from `9900001` up
  (beyond any real FRN) and have no firm record: looking one up gives
  `"Data": null`.
- `CIS/{PRN}` (funds), `Requirements/{REQREF}/InvestmentTypes` and
  `Passports/{Country}/Permission` aren't generated (not needed here).
"""


def write(out, files, mappings, manifest):
    tmp = out.rstrip("/") + ".tmp"
    if os.path.exists(tmp):
        shutil.rmtree(tmp)
    for rel, body in sorted(files.items()):
        path = os.path.join(tmp, "__files", rel)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="\n") as fh:
            json.dump(body, fh, ensure_ascii=False, indent=2)
            fh.write("\n")
    os.makedirs(os.path.join(tmp, "mappings"))
    groups = collections.OrderedDict()
    for m in mappings:
        req = m["request"]
        path = req.get("urlPath") or req.get("urlPathPattern")
        if m["priority"] >= 100:
            key = "fallbacks"
        elif path.startswith("/services/V0.1/Search"):
            key = "search"
        elif path.startswith("/services/V0.1/Individuals"):
            key = "individuals"
        else:
            key = "firms"
        groups.setdefault(key, []).append(m)
    for key, ms in groups.items():
        with open(os.path.join(tmp, "mappings", f"{key}.json"), "w", encoding="utf-8", newline="\n") as fh:
            json.dump({"mappings": ms}, fh, ensure_ascii=False, indent=1)
            fh.write("\n")
    with open(os.path.join(tmp, "manifest.json"), "w", encoding="utf-8", newline="\n") as fh:
        json.dump(manifest, fh, ensure_ascii=False, indent=2)
        fh.write("\n")
    with open(os.path.join(tmp, "TODO.md"), "w", encoding="utf-8", newline="\n") as fh:
        fh.write(TODO)
    if os.path.exists(out):
        shutil.rmtree(out)
    os.rename(tmp, out)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--seed-file", default="data/mock-kit/seed/gtm-firms-firm-only.json")
    ap.add_argument("--limit", type=int, default=None, help="only the first N seed firms (plus their networks)")
    ap.add_argument("--random-seed", type=int, default=DEFAULT_RANDOM_SEED)
    ap.add_argument("--as-of", type=datetime.date.fromisoformat, default=BASE_AS_OF,
                    help=f"snapshot date (default {BASE_AS_OF}); a later one adds a month of made-up changes")
    ap.add_argument("--onboarded", default=DEFAULT_ONBOARDED,
                    help="mock Metabase list, for which firms are customers (--as-of only)")
    ap.add_argument("--out", dest="out_dir", default=None)
    args = ap.parse_args(argv)
    if args.as_of < BASE_AS_OF:
        ap.error(f"--as-of must be {BASE_AS_OF} or later")
    if args.as_of > BASE_AS_OF and args.limit is not None:
        ap.error("--as-of a later date needs every firm (no --limit)")
    args.out = args.out_dir or ("data/mock-fca" if args.as_of == BASE_AS_OF
                                else f"data/mock-fca-{args.as_of:%Y-%m}")
    if args.limit is not None and args.limit < 1:
        ap.error("--limit must be at least 1")
    files, mappings, manifest = build(args)
    write(args.out, files, mappings, manifest)
    print(f"{args.out} (as of {args.as_of}): {manifest['firms']} firms ({manifest['network_records_created']} network records created), "
          f"{manifest['people']} people, {manifest['files']} files, {manifest['mappings']} mappings")


if __name__ == "__main__":
    sys.exit(main())
