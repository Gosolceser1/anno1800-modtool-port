//! Legacy-compatible ModOps project compiler and edited-asset wrapper.
//!
//! # PACKMOD semantics
//!
//! `PACKMOD` (5.5 lines 69462–69492) builds `new_mods\<package>\`:
//!
//! 1. copies the project's `data\` tree (then deletes the copied
//!    `data\config\export\main\asset\assets.xml`),
//! 2. writes `assets.xml` starting with `<?xml version="1.0"?>` and
//!    `<ModOps>`,
//! 3. for every top-level `*.xml` project file writes
//!    `<!-- START <filename> -->`, copies every line except those containing
//!    `<ModOps>`, `</ModOps>` or `<?xml version`, then writes
//!    `<!-- END <filename> -->`,
//! 4. closes with `</ModOps>`.
//!
//! This implementation keeps that contract and fixes two legacy limitations:
//! compact single-line wrapper files produced by the asset splitter are
//! unwrapped correctly (the old line filter dropped the whole line), and the
//! compile order is deterministic (project-relative path order instead of the
//! file-system enumeration order). Non-recursive mode reproduces the legacy
//! top-level-only scan; recursion is opt-in for split-by-template projects.
//!
//! # Output conventions
//!
//! * Compiled output is UTF-8. Generated wrapper lines (`<?xml …?>`,
//!   `<ModOps>`, markers, `</ModOps>`) use `\n`; the old Windows build wrote
//!   CRLF through `FileWriteLine` and XML readers accept both.
//! * Every operation payload is copied verbatim: only the per-file
//!   `<ModOps>`/`</ModOps>` wrapper tags, the XML declaration and the
//!   wrapper-line whitespace around them are removed. Element, attribute,
//!   text, comment, ordering content **and internal line endings/indentation**
//!   are preserved byte-for-byte. This matters for real retail splitter
//!   output, whose `<Asset>` bodies keep the original CRLF line endings.
//! * If metadata is supplied, `modtool.tag`/`modtool.desc` are written and
//!   the `<!-- ModTool <type> -->` comment is inserted after `<ModOps>` when
//!   missing (`FIXMODTAGS`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId, XmlError};
use modtool_core::path::SafeRelativePath;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::fsutil::{
    TempDirGuard, absolute_path, is_link_or_reparse, remove_path, symlink_metadata_opt,
    unique_child_path,
};
use crate::guid::{GUID_RANGE_LOW, Guid};
use crate::metadata::{MetadataError, ModMetadata};
use crate::modinfo::{MODINFO_FILE, ModInfo, ModInfoError};
use crate::modops::{
    IssueCode, ModOpsDocument, ModOpsError, ModOpsIssue, Severity, parse_utf8_document,
    summarize_issues,
};
use crate::xmlspan::{ElementSpan, scan_elements};
use crate::{ASSETS_XML_RELATIVE_PATH, MODTOOL_DESC_FILE, MODTOOL_TAG_FILE};

mod compile;
mod files;
mod wrap;

pub use compile::*;
pub use files::*;
pub use wrap::*;

impl LegacyEditor {
    /// `GUID` attribute used for the `addNextSibling` operation when saving a
    /// new asset from this editor.
    pub fn new_asset_anchor(self) -> Guid {
        match self {
            Self::Product | Self::Vehicle | Self::Public => NEW_ASSET_ANCHOR_PRODUCT,
            Self::Farm | Self::Factory => NEW_ASSET_ANCHOR_FARM_FACTORY,
            Self::Item => NEW_ASSET_ANCHOR_ITEM,
        }
    }
}

impl AssetWrapOptions {
    /// Force a whole-asset replacement (`Type="Replace" Path="/"`).
    pub fn replace() -> Self {
        Self {
            mode: AssetWrapMode::Replace,
            ..Self::default()
        }
    }

    /// Force an old-style new-asset insertion with the given anchor GUID.
    pub fn add_next_sibling(anchor_guid: Guid) -> Self {
        Self {
            mode: AssetWrapMode::AddNextSibling,
            anchor_guid,
            ..Self::default()
        }
    }

    /// Legacy save behavior for the given editor (auto Replace vs
    /// addNextSibling with that editor's anchor).
    pub fn for_editor(editor: LegacyEditor) -> Self {
        Self {
            anchor_guid: editor.new_asset_anchor(),
            ..Self::default()
        }
    }

    pub fn with_author(mut self, author: impl Into<String>) -> Self {
        self.author = Some(author.into());
        self
    }

    pub fn without_declaration(mut self) -> Self {
        self.declaration = false;
        self
    }
}

/// A single per-asset ModOps fragment held in memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModOpsFragment {
    /// Marker name / relative project path, e.g. `1234 [Name].xml`.
    pub name: String,
    /// Full XML text, normally `<ModOps>…</ModOps>` (single-line or
    /// beautified).
    pub xml: String,
}

