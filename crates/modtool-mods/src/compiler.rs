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

/// Anchor GUID used by `SAVEPRODUCT`, `SAVEVEHICLE` and `SAVEPUBLIC` for new
/// assets: `<ModOp GUID='114341' Type="addNextSibling">`.
pub const NEW_ASSET_ANCHOR_PRODUCT: Guid = Guid::new(114_341);
/// Anchor GUID used by `SAVEFARM`/`SAVEFACTORY` for new assets.
pub const NEW_ASSET_ANCHOR_FARM_FACTORY: Guid = Guid::new(100_451);
/// Anchor GUID used by `SAVEITEM` for new assets.
pub const NEW_ASSET_ANCHOR_ITEM: Guid = Guid::new(191_388);
/// Default new-asset anchor (the SAVEPRODUCT pattern).
pub const NEW_ASSET_ANCHOR_DEFAULT: Guid = NEW_ASSET_ANCHOR_PRODUCT;
/// Anchor GUID used by `MODCLONE`: `<ModOp GUID='130248' Type="addnextsibling">`.
pub const CLONE_ANCHOR_GUID: Guid = Guid::new(130_248);

/// The six legacy editors; selects the anchor GUID recovered for each one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegacyEditor {
    Product,
    Farm,
    Factory,
    Item,
    Vehicle,
    Public,
}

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

/// How [`wrap_asset_document`] chooses the operation that introduces the
/// asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetWrapMode {
    /// Recovered `SAVEPRODUCT` rule: an existing GUID (`< 1,400,000,000`)
    /// becomes `Type="Replace" Path="/"`; a mod-range GUID (new asset or
    /// clone) becomes `Type="addNextSibling"` anchored at
    /// [`AssetWrapOptions::anchor_guid`] with no `Path`.
    LegacyAuto,
    /// Force `<ModOp GUID="<asset guid>" Type="Replace" Path="<path>">`.
    Replace,
    /// Force `<ModOp GUID="<anchor>" Type="addNextSibling">` (no `Path`).
    AddNextSibling,
}

/// Options for [`wrap_asset_document`] / [`wrap_asset_xml`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetWrapOptions {
    pub mode: AssetWrapMode,
    /// `GUID` attribute for `AddNextSibling` operations (anchor). Defaults to
    /// `114341` (SAVEPRODUCT); use `130248` for the MODCLONE style.
    pub anchor_guid: Guid,
    /// `Path` attribute for `Replace` operations. Defaults to `/`.
    pub path: String,
    /// Optional author name written as `<!-- Author: <name> -->` before
    /// `<ModOps>`, like the save routines.
    pub author: Option<String>,
    /// Emit `<?xml version="1.0"?>` before the wrapper (default `true`).
    pub declaration: bool,
}

