//! Mod projects, ModOps compilation, GUID allocation, cloning and safe mod
//! installation for the Rust ModTool revival.
//!
//! The crate is toolkit-neutral (no CLI/GUI types) and built over
//! [`modtool_core::asset_xml`] and [`modtool_anno`]. Recovered legacy behavior
//! comes from the AutoIt analysis in `_research/reports/autoit.md` §6.2–6.5/§9
//! and the excerpts in `_research/autoit/{mod_ops,saveproduct,createmod}.txt`.
//!
//! # Modules
//!
//! | Module | Responsibility |
//! |---|---|
//! | [`modops`] | Lossless `<ModOps>` model, structural validation, duplicate-GUID reporting |
//! | [`guid`] | Canonical decimal [`Guid`], registry with witnesses/collisions, legacy allocator |
//! | [`metadata`] | `modtool.tag` / `modtool.desc` generation and the `FIXMODTAGS` comment |
//! | [`modinfo`] | Updated Anno Mod Loader `modinfo.json` (Anno 1800) generation, parsing and validation (2026: `Development` + aliases, DLC list, lenient DLC warnings) |
//! | [`guidranges`] | GUID range registry (`anno-mods/GuidRanges`) parsing, allocation and publication checks |
//! | [`compat`] | Anno 1800 ModOps subset lint (117/2070-only ModValue/ModItem/short ops/Property/MaxRepeat) |
//! | [`check`] | `mods check`: mod-folder validation (modinfo, ModOps, 1800 compat, GUID policy) |
//! | [`compiler`] | PACKMOD-compatible project compiler, atomic mod-folder writer, edited-asset wrapper |
//! | [`clone`] | `MODCLONE` essentials (new GUID, anchor 130248, Locked/ID/GUID rewrites) |
//! | [`store`] | Preflight, staging, collision policies, `-<name>.NNNN` backups, rollback, dry run |
//!
//! # Typical flow
//!
//! ```no_run
//! use modtool_mods::{
//!     CompileOptions, CollisionPolicy, GuidRegistry, InstallRequest, ModMetadata, ModStore,
//!     compile_to_mod_folder,
//! };
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! // 1. Reserve every GUID that already exists in the game catalogue and mods.
//! let mut registry = GuidRegistry::with_legacy_reservations();
//! registry.collect_catalog_file(std::path::Path::new("assets.xml"))?;
//! // 2. Compile a project of per-asset ModOps files into a ready mod folder.
//! let options = CompileOptions::default()
//!     .with_metadata(ModMetadata::new("Product").with_description("My mod"));
//! let outcome = compile_to_mod_folder(
//!     std::path::Path::new("project"),
//!     std::path::Path::new("new_mods/MyMod"),
//!     &options,
//! )?;
//! let new_guid = registry.allocate()?;
//! // 3. Install into an explicit destination root with backup + rollback.
//! let store = ModStore::new("D:/Anno1800/mods");
//! let install = store.install(
//!     &InstallRequest::new(&outcome.written.out_dir).with_collision(CollisionPolicy::Backup),
//! )?;
//! if let Some(backup) = &install.backup_path {
//!     println!("previous mod folder kept at {}", backup.display());
//! }
//! # Ok(())
//! # }
//! ```
//!
//! # Safety invariants
//!
//! * No operation in this crate writes outside the paths the caller supplies.
//! * The compiler and install store stage into hidden directories inside the
//!   destination parent/root, verify staged content, and rename into place;
//!   failures restore the previous target.
//! * Symbolic links and Windows reparse points in mod sources/targets are
//!   rejected. Mod-relative paths are validated with
//!   [`modtool_core::path::SafeRelativePath`]; traversal, drives/streams,
//!   reserved names and trailing dots/spaces are refused.
//! * Only paths that this crate created or moved are ever deleted. No
//!   "uninstall everything else" or unrelated deletion is implemented.
//!
//! # Deliberate differences from the AutoIt implementation
//!
//! * Deterministic compile order (project-relative path order) instead of
//!   `_FILELISTTOARRAY` order; compact splitter wrappers are unwrapped
//!   correctly instead of being dropped by the line filter.
//! * Compiled `assets.xml` is UTF-8; generated wrapper/marker lines use `\n`
//!   (the old build wrote CRLF through `FileWriteLine`). Operation payloads
//!   keep their original bytes and internal line endings verbatim.
//! * `AUTOINSTALL` semantics are preserved through [`CollisionPolicy`], but the
//!   default is the safe [`CollisionPolicy::Error`]; `Replace` keeps the old
//!   target aside until the swap succeeds.
//! * Semantic minimal-diff ModOp generation is intentionally **not**
//!   implemented: no recovered behavior proves a minimal-diff rule set, so this
//!   crate emits the legacy whole-asset `Replace` / `addNextSibling` forms
//!   only.