impl ModOpsFragment {
    pub fn new(name: impl Into<String>, xml: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            xml: xml.into(),
        }
    }
}

/// What to do when a fragment fails validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvalidFragmentPolicy {
    /// Abort the compile with [`CompileError::InvalidFragment`] (default;
    /// safest).
    #[default]
    Fail,
    /// Skip the fragment and record it in [`CompiledMod::skipped`]. If no
    /// fragment remains, compilation fails with
    /// [`CompileError::NoUsableFragments`].
    Skip,
}

/// Options for project compilation.
#[derive(Debug, Clone)]
pub struct CompileOptions {
    /// Recurse into subdirectories for `*.xml` fragments (default `false`,
    /// matching PACKMOD's top-level `_FILELISTTOARRAY` scan). Directories
    /// named `data` are always reserved for project resources.
    pub recursive: bool,
    /// Emit `<!-- START <name> -->` / `<!-- END <name> -->` markers
    /// (default `true`, PACKMOD format).
    pub include_markers: bool,
    /// Copy the project's `data/` tree into the mod folder (default `true`,
    /// matching PACKMOD's `DirCopy($FOLDER\data, …)`). The generated
    /// `data/config/export/main/asset/assets.xml` always replaces any copy.
    pub copy_resources: bool,
    /// Metadata used to generate `modtool.tag`, `modtool.desc` and the
    /// `<!-- ModTool … -->` comment.
    pub metadata: Option<ModMetadata>,
    /// Updated Anno Mod Loader metadata written as `modinfo.json` in the mod
    /// root (Anno 1800; docs: <https://jakobharder.github.io/anno-mod-loader/modinfo/>).
    pub modinfo: Option<ModInfo>,
    pub on_invalid_fragment: InvalidFragmentPolicy,
}

impl Default for CompileOptions {
    fn default() -> Self {
        Self {
            recursive: false,
            include_markers: true,
            copy_resources: true,
            metadata: None,
            modinfo: None,
            on_invalid_fragment: InvalidFragmentPolicy::Fail,
        }
    }
}

impl CompileOptions {
    /// Explicit PACKMOD-compatible defaults.
    pub fn legacy() -> Self {
        Self::default()
    }

    pub fn recursive(mut self) -> Self {
        self.recursive = true;
        self
    }

    pub fn without_markers(mut self) -> Self {
        self.include_markers = false;
        self
    }

    /// Do not copy the project's `data/` tree (only `assets.xml` and metadata
    /// are written).
    pub fn without_resources(mut self) -> Self {
        self.copy_resources = false;
        self
    }

    pub fn with_metadata(mut self, metadata: ModMetadata) -> Self {
        self.metadata = Some(metadata);
        self
    }

    /// Generate a `modinfo.json` (Anno Mod Loader metadata) in the mod root.
    pub fn with_modinfo(mut self, modinfo: ModInfo) -> Self {
        self.modinfo = Some(modinfo);
        self
    }

    pub fn skip_invalid_fragments(mut self) -> Self {
        self.on_invalid_fragment = InvalidFragmentPolicy::Skip;
        self
    }
}

/// A fragment that made it into the compiled mod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledFragment {
    /// Marker name (relative path with `/` separators).
    pub name: String,
    /// Source file, when compiled from a project directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_path: Option<PathBuf>,
    pub op_count: usize,
}

/// A project resource copied under `data/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledResource {
    /// Mod-relative path with `/` separators, e.g. `data/config/gui/texts_en.xml`.
    pub relative_path: String,
    pub source_path: PathBuf,
    pub size: u64,
}

/// A fragment rejected by the `Skip` policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedFragment {
    pub name: String,
    pub issues: Vec<ModOpsIssue>,
}

/// A validation finding tied to a source fragment. Cross-fragment duplicate
/// GUID warnings use the first defining fragment as `source`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompileIssue {
    pub source: String,
    #[serde(flatten)]
    pub issue: ModOpsIssue,
}

/// The in-memory result of compiling a ModOps project.
#[derive(Debug, Clone)]
pub struct CompiledMod {
    /// Complete `data/config/export/main/asset/assets.xml` contents.
    pub assets_xml: String,
    pub fragments: Vec<CompiledFragment>,
    /// Project resources under `data/` (assets.xml excluded).
    pub resources: Vec<CompiledResource>,
    /// Warnings from accepted fragments plus cross-fragment duplicate GUIDs.
    pub issues: Vec<CompileIssue>,
    /// Fragments rejected under [`InvalidFragmentPolicy::Skip`].
    pub skipped: Vec<SkippedFragment>,
    /// `//Standard/GUID` values used for `modtool.tag` (`GUIDs used:`).
    pub guids_used: Vec<Guid>,
    pub metadata: Option<ModMetadata>,
    /// Anno Mod Loader metadata written as `modinfo.json` when present.
    pub modinfo: Option<ModInfo>,
}

