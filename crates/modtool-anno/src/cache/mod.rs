//! `CreateCache.exe`: the lists in `Temp` that the editors read, the merged
//! `bin/collection.xml` and the construction menu.
//!
//! Source: the ILSpy decompilation in
//! `_research/extracted/ilspy/CreateCache/CreateCache.decompiled.cs`; every
//! ported function names the original one. A full build
//!
//! 1. reads the texts of the language (`integrateAnnoLang`),
//! 2. reads every object of `EditorFiles/_tAll` (`addInternalMods`),
//! 3. reads the mods in `Temp`, `new_mods` and `<Anno>/mods` and writes the
//!    ones made with ModTool back to `EditorFiles` (`addExternalMods`),
//! 4. merges `_tAll` into `collection.xml` and the construction menu
//!    (`CreateCollection`),
//! 5. keeps only the texts that are needed and collects rarities and models
//!    (`cleanLanguage`),
//! 6. writes the eleven `.cache` files (`saveCache`).
//!
//! `-c` does step 4 only. The original never starts `-m:<folder>`, so it is
//! not here. The ID lists in `res/cache` are shipped files: the original
//! declares them, but never fills them.
//!
//! The name of the text list has a capital letter (`texts_German.cache`), as
//! `_STARTUP` (42997) passes `$G_LANG_NAMES`.
//!
//! # Corrected mistakes of the original
//!
//! * Numbers are compared as a whole (`String.Contains` dropped a number that
//!   was part of another one), and a mod replaces the entries of the object it
//!   changes. All inputs and outputs of a building are read.
//! * `unsupported.guid` applies to the building and to its goods.
//! * An object without a template is not in `guids.cache`; empty values make
//!   no entries.
//! * The objects of ModTool mods keep the order of their nodes; `Author:`
//!   keeps everything behind the first colon.
//! * Every number has one text: the last of the game, replaced by a mod's.
//! * All `ModOp`s of a file are merged, not only the first.
//! * `-f` overwrites the copied files at every depth.
//! * A damaged file is reported and skipped instead of ending the program;
//!   folders are read in alphabetical order.

use std::collections::{HashMap, HashSet};
use std::fs::{self};
use std::io;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId, NodeKind, XmlError};
use modtool_core::path::SafeRelativePath;
use serde::Serialize;

use crate::progress::parallel;
use thiserror::Error;

mod builder;
mod collection;
mod copy;
mod editor;
mod files;
mod languages;
mod layout;
mod names;
mod newer_objects;
mod pairs;
mod report;
mod templates;

pub use builder::*;
pub use collection::*;
pub use copy::*;
pub use editor::*;
pub use files::*;
use languages::*;
pub use layout::*;
pub use names::*;
pub use newer_objects::{complete_lists, lists_are_complete};
pub use pairs::*;
pub use report::*;
pub use templates::*;
