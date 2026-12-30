//! `AssetSplit.exe` (`BaseAssetFixer`): one file per object of the game.
//!
//! Source: `_research/extracted/ilspy/AssetSplit/AssetSplit.decompiled.cs`;
//! the line numbers in this folder refer to it. A run
//!
//! 1. reads the options `<source> <out> <lang> [-c] [-f] [-t] [-y] [-u[:file]]
//!    [-g:GUID] [-m]` (227–353),
//! 2. writes every object whose template contains an entry of the list, or
//!    that has a base object; the latter go to `BaseAssetGUID/` (627–722),
//! 3. rebuilds the objects of the 67 [`FIXLIST`] templates from the template
//!    and the default values, then sets the object's own values (355–409),
//! 4. with `-f`, does the same with the base object (410–443),
//! 5. removes `<VectorElement>`, adds the names as comments (`-c`) and the
//!    goods of the six costs (830–957),
//! 6. with `-m`, copies the objects of the editors into their folders
//!    (724–790) and writes `collection.xml`,
//! 7. with `-t`, sorts the files into folders by template.
//!
//! Kept as it is: a template is chosen by "contains", files with `PaMSy` in
//! their name are not completed, and `BaseAssetGUID/` holds unchanged objects.
//!
//! # Corrected mistakes of the original
//!
//! * `findAllNodes` gives every path once, and `FixFile` creates missing
//!   neighbours, so no value of a later `Item` is lost (477–581, 792–823).
//! * GUID, template and base object are read from the object itself, never
//!   from something inside it.
//! * `-f` repeats until nothing changes: the order of the files in the folder
//!   no longer matters.
//! * `-u:<file>` also counts together with `-m`; a missing file is an error.
//! * Several hyphens in a row in a name no longer spoil the comment.
//! * A circle of base objects, a missing base object or a missing `-g` number
//!   is reported.
//!
//! # Safety
//!
//! All files are read before an old output folder is emptied. The output
//! folder cannot be a drive, the working folder or a parent of the sources,
//! and no file name can leave it. The original reads the game archives here;
//! this program does that before ([`plan_local_source`] tells what is
//! missing).
//!
//! The text is the one `XmlDocument.Save` writes, except that an element that
//! became empty is always `<X />`, where .NET sometimes writes two tags.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId, NodeKind, XmlError};
use modtool_core::path::SafeRelativePath;
use serde::Serialize;
use thiserror::Error;

use crate::progress;

mod arguments;
mod dom;
mod fix;
mod format;
mod loading;
mod names;
mod options;
mod output;
mod pipeline;
mod selection;
mod serialize;

pub use arguments::*;
pub use dom::*;
pub use fix::*;
pub use format::*;
pub use loading::*;
pub use names::*;
pub use options::*;
pub use output::*;
pub use pipeline::*;
pub use selection::*;
pub use serialize::*;
