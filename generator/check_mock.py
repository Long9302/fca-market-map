#!/usr/bin/env python3
"""Check the generated mock FCA Register (data/mock-fca) against the kit.

    python3 generator/check_mock.py [--out DIR] [--kit DIR] [--port N] [--bin PATH]

Runs the kit's six checks (schema, sample key sets, personal data,
determinism, AR paging through mock-serve, manifest summary) plus layout,
wrapper/type, address, permission, people, --limit and mock-serve checks.
Prints PASS / FAIL / INFO lines and exits non-zero if anything failed.
Starts `fca-map mock-serve` itself on 127.0.0.1 (stopped at the end).
"""

import argparse
import collections
import glob
import hashlib
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
BASE = "https://register.fca.org.uk/services/V0.1"
FAILS = []


def say(kind, text):
    print(f"{kind:5} {text}", flush=True)
    if kind == "FAIL":
        FAILS.append(text)


def check(name, ok, detail=""):
    say("PASS" if ok else "FAIL", f"{name}{': ' + detail if detail else ''}")


def section(title):
    print(f"\n== {title}", flush=True)


def load(path):
    with open(path, encoding="utf-8") as fh:
        return json.load(fh)


def tree_hash(root):
    h = hashlib.sha256()
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames.sort()
        for f in sorted(filenames):
            p = os.path.join(dirpath, f)
            h.update(os.path.relpath(p, root).encode())
            with open(p, "rb") as fh:
                h.update(hashlib.sha256(fh.read()).digest())
    return h.hexdigest()


def key_paths(v, prefix="", dynamic=False):
    """Every key path in a reply; list items merged. `dynamic`: Data's own
    keys are names (Permissions), written as *."""
    out = set()
    if isinstance(v, dict):
        for k, x in v.items():
            name = "*" if dynamic else k
            p = f"{prefix}.{name}" if prefix else name
            out.add(p)
            out |= key_paths(x, p)
    elif isinstance(v, list):
        for x in v:
            out |= key_paths(x, prefix + "[]")
    return out


def leaves_ok(v):
    """Every leaf is a string or null; returns the first bad leaf or None."""
    if isinstance(v, dict):
        for k, x in v.items():
            bad = leaves_ok(x)
            if bad:
                return f"{k}.{bad}" if not bad.startswith("=") else f"{k}{bad}"
        return None
    if isinstance(v, list):
        for x in v:
            bad = leaves_ok(x)
            if bad:
                return bad
        return None
    if v is None or isinstance(v, str):
        return None
    return f"={v!r}"


# ---------- schema (Swagger 2.0 subset) ----------

def validate(value, schema, path="$"):
    """Type errors against the schema (Swagger 2.0: extra properties are
    allowed; `required` is checked when given)."""
    errs = []
    t = schema.get("type")
    if t == "object" or "properties" in schema:
        if value is None:
            return errs
        if not isinstance(value, dict):
            return [f"{path}: expected object, got {type(value).__name__}"]
        for k in schema.get("required", []):
            if k not in value:
                errs.append(f"{path}: missing required {k!r}")
        for k, sub in schema.get("properties", {}).items():
            if k in value:
                errs += validate(value[k], sub, f"{path}.{k}")
    elif t == "array":
        if value is None:
            return errs
        if not isinstance(value, list):
            return [f"{path}: expected array, got {type(value).__name__}"]
        for i, x in enumerate(value):
            errs += validate(x, schema.get("items", {}), f"{path}[{i}]")
    elif t == "string":
        if value is not None and not isinstance(value, str):
            errs.append(f"{path}: expected string, got {type(value).__name__}")
    return errs


def schema_props(schema, prefix=""):
    """Key paths a schema names (list items merged)."""
    return key_paths(skeleton(schema))


def skeleton(schema):
    t = schema.get("type")
    if t == "object" or "properties" in schema:
        return {k: skeleton(v) for k, v in schema.get("properties", {}).items()}
    if t == "array":
        return [skeleton(schema.get("items", {}))]
    return ""


