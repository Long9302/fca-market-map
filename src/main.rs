mod build;
mod collect;
mod fca;
mod serve;

use std::path::PathBuf;

use axum::{Router, routing::get};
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
    /// Fetch firm data into data/
    Collect,
    /// Build data/market.sqlite from the seed JSON
    Build {
        /// Seed JSON file (array of firm objects)
        #[arg(long, default_value = "data/gtm-firms-firm-only.json")]
        seed: PathBuf,
        /// Output database
        #[arg(long, default_value = "data/market.sqlite")]
        out: PathBuf,
    },
    /// Serve the HTTP API on :3000
    Serve,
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
        Command::Collect => tracing::info!("collect: not implemented yet"),
        Command::Build { seed, out } => {
            tracing::info!("building {} from {}", out.display(), seed.display());
            let summary = build::run(&seed, &out)?;
            println!("Built {}\n{summary}", out.display());
        }
        Command::Serve => {
            let app = Router::new().route("/api/health", get(|| async { "ok" }));
            let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await?;
            tracing::info!("serving on http://localhost:3000");
            axum::serve(listener, app).await?;
        }
    }
    Ok(())
}
