#!/usr/bin/env python3
"""Writes firms.json and people.json: the invented demo data for
`fca-map build --demo`. Deterministic: rerun to regenerate.

Everything here is made up. Firm IDs are DEMO-F001... and networks
DEMO-N001/2 (never numeric, so they can't match a real FRN), IRNs start DEMO, names are
"Demo ..." firms and people surnamed Example, Sample, Placeholder and so on.
Coordinates are invented points near real district centres (no postcodes).

Two snapshots a month apart (2026-10-15 and 2026-11-15) with 15 moves,
5 joiners and 5 leavers between them, plus one adviser who left a firm and
joined another 116 days later (recorded as left + joined, not moved).
"""

import json
import random
from datetime import date, timedelta
from pathlib import Path

HERE = Path(__file__).parent
rng = random.Random(20261115)

PREVIOUS, AS_OF = "2026-10-15", "2026-11-15"
IN_SCOPE = ["ADVISORY", "RETIREMENT_PLANNING", "INVESTMENT"]

# (region, district, ONS district code, lat, lon): centres to jitter around.
PLACES = [
    ("London", "City of London", "E09000001", 51.515, -0.092),
    ("London", "Westminster", "E09000033", 51.500, -0.135),
    ("South East", "Brighton and Hove", "E06000043", 50.830, -0.140),
    ("South East", "Reading", "E06000038", 51.455, -0.970),
    ("South West", "Bristol, City of", "E06000023", 51.455, -2.590),
    ("South West", "Exeter", "E07000041", 50.720, -3.530),
    ("East of England", "Cambridge", "E07000008", 52.205, 0.120),
    ("East of England", "Norwich", "E07000148", 52.630, 1.295),
    ("West Midlands", "Birmingham", "E08000025", 52.480, -1.900),
    ("East Midlands", "Nottingham", "E06000018", 52.950, -1.150),
    ("Yorkshire and The Humber", "Leeds", "E08000035", 53.800, -1.550),
    ("Yorkshire and The Humber", "York", "E06000014", 53.960, -1.080),
    ("North West", "Manchester", "E08000003", 53.480, -2.240),
    ("North West", "Liverpool", "E08000012", 53.410, -2.980),
    ("North East", "Newcastle upon Tyne", "E08000021", 54.975, -1.610),
    ("Wales", "Cardiff", "W06000015", 51.480, -3.180),
    ("Scotland", "City of Edinburgh", "S12000036", 55.950, -3.190),
    ("Scotland", "Glasgow City", "S12000049", 55.860, -4.250),
    ("Northern Ireland", "Belfast", "N09000003", 54.600, -5.930),
]
SOUTH = {"London", "South East", "South West", "East of England", "Wales"}

TREES = [
    "Alder", "Birch", "Cedar", "Damson", "Elder", "Fir", "Ginkgo", "Hazel", "Juniper", "Larch",
    "Maple", "Nutmeg", "Olive", "Pine", "Quince", "Rowan", "Spruce", "Tamarind", "Upas", "Walnut",
    "Yew", "Aspen", "Beech", "Cherry", "Dogwood", "Elm", "Fig", "Gorse", "Holly", "Ivy",
    "Jasmine", "Kauri", "Laurel", "Magnolia", "Nettle", "Oak", "Poplar", "Redwood", "Sycamore", "Teak",
]
SUFFIXES = ["Wealth Ltd", "Financial Planning Ltd", "Advisers LLP", "Private Clients Ltd", "Retirement Planning Ltd"]
FIRST = [
    "Ada", "Ben", "Cara", "Dev", "Eve", "Finn", "Gita", "Hal", "Isla", "Jon", "Kai", "Lena", "Max",
    "Nia", "Omar", "Pia", "Quin", "Rosa", "Sam", "Tia", "Uma", "Vic", "Wyn", "Xena", "Yara", "Zac",
]
SURNAMES = ["Example", "Sample", "Placeholder", "Fictional", "Madeup", "Testperson", "Dummy", "Notreal"]

ADVISER = "CF30 Customer"
DIRECTOR = "SMF3 Executive Director"
COMPLIANCE = "SMF16 Compliance Oversight"