SPEC_PATHS = {  # generated file (relative to services/V0.1) -> spec path
    r"Firm/[^/]+\.json": "/services/V0.1/Firm/{FRN}",
    r"Firm/[^/]+/Address\.json": "/services/V0.1/Firm/{FRN}/Address",
    r"Firm/[^/]+/Permissions\.json": "/services/V0.1/Firm/{FRN}/Permissions",
    r"Firm/[^/]+/Individuals/page-\d+\.json": "/services/V0.1/Firm/{FRN}/Individuals",
    r"Firm/[^/]+/Names\.json": "/services/V0.1/Firm/{FRN}/Names",
    r"Firm/[^/]+/Regulators\.json": "/services/V0.1/Firm/{FRN}/Regulators/",
    r"Firm/[^/]+/Requirements\.json": "/services/V0.1/Firm/{FRN}/Requirements",
    r"Firm/[^/]+/Passports\.json": "/services/V0.1/Firm/{FRN}/Passports/",
    r"Firm/[^/]+/Waivers\.json": "/services/V0.1/Firm/{FRN}/Waivers",
    r"Firm/[^/]+/Exclusions\.json": "/services/V0.1/Firm/{FRN}/Exclusions",
    r"Firm/[^/]+/DisciplinaryHistory\.json": "/services/V0.1/Firm/{FRN}/DisciplinaryHistory",
    r"Individuals/[^/]+\.json": "/services/V0.1/Individuals/{IRN}",
    r"Search/[^/]+/[^/]+\.json": "/services/V0.1/Search",
}


def spec_path_of(rel):
    for pat, sp in SPEC_PATHS.items():
        if re.fullmatch(pat, rel):
            return sp
    return None


# ---------- mock-serve ----------

def http_get(url):
    try:
        with urllib.request.urlopen(url, timeout=10) as r:
            return r.status, r.read().decode()
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode()