impl CompiledMod {
    pub fn assets_xml_bytes(&self) -> &[u8] {
        self.assets_xml.as_bytes()
    }

    /// Write the compiled mod folder.
    ///
    /// Fails if `out_dir` already exists and is not empty. The folder is
    /// assembled in a hidden staging directory next to `out_dir` and renamed
    /// into place, so a failed compile never leaves a partial mod folder.
    pub fn write_to_folder(&self, out_dir: &Path) -> Result<WriteOutcome, CompileError> {
        self.write_to_folder_with(out_dir, &WriteOptions::default())
    }

    /// Write the compiled mod folder with explicit write options.
    ///
    /// With [`WriteOptions::overwrite`] an existing non-empty folder is moved
    /// aside, the new folder is renamed into place, and only then is the old
    /// folder deleted. Any failure before the swap restores the old folder.
    pub fn write_to_folder_with(
        &self,
        out_dir: &Path,
        options: &WriteOptions,
    ) -> Result<WriteOutcome, CompileError> {
        if let Some(metadata) = &self.metadata {
            metadata.validate()?;
        }
        let modinfo_json = match &self.modinfo {
            Some(modinfo) => {
                modinfo.validate()?;
                Some(modinfo.to_json_string()?)
            }
            None => None,
        };
        if out_dir.as_os_str().is_empty() || out_dir.file_name().is_none() {
            return Err(CompileError::InvalidOutputPath(out_dir.to_path_buf()));
        }
        let parent = match out_dir.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
            _ => PathBuf::from("."),
        };
        fs::create_dir_all(&parent).map_err(|source| CompileError::Io {
            path: parent.clone(),
            source,
        })?;

        let existing = symlink_metadata_opt(out_dir).map_err(|source| CompileError::Io {
            path: out_dir.to_path_buf(),
            source,
        })?;
        let mut existing_empty_dir = false;
        let mut replace_existing = false;
        if let Some(meta) = &existing {
            if is_link_or_reparse(meta) {
                return Err(CompileError::OutputIsSymlink(out_dir.to_path_buf()));
            }
            if !meta.is_dir() {
                return Err(CompileError::OutputNotDirectory(out_dir.to_path_buf()));
            }
            let mut entries = fs::read_dir(out_dir).map_err(|source| CompileError::Io {
                path: out_dir.to_path_buf(),
                source,
            })?;
            if entries.next().is_none() {
                existing_empty_dir = true;
            } else if options.overwrite {
                replace_existing = true;
            } else {
                return Err(CompileError::OutputExists(out_dir.to_path_buf()));
            }
        }

        let mut guard =
            TempDirGuard::create(&parent, ".modtool-compile-stage").map_err(|source| {
                CompileError::Io {
                    path: parent.clone(),
                    source,
                }
            })?;
        let stage = guard.path().to_path_buf();

        let mut files: Vec<String> = Vec::new();
        // 1. assets.xml
        let assets_dest = stage.join(relative_path(ASSETS_XML_RELATIVE_PATH)?);
        write_new_file(&assets_dest, self.assets_xml.as_bytes())?;
        files.push(ASSETS_XML_RELATIVE_PATH.to_owned());
        // 2. project resources
        for resource in &self.resources {
            let safe = validate_relative(&resource.relative_path)?;
            let dest = stage.join(safe.as_path());
            if let Some(dest_parent) = dest.parent() {
                fs::create_dir_all(dest_parent).map_err(|source| CompileError::Io {
                    path: dest_parent.to_path_buf(),
                    source,
                })?;
            }
            fs::copy(&resource.source_path, &dest).map_err(|source| CompileError::Io {
                path: resource.source_path.clone(),
                source,
            })?;
            files.push(safe.as_slash_string());
        }
        // 3. metadata sidecars
        if let Some(metadata) = &self.metadata {
            write_new_file(
                &stage.join(MODTOOL_TAG_FILE),
                metadata.tag_contents(&self.guids_used).as_bytes(),
            )?;
            files.push(MODTOOL_TAG_FILE.to_owned());
            if let Some(desc) = metadata.desc_contents() {
                write_new_file(&stage.join(MODTOOL_DESC_FILE), desc.as_bytes())?;
                files.push(MODTOOL_DESC_FILE.to_owned());
            }
        }
        // 4. Anno Mod Loader metadata (Anno 1800 modinfo.json).
        if let Some(json) = &modinfo_json {
            write_new_file(&stage.join(MODINFO_FILE), json.as_bytes())?;
            files.push(MODINFO_FILE.to_owned());
        }
        files.sort();