# Current (2026-11-15) advisers per firm, firm 1 first: one 50+, two 11-50,
# four 6-10, fifteen 2-5, fifteen with 1, three with none.
ADVISERS = [55, 14, 12, 8, 7, 6, 6] + [rng.randint(2, 5) for _ in range(15)] + [1] * 15 + [0, 0, 0]
# Mixed: accountancy, legal or software. Corporate advisory (firms 3 and
# 30) is listed but doesn't make a firm mixed.
MIXED = {3: ["CORPORATE_ADVISORY"], 7: ["ACCOUNTANT"], 12: ["LEGAL"], 18: ["SOFTWARE"],
         25: ["ACCOUNTANT"], 30: ["CORPORATE_ADVISORY", "LEGAL"]}
# Firm 7: an accountancy with 90 staff of whom one is an adviser.
ADVISERS[6] = 1
ADVISERS[23] = 6
ADVISERS[39] = 2

NETWORKS = [("DEMO-N001", "Demo North Network Ltd"), ("DEMO-N002", "Demo South Network Ltd")]


def frn(i):
    return f"DEMO-F{i:03d}"


def jitter(lat, lon):
    return round(lat + rng.uniform(-0.03, 0.03), 5), round(lon + rng.uniform(-0.045, 0.045), 5)


def date_between(a, b):
    d0, d1 = date.fromisoformat(a), date.fromisoformat(b)
    return (d0 + timedelta(days=rng.randint(0, (d1 - d0).days))).isoformat()


firms, places = [], {}
for i in range(1, 41):
    place = PLACES[(i * 7) % len(PLACES)]
    region, district, code, lat, lon = place
    lat, lon = jitter(lat, lon)
    # Firms 23-38: appointed representatives of a network (north or south).
    is_ar = 23 <= i <= 38
    # Every demo firm offers the three scope services (others aren't loaded).
    services = IN_SCOPE + MIXED.get(i, []) + rng.sample(["INSURANCE", "MORTGAGES", "OTHER"], rng.randint(0, 2))
    staff = 90 if i == 7 else 140 if i == 1 else ADVISERS[i - 1] * 2 + rng.randint(1, 6)
    net = NETWORKS[1] if region in SOUTH else NETWORKS[0]
    firms.append({
        "id": f"demo-{i}",
        "regulatoryNumber": frn(i),
        "name": f"Demo {TREES[i - 1]} {'Accountants & Wealth LLP' if i == 7 else SUFFIXES[i % len(SUFFIXES)]}",
        "type": "firm",
        "regulatoryStatus": "Appointed Representative" if is_ar else "Authorised",
        "network": {"name": net[1], "regulatoryNumber": net[0]} if is_ar else None,
        "fcaUrl": None,
        "address": None,
        "city": district,
        "postcode": None,
        "latitude": lat,
        "longitude": lon,
        # Ofcom's range for drama (01632 960000-960999): never a real line.
        # Every fifth firm has no phone.
        "phone": None if i % 5 == 0 else f"01632 960{i:03d}",
        "website": f"https://example.com/demo-{TREES[i - 1].lower()}",
        "linkedIn": None,
        "yearFounded": rng.randint(1985, 2022),
        "employeeCount": staff,
        "services": services,
    })
    places[frn(i)] = {"region": region, "district": district, "district_code": code}
for (net_frn, name), place in zip(NETWORKS, [PLACES[14], PLACES[3]]):
    region, district, code, lat, lon = place
    lat, lon = jitter(lat, lon)
    firms.append({
        "id": f"demo-{net_frn}", "regulatoryNumber": net_frn, "name": name, "type": "firm",
        "regulatoryStatus": "Authorised", "network": None, "fcaUrl": None, "address": None,
        "city": district, "postcode": None, "latitude": lat, "longitude": lon, "phone": None,
        "website": None, "linkedIn": None, "yearFounded": 2004, "employeeCount": 60,
        "services": IN_SCOPE + ["MORTGAGES", "INSURANCE"],
    })
    places[net_frn] = {"region": region, "district": district, "district_code": code}

people, roles, previous = [], [], []
names = iter(f"{f} {s}" for s in SURNAMES for f in FIRST)