impl Default for AssetWrapOptions {
    fn default() -> Self {
        Self {
            mode: AssetWrapMode::LegacyAuto,
            anchor_guid: NEW_ASSET_ANCHOR_DEFAULT,
            path: "/".to_owned(),
            author: None,
            declaration: true,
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

/// Wrap an edited `<Asset>` DOM in the legacy ModOps envelope and return the
/// complete XML text.
///
/// The helper accepts a document whose root is `<Asset>` (the usual
/// compile-from-edited-asset case) or `<ModOps>` (the first `<ModOp>`'s first
/// `<Asset>` is re-wrapped, which is convenient after reading a splitter
/// file). The embedded `Values/Standard/GUID` is set to `guid` when it differs,
/// mirroring the save routines (`_XMLREPLACE(…/Standard, "GUID", $GUID)`), and
/// all other content is preserved as parsed by the core DOM.
///
/// The operation is selected as follows:
///
/// * [`AssetWrapMode::Replace`] — `<ModOp GUID='<guid>' Type="Replace"
///   Path="/">`;
/// * [`AssetWrapMode::AddNextSibling`] — `<ModOp GUID='<anchor>'
///   Type="addNextSibling">` with no `Path` (no attribute in the recovered
///   writers; clone-style anchors such as `130248` are selected via
///   [`AssetWrapOptions::anchor_guid`]);
/// * [`AssetWrapMode::LegacyAuto`] (default) — `Replace` when `guid <
///   1,400,000,000`, otherwise `addNextSibling` anchored at
///   [`AssetWrapOptions::anchor_guid`] (default `114341`, SAVEPRODUCT).
///
/// The emitted header reproduces the legacy attribute forms: single-quoted
/// `GUID`, double-quoted `Type`/`Path`, and `Type="addNextSibling"` with a
/// capital `N`/`S` as written by the save routines. Preserving the old-style
/// `addNextSibling` behavior for new assets and clones is therefore the
/// default for mod-range GUIDs.
pub fn wrap_asset_document(
    document: &Document,
    guid: Guid,
    options: &AssetWrapOptions,
) -> Result<String, CompileError> {
    if let Some(author) = &options.author {
        validate_comment_text(author)?;
    }
    let root = document
        .root_element()
        .ok_or_else(|| CompileError::WrapUnsupportedRoot("(none)".to_owned()))?;
    let root_name = document.name(root).unwrap_or("").to_owned();
    let asset_node: NodeId = if root_name == "Asset" {
        root
    } else if root_name == "ModOps" {
        let modop = document
            .child_elements(root)
            .find(|&child| document.name(child) == Some("ModOp"))
            .ok_or_else(|| CompileError::WrapNoAsset("<ModOps> has no <ModOp>".to_owned()))?;
        document
            .child_elements(modop)
            .find(|&child| document.name(child) == Some("Asset"))
            .ok_or_else(|| CompileError::WrapNoAsset("first <ModOp> has no <Asset>".to_owned()))?
    } else {
        return Err(CompileError::WrapUnsupportedRoot(root_name));
    };

    // Keep Standard/GUID in sync with the identity passed by the caller; if it
    // already matches, the node stays untouched and its raw spelling is kept.
    let mut edited = document.clone();
    let guid_node = edited
        .find_path(asset_node, &["Values", "Standard", "GUID"])
        .ok_or(CompileError::WrapMissingAssetGuid)?;
    let current = edited
        .text_content(guid_node)
        .map(|text| text.trim().to_owned())
        .unwrap_or_default();
    let wanted = guid.to_string();
    if current != wanted {
        edited.set_text_content(guid_node, &wanted)?;
    }

    let serialized = edited.to_string();
    let spans = scan_elements(&serialized).map_err(CompileError::WrapStructure)?;
    let asset_span = locate_wrapped_asset(&spans, &root_name, false)?;
    let asset_raw = asset_span.raw(&serialized);

    let add_next_sibling = match options.mode {
        AssetWrapMode::LegacyAuto => guid.value() >= GUID_RANGE_LOW,
        AssetWrapMode::Replace => false,
        AssetWrapMode::AddNextSibling => true,
    };
    let mut out = String::new();
    if options.declaration {
        out.push_str("<?xml version=\"1.0\"?>\n");
    }
    if let Some(author) = &options.author {
        out.push_str("<!-- Author: ");
        out.push_str(author);
        out.push_str(" -->\n");
    }
    out.push_str("<ModOps>\n");
    if add_next_sibling {
        out.push_str(&format!(
            "<ModOp GUID='{}' Type=\"addNextSibling\">\n",
            options.anchor_guid
        ));
    } else {
        out.push_str(&format!(
            "<ModOp GUID='{}' Type=\"Replace\" Path=\"{}\">\n",
            guid,
            escape_attribute(&options.path)
        ));
    }
    out.push_str(asset_raw);
    out.push_str("\n</ModOp>\n</ModOps>\n");
    Ok(out)
}

/// Parse XML text (already decoded UTF-8) and wrap its `<Asset>`.
pub fn wrap_asset_xml(
    xml: &str,
    guid: Guid,
    options: &AssetWrapOptions,
) -> Result<String, CompileError> {
    let document = parse_utf8_document(xml)?;
    wrap_asset_document(&document, guid, options)
}

/// Parse raw asset XML bytes (honouring BOM / declared encoding) and wrap the
/// `<Asset>`. The output is a UTF-8 ModOps document.
pub fn wrap_asset_bytes(
    bytes: &[u8],
    guid: Guid,
    options: &AssetWrapOptions,
) -> Result<String, CompileError> {
    let document = Document::parse_bytes(bytes)?;
    wrap_asset_document(&document, guid, options)
}

fn locate_wrapped_asset<'a>(
    spans: &'a [ElementSpan],
    root_name: &str,
    _allow_missing_root: bool,
) -> Result<&'a ElementSpan, CompileError> {
    let root_index = spans
        .iter()
        .position(|span| span.parent.is_none())
        .ok_or_else(|| {
            CompileError::WrapStructure("serialized document has no root element".to_owned())
        })?;
    if root_name == "Asset" {
        return spans
            .get(root_index)
            .filter(|span| span.name == "Asset")
            .ok_or_else(|| CompileError::WrapNoAsset("no root <Asset> element".to_owned()));
    }
    let modop_index = spans
        .iter()
        .position(|span| span.parent == Some(root_index) && span.name == "ModOp")
        .ok_or_else(|| CompileError::WrapNoAsset("<ModOps> has no <ModOp>".to_owned()))?;
    spans
        .iter()
        .find(|span| span.parent == Some(modop_index) && span.name == "Asset")
        .ok_or_else(|| CompileError::WrapNoAsset("first <ModOp> has no <Asset>".to_owned()))
}

/// Compile in-memory fragments in the order given.
pub fn compile_fragments(
    fragments: &[ModOpsFragment],
    options: &CompileOptions,
) -> Result<CompiledMod, CompileError> {
    let inputs: Vec<FragmentInput> = fragments
        .iter()
        .map(|fragment| FragmentInput {
            name: fragment.name.clone(),
            source_path: None,
            parsed: ModOpsDocument::parse(&fragment.xml).map_err(|error| vec![fatal_issue(error)]),
        })
        .collect();
    compile_inputs(inputs, options, Vec::new())
}

/// Compile a project directory into the in-memory mod representation.
///
/// Project layout (PACKMOD conventions):
///
/// * `*.xml` at the project root are ModOps fragments; with
///   [`CompileOptions::recursive`] XML files in subdirectories (except `data/`)
///   are included too and the marker name is the `/`-separated relative path;
/// * `data/**` is copied into the mod folder, except that the generated
///   `data/config/export/main/asset/assets.xml` replaces any existing copy;
/// * fragments are compiled in project-relative path order.
pub fn compile_project(
    project_dir: &Path,
    options: &CompileOptions,
) -> Result<CompiledMod, CompileError> {
    match fs::metadata(project_dir) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Err(CompileError::ProjectNotDirectory(project_dir.to_path_buf())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(CompileError::ProjectMissing(project_dir.to_path_buf()));
        }
        Err(source) => {
            return Err(CompileError::Io {
                path: project_dir.to_path_buf(),
                source,
            });
        }
    }
    if let Some(metadata) = &options.metadata {
        metadata.validate()?;
    }
    if let Some(modinfo) = &options.modinfo {
        modinfo.validate()?;
    }
    let root = absolute_path(project_dir);
    let mut fragments: Vec<(String, PathBuf)> = Vec::new();
    scan_fragments(&root, "", options.recursive, &mut fragments)?;
    fragments.sort_by(|a, b| a.0.cmp(&b.0));
    if fragments.is_empty() {
        return Err(CompileError::NoFragments(project_dir.to_path_buf()));
    }
    let mut resources: Vec<CompiledResource> = Vec::new();
    if options.copy_resources {
        let data = root.join("data");
        match symlink_metadata_opt(&data).map_err(|source| CompileError::Io {
            path: data.clone(),
            source,
        })? {
            Some(meta) if is_link_or_reparse(&meta) => {
                return Err(CompileError::UnsafeEntry {
                    path: "data".to_owned(),
                    reason: "symbolic links and reparse points are not allowed in mod projects"
                        .to_owned(),
                });
            }
            Some(meta) if meta.is_dir() => walk_resources(&data, "data", &mut resources)?,
            _ => {}
        }
        resources.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    }

