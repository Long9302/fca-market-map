# UK adviser market map: project report

All figures were recomputed on 11 December 2026 from the current code and data. Each table names its source:

- **seed DB:** `data/market.sqlite`, rebuilt by `make check` that day.
- **seed file:** `data/gtm-firms-firm-only.json`.
- **build_stat:** the `build_stat` table in the seed DB.
- **data_issue:** the `data_issue` table in the seed DB.
- **mock run:** a full collection against the mock FCA Register into a temporary store.

Market facts come only from the seed DB. The mock is used only to describe what the pipeline was tested on. The report names no people. Example firms are given by FRN, apart from networks and well-known brands.

## 1. Summary

**What was built.** `fca-map`, a Rust tool with three steps:

- **collect:** fetches the FCA Register API into a store of raw replies.
- **build:** turns those replies, the seed and postcodes.io lookups into one SQLite database.
- **serve:** a read-only API behind a React app with search, a map, firm pages, an overview, Best prospects, check-ins, notifications and CSV export.

**Key numbers (seed DB)**

| | |
|---|---|
| Seed firms in the file | 4,171 |
| Loaded (current firms in scope) | 4,005 |
| ... directly authorised (not networks) | 2,373 |
| ... appointed representatives (ARs) | 1,583 |
| ... directly authorised firms that are networks | 49 |
| Network records added from AR links | 106 |
| Firms in the database | 4,111 |
| Networks | 155 (128 with linked members) |
| ARs linked to a network | 1,552 of 1,583 (98.0%) |
| Firms placed on the map | 3,879 of 4,005 seed firms (96.9%) |
| Pure advice firms | 3,684 (92.0%) |
| Best prospects (`make check`) | 3,032 (1,913 DA, 1,119 AR) |
| Full live collection, measured on the mock | 39,680 requests, about 2h 45m at 4 a second |

**Main caveat.** The FCA developer portal was down for the whole project, so every market fact comes from the seed:

- It is an internal list from the GTM map, last updated December 2025, so it is a year old.
- It covers IFAs only (`type` is `IFA` on all 4,171 rows).
- 11 of 19 well-known wealth firms checked by name, including Rathbones, are not in it at all.

The full pipeline was tested end to end against a generated mock of the FCA Register. Switching to the live Register is a configuration change.

## 2. How the data was gathered

