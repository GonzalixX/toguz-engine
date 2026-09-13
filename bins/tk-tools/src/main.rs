//! Command-line utilities for Toguz Korgooly: perft, notation conversion,
//! and analysis helpers. Only the `version` subcommand exists so far; the
//! rest is added alongside the corresponding `tk-core` functionality.

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "tk-tools", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print the crate version.
    Version,
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        Command::Version => println!("tk-tools {}", env!("CARGO_PKG_VERSION")),
    }
}