    let mut inputs = Vec::with_capacity(fragments.len());
    for (name, path) in fragments {
        let bytes = fs::read(&path).map_err(|source| CompileError::Io {
            path: path.clone(),
            source,
        })?;
        let parsed = ModOpsDocument::parse_bytes(&bytes).map_err(|error| vec![fatal_issue(error)]);
        inputs.push(FragmentInput {
            name,
            source_path: Some(path),
            parsed,
        });
    }
    compile_inputs(inputs, options, resources)
}

/// Compile a project directory and write the ready mod folder (no overwrite).
pub fn compile_to_mod_folder(
    project_dir: &Path,
    out_dir: &Path,
    options: &CompileOptions,
) -> Result<CompileOutcome, CompileError> {
    compile_to_mod_folder_with(project_dir, out_dir, options, &WriteOptions::default())
}

/// Compile a project directory and write the ready mod folder with explicit
/// compile and write options.
pub fn compile_to_mod_folder_with(
    project_dir: &Path,
    out_dir: &Path,
    compile_options: &CompileOptions,
    write_options: &WriteOptions,
) -> Result<CompileOutcome, CompileError> {
    let compiled = compile_project(project_dir, compile_options)?;
    let written = compiled.write_to_folder_with(out_dir, write_options)?;
    Ok(CompileOutcome { compiled, written })
}