| Source | What it is | Used for |
|---|---|---|
| **Seed** (`data/gtm-firms-firm-only.json`) | 4,171 UK IFA firms from the dataset behind the internal GTM map, last updated December 2025 (from the seed's own README). Rows are loaded with `source = 'gtm_seed'`. | Every market fact in this report |
| **postcodes.io** | Every seed postcode is looked up again, because the seed's coordinates proved unreliable (section 6). Results are cached in `data/raw.sqlite`, so a rebuild makes 0 requests (`make check`: 3,706 postcodes, all from the cache). | Map position, region and local authority district |
| **Mock FCA Register** (`generator/gen_mock.py` → `data/mock-fca/`, served by `fca-map mock-serve` on 127.0.0.1:4010) | A generated copy of the Register API, built from the seed, with invented people (IRNs start `EXM`) and fictional phone numbers. It covers 4,277 firms (the 4,171 seed firms plus 106 network records) and 19,547 people, plus a second monthly snapshot (10 Dec 2026) with invented changes. | Testing collect, build and the app end to end, including paging, snapshots and notifications. Its numbers are never market facts. |
| **Mock Metabase** (`generator/gen_metabase.py`, served by `fca-map mock-metabase` on 127.0.0.1:4020) | A made-up "Onboarded firms by FRN" list: 170 rows picked at random from the seed (155 customers, 12 signing up, 3 former). It includes 10 FRNs not in the market list, to test the unmatched path. | Testing Obsidian customer status, Win back/Expand, check-ins and the stale-data warning |

**Replacing the stand-ins:**
- **FCA Register:** clear `FCA_BASE_URL` and set `FCA_AUTH_EMAIL` and `FCA_AUTH_KEY` in `.env`.
- **Metabase:** set `ONBOARDED_SOURCE=metabase` with `METABASE_URL`, `METABASE_CARD_ID` and `METABASE_API_KEY`.

No code changes are needed for either. The collector holds any non-local host to 4 requests a second.

## 3. Scope rules

Both rules live in `in_scope()` and `REMOVED_STATUSES` in `src/build/mod.rs`. Counts come from the seed file and the seed DB.

| Rule | Keeps | Removed |
|---|---|---|
| **Status:** current firms only | `Authorised` (2,422) and `Appointed Representative` (1,583) | **166:** 77 "No longer registered as an Appointed Representative", 57 "No longer authorised", 27 "Authorised - applied to cancel", 5 with no status |
| **Service:** advisory, retirement planning or investment (any one) | 4,005 | **0:** every seed firm lists INVESTMENT |

The service rule removes nothing today because of INVESTMENT. It is kept in one function so it can switch to FCA permissions once live data exists (section 11).

## 4. Market facts (seed DB)

### Firms by type

| Type | Firms |
|---|---:|
| Directly authorised (not a network) | 2,373 |
| Appointed representative | 1,583 |
| Network, in the seed as a directly authorised firm | 49 |
| Network, added from AR links (not a seed row) | 106 |
| **Total** | **4,111** |

Of the 155 networks, 128 have at least one linked AR, 91 of them only one. 27 have no linked ARs.

### Top 10 networks by linked member firms

| # | Network | FRN | Member firms |
|---:|---|---|---:|
| 1 | St. James's Place | 195351 | 836 |
| 2 | 2Plan | 461598 | 103 |
| 3 | Quilter (FRN 440703) | 440703 | 101 |
| 4 | Openwork | 408285 | 64 |
| 5 | Sense Network | 465124 | 61 |
| 6 | ValidPath | 197107 | 56 |
| 7 | Best Practice IFA Group | 223112 | 38 |
| 8 | M&G Wealth | 584256 | 35 |
| 9 | The On-Line Partnership | 192638 | 30 |
| 10 | Vision Independent Financial Planning | 487395 | 20 |

St. James's Place alone accounts for 53.9% of linked ARs (836 of 1,552). Quilter is spread over four FRNs: 101 + 13 + 5 + 4 = 123 linked members, plus 6 that can't be linked (section 6).

### Firms by region (postcodes.io region of each seed firm's postcode)

| Region | Firms | Share |
|---|---:|---:|
| South East | 646 | 16.1% |
| London | 500 | 12.5% |
| South West | 432 | 10.8% |
| North West | 412 | 10.3% |
| East of England | 410 | 10.2% |
| West Midlands | 302 | 7.5% |
| Scotland | 280 | 7.0% |
| East Midlands | 279 | 7.0% |
| Yorkshire and The Humber | 273 | 6.8% |
| Wales | 159 | 4.0% |
| North East | 115 | 2.9% |
| Northern Ireland | 71 | 1.8% |
| Not placed (section 5) | 126 | 3.1% |
| **Total** | **4,005** | |

### Pure advice vs advice plus other services

A firm is "pure advice" unless its services include accountancy, legal or software. Corporate advisory, insurance and mortgages don't count.

| | Firms | Share |
|---|---:|---:|
| Pure advice | 3,684 | 92.0% |
| Advice + legal | 176 | 4.4% |
| Advice + software | 65 | 1.6% |
| Advice + accountancy | 44 | 1.1% |
| Advice + accountancy and legal | 26 | 0.6% |
| Other combinations | 10 | 0.2% |
| **Advice + other services, total** | **321** | **8.0%** |

### Services offered (share of 4,005 firms; a firm can list several)

| Service | Firms | Share |
|---|---:|---:|
| Investment | 4,005 | 100.0% |
| Retirement planning | 3,898 | 97.3% |
| Advisory | 3,477 | 86.8% |
| Insurance | 3,286 | 82.0% |
| Mortgages | 2,566 | 64.1% |
| Corporate advisory | 1,799 | 44.9% |
| Other | 1,393 | 34.8% |
| Legal | 210 | 5.2% |
| Accountancy | 76 | 1.9% |
| Software | 75 | 1.9% |

## 5. How complete the data is

### Fill rate per field (4,005 loaded seed firms)

| Field | Filled | Share | Notes |
|---|---:|---:|---|
| Address | 4,004 | 100.0% | |
| Website | 4,001 | 99.9% | Matched by name in the seed; some belong to another company (section 6) |
| Town | 3,908 | 97.6% | |
| Postcode | 3,890 | 97.1% | 3,883 valid; 7 invalid |
| Phone | 3,348 | 83.6% | Firm switchboard numbers only |
| LinkedIn | 2,651 | 66.2% | Matched by name; 268 aren't company pages |
| Email | 0 | 0% | The seed has no email field, and no FCA Register endpoint returns an email address, for firms or people (mock kit's API reference). Not collectable from the allowed sources. |
| Adviser (client-facing) count | 0 | 0% | Awaiting the FCA Register's people data. The seed's headcount is never used as a client-facing count. |
| Companies House number, authorised since | 0 | 0% | Come from the FCA Register's firm details |

### Placed on the map (build_stat)

| | Firms |
|---|---:|
| Placed at their own postcode | 3,854 |
| Placed at the nearest live postcode (theirs is terminated) | 25 |
| **Placed** | **3,879 (96.9%)** |
| Not placed: no postcode in the seed | 115 |
| Not placed: invalid postcode (e.g. a bare number) | 7 |
| Not placed: postcode not found by postcodes.io | 4 |
| **Not placed (seed firms)** | **126** |

The 106 added network records have no address, so they are never placed. That makes 232 unplaced firms in all.

## 6. Data problems found

| Problem | Count | Example | Source |
|---|---:|---|---|
| **Seed location more than 1 km from its postcode** | 1,622 of 3,879 compared (41.8%) | FRN 627831: the seed point is 691 km from its Ipswich postcode | build_stat, data_issue |
| **Several postcodes in one field** | 361 | e.g. "SK12 2NA; SK6 6AF" | data_issue |
| **... of which more than 50 km apart** | 81 (351 compared, 10 not comparable) | FRN 789217: 720 km between IV31 (Moray) and EC2M (London) | data_issue |
| **... placed at the second postcode** (first not found) | 1 | | build_stat |
| **Cross-border postal towns** | 6 | 2 firms with postal town "Chester" whose postcodes are in Flintshire, Wales. Also 1 "Liverpool" in Flintshire, 1 "Oswestry" in Wrexham, and 2 Berwick-upon-Tweed (England) firms with Scottish TD postcodes | seed DB (town vs postcodes.io region) |
| **Network link with no FRN, inferred from the name** | 41 links | 35 St. James's Place ARs named the network without its FRN | network_member |
| **Network name matching several networks** | 6 ARs not linked | "Quilter" matches 4 network FRNs | data_issue |
| **AR naming itself as its network** | 4 | FRN 649925 | data_issue |
| **Status/network conflict** (directly authorised, but a network is named) | 4 | FRN 207663: Authorised, network "Openwork" | data_issue |
| **ARs with no network at all** | 21 | | seed file |
| **Website or LinkedIn matched to the wrong company** | Not countable exactly. Signals: 12 websites shared by firms not in the same network (59 firms); 31 LinkedIn pages shared by unrelated firms (81 firms); 36 LinkedIn pages with foreign company suffixes (-inc, -llc, -corp, -gmbh, -pty) | A UK IFA linked to a US "-inc" company page | seed DB |
| **Headcount and founding year unreliable** | Headcount on all 4,005; year founded on 2,073 | Headcount maxes at 88 for any firm; Fairstone Group (FRN 188596), a national firm, shows 35; 19 of 49 seed networks show 5 or fewer; 22 firms "founded" before 1900 | seed_extra |
| **"Other" service label** | 1,393 firms (34.8%) | A catch-all with no meaning: kept in the database and CSV, hidden in the app | firm_service |

#### Seed location error, by distance (build_stat)

| Distance | Firms |
|---|---:|
| 0–1 km | 2,257 |
| 1–5 km | 1,027 |
| 5–20 km | 346 |
| 20–100 km | 162 |
| Over 100 km | 87 |

Headcount and founding year were removed from the app and API. They are kept only in `seed_extra`, as an audit trail.

### Coverage gaps (19 name searches of the seed file and the seed DB)

| Result | Firms |
|---|---|
| **Not in the seed at all (11)** | Rathbones, Investec, Evelyn Partners, Brewin Dolphin / RBC Brewin Dolphin, Quilter Cheviot, Charles Stanley, Tilney, Saunderson House, AFH, Söderberg, Tenet |
| In the seed but not loaded (closed) | Canaccord Genuity Wealth Management |
| Only as a network record | Succession Wealth (one member) |
| Loaded | Fairstone, Ascot Lloyd, Lighthouse, Atomos, one Kingswood firm (two others are cancelling), five Perspective firms plus a Perspective network |

Most of the large discretionary wealth managers are missing. The live Register, with firm discovery, is needed for a complete market.

## 7. What a location means

A firm's map point is the postcode of the address the seed holds for it. When FCA data arrives, it becomes the Register's principal place of business. Either way it is **a registered address, not where the firm's advisers work or where its clients are**. Network ARs are placed at their own address, not the network's, and a national firm appears as a single point. Regional counts therefore measure registered offices, not advice capacity.

## 8. The FCA Register API

**Endpoints:**
- **Used:** `Firm/{FRN}`, `/Address`, `/Permissions`, `/Names`, `/Individuals` (paged, 20 a page), `/AR` (networks' appointed representatives, paged, 10 a page) and `Individuals/{IRN}`.
- **Optional, with `--extras`:** `/Regulators`, `/Requirements`, `/Passports`, `/Waivers`, `/Exclusions` and `/DisciplinaryHistory`.

### Measured request budget (mock run, current scope: 155 networks, 4,111 firms, 18,763 people)

| Endpoint | Requests |
|---|---:|
| `Firm/{FRN}/AR` (pages) | 282 |
| `Firm/{FRN}` | 4,111 |
| `Firm/{FRN}/Address` | 4,111 |
| `Firm/{FRN}/Permissions` | 4,111 |
| `Firm/{FRN}/Names` | 4,111 |
| `Firm/{FRN}/Individuals` (pages) | 4,191 |
| `Individuals/{IRN}` | 18,763 |
| **Total** | **39,680 (0 errors)** |
| **Time at 4 a second** | **9,920 s ≈ 2h 45m** |

- **Plan vs real:** `collect --plan` on an empty store predicts 20,710 requests (1h 26m). It can't see extra pages or people until firms are fetched.
- **Extras:** about 6–7 requests per firm, adding about 1h 45m–2h.
- **Real data:** if live firms have more people than the mock, each extra person adds one request.

### Rate limit, retries and restarts (`src/fca/mod.rs`, `src/collect/`)

- **Rate:** a steady 4 requests a second (governor), plus a hard cap of 50 in any 10 seconds, for any host other than 127.0.0.1/localhost. Faster rates are refused for real hosts.
- **Retries** (backon, exponential with jitter, 500 ms doubling to at most 30 s):
  - **429:** up to 10 retries, honouring `Retry-After` up to 5 minutes.
  - **5xx, timeouts and connection failures:** up to 5 retries.
- **Failures aren't stored:** a reply that still fails after its retries is not saved, so the next run asks again.
- **Restarts:** every final reply is saved by URL in the raw store before moving on, and saved URLs are never fetched again. A crash or Ctrl+C costs nothing. A dated `--snapshot` fetches everything again, kept apart from other snapshots.
- **Key safety:** the API key is held only in memory and never logged.

**What the mock proved:**
- The crawl completes: 39,680 replies, 0 errors.
- Paging joins up: 155 networks needed 282 AR pages, and 4,111 firms needed 4,191 people pages.
- The build turns raw replies into firms, people and roles.
- Two monthly snapshots produce notifications.
- Restarts skip saved URLs, and the real store is never written by a mock run.

It cannot prove the live Register's exact reply shapes, terms or data volumes (section 10).

## 9. Checks

All suites were run on 11 December 2026 and all passed.

| Suite | Result |
|---|---|
| `cargo test` | 211 passed |
| `npm test` (web) | 328 passed |
| `make check` (seed: rebuilds `data/market.sqlite`, then counts, search, API, map files, nothing in git) | 210 / 210 |
| `make check-mock` (mock stores and database) | 128 / 128 |
| `make check-demo` (invented demo database) | 27 / 27 |

**Hand comparison against the seed.** `scripts/compare_seed_api.py` picks random firms per category and compares each seed record field by field with what the API serves. The categories are:
- ARs linked by FRN
- directly authorised firms
- multiple postcodes
- name-inferred network links

The closed-firm category no longer applies, since closed firms aren't loaded.

Three random samples covered 12 firms and 108 fields: **100 the same, 8 changed on purpose** (for example the first of several postcodes used, or a network inferred from its name), **0 different**.

**People can only be checked against the live Register.** The mock's people are invented, so names, roles and adviser counts can't be verified until live data exists.

## 10. Still to confirm on the live Register (day-1 checks)

- **Terms of use:** any daily or monthly cap, and whether bulk use for sales is allowed.
- **Client-facing count method:** whether a person's "Workplace Location" means a customer-facing role. Check 10 firms against the Register website. Until then, adviser counts are labelled "unconfirmed".
- **Roles and senior managers:** what the roles endpoint returns, and whether senior manager functions identify decision-makers.
- **Paging shapes:** page sizes, the last and empty pages, and the "not found" replies (listed in `data/mock-fca/TODO.md`).
- **System Timestamp:** whether it changes whenever anything about a firm changes. If it does, monthly refreshes could skip unchanged firms.

## 11. What I'd do next (in priority order)

1. **Get an FCA API key and run the live collection.** Run the day-1 checks on 10 firms, `collect --plan`, then the full collection (about 40,000 requests, under 3 hours).
2. **Firm discovery beyond the seed.** Use networks' AR lists (`--new-ars`) and name searches to find firms the seed lacks, such as the 11 missing wealth managers.
3. **Switch scope to FCA permissions** (in `in_scope()`), instead of the seed's service labels.
4. **Connect the real Metabase** customer list (`ONBOARDED_SOURCE=metabase`).
5. **Scheduled refreshes, with notifications from the differences:**
   - daily network AR lists (about 300 requests)
   - weekly people lists (about 4,200)
   - monthly full collection (about 40,000)

   Only the monthly snapshot run exists today.
6. **CRM and contact-history link by FRN**, so call lists show past contact.
7. **Hosting for the team.** It runs on one laptop today.
8. **A data-protection decision on adviser-movement tracking** before it is turned on for real data (`ADVISER_MOVES_ENABLED`, `MOVEMENT_ENABLED`).
9. **A compliant data provider if direct adviser contacts are needed.** The Register publishes no personal emails or phone numbers.

## 12. Data handling

- **`data/` holds:**
  - the seed
  - the mock kits (`data/mock-kit/`, `data/metabase-mock/`) and generated mocks (`data/mock-fca/`, `data/mock-fca-2026-12/`)
  - the raw reply stores (`raw.sqlite`, which is also the postcode cache, and `raw-mock.sqlite`)
  - the built databases (`market.sqlite`, `market-mock.sqlite`, `demo.sqlite`)
  - the sample events file
- **Never committed:** `data/`, `.env`, `*.sqlite` and data JSON files are git-ignored. `make check` confirms that git tracks no data or `.env` file.
- **Collection sources:** data is collected only from the FCA Register API and postcodes.io. No individual emails or phone numbers are collected.
- **Handover:** the `data/` folder goes to Ron through company storage, and local copies are then deleted.
