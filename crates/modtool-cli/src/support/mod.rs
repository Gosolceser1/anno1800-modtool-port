//! Small helpers shared by command handlers.
//!
//! - `filter`: `--filter` glob compilation and matching.
//! - `mods`: conversion of mod-command flags into `modtool-mods` types.
//! - `output`: atomic output writing and single-line text rendering.

pub(crate) mod filter;
pub(crate) mod mods;
pub(crate) mod output;