// ---------------------------------------------------------------------------
// Internals
// ---------------------------------------------------------------------------

struct FragmentInput {
    name: String,
    source_path: Option<PathBuf>,
    parsed: Result<ModOpsDocument, Vec<ModOpsIssue>>,
}

fn fatal_issue(error: ModOpsError) -> ModOpsIssue {
    ModOpsIssue {
        severity: Severity::Error,
        code: IssueCode::Xml,
        message: error.to_string(),
        op: None,
    }
}

fn validate_comment_text(text: &str) -> Result<(), CompileError> {
    if text.contains("--") || text.chars().any(char::is_control) {
        return Err(CompileError::InvalidComment(text.to_owned()));
    }
    Ok(())
}

fn escape_attribute(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

fn validate_relative(raw: &str) -> Result<SafeRelativePath, CompileError> {
    SafeRelativePath::parse(raw).map_err(|error| CompileError::UnsafeEntry {
        path: raw.to_owned(),
        reason: error.to_string(),
    })
}

fn relative_path(raw: &str) -> Result<PathBuf, CompileError> {
    Ok(validate_relative(raw)?.as_path())
}

fn validate_fragment_name(name: &str, include_markers: bool) -> Result<String, CompileError> {
    let safe = validate_relative(name)?;
    let normalized = safe.as_slash_string();
    if include_markers && normalized.contains("--") {
        return Err(CompileError::UnsafeEntry {
            path: name.to_owned(),
            reason: "file name cannot be represented inside an XML comment marker".to_owned(),
        });
    }
    Ok(normalized)
}

fn trim_wrapper_line_breaks(inner: &str) -> &str {
    let mut text = inner;
    if let Some(rest) = text.strip_prefix("\r\n") {
        text = rest;
    } else if let Some(rest) = text.strip_prefix('\n') {
        text = rest;
    }
    if let Some(position) = text.rfind(['\n', '\r']) {
        let after = &text[position + 1..];
        if after.chars().all(|ch| ch == ' ' || ch == '\t') {
            let mut end = position;
            if end > 0 && text.as_bytes()[position] == b'\n' && text.as_bytes()[end - 1] == b'\r' {
                end -= 1;
            }
            text = &text[..end];
        }
    }
    if text.trim().is_empty() { "" } else { text }
}

fn compile_inputs(
    inputs: Vec<FragmentInput>,
    options: &CompileOptions,
    resources: Vec<CompiledResource>,
) -> Result<CompiledMod, CompileError> {
    if let Some(metadata) = &options.metadata {
        metadata.validate()?;
    }
    let mut issues: Vec<CompileIssue> = Vec::new();
    let mut skipped: Vec<SkippedFragment> = Vec::new();
    let mut compiled_fragments: Vec<CompiledFragment> = Vec::new();
    let mut bodies: Vec<(String, String)> = Vec::new();
    let mut guids_used: Vec<Guid> = Vec::new();
    let mut definitions: BTreeMap<Guid, Vec<(String, usize)>> = BTreeMap::new();

    for input in inputs {
        let name = validate_fragment_name(&input.name, options.include_markers)?;
        let document = match input.parsed {
            Ok(document) => document,
            Err(issues) => match options.on_invalid_fragment {
                InvalidFragmentPolicy::Fail => {
                    return Err(CompileError::InvalidFragment {
                        fragment: input.name,
                        issues,
                    });
                }
                InvalidFragmentPolicy::Skip => {
                    skipped.push(SkippedFragment { name, issues });
                    continue;
                }
            },
        };
        if document.has_errors() {
            let all_issues = document.issues().to_vec();
            match options.on_invalid_fragment {
                InvalidFragmentPolicy::Fail => {
                    return Err(CompileError::InvalidFragment {
                        fragment: name,
                        issues: all_issues,
                    });
                }
                InvalidFragmentPolicy::Skip => {
                    skipped.push(SkippedFragment {
                        name,
                        issues: all_issues,
                    });
                    continue;
                }
            }
        }
        for issue in document.issues() {
            issues.push(CompileIssue {
                source: name.clone(),
                issue: issue.clone(),
            });
        }
        for op in document.ops() {
            for guid in op.defined_guids() {
                definitions
                    .entry(guid)
                    .or_default()
                    .push((name.clone(), op.index));
            }
        }
        guids_used.extend_from_slice(document.standard_guids());
        // Payload bytes are preserved exactly (including CRLF/LF, indentation
        // and comments); only the per-file wrapper and its own line breaks are
        // removed.
        let payload = trim_wrapper_line_breaks(document.inner()).to_owned();
        bodies.push((name.clone(), payload));
        compiled_fragments.push(CompiledFragment {
            name,
            source_path: input.source_path,
            op_count: document.ops().len(),
        });
    }

    if bodies.is_empty() {
        return Err(CompileError::NoUsableFragments);
    }

    for (guid, locations) in &definitions {
        let distinct_files: BTreeSet<&str> =
            locations.iter().map(|(name, _)| name.as_str()).collect();
        if locations.len() > 1 && distinct_files.len() > 1 {
            let list = locations
                .iter()
                .map(|(name, op)| format!("{name} (ModOp {op})"))
                .collect::<Vec<_>>()
                .join(", ");
            issues.push(CompileIssue {
                source: locations[0].0.clone(),
                issue: ModOpsIssue {
                    severity: Severity::Warning,
                    code: IssueCode::DuplicateGuid,
                    message: format!("asset GUID {guid} is defined by multiple operations: {list}"),
                    op: None,
                },
            });
        }
    }

    let mut assets_xml = String::from("<?xml version=\"1.0\"?>\n<ModOps>\n");
    for (name, payload) in &bodies {
        if options.include_markers {
            assets_xml.push_str(&format!("<!-- START {name} -->\n"));
        }
        if !payload.is_empty() {
            assets_xml.push_str(payload);
            assets_xml.push('\n');
        }
        if options.include_markers {
            assets_xml.push_str(&format!("<!-- END {name} -->\n"));
        }
    }
    assets_xml.push_str("</ModOps>\n");

    // Self-check the assembled document before it can ever reach a mod folder.
    let mut checked =
        ModOpsDocument::parse(&assets_xml).map_err(|error| CompileError::GeneratedInvalid {
            issues: vec![fatal_issue(error)],
        })?;
    if checked.has_errors() {
        return Err(CompileError::GeneratedInvalid {
            issues: checked.issues().to_vec(),
        });
    }
    if let Some(metadata) = &options.metadata {
        let (bytes, _inserted) = metadata.apply_modtool_comment(&checked)?;
        assets_xml = String::from_utf8(bytes).map_err(|_| CompileError::GeneratedInvalid {
            issues: vec![ModOpsIssue {
                severity: Severity::Error,
                code: IssueCode::Xml,
                message: "generated assets.xml was not valid UTF-8 after comment insertion"
                    .to_owned(),
                op: None,
            }],
        })?;
        checked =
            ModOpsDocument::parse(&assets_xml).map_err(|error| CompileError::GeneratedInvalid {
                issues: vec![fatal_issue(error)],
            })?;
        if checked.has_errors() {
            return Err(CompileError::GeneratedInvalid {
                issues: checked.issues().to_vec(),
            });
        }
    }

    Ok(CompiledMod {
        assets_xml,
        fragments: compiled_fragments,
        resources,
        issues,
        skipped,
        guids_used,
        metadata: options.metadata.clone(),
        modinfo: options.modinfo.clone(),
    })
}

fn read_sorted_entries(dir: &Path) -> Result<Vec<(String, PathBuf)>, CompileError> {
    let mut entries = Vec::new();
    let read = fs::read_dir(dir).map_err(|source| CompileError::Io {
        path: dir.to_path_buf(),
        source,
    })?;
    for entry in read {
        let entry = entry.map_err(|source| CompileError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            return Err(CompileError::UnsafeEntry {
                path: format!("{}/{}", dir.display(), file_name.to_string_lossy()),
                reason: "file name is not valid UTF-8".to_owned(),
            });
        };
        entries.push((name.to_owned(), entry.path()));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(entries)
}

fn is_xml_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("xml"))
}

