# UK adviser market map (fca-map)

A tool for Obsidian's go-to-market team: every UK financial advice firm on one map, searchable by firm, person, FRN, town or postcode, with each firm's contact details, network, advisers and Obsidian customer status, plus call lists and "why now" notifications.

It is built on the FCA Financial Services Register. The Register's developer portal was down while this was built, so the tool currently runs on two stand-ins:

- **Seed data:** an internal list of 4,171 IFA firms from the GTM map (December 2025). Real firms, but a year old and IFA-only.
- **Mock FCA data:** a generated copy of the FCA Register API, built from the seed, with **invented people and phone numbers**. It exercises the full pipeline (collect, build, app) exactly as the real API will.

Switching to the real Register is a configuration change, not a code change (see [Switching to the real FCA Register](#switching-to-the-real-fca-register)).

> **Internal use only.** Never commit anything in `data/`, never put the data in a personal account, personal cloud drive or AI chat tool, and don't share data or exports outside the team.

---

## How it works

```
FCA Register API ──► fca-map collect ──► data/raw*.sqlite      every reply, as returned
(4 requests/second)                          │
                                             ▼
postcodes.io ─────►  fca-map build   ──► data/market*.sqlite   tables, search index, map locations
Metabase (customers)                         │
                                             ▼
                     fca-map serve   ──► web app (React)        search, map, firm pages, overview, export
```

- **collect** only fetches and saves. It never fetches a URL it already has, so a crash or restart costs nothing. (A dated `--snapshot` is the exception: it fetches everything again, kept apart from other snapshots.)
- **build** turns saved replies into clean tables in seconds, without calling the FCA again.
- **serve** is read-only and listens on 127.0.0.1 only. The app never contacts the FCA.

---

## Setup

Requirements: macOS or Linux, Rust (via [rustup](https://rustup.rs)), Node 20.19+ or 22.12+, Python 3 (for the mock generators) and git.

```bash
git clone <repo URL> fca-market-map
cd fca-market-map
make setup                 # fetches Rust crates, installs web dependencies, copies .env.example to .env
                           # if there is none, and downloads the map boundaries and places
mkdir -p data              # data/ is git-ignored
```

Then fill in the values you need in `.env` (see Settings).

Put the seed file at `data/gtm-firms-firm-only.json` (from Ron, via company storage). For the mock, also put the mock kit at `data/mock-kit/` (it holds its own copy of the seed in `data/mock-kit/seed/`).

The commands below are `make` targets. To run `fca-map` itself, use `cargo run --release -- <command>` (for example `cargo run --release -- collect --help`); the binary is built at `target/release/fca-map`.

---

## Running it

| Command | What it does |
|---|---|
| `make build` | builds `data/market.sqlite` from the seed (looks up postcodes once, then uses the cache) |
| `make dev` | runs the app on the **seed** data: open http://localhost:5173 |
| `make mock-data` | generates the mock FCA Register into `data/mock-fca/` |
| `make mock-serve` | serves the mock FCA API on 127.0.0.1:4010 |
| `make dev-mock` | runs the app on the **mock FCA** data (banner: "Mock FCA data") |
| `make demo`, then `make dev DB=data/demo.sqlite` | builds and runs the app on a small invented demo database (`data/demo.sqlite`) |

`make dev` serves the API on 127.0.0.1:3000 and the app on :5173 (which proxies `/api` to :3000). It keeps running; stop it with Ctrl+C. Restart it after any change to Rust code. A rebuilt database is picked up without a restart (it is reopened for every request). Front-end changes reload by themselves.

### Building the mock version end to end

```bash
make build                # data/market.sqlite from the seed: the collector takes its FRNs from it
make mock-data            # generate the mock FCA Register into data/mock-fca/
make collect-mock         # starts the mock on 127.0.0.1:4010 for the run, collects into data/raw-mock.sqlite
make build-mock           # data/market-mock.sqlite, with the mock Metabase customer list
make dev-mock
```

`make collect-mock` sets `FCA_BASE_URL` for you, prints `collect --plan` first, and never writes to `data/raw.sqlite`. `make build-mock` uses only the postcode cache in `data/raw.sqlite` (`--offline`) and generates the mock Metabase list if it is missing.

For the Notifications page, which compares two monthly snapshots (10 Nov and 10 Dec 2026), also run `make collect-mock-snapshots` before `make build-mock`. `make check-mock` expects both runs.

---

## Checks

| Command | What it checks |
|---|---|
| `make test` | `cargo fmt --check`, `cargo clippy` (warnings are errors) and `cargo test`: Rust unit and integration tests (FCA client, collector, build, search, API) |
| `cd web && npm test` | front-end tests |
| `make check` | rebuilds `data/market.sqlite` from scratch (the old one is kept as `data/market.sqlite.prev`) and checks 210 expected values (counts, search, API, no data in git) |
| `make check-mock` | checks 128 key counts of the existing `data/raw-mock.sqlite` and `data/market-mock.sqlite` (it does not rebuild them: run the mock steps above first) |
| `make check-demo` | rebuilds `data/demo.sqlite` and checks it |

Run `make check` after every change. The expected values sit at the top of `scripts/check.sh`; update them deliberately when the data or rules change.

---

## Settings (`.env`)

| Setting | Purpose |
|---|---|
| `FCA_AUTH_EMAIL`, `FCA_AUTH_KEY` | your own FCA Register API credentials (each person registers their own; the mock needs none) |
| `FCA_BASE_URL` | defaults to the real Register; for the mock (`make mock-serve`) set it to `http://127.0.0.1:4010/services/V0.1/` |
| `FCA_MOCK_RATE` | request rate for 127.0.0.1/localhost **only** (default 200 a second). Any other host is always held at 4 requests a second |
| `ONBOARDED_SOURCE` | where the Obsidian customer list comes from: `mock`, `file` or `metabase`. Unset: not loaded |
| `ONBOARDED_MOCK_FILE` | for `mock`: the generated list (default `data/metabase-mock/out/metabase/onboarded-firms.json`) |
| `ONBOARDED_FILE` | for `file`: a JSON or CSV file with the Metabase question's columns |
| `METABASE_URL`, `METABASE_CARD_ID`, `METABASE_API_KEY` | for `metabase`: the real Metabase question ("Onboarded firms by FRN"), from Ron |
| `ADVISER_MOVES_ENABLED` | shows notifications about named advisers moving firm. Unset: on for mock data, off for the real Register until approved |
| `MOVEMENT_ENABLED` | serves adviser movements from the real database (also needs people data). Default `false` |
| `CHECKIN_WINDOW_DAYS` | customer anniversary check-ins are due within this many days either side of a sign-up anniversary (default 30) |
| `EVENTS_FILE` | adviser events CSV for event notifications. `make build` and `make build-mock` set it to `data/events-sample.csv` (invented sample) |

Never commit `.env`. The API keys are never logged or stored anywhere else.

---

## Switching to the real FCA Register

1. Register for an API key at https://register.fca.org.uk/Developer/s/ and put it in `.env`. Remove `FCA_BASE_URL`.
2. **Read the API terms of use.** If they restrict bulk collection or sales use, stop and tell Ron.
3. Run the day-1 checks below on 10 firms (`cargo run --release -- collect --limit 10`).
4. `cargo run --release -- collect --plan` prints the number of requests and the time at 4 a second. Agree it with Ron.
5. Collect, then `make build`, then `make dev`. `make collect` reads its FRNs from `data/frns.txt` (one per line; `make collect FRNS=<file>` for another file). To collect every firm in `data/market.sqlite`, run `cargo run --release -- collect` instead.

### Request budget

Measured on the mock: one request per firm for each of details, addresses, permissions and other names; one per page of 20 people; one per person; one per page of 10 network members.

| | Requests | Time at 4/second |
|---|---|---|
| Full collection, current scope (measured on the mock: 155 networks, 4,111 firms, 18,763 people) | 39,680 | about 2h 45m |
| Optional extras (`--extras`: regulators, requirements, passports, waivers, exclusions, disciplinary history) | about 6–7 per firm | about 1h 45m–2h more |

`collect --plan` can't see extra pages or people before firms are fetched, so on an empty store it shows only the first page of each list (20,710 requests for the current scope).

The real Register may have more people per firm than the mock, which adds one request per extra person.

### Day-1 checks still to do on the real Register

- Terms of use: any daily or monthly cap, and whether bulk use for sales is allowed.
- Client-facing count: confirm that a person's "Workplace Location" means a customer-facing role, on 10 firms checked against the Register website. Adviser counts are labelled "unconfirmed" until then.
- People's roles: confirm what the "Roles & Activities" endpoint returns (senior manager functions would identify decision-makers).
- Paging and empty-page shapes, and the "not found" replies (see `data/mock-fca/TODO.md`).
- Whether a firm's "System Timestamp" changes whenever anything about it changes (it would make monthly refreshes much faster).

---

## Refreshing

The app reads only the local database, so refreshing is a background job. The proposed schedule:

| How often | What | Size |
|---|---|---|
| Daily | network appointed-representative lists, and the Metabase customer list | about 300 requests, 1–2 minutes |
| Weekly | every firm's people list, plus details of new people | about 4,200 requests, 17–20 minutes |
| Monthly | full collection | about 40,000 requests, under 3 hours |

Only the monthly run exists today (`collect --snapshot YYYY-MM-DD`; the build compares the latest two snapshots). The daily and weekly runs aren't built yet. The API has no "what changed" feed, so changes are found by comparing snapshots. A machine that runs these on a schedule is still to be agreed with Ron.

---

## Data rules and handling

- `data/` holds the seed, the mock kits, the mock outputs and every database. It is git-ignored and must never be committed.
- Data is collected only from the FCA Register API and postcodes.io. No other websites (no directories, LinkedIn or firm websites).
- Individuals' phone numbers and emails are not published by the FCA and are not collected.
- The mock contains invented people (IRNs start `EXM`) and fictional phone numbers only. Its numbers are never market facts.
- At handover, give Ron the `data/` folder through company storage and delete your local copies.

---

## Known limitations

- **The seed is IFA-focused and a year old.** For example, 11 of 20 well-known wealth managers (including Rathbones, Evelyn Partners and RBC Brewin Dolphin) are not in it. The live collection is needed for a complete market.
- **Seed locations were unreliable**, so every postcode is looked up again with postcodes.io. Locations are a firm's registered address, not where its advisers or clients are.
- **Seed headcount and founding year proved wrong** and are not used.
- **Scope:** all current firms listing advisory, retirement planning or investment services. Once FCA data is available, scope should use each firm's actual permissions.
- **Obsidian status** currently comes from a mock Metabase list. If a refresh fails, the last good copy is kept and marked as out of date.
- The tool runs on one laptop. Sharing it with the team needs hosting.

---

## Project layout

```
src/            Rust: FCA client, collector, build, geocoding, search, API server, mock servers
web/            React + TypeScript front end (Vite)
generator/      mock FCA Register and Metabase generators, and the mock kit's checks
scripts/        acceptance checks (check.sh, check_mock.sh, check_demo.sh), the mock collect
                script, and the map boundary and places downloads
tests/fixtures/ sample FCA replies (no real people)
data/           all data and databases (never committed)
```
