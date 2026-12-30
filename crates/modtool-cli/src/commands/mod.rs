//! Command handlers, one module per top-level `modtool` subcommand.
//!
//! Each handler exposes a single `run` entry point that takes the parsed clap
//! arguments and returns the command result.

pub(crate) mod assets;
pub(crate) mod dds;
pub(crate) mod doctor;
pub(crate) mod extract;
pub(crate) mod extract_latest;
pub(crate) mod features;
pub(crate) mod filedb;
pub(crate) mod inspect;
pub(crate) mod mods;