fn scan_fragments(
    dir: &Path,
    prefix: &str,
    recursive: bool,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), CompileError> {
    for (name, path) in read_sorted_entries(dir)? {
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        // Root `data/` is reserved for resources (handled separately).
        if prefix.is_empty() && name == "data" {
            continue;
        }
        let meta = fs::symlink_metadata(&path).map_err(|source| CompileError::Io {
            path: path.clone(),
            source,
        })?;
        let is_xml = is_xml_file(&path);
        if is_link_or_reparse(&meta) {
            // A link is only a problem when the compiler would read through
            // it: selected XML files and directories it would recurse into
            // (directories named `data` are always skipped here).
            let traversed_dir = recursive
                && !name.eq_ignore_ascii_case("data")
                && fs::metadata(&path)
                    .map(|target| target.is_dir())
                    .unwrap_or(false);
            if is_xml || traversed_dir {
                return Err(CompileError::UnsafeEntry {
                    path: rel,
                    reason: "symbolic links and reparse points are not allowed in mod projects"
                        .to_owned(),
                });
            }
            continue;
        }
        if meta.is_dir() {
            if recursive {
                if name.eq_ignore_ascii_case("data") {
                    continue;
                }
                validate_relative(&rel)?;
                scan_fragments(&path, &rel, recursive, out)?;
            }
        } else if meta.is_file() && is_xml {
            validate_relative(&rel)?;
            out.push((rel, path));
        }
    }
    Ok(())
}