def person(status="Active"):
    irn = f"DEMO{len(people) + 1:04d}"
    people.append({"irn": irn, "name": next(names), "status": status})
    return irn


def role(irn, at, name, cf, start, end=None, in_previous=True):
    r = {"irn": irn, "frn": at, "role": name, "is_client_facing": cf,
         "status": "Inactive" if end else "Active", "effective_from": start, "effective_to": end}
    roles.append(r)
    if in_previous:
        previous.append({k: r[k] for k in ("irn", "frn", "role", "is_client_facing")} | {"status": "Active"})


# Current advisers, firm by firm. The first adviser of each directly
# authorised firm is also its director (two roles, one person).
adviser_slots = []  # (irn, frn)
directors = set()
for i, n in enumerate(ADVISERS, start=1):
    for k in range(n):
        irn = person()
        adviser_slots.append((irn, frn(i)))
        if k == 0 and not 23 <= i <= 38:
            directors.add(irn)
            role(irn, frn(i), DIRECTOR, False, date_between("2008-01-01", "2020-12-31"))
# Compliance officers (not client-facing) at the larger firms and networks.
for at in [frn(i) for i in range(1, 19)] + [n for n, _ in NETWORKS] * 2:
    role(person(), at, COMPLIANCE, False, date_between("2012-01-01", "2024-12-31"))

slots = adviser_slots[:]
rng.shuffle(slots)
# Directors and firm 7's lone adviser stay put; movers and joiners are
# advisers only.
slots = [s for s in slots if s[1] != frn(7) and s[0] not in directors]
movers, joiners = slots[:15], slots[15:20]
firm_choices = [frn(i) for i in range(1, 41)]
moved_from = {}
for k, (irn, to) in enumerate(movers):
    # One mover leaves firm 38, which then has no advisers.
    # Firm 39 never has anyone (no role data, so no adviser count).
    src = frn(38) if k == 0 else rng.choice([f for f in firm_choices if f not in (to, frn(39))])
    moved_from[irn] = src
for irn, at in adviser_slots:
    if irn in moved_from:
        left_on = date_between("2026-10-16", "2026-11-05")
        role(irn, moved_from[irn], ADVISER, True, date_between("2015-01-01", "2023-12-31"), left_on)
        joined_on = (date.fromisoformat(left_on) + timedelta(days=rng.randint(0, 9))).isoformat()
        role(irn, at, ADVISER, True, joined_on, in_previous=False)
    elif (irn, at) in joiners:
        role(irn, at, ADVISER, True, date_between("2026-10-16", "2026-11-14"), in_previous=False)
    else:
        role(irn, at, ADVISER, True, date_between("2010-01-01", "2026-09-30"))
# Leavers: advisers in the previous snapshot only.
for _ in range(5):
    irn = person("Inactive")
    at = rng.choice(firm_choices[:22])
    role(irn, at, ADVISER, True, date_between("2012-01-01", "2022-12-31"), date_between("2026-10-16", "2026-11-14"))
# Left firm 10 on 2026-07-10 and joined firm 20 on 2026-11-03 (116 days
# later). The register still showed the old role in October (it lagged),
# so it is in the previous snapshot; the gap makes it left + joined.
gap = person()
role(gap, frn(10), ADVISER, True, "2014-03-01", "2026-07-10")
role(gap, frn(20), ADVISER, True, "2026-11-03", in_previous=False)
# The previous snapshot shows ended roles as they were then: active.
previous.sort(key=lambda r: (r["irn"], r["frn"], r["role"]))

(HERE / "firms.json").write_text(json.dumps(firms, indent=2) + "\n")
(HERE / "people.json").write_text(json.dumps({
    "note": "Invented demo data for `fca-map build --demo`; written by generate.py. Not real firms or people.",
    "as_of": AS_OF,
    "previous_snapshot": {"date": PREVIOUS, "roles": previous},
    "people": people,
    "roles": roles,
    "places": places,
}, indent=2) + "\n")
cf_now = sum(1 for r in roles if r["is_client_facing"] and not r["effective_to"])
print(f"{len(firms)} firms, {len(people)} people, {len(roles)} roles ({cf_now} current advisers), "
      f"{len(previous)} roles in the previous snapshot")