pub mod check;
pub mod clone;
pub mod compat;
pub mod compiler;
mod fsutil;
pub mod guid;
pub mod guidranges;
pub mod metadata;
pub mod modinfo;
pub mod modops;
pub mod store;
mod xmlspan;

pub use check::{CheckFinding, CheckSeverity, ModCheckReport, check_mod_path};
pub use clone::{
    CLONE_MODOP_TYPE, CloneError, CloneOptions, CloneResult, clone_modops_bytes, clone_modops_file,
    clone_modops_xml, clone_with_registry,
};
pub use compat::{CompatFinding, CompatSeverity, check_anno_1800};
pub use compiler::{
    AssetWrapMode, AssetWrapOptions, CLONE_ANCHOR_GUID, CompileError, CompileIssue, CompileOptions,
    CompileOutcome, CompiledFragment, CompiledMod, CompiledResource, InvalidFragmentPolicy,
    LegacyEditor, ModOpsFragment, NEW_ASSET_ANCHOR_DEFAULT, NEW_ASSET_ANCHOR_FARM_FACTORY,
    NEW_ASSET_ANCHOR_ITEM, NEW_ASSET_ANCHOR_PRODUCT, SkippedFragment, WriteOptions, WriteOutcome,
    compile_fragments, compile_project, compile_to_mod_folder, compile_to_mod_folder_with,
    wrap_asset_bytes, wrap_asset_document, wrap_asset_xml,
};
pub use guid::{
    DEFAULT_BASE_GUID, GUID_RANGE_HIGH, GUID_RANGE_LOW, Guid, GuidCollectError, GuidCollision,
    GuidError, GuidRegistry, LEGACY_RESERVED_GUIDS, LEGACY_SOURCE,
};
pub use guidranges::{
    BUNDLED_1800_GUID_RANGES, GuidDeclarationIssue, GuidIssue, GuidRange, GuidRangeError,
    GuidRangeRegistry, GuidRegistryMode, SAFE_GUID_RANGE, check_new_asset_guids, creator_key,
    validate_guid_range_declarations,
};
pub use metadata::{MetadataError, ModMetadata};
pub use modinfo::{
    ANNO_1800, ANNO_1800_DLC_IDS, ANNO_1800_LANGUAGE_KEYS, DEFAULT_DEVELOPMENT_DEPLOY_PATH,
    DEVELOPMENT_FIELDS, DLC_DEPENDENCY_FIELDS, Development, DlcDependant, DlcDependency,
    GuidRangeDeclaration, KNOWN_TOP_LEVEL_FIELDS, LATE_PHASE_LOAD_AFTER, LocalizedText,
    MODINFO_FILE, ModInfo, ModInfoError, PERSONAL_GUID_RANGE, is_anno_1800_dlc,
};
pub use modops::{
    EmbeddedAsset, IssueCode, ModOp, ModOpsDocument, ModOpsError, ModOpsIssue, Severity,
    summarize_issues,
};
pub use store::{
    BACKUP_SLOT_MAX, BACKUP_SLOT_MIN, CollisionPolicy, InstallAction, InstallOutcome,
    InstallRequest, ModFile, ModFileKind, ModPlan, ModStore, RollbackAction, RollbackOutcome,
    StoreError, next_backup_path, validate_mod_name, validate_mod_relative_path,
};

/// Mod-relative path of the compiled/generated asset file
/// (`$G_ASSETXML` in the AutoIt layer).
pub const ASSETS_XML_RELATIVE_PATH: &str = "data/config/export/main/asset/assets.xml";
/// Name of the ModTool tag sidecar (line 1 `[ModTool]`, line 2 content type).
pub const MODTOOL_TAG_FILE: &str = "modtool.tag";
/// Name of the optional ModTool description sidecar.
pub const MODTOOL_DESC_FILE: &str = "modtool.desc";
