mod batch;
mod terminal;
use batch::read_bytes;
use rustytavern_server::protocol::*;
mod client;
use clap::Parser;
use rustytavern::{Error, Result};
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "rustytavern-cli",
    version,
    about = "RustyTavern runs persistent character conversations."
)]
struct Cli {
    /// The home directory holds config.toml and rustytavern.db. The default is ~/.rustytavern.
    #[arg(long, global = true)]
    home: Option<PathBuf>,
    /// The option approves every tool call that `[plugins.agent] confirm_tools` holds. Without it, a script command declines them.
    #[arg(long, global = true)]
    approve_tools: bool,
    #[command(subcommand)]
    command: Option<Command>,
}
#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let result = if cli.command.is_some() {
        batch::run(cli).await
    } else {
        terminal::run(cli.home).await
    };
    if let Err(error) = result {
        eprintln!(
            "{}",
            serde_json::to_string(&error).unwrap_or_else(|_| "The operation failed.".into())
        );
        std::process::exit(error.exit_code());
    }
}
