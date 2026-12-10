mod build;
mod collect;
mod fca;
mod geo;
mod mock_serve;
mod onboarded;
mod search;
mod serve;

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(
    name = "fca-map",
    about = "UK adviser market map from the FCA Register"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Fetch FCA Register replies (networks' AR lists, then each firm and
    /// its people) into a raw reply store
    Collect {
        /// File with one FRN per line (blank lines and # comments ignored)
        /// [default: every firm in --db]
        #[arg(long)]
        frns: Option<PathBuf>,
        /// Raw reply store [default: data/raw.sqlite, or data/raw-mock.sqlite
        /// for a 127.0.0.1/localhost base URL]
        #[arg(long)]
        raw: Option<PathBuf>,
        /// Built database; firms with is_network = 1 also get their AR list
        #[arg(long, default_value = "data/market.sqlite")]
        db: PathBuf,
        /// Print how many requests would be made and how long they'd take; make none
        #[arg(long)]
        plan: bool,
        /// Also fetch Regulators, Requirements, Passports, Waivers,
        /// Exclusions and DisciplinaryHistory for each firm
        #[arg(long)]
        extras: bool,
        /// Only the first N firms (every network's AR list is still fetched)
        #[arg(long)]
        limit: Option<usize>,
        /// FCA Register API base URL [default: FCA_BASE_URL from .env, else
        /// the real register]
        #[arg(long)]
        base_url: Option<String>,
        /// Collect a dated snapshot (YYYY-MM-DD), kept apart from other
        /// snapshots: everything is fetched again for it, and builds compare
        /// the latest two
        #[arg(long)]
        snapshot: Option<String>,
        /// Also crawl current appointed representatives on the networks' AR
        /// lists that aren't in the FRN list (new firms)
        #[arg(long)]
        new_ars: bool,
    },
    /// Build data/market.sqlite from the seed JSON
    Build {
        /// Raw FCA reply store to load on top of the seed (firm details,
        /// addresses, names, permissions, AR lists, people), e.g.
        /// data/raw-mock.sqlite
        #[arg(long)]
        fca: Option<PathBuf>,
        /// Seed JSON file (array of firm objects)
        #[arg(long, default_value = "data/gtm-firms-firm-only.json")]
        seed: PathBuf,
        /// Output database [default: data/market.sqlite, or data/demo.sqlite with --demo]
        #[arg(long)]
        out: Option<PathBuf>,
        /// Postcode cache database
        #[arg(long, default_value = "data/raw.sqlite")]
        raw: PathBuf,
        /// Geocode from the postcode cache only; make no network calls
        #[arg(long)]
        offline: bool,
        /// Build the demo database instead: invented firms and people from
        /// --demo-dir, no network calls, flagged is_demo
        #[arg(long)]
        demo: bool,
        /// Demo fixture directory (firms.json, people.json)
        #[arg(long, default_value = build::demo::DEMO_DIR)]
        demo_dir: PathBuf,
    },
    /// Search firms in the built database (dev tool): top 20 results
    Search {
        /// FRN, postcode, town or part of a firm name
        query: String,
        /// Database to search
        #[arg(long, default_value = "data/market.sqlite")]
        db: PathBuf,
        /// Number of results
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Serve the generated mock FCA Register (test data, from `make
    /// mock-data`) on 127.0.0.1, routed by its wiremock mappings
    MockServe {
        /// Generated mock folder (mappings/, __files/, manifest.json)
        #[arg(long, default_value = "data/mock-fca")]
        dir: PathBuf,
        /// Port on 127.0.0.1
        #[arg(long, default_value_t = mock_serve::DEFAULT_PORT)]
        port: u16,
    },
    /// Serve the mock Metabase (made-up test data, from `make
    /// metabase-mock-data`) on 127.0.0.1: POST /api/card/{id}/query/json
    MockMetabase {
        /// Generated onboarded list (JSON array)
        #[arg(long, default_value = onboarded::DEFAULT_MOCK_FILE)]
        file: PathBuf,
        #[arg(long, default_value_t = onboarded::mock::DEFAULT_PORT)]
        port: u16,
        /// Card ID the mock answers (any other gets 404)
        #[arg(long, default_value = onboarded::mock::MOCK_CARD_ID)]
        card_id: String,
        /// API key the mock accepts (any other gets 401)
        #[arg(long, default_value = onboarded::mock::MOCK_API_KEY, hide_default_value = true)]
        api_key: String,
    },
    /// Serve the read-only JSON API (and web/dist if built) on 127.0.0.1
    Serve {
        /// Database to serve (reopened per request, so rebuilds are picked up)
        #[arg(long, default_value = "data/market.sqlite")]
        db: PathBuf,
        /// Port on 127.0.0.1
        #[arg(long, default_value_t = 3000)]
        port: u16,
        /// Built front end to serve as static files, if it exists
        #[arg(long, default_value = "web/dist")]
        web: PathBuf,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    match Cli::parse().command {
        Command::Collect {
            frns,
            raw,
            db,
            plan,
            extras,
            limit,
            base_url,
            snapshot,
            new_ars,
        } => {
            let opts = collect::CrawlOptions {
                extras,
                limit,
                new_ars,
            };
            run_collect(frns.as_deref(), raw, &db, plan, opts, base_url, snapshot).await?
        }
        Command::Build {
            out,
            demo: true,
            demo_dir,
            ..
        } => {
            let out = out.unwrap_or_else(|| PathBuf::from(build::demo::DEMO_OUT));
            tracing::info!(
                "building demo {} from {}",
                out.display(),
                demo_dir.display()
            );
            let summary = build::demo::run(&demo_dir, &out)?;
            println!(
                "Built {} (DEMO: invented firms and people)\n{summary}",
                out.display()
            );
        }
        Command::Build {
            fca,
            seed,
            out,
            raw,
            offline,
            ..
        } => {
            let out = out.unwrap_or_else(|| PathBuf::from("data/market.sqlite"));
            tracing::info!("building {} from {}", out.display(), seed.display());
            let opts = build::BuildOptions {
                seed,
                out,
                raw,
                offline,
                postcodes_base_url: build::geocode::POSTCODES_IO.to_string(),
                fca,
                onboarded: onboarded::Source::from_env(|k| std::env::var(k).ok())?,
                events: std::env::var("EVENTS_FILE")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .map(PathBuf::from),
            };
            let summary = build::run(&opts).await?;
            println!("Built {}\n{summary}", opts.out.display());
        }
        Command::Search { query, db, limit } => {
            let conn = rusqlite::Connection::open_with_flags(
                &db,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )?;
            let hits = search::search(&conn, &query, limit)?;
            println!("{} results for {query:?}", hits.len());
            for (i, h) in hits.iter().enumerate() {
                let kind = match h.kind {
                    search::MatchKind::ExactFrn => "FRN",
                    search::MatchKind::ExactName => "name",
                    search::MatchKind::ExactPostcode => "postcode",
                    search::MatchKind::ExactTown => "town",
                    search::MatchKind::WordStart => "word",
                    search::MatchKind::OtherName => "other name",
                    search::MatchKind::Text => "",
                };
                println!(
                    "{:>2}. {:<8} {:<50} {:<7} {:<24} {:<20} {:<9} {:<8} {}",
                    i + 1,
                    h.frn,
                    truncate(h.name.as_deref().unwrap_or("-"), 50),
                    match h.is_active {
                        Some(_) => "active",
                        None => "unknown",
                    },
                    truncate(h.status.as_deref().unwrap_or("-"), 24),
                    truncate(h.town.as_deref().unwrap_or("-"), 20),
                    h.postcode.as_deref().unwrap_or("-"),
                    kind,
                    h.firm_type.as_deref().unwrap_or("-"),
                );
            }
        }
        Command::Serve { db, port, web } => serve::run(db, port, &web).await?,
        Command::MockServe { dir, port } => mock_serve::run(dir, port).await?,
        Command::MockMetabase {
            file,
            port,
            card_id,
            api_key,
        } => {
            let config = onboarded::mock::Config {
                card_id,
                api_key,
                ..Default::default()
            };
            onboarded::mock::run(&file, port, config).await?
        }
    }
    Ok(())
}

async fn run_collect(
    frns: Option<&std::path::Path>,
    raw: Option<PathBuf>,
    db: &std::path::Path,
    plan: bool,
    opts: collect::CrawlOptions,
    base_url: Option<String>,
    snapshot: Option<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    let env = |name: &str| std::env::var(name).ok();
    let config = fca::FcaConfig::from_lookup(base_url, env)?;
    let base = fca::base_url(&config.base_url)?;
    let local = fca::is_local(&base);
    let raw = raw.unwrap_or_else(|| {
        PathBuf::from(if local {
            "data/raw-mock.sqlite"
        } else {
            "data/raw.sqlite"
        })
    });
    if local && raw.file_name().is_some_and(|n| n == "raw.sqlite") {
        return Err(format!(
            "{} is the real reply store: write the mock's replies elsewhere \
             (default data/raw-mock.sqlite)",
            raw.display()
        )
        .into());
    }
    let frns = match frns {
        Some(path) => collect::read_frns(path)?,
        None => collect::db_frns(db)?,
    };
    let networks = collect::network_frns(db)?;
    let store = match &snapshot {
        Some(date) => collect::store::RawStore::open_snapshot(&raw, date)?,
        None => collect::store::RawStore::open(&raw)?,
    };
    if let Some(url) = store.foreign_url(base.as_str())? {
        return Err(format!(
            "{} holds replies from another source ({url}); use a separate --raw for {base}",
            raw.display()
        )
        .into());
    }
    println!(
        "{} ({}): {} requests a second, into {}{}",
        base,
        if local { "local mock" } else { "FCA Register" },
        config.limits.per_second,
        raw.display(),
        snapshot
            .as_deref()
            .map(|d| format!(" (snapshot {d})"))
            .unwrap_or_default()
    );
    if plan {
        let p = collect::plan(
            &base,
            &store,
            &frns,
            &networks,
            opts,
            config.limits.per_second,
        )?;
        println!("{p}");
        return Ok(());
    }
    let auth = match fca::Auth::for_base(&base, env) {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("{msg}");
            std::process::exit(2);
        }
    };
    let client = fca::FcaClient::new(&config, &auth)?;
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    {
        let stop = stop.clone();
        tokio::spawn(async move {
            if tokio::signal::ctrl_c().await.is_ok() {
                eprintln!("Ctrl+C: stopping (press again to quit at once)");
                stop.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            if tokio::signal::ctrl_c().await.is_ok() {
                eprintln!("Ctrl+C again: quitting without recording the run");
                std::process::exit(130);
            }
        });
    }
    tracing::info!(
        "collecting {} networks' AR lists, then {} firms",
        networks.len(),
        opts.limit.unwrap_or(frns.len()).min(frns.len())
    );
    let started = std::time::Instant::now();
    let stats = collect::crawl(&client, &store, &frns, &networks, opts, &stop).await?;
    println!("{stats}");
    println!("Took {:.1}s", started.elapsed().as_secs_f64());
    Ok(())
}

/// Cut `s` to at most `max` characters for table output.
fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max - 1).collect();
        t.push('…');
        t
    }
}