        let mut leftover_paths = Vec::new();
        if replace_existing {
            let stash = unique_child_path(&parent, ".modtool-compile-old");
            fs::rename(out_dir, &stash).map_err(|source| CompileError::Io {
                path: out_dir.to_path_buf(),
                source,
            })?;
            match fs::rename(guard.path(), out_dir) {
                Ok(()) => {
                    guard.disarm();
                    if remove_path(&stash).is_err() {
                        leftover_paths.push(stash);
                    }
                }
                Err(error) => {
                    if fs::rename(&stash, out_dir).is_err() {
                        return Err(CompileError::OutputSwapFailed(stash));
                    }
                    return Err(CompileError::Io {
                        path: out_dir.to_path_buf(),
                        source: error,
                    });
                }
            }
        } else {
            if existing_empty_dir {
                fs::remove_dir(out_dir).map_err(|source| CompileError::Io {
                    path: out_dir.to_path_buf(),
                    source,
                })?;
            }
            match fs::rename(guard.path(), out_dir) {
                Ok(()) => {
                    guard.disarm();
                }
                Err(error) => {
                    return Err(CompileError::Io {
                        path: out_dir.to_path_buf(),
                        source: error,
                    });
                }
            }
        }

        Ok(WriteOutcome {
            out_dir: out_dir.to_path_buf(),
            files,
            replaced_existing: replace_existing,
            leftover_paths,
        })
    }
}

/// Options for [`CompiledMod::write_to_folder_with`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WriteOptions {
    /// Replace an existing non-empty output folder atomically (old contents
    /// are removed only after the new folder is in place).
    pub overwrite: bool,
}

/// What [`CompiledMod::write_to_folder`] wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WriteOutcome {
    pub out_dir: PathBuf,
    /// Mod-relative paths of all written files, sorted.
    pub files: Vec<String>,
    /// `true` when a previous non-empty folder was replaced.
    pub replaced_existing: bool,
    /// Hidden old-content folders that could not be deleted after a
    /// successful overwrite (normally empty).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub leftover_paths: Vec<PathBuf>,
}

/// Result of [`compile_to_mod_folder`].
#[derive(Debug, Clone)]
pub struct CompileOutcome {
    pub compiled: CompiledMod,
    pub written: WriteOutcome,
}

/// Errors from wrapping, compiling or writing a mod project.
#[derive(Debug, Error)]
pub enum CompileError {
    #[error(transparent)]
    Xml(#[from] XmlError),
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Metadata(#[from] MetadataError),
    #[error(transparent)]
    ModInfo(#[from] ModInfoError),
    #[error("project directory does not exist: {0}")]
    ProjectMissing(PathBuf),
    #[error("project path is not a directory: {0}")]
    ProjectNotDirectory(PathBuf),
    #[error("no ModOps XML fragment files found in {0}")]
    NoFragments(PathBuf),
    #[error("no usable ModOps fragments were compiled")]
    NoUsableFragments,
    #[error("unsafe entry in project: {path:?}: {reason}")]
    UnsafeEntry { path: String, reason: String },
    #[error("fragment {fragment:?} is not a valid ModOps document: {}", summarize_issues(.issues))]
    InvalidFragment {
        fragment: String,
        issues: Vec<ModOpsIssue>,
    },
    #[error("generated assets.xml failed validation: {}", summarize_issues(.issues))]
    GeneratedInvalid { issues: Vec<ModOpsIssue> },
    #[error("output path already exists and is not empty: {0}")]
    OutputExists(PathBuf),
    #[error("output path exists and is not a directory: {0}")]
    OutputNotDirectory(PathBuf),
    #[error("output path is a symbolic link or reparse point: {0}")]
    OutputIsSymlink(PathBuf),
    #[error("invalid output path: {0}")]
    InvalidOutputPath(PathBuf),
    #[error(
        "output swap failed and the previous contents could not be restored; they were kept at {0}"
    )]
    OutputSwapFailed(PathBuf),
    #[error("asset document has unsupported root <{0}>; expected <Asset> or <ModOps>")]
    WrapUnsupportedRoot(String),
    #[error("no <Asset> element found in the document: {0}")]
    WrapNoAsset(String),
    #[error("asset has no Values/Standard/GUID to wrap")]
    WrapMissingAssetGuid,
    #[error("could not map the serialized asset document to source markup: {0}")]
    WrapStructure(String),
    #[error("comment text {0:?} cannot be represented as an XML comment")]
    InvalidComment(String),
}

impl From<modtool_core::files::SortedDirError> for CompileError {
    fn from(error: modtool_core::files::SortedDirError) -> Self {
        match error {
            modtool_core::files::SortedDirError::Io { path, source } => Self::Io { path, source },
            modtool_core::files::SortedDirError::InvalidName { path } => Self::UnsafeEntry {
                path,
                reason: "file name is not valid UTF-8".to_owned(),
            },
        }
    }
}
