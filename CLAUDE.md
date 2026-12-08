# fca-market-map

UK adviser market map from the FCA Register. Intern project, 4 days.

## Stack (fixed, don't substitute)
- Rust back end, one binary `fca-map` with clap commands: collect, build, serve
- tokio, reqwest, governor (4 req/s), backon (retry 429/5xx), serde/serde_json,
  rusqlite (bundled, FTS5), axum + tower-http, dotenvy, csv, tracing
- Tests: cargo test, wiremock, insta. cargo fmt + clippy clean.
- Front end: web/ with Vite + React + TypeScript, maplibre-gl + react-map-gl,
  supercluster, @tanstack/react-query. Base map: CARTO Dark Matter.

## Layout
src/main.rs, src/fca/, src/collect/, src/build/, src/serve/,
tests/fixtures/, web/, data/ (never committed)

## Data rules
- Never commit anything in data/ or any .sqlite/.json data file.
- Don't print or read whole data files; inspect structure with a few records only.
- Only network calls allowed: FCA Register API and api.postcodes.io.
- The FCA developer portal is down. For now the data source is
  data/gtm-firms-firm-only.json (seed). Seed rows get source = 'gtm_seed'.
  Never treat employeeCount as a client-facing count.

## Commands
make setup | collect | build | dev | test
make dev: serve on :3000, Vite on :5173 proxying /api to :3000
