mod build;
mod collect;
mod fca;
mod geo;
mod mock_serve;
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
    /// Fetch FCA Register replies for a list of FRNs into data/raw.sqlite
    Collect {
        /// File with one FRN per line (blank lines and # comments ignored)
        #[arg(long)]
        frns: PathBuf,
        /// Raw reply store
        #[arg(long, default_value = "data/raw.sqlite")]
        raw: PathBuf,
        /// Built database; firms with is_network = 1 also get their AR list
        #[arg(long, default_value = "data/market.sqlite")]
        db: PathBuf,
        /// Print how many requests would be made and how long they'd take; make none
        #[arg(long)]
        plan: bool,
        /// FCA Register API base URL
        #[arg(long, default_value = fca::FCA_BASE_URL)]
        base_url: String,
    },
    /// Build data/market.sqlite from the seed JSON
    Build {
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
            base_url,
        } => run_collect(&frns, &raw, &db, plan, base_url).await?,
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
    }
    Ok(())
}

async fn run_collect(
    frns: &std::path::Path,
    raw: &std::path::Path,
    db: &std::path::Path,
    plan: bool,
    base_url: String,
) -> Result<(), Box<dyn std::error::Error>> {
    let frns = collect::read_frns(frns)?;
    let networks = collect::network_frns(db)?;
    let store = collect::store::RawStore::open(raw)?;
    let config = fca::FcaConfig {
        base_url,
        ..Default::default()
    };
    if plan {
        let base = fca::base_url(&config.base_url)?;
        let p = collect::plan(&base, &store, &frns, &networks, config.limits.per_second)?;
        println!("{p}");
        return Ok(());
    }
    let auth = match fca::Auth::from_env() {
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
        "collecting {} firms ({} networks)",
        frns.len(),
        networks.len()
    );
    let stats = collect::crawl(&client, &store, &frns, &networks, &stop).await?;
    println!("{stats}");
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