fn walk_resources(
    dir: &Path,
    prefix: &str,
    out: &mut Vec<CompiledResource>,
) -> Result<(), CompileError> {
    for (name, path) in read_sorted_entries(dir)? {
        let rel = format!("{prefix}/{name}");
        let safe = validate_relative(&rel)?;
        let meta = fs::symlink_metadata(&path).map_err(|source| CompileError::Io {
            path: path.clone(),
            source,
        })?;
        if is_link_or_reparse(&meta) {
            return Err(CompileError::UnsafeEntry {
                path: rel,
                reason: "symbolic links and reparse points are not allowed in mod projects"
                    .to_owned(),
            });
        }
        if meta.is_dir() {
            walk_resources(&path, &rel, out)?;
        } else if meta.is_file() {
            let normalized = safe.as_slash_string();
            // PACKMOD deletes the copied assets.xml before writing the
            // compiled one; do not carry a stale copy as a resource.
            if normalized.eq_ignore_ascii_case(ASSETS_XML_RELATIVE_PATH) {
                continue;
            }
            out.push(CompiledResource {
                relative_path: normalized,
                source_path: path,
                size: meta.len(),
            });
        } else {
            return Err(CompileError::UnsafeEntry {
                path: rel,
                reason: "unsupported file type in project resources".to_owned(),
            });
        }
    }
    Ok(())
}

fn write_new_file(path: &Path, bytes: &[u8]) -> Result<(), CompileError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| CompileError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    fs::write(path, bytes).map_err(|source| CompileError::Io {
        path: path.to_path_buf(),
        source,
    })
}
