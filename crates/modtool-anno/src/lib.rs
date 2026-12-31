//! Anno 1800 asset-level domain operations.
//!
//! The first slice builds the asset catalog and reproduces the original
//! AssetSplit per-asset output from the tolerant XML DOM.

pub mod cache;
pub mod catalog;
pub mod kept_files;
pub mod legacy_split;
pub mod progress;
pub mod splitter;
pub mod typed;
