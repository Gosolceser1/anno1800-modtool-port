//! `modtool` — read-only Anno 1800 ModTool engine (Phase 1).
//!
//! Entry point and subcommand dispatch only. The clap command surface lives in
//! `cli`, command handlers in `commands`, and shared helpers in `support`.

mod cli;
mod commands;
mod support;

use anyhow::Result;
use clap::Parser;

use crate::cli::{Cli, Command};

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Doctor(args) => commands::doctor::run(&args),
        Command::Inspect(args) => commands::inspect::run(&args),
        Command::Extract(args) => commands::extract::run(&args),
        Command::ExtractLatest(args) => commands::extract_latest::run(&args),
        Command::Filedb(args) => commands::filedb::run(&args),
        Command::Dds(args) => commands::dds::run(&args),
        Command::Assets(args) => commands::assets::run(&args),
        Command::Mods(args) => commands::mods::run(&args),
        Command::Features(args) => commands::features::run(&args),
    }
}