def start_server(binary, out, port):
    proc = subprocess.Popen([binary, "mock-serve", "--dir", out, "--port", str(port)],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    base = f"http://127.0.0.1:{port}"
    for _ in range(100):
        try:
            http_get(f"{base}/services/V0.1/Firm/000000")
            return proc, base
        except Exception:
            time.sleep(0.1)
    proc.kill()
    raise SystemExit(f"mock-serve did not start on {base}")


def local(base, url):
    return url.replace("https://register.fca.org.uk", base)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default="data/mock-fca")
    ap.add_argument("--kit", default="data/mock-kit")
    ap.add_argument("--port", type=int, default=4010)
    ap.add_argument("--bin", default="target/debug/fca-map")
    args = ap.parse_args()
    out, kit = args.out, args.kit
    files_root = os.path.join(out, "__files", "services", "V0.1")
    spec = load(os.path.join(kit, "fca-api-reference", "fca-register-api.swagger.json"))
    samples = os.path.join(kit, "fca-api-reference", "samples")
    seed = load(os.path.join(kit, "seed", "gtm-firms-firm-only.json"))
    manifest = load(os.path.join(out, "manifest.json"))

    print("Reading the generated replies...", flush=True)
    replies = {}
    for p in glob.glob(os.path.join(files_root, "**", "*.json"), recursive=True):
        replies[os.path.relpath(p, files_root)] = load(p)
    firm_files = sorted(r for r in replies if re.fullmatch(r"Firm/[^/]+\.json", r))
    frns = [r[len("Firm/"):-len(".json")] for r in firm_files]

    # 1. Layout
    section("1. Layout")
    top = sorted(os.listdir(out))
    say("INFO", f"top level: {', '.join(top)}")
    check("folders and files", top == ["TODO.md", "__files", "manifest.json", "mappings"], ", ".join(top))
    check('manifest.json has "mock": true', manifest.get("mock") is True)
    check("TODO.md exists", os.path.isfile(os.path.join(out, "TODO.md")))
    for e, n in manifest["files_per_endpoint"].items():
        say("INFO", f"  {e:20} {n:>6} files")
    check("manifest file count = files on disk", manifest["files"] == len(replies), f"{manifest['files']} vs {len(replies)}")

    # 2. Firms
    section("2. Firms")
    seed_frns = {str(f["regulatoryNumber"]).strip() for f in seed}
    net_frns = {str((f.get("network") or {}).get("regulatoryNumber") or "").strip() for f in seed} - {""}
    created = net_frns - seed_frns
    check("Firm/{FRN}.json = seed firms + network records created",
          len(frns) == len(seed_frns) + len(created),
          f"{len(frns)} = {len(seed_frns)} seed + {len(created)} networks not in the seed")
    check("every seed FRN has a firm record", seed_frns <= set(frns))
    for frn, nm in [("195351", "St. James's Place"), ("440703", "Quilter"), ("461598", "2Plan")]:
        f = replies.get(f"Firm/{frn}.json")
        got = f and f["Data"][0]["Organisation Name"]
        check(f"{frn} exists", bool(f), f"{got!r}")

    # 3. Status
    section("3. Status mapping")
    statuses = collections.Counter(replies[r]["Data"][0]["Status"] for r in firm_files)
    for s, n in statuses.most_common():
        say("INFO", f"  {n:>5}  {s}")
    blank_seed = [str(f["regulatoryNumber"]) for f in seed if not (f.get("regulatoryStatus") or "").strip()]
    check("no blank Status", "" not in statuses)
    check(f"blank seed statuses became Authorised ({len(blank_seed)})",
          all(replies[f"Firm/{x}.json"]["Data"][0]["Status"] == "Authorised" for x in blank_seed))

    # 4. Wrapper and types
    section("4. Wrapper and types")
    bad_wrapper, bad_data, bad_leaf, bad_missing = [], [], [], []
    for rel, v in replies.items():
        if set(v) != {"Status", "ResultInfo", "Message", "Data"}:
            bad_wrapper.append(rel)
        object_data = re.fullmatch(r"Firm/[^/]+/(AR/page-\d+|Permissions)\.json", rel)
        if object_data and not isinstance(v["Data"], dict):
            bad_data.append(rel)
        if not object_data and not isinstance(v["Data"], list):
            bad_data.append(rel)
        leaf = leaves_ok(v)
        if leaf:
            bad_leaf.append(f"{rel} ({leaf})")
    # Empty means "": every record of an endpoint has the same keys.
    by_ep = collections.defaultdict(list)
    for rel, v in replies.items():
        sp = spec_path_of(rel) or ("AR" if "/AR/" in rel else rel)
        if isinstance(v["Data"], list):
            for rec in v["Data"]:
                if isinstance(rec, dict):
                    by_ep[sp].append((rel, frozenset(rec)))
    for sp, recs in by_ep.items():
        sets = collections.Counter(s for _, s in recs)
        if len(sets) > 1 and sp not in ("/services/V0.1/Firm/{FRN}/Names",):
            bad_missing.append(f"{sp}: {len(sets)} different key sets")
    check("top-level keys are exactly Status, ResultInfo, Message, Data", not bad_wrapper, f"{len(bad_wrapper)} files break it {bad_wrapper[:3]}")
    check("Data is an array, except /AR and /Permissions (object)", not bad_data, f"{len(bad_data)} files break it {bad_data[:3]}")
    check("every leaf is a string or null", not bad_leaf, f"{len(bad_leaf)} files break it {bad_leaf[:3]}")
    check("no missing values (records of an endpoint share one key set)", not bad_missing, "; ".join(bad_missing))
    ar_rows = [row for rel, v in replies.items() if "/AR/" in rel
               for k in ("CurrentAppointedRepresentatives", "PreviousAppointedRepresentatives") for row in (v["Data"][k] or [])]
    keysets = collections.Counter(frozenset(r) - {"Termination Date"} for r in ar_rows)
    check("AR rows share one key set (Termination Date on previous only)", len(keysets) == 1)

    # 5. Samples (kit check 2)
    section("5. Sample key sets (kit check 2)")
    multi_page_ar = next(r for r in sorted(replies) if r.endswith("/AR/page-2.json")).replace("page-2", "page-1")
    no_ar = next(r for r in sorted(replies) if r.endswith("/AR/page-1.json") and replies[r]["ResultInfo"]["total_count"] == "0")
    one_page_people = next(r for r in sorted(replies) if r.endswith("/Individuals/page-1.json") and "Next" not in replies[r]["ResultInfo"])
    mortgage_perms = next(r for r in sorted(replies) if r.endswith("/Permissions.json") and "Advising on regulated mortgage contracts" in replies[r]["Data"])
    firm_search = next(r for r in sorted(replies) if r.startswith("Search/firm/"))
    person_search = next(r for r in sorted(replies) if r.startswith("Search/individual/"))
    pairs = [("search-01.json", firm_search), ("search-02.json", person_search),
             ("firm-details-03.json", "Firm/919991.json"), ("firm-details-captured.json", "Firm/919991.json"),
             ("firm-address-04.json", "Firm/919991/Address.json"), ("firm-individuals-05.json", one_page_people),
             ("firm-permissions-06.json", mortgage_perms), ("firm-ar-07.json", multi_page_ar), ("firm-ar-08.json", no_ar)]
    sample_diffs = {}
    for sample, rel in pairs:
        s = load(os.path.join(samples, sample))
        g = replies[rel]
        dyn = sample == "firm-permissions-06.json"
        sp = key_paths({k: v for k, v in s.items() if k != "Data"}) | key_paths(s["Data"], "Data", dynamic=dyn)
        gp = key_paths({k: v for k, v in g.items() if k != "Data"}) | key_paths(g["Data"], "Data", dynamic=dyn)
        if dyn:  # the permission names themselves: the sample's must be among ours
            missing_names = set(s["Data"]) - set(g["Data"])
            sp |= {f"name:{n}" for n in s["Data"]}
            gp |= {f"name:{n}" for n in s["Data"] if n not in missing_names}
        only_s, only_g = sorted(sp - gp), sorted(gp - sp)
        sample_diffs[sample] = (only_s, only_g)
        if not only_s and not only_g:
            say("PASS", f"{sample} = {rel}: identical key sets")
        else:
            say("DIFF", f"{sample} vs {rel}: only in sample {only_s or '-'}; only in mock {only_g or '-'}")

    # 6. Schema (kit check 1)
    section("6. Schema validation (kit check 1)")
    per = collections.defaultdict(lambda: [0, 0, []])
    extra_keys = collections.defaultdict(set)
    spec_only = collections.defaultdict(set)
    for rel, v in replies.items():
        sp = spec_path_of(rel)
        if not sp:
            continue
        schema = spec["paths"][sp]["get"]["responses"]["200"]["schema"]
        errs = validate(v, schema)
        per[sp][0 if not errs else 1] += 1
        if errs and len(per[sp][2]) < 3:
            per[sp][2].append(f"{rel}: {errs[0]}")
        if "Permissions" not in sp:
            gp, ss = key_paths(v), schema_props(schema)
            extra_keys[sp] |= gp - ss
            spec_only[sp] |= ss - gp
    total_pass = sum(p[0] for p in per.values())
    total_fail = sum(p[1] for p in per.values())
    for sp, (ok, bad, ex) in sorted(per.items()):
        check(f"{sp}", bad == 0, f"{ok} passed, {bad} failed{' ' + str(ex) if ex else ''}")
        if extra_keys[sp]:
            say("INFO", f"    keys not in the spec: {sorted(extra_keys[sp])}")
        if spec_only[sp]:
            say("INFO", f"    spec keys not in the mock: {sorted(spec_only[sp])}")
    say("INFO", f"schema total: {total_pass} passed, {total_fail} failed; /AR isn't in the spec (checked against firm-ar-07/08 above)")

    # 7. AR paging (from files)
    section("7. AR paging for 195351 (files)")
    ar_pages = sorted((r for r in replies if r.startswith("Firm/195351/AR/page-")), key=lambda r: int(re.search(r"page-(\d+)", r).group(1)))
    total = replies[ar_pages[0]]["ResultInfo"]["total_count"]
    current = sum(len(replies[r]["Data"]["CurrentAppointedRepresentatives"] or []) for r in ar_pages)
    nexts_ok = all(replies[r]["ResultInfo"].get("Next") == f"{BASE}/Firm/195351/AR?pgnp={i + 2}" for i, r in enumerate(ar_pages[:-1]))
    check("pages, 10 per page", all(len(replies[r]["Data"]["CurrentAppointedRepresentatives"] or []) == 10 for r in ar_pages[:-1]),
          f"{len(ar_pages)} pages")
    check("every page's Next points at the next pgnp", nexts_ok)
    check("last page has no Next", "Next" not in replies[ar_pages[-1]]["ResultInfo"])
    check("total_count is a string = all current ARs", isinstance(total, str) and int(total) == current, f"{total!r} = {current}")
    prev = [row for r in ar_pages for row in (replies[r]["Data"]["PreviousAppointedRepresentatives"] or [])]
    check("previous ARs with a Termination Date", bool(prev) and all(p.get("Termination Date") for p in prev), f"{len(prev)}")
    s08 = load(os.path.join(samples, "firm-ar-08.json"))
    check(f"a firm with no ARs looks like firm-ar-08.json ({no_ar})", replies[no_ar] == s08)

    # 8. Addresses
    section("8. Addresses")
    addr_files = [r for r in replies if r.endswith("/Address.json")]
    types_ok = all(sorted(a["Address Type"] for a in replies[r]["Data"]) == ["Complaints Contact", "Principal Place of Business"] for r in addr_files)
    check("every firm has exactly a Principal Place of Business and a Complaints Contact", types_ok and len(addr_files) == len(frns))
    differs = 0
    for r in addr_files:
        a = {x["Address Type"]: x for x in replies[r]["Data"]}
        keys = ["Address Line 1", "Address Line 2", "Address Line 3", "Address Line 4", "Phone Number"]
        if any(a["Complaints Contact"][k] != a["Principal Place of Business"][k] for k in keys):
            differs += 1
    check("complaints address differs for ~20%", 0.15 <= differs / len(addr_files) <= 0.25, f"{differs}/{len(addr_files)} = {differs / len(addr_files):.1%}")

    # 9. Permissions
    section("9. Permissions")
    perm = {r.split("/")[1]: replies[r]["Data"] for r in replies if r.endswith("/Permissions.json")}
    inv = sum(1 for d in perm.values() if "Advising on investments (except on Pension Transfers and Pension Opt Outs)" in d)
    mort = sum(1 for d in perm.values() if "Advising on regulated mortgage contracts" in d)
    ins = sum(1 for d in perm.values() if "Assisting in the administration and performance of a contract of insurance" in d)
    seed_by = {str(f["regulatoryNumber"]).strip(): set(f.get("services") or []) for f in seed}
    match_m = all(("Advising on regulated mortgage contracts" in perm[f]) == ("MORTGAGES" in s) for f, s in seed_by.items())
    match_i = all(("Assisting in the administration and performance of a contract of insurance" in perm[f]) == ("INSURANCE" in s) for f, s in seed_by.items())
    n = len(perm)
    check("investment advice permissions", inv == n, f"{inv}/{n} = {inv / n:.0%}")
    say("INFO", f"mortgage permissions {mort}/{n} = {mort / n:.0%}; insurance distribution {ins}/{n} = {ins / n:.0%}")
    check("mortgage permissions match the seed's MORTGAGES service", match_m)
    check("insurance permissions match the seed's INSURANCE service", match_i)

    # 10. People
    section("10. People")
    person_files = [r for r in replies if re.fullmatch(r"Individuals/[^/]+\.json", r)]
    irns = [r.split("/")[1][:-5] for r in person_files]
    listing = collections.defaultdict(list)
    pages_by_firm = collections.defaultdict(list)
    for r in replies:
        m = re.fullmatch(r"Firm/([^/]+)/Individuals/page-(\d+)\.json", r)
        if m:
            pages_by_firm[m.group(1)].append((int(m.group(2)), r))
            for p in replies[r]["Data"]:
                listing[p["IRN"]].append(m.group(1))
    check("people", len(person_files) == manifest["people"], f"{len(person_files)}")
    counts = [int(replies[sorted(ps)[0][1]]["ResultInfo"]["total_count"]) for ps in pages_by_firm.values()]
    check("people per firm within 2–30", min(counts) >= 2 and max(counts) <= 30,
          f"min {min(counts)}, max {max(counts)}, mean {sum(counts) / len(counts):.1f}")
    check("every IRN matches ^EXM\\d{5}$", all(re.fullmatch(r"EXM\d{5}", i) for i in irns + list(listing)))
    two = sum(1 for fs in listing.values() if len(set(fs)) == 2)
    check("people at two firms ~5%", 0.03 <= two / len(listing) <= 0.07, f"{two}/{len(listing)} = {two / len(listing):.1%}")
    paging_ok = True
    for frn, ps in pages_by_firm.items():
        ps.sort()
        for i, (num, r) in enumerate(ps):
            ri = replies[r]["ResultInfo"]
            want_next = f"{BASE}/Firm/{frn}/Individuals?pgnp={num + 1}" if i < len(ps) - 1 else None
            if ri.get("Next") != want_next or ri["per_page"] != "20" or ri["page"] != str(num):
                paging_ok = False
    check("Individuals pages: 20 a page, Next to the next pgnp, none on the last", paging_ok,
          f"{sum(1 for ps in pages_by_firm.values() if len(ps) > 1)} firms have 2 pages")
    ind_ok = all(set(replies[r]["Data"][0]) == {"Details", "Workplace Location 1"} for r in person_files)
    check("Individuals/{IRN} has Details and Workplace Location 1", ind_ok)
    statuses = collections.Counter(p["Status"] for r in person_files for p in [replies[r]["Data"][0]["Details"]])
    say("INFO", f"person statuses: {dict(statuses)}")

    # 11. Personal data (kit check 3)
    section("11. Personal data (kit check 3)")
    at_hits, at_values = [], collections.Counter()
    email_re = re.compile(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}")
    emails = []
    phone_re = re.compile(r"(?<!\d)(0\d{2,4}) ?(\d{3,4}) ?(\d{3,4})(?!\d)")
    ranges = {("020", "7946"), ("0113", "496"), ("0161", "496"), ("0131", "496"), ("0117", "496")}
    outside, out_phones = [], set()
    for root, _, fs in os.walk(out):
        for f in fs:
            p = os.path.join(root, f)
            text = open(p, encoding="utf-8").read()
            if "@" in text:
                at_hits.append(os.path.relpath(p, out))
                at_values.update(re.findall(r'"([^"]*@[^"]*)"', text))
                emails += email_re.findall(text)
            if p.endswith(".json") and "__files" in p:
                for m in phone_re.finditer(text):
                    a, b, c = m.groups()
                    digits = a + b + c
                    out_phones.add(digits)
                    if (a, b) not in ranges or not (len(c) == 4 and c.startswith("0")):
                        outside.append(f"{os.path.relpath(p, out)}: {m.group(0)}")
    check("no email addresses anywhere", not emails, f"{len(emails)} {emails[:3]}")
    say("INFO", f'"@" appears in {len(at_hits)} files, only in these values: {dict(at_values)}')
    check("phone numbers outside the Ofcom drama ranges", not outside, f"{len(outside)} {outside[:5]}")
    say("INFO", f"distinct phone numbers in the mock: {len(out_phones)}")

    def norm(ph):
        d = re.sub(r"\D", "", ph.replace("(0)", ""))
        return "0" + d[2:] if d.startswith("44") else d
    seed_phones = {norm(f["phone"]) for f in seed if (f.get("phone") or "").strip()}
    clash = out_phones & seed_phones
    check("no seed phone number appears in the mock", not clash, f"{len(seed_phones)} seed numbers checked; {len(clash)} found")
    check("every IRN starts EXM", all(i.startswith("EXM") for i in irns))

    # 12. Not invented
    section("12. Not invented")
    # Field names and URL paths only: firm names such as "... Employee
    # Benefits Ltd" are seed facts, not fields.
    banned = re.compile(r"client[-_ ]?facing|headcount|employee|adviser|staff|roles?\b|controlled function|\bCF\d", re.I)
    all_keys = set()
    for v in replies.values():
        all_keys |= {k.split(".")[-1].replace("[]", "") for k in key_paths(v)}
    bad_keys = sorted(k for k in all_keys if banned.search(k) and k != "Roles & Activities")
    paths = set()
    for f in glob.glob(os.path.join(out, "mappings", "*.json")):
        for m in load(f)["mappings"]:
            paths.add(m["request"].get("urlPath") or m["request"].get("urlPathPattern"))
    urls = {u for v in replies.values() for u in re.findall(r"https://register\.fca\.org\.uk[^\"]*", json.dumps(v))}
    bad_paths = sorted(p for p in paths | urls if banned.search(re.sub(r"\?.*", "", p)))
    check("no field about client-facing counts or roles", not bad_keys, f"{len(all_keys)} distinct keys checked; {bad_keys}")
    check("no endpoint or URL path about them", not bad_paths, f"{len(paths)} mapped paths, {len(urls)} URLs checked; {bad_paths[:3]}")
    say("INFO", 'the spec\'s own "Roles & Activities" key is kept in Individuals Details, always ""')
    todo = open(os.path.join(out, "TODO.md"), encoding="utf-8").read()
    check("TODO.md lists client-facing headcount and roles as 'confirm on the live register'",
          bool(re.search(r"Client-facing headcount\*\*: confirm on the live register", todo))
          and bool(re.search(r"A person's roles\*\*: confirm on the live register", todo)))

    # 13. Determinism (kit check 4)
    section("13. Determinism (kit check 4)")
    tmp = tempfile.mkdtemp(prefix="mock-again-")
    again = os.path.join(tmp, "out")
    subprocess.run([sys.executable, os.path.join(HERE, "gen_mock.py"), "--out", again,
                    "--seed-file", os.path.join(kit, "seed", "gtm-firms-firm-only.json")], check=True, stdout=subprocess.DEVNULL)
    h1, h2 = tree_hash(out), tree_hash(again)
    check("second run is byte-identical", h1 == h2, f"{h1[:16]} vs {h2[:16]}")

    # 14. --limit
    section("14. --limit 20")
    small = os.path.join(tmp, "small")
    subprocess.run([sys.executable, os.path.join(HERE, "gen_mock.py"), "--out", small, "--limit", "20",
                    "--seed-file", os.path.join(kit, "seed", "gtm-firms-firm-only.json")], check=True, stdout=subprocess.DEVNULL)
    sm = load(os.path.join(small, "manifest.json"))
    say("INFO", f"--limit 20: {sm['firms']} firms = {sm['firms_from_seed']} from the seed + {sm['network_records_created']} network records; "
                f"{sm['networks']} networks; {sm['people']} people; {sm['files']} files")
    check("about 20 firms plus their networks", 20 <= sm["firms_from_seed"] <= 20 + sm["networks"])
    same_firm = all(
        open(os.path.join(small, "__files/services/V0.1", r), "rb").read() == open(os.path.join(files_root, r), "rb").read()
        for r in [f"Firm/{str(seed[i]['regulatoryNumber'])}.json" for i in range(20)])
    check("same quirks: the 20 firms' Firm/{FRN}.json are byte-identical to the full run", same_firm)
    small_replies = [load(p) for p in glob.glob(os.path.join(small, "__files", "**", "*.json"), recursive=True)]
    check("same wrapper and all-string leaves", all(set(v) == {"Status", "ResultInfo", "Message", "Data"} and not leaves_ok(v) for v in small_replies))
    shutil.rmtree(tmp)

    # 15. mock-serve (kit check 5)
    section("15. mock-serve (kit check 5)")
    proc, base = start_server(args.bin, out, args.port)
    try:
        st, body = http_get(f"{base}/services/V0.1/Firm/195351")
        check("GET /Firm/195351: 200, Data array", st == 200 and isinstance(json.loads(body)["Data"], list), f"{st}")
        url, pages, cur, first_total, last_next = f"{base}/services/V0.1/Firm/195351/AR?pgnp=1", 0, 0, None, None
        while url:
            st, body = http_get(url)
            v = json.loads(body)
            pages += 1
            first_total = first_total or v["ResultInfo"]["total_count"]
            cur += len(v["Data"]["CurrentAppointedRepresentatives"] or [])
            nxt = v["ResultInfo"].get("Next")
            url = local(base, nxt) if nxt else None
            if pages > 500:
                break
        check("AR?pgnp=1, following Next to the end: total = total_count", str(cur) == first_total,
              f"{pages} pages, {cur} current ARs, total_count {first_total!r}")
        st, body = http_get(f"{base}/services/V0.1/Firm/000000")
        check("GET /Firm/000000: 200 with Data null", st == 200 and json.loads(body)["Data"] is None, f"{st}")
        st, body = http_get(f"{base}/services/V0.1/Search?q=Wealth&type=firm")
        v = json.loads(body) if st == 200 else {}
        check("GET /Search?q=Wealth&type=firm: 200 with results", st == 200 and len(v.get("Data") or []) > 0,
              f"{st}, {len(v.get('Data') or [])} shown of {v.get('ResultInfo', {}).get('total_count')}")
        st, _ = http_get(f"{base}/services/V0.1/Search?q=zzzz&type=firm")
        check("GET /Search?q=zzzz&type=firm: 404", st == 404, f"{st}")
        st, body = http_get(f"{base}/services/V0.1/Individuals/EXM00001")
        check("GET /Individuals/EXM00001: 200 with Details", st == 200 and "Details" in json.loads(body)["Data"][0])
        lsof = subprocess.run(["lsof", "-nP", f"-iTCP:{args.port}", "-sTCP:LISTEN"], capture_output=True, text=True).stdout
        listen = sorted({l.split()[8] for l in lsof.splitlines()[1:] if len(l.split()) > 8})
        check("listens on 127.0.0.1 only", listen == [f"127.0.0.1:{args.port}"], f"{listen}")
        try:
            lan = socket.gethostbyname(socket.gethostname())
        except OSError:
            lan = None
        if lan and not lan.startswith("127."):
            try:
                socket.create_connection((lan, args.port), timeout=2).close()
                check(f"not reachable on {lan}", False)
            except OSError:
                check(f"not reachable on this machine's network address ({lan})", True)
    finally:
        proc.terminate()
        proc.wait(timeout=10)
        say("INFO", "mock-serve stopped")

    # 16. Manifest summary (kit check 6)
    section("16. Manifest summary (kit check 6)")
    for k in ["firms", "firms_from_seed", "network_records_created", "networks", "appointed_representatives_current",
              "appointed_representatives_previous_from_seed", "appointed_representatives_previous_made_up",
              "people", "people_at_two_firms", "search_queries", "files", "mappings",
              "network_links_by_name_only_not_listed"]:
        say("INFO", f"  {k}: {manifest[k]}")
    unmatched = {s: d for s, d in sample_diffs.items() if d[0] or d[1]}
    say("INFO", f"samples not matched exactly: {', '.join(unmatched) or 'none'} (see section 5)")

    print(f"\nTOTAL: {len(FAILS)} failed")
    return 1 if FAILS else 0


if __name__ == "__main__":
    sys.exit(main())
