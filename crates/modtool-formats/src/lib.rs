//! Read-only format support for the first Rust revival milestone.
//!
//! RDA v2.2 is implemented against both the recovered ModTool logic and real
//! retail archives. RDA v2.0, encryption, and FileDB v2/v3 are code-derived
//! paths until fixtures are available; FileDB v1 is fixture-validated.

pub mod dds;
pub mod filedb;
pub mod filedb_interp;
pub mod filedb_xml;
pub mod game;
pub mod model;
pub mod rda;
