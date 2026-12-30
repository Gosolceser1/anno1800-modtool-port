//! Direct Rust ports of the three remaining ModTool C# helper programs:
//! `AssetFix.exe`, `BeautifyXML.exe` and `WatchDog.exe` (the MOD
//! Composer/Manager backend).
//!
//! The authoritative sources are the ILSpy outputs under
//! `_research/extracted/ilspy/`:
//!
//! | Program | Source | Lines |
//! |---|---|---|
//! | AssetFix | `AssetFix/AssetFix.decompiled.cs` | 869 |
//! | BeautifyXML | `BeautifyXML/BeautifyXML.decompiled.cs` | 186 |
//! | WatchDog (5.5) | `WatchDog/WatchDog.decompiled.cs` | 761 |
//!
//! WatchDog 5.55 adds `SortList`, which is not in the 5.5 ILSpy output. It was
//! recovered from the official 5.55 distribution binary
//! `_research/official/5.55/ModTool/bin/Watchdog.exe`; see [`watchdog`] docs.
//!
//! # Modules
//!
//! | Module | Contents |
//! |---|---|
//! | [`common`] | shared errors, safe atomic I/O, C# line/`InnerText` helpers, cross-document import, `CopyAll`, localized comment insertion |
//! | [`xpath`] | XPath 1.0 subset used by the legacy helpers and AutoIt filter catalogue |
//! | [`pretty`] | `.NET XmlDocument.Save`-style indented serialization with source-encoding/BOM preservation |
//! | [`worldmap`] | world-map `fixWorldMap`/`deleteWorldMap`/`readSplines`/`countSplines`/`replaceSplines`/`CalcZ` |
//! | [`assetfix`] | `AssetFix` layout, CLI grammar, `run_main`, `Extract`, helper mappings |
//! | [`beautify`] | `BeautifyXml` formatting + `-c` `commentFile` |
//! | [`watchdog`] | `WatchDog` session, MOD Composer/Manager operations, `Process` dispatch |
//!
//! Every module's documentation contains a C# function → Rust mapping with the
//! exact line ranges and lists the deliberate bug fixes/safety deviations.
//!
//! # What the ports reuse
//!
//! `AssetFix` shares the exact `FixFile`, `findAllNodes` and `formatXML`
//! (`format_document`) logic with the already-ported AssetSplit C# program, so
//! this crate reuses [`modtool_anno::legacy_split`] for those functions rather
//! than duplicating them. `FIXLIST`, the comment sanitizer, the
//! dictionary/property readers and `serialize_legacy_document` are reused from
//! the same module. The tolerant DOM in [`modtool_core::asset_xml`] is the
//! model for all XML; `SafeRelativePath` validates generated folder names, and
//! no external binary, AutoIt script or `.NET` runtime is invoked.
//!
//! # Quick start
//!
//! ```no_run
//! use std::path::Path;
//! use modtool_tools::assetfix::{
//!     AssetFix, AssetFixLanguage, AssetFixLayout, AssetFixRequest,
//! };
//! use modtool_tools::beautify::BeautifyXml;
//! use modtool_tools::watchdog::{WatchDog, WatchDogLayout};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let modtool_root = Path::new("ModTool");
//! let anno_mods = Path::new("Anno1800/mods");
//!
//! // 1. AssetFix: fix a partial asset into `out/123 [Name].xml`.
//! let asset_fix = AssetFix::new(AssetFixLayout::from_modtool_root(modtool_root, anno_mods));
//! let mut request = AssetFixRequest::new(
//!     "partial/123 [Name].xml",
//!     "out/123 [Name].xml",
//!     AssetFixLanguage::Named("english".to_owned()),
//! );
//! request.comments = true;
//! request.overwrite = true; // the fixed `-y`
//! let report = asset_fix.run_main(&request)?;
//! println!("merged {} comments", report.format.comments_inserted);
//!
//! // 2. BeautifyXML: format a file and add German GUID comments.
//! let beautify = BeautifyXml::for_source_xml(modtool_root.join("source_xml"));
//! beautify.run(Path::new("out/123 [Name].xml"), true)?;
//!
//! // 3. WatchDog: open a session, refresh the collection, query it.
//! let layout = WatchDogLayout::from_modtool_root(modtool_root, anno_mods);
//! let (mut watchdog, _open) = WatchDog::open(layout, "english")?;
//! watchdog.create_collection()?;
//! let result = watchdog.create_result(
//!     ";Product",
//!     "Values//Standard/GUID",
//!     "1010017",
//!     "is equal to",
//! )?;
//! println!("{} matching products", result.matched_assets);
//! # Ok(())
//! # }
//! ```
//!
//! # Global design and safety notes
//!
//! * **Explicit paths only.** The C# tools ran with CWD = `ModTool\bin` and
//!   hard-coded `..\source_xml`, `..\res`, `..\EditorFiles`, `..\new_mods`,
//!   `..\Temp`, `splines.txt`, `collection.xml`, `WD.*`, `_outtraders1.xml`
//!   and `__TEST.xml`. Every Rust operation takes an explicit layout/input/
//!   output path. [`assetfix::AssetFixLayout::from_modtool_root`] and
//!   [`watchdog::WatchDogLayout::from_modtool_root`] are convenience mappers for
//!   callers that have an extracted ModTool tree; they never consult the
//!   process working directory (except the safety checks that refuse to delete
//!   a target containing it).
//! * **No writes outside explicit outputs.** Saves are atomic (temp sibling +
//!   rename). BeautifyXML refuses to write onto its dictionary/properties;
//!   AssetFix refuses a target equal to any input; WatchDog Compose validates
//!   its target before a recursive delete. World-map commands still edit their
//!   explicitly supplied world-map file in place (as the original did); callers
//!   that need a backup should copy the file first.
//! * **Structured errors.** All APIs return [`common::ToolsError`] instead of
//!   calling `Environment.Exit`, printing only to a console, or throwing
//!   unhandled exceptions. Help text is available as constants
//!   ([`assetfix::ASSETFIX_SHORT_HELP`], [`assetfix::ASSETFIX_LONG_HELP`],
//!   [`beautify::BEAUTIFY_HELP`], [`watchdog::WATCHDOG_HELP`]).
//! * **Original defects fixed, not replicated.** The user rule for this
//!   revival is that crashes, null hazards, hang/handshake bugs, wrong
//!   targets, malformed output and encoding/mutation bugs are fixed and
//!   documented. Each module's docs list its deviations; the principal ones are
//!   AssetFix's ignored `-y`, unreachable `countSplines`, always-true `none`
//!   language check and no-merge-path formatting; BeautifyXML's unconditional
//!   German dictionary load and stale comment node; WatchDog's no-finish hangs,
//!   stale collection after `CreateCollection`, duplicate/flag-carrying
//!   `CreateResult`, path traversal in package names, swallowed Compose
//!   errors and unsafe target deletion.
//! * **Preserved formats.** Generated file names/line formats that downstream
//!   tools or AutoIt consume are preserved: `GUID [Name].xml`, `WD.result*`,
//!   `splines.txt` (`x|z` vs `x;y;z`), `splines_count.txt`, `collection.xml`,
//!   `_outtraders1.xml`, `modtool.tag`, `package_dir.txt`, `package_info.txt`,
//!   the 11 `texts_*.xml` names and the `ERR1`/`ERR2`/`OK` protocol strings.
//!   One cosmetic difference is documented in [`pretty`]: loaded explicit-empty
//!   elements serialize as `<X />` rather than a two-line pair; the generated
//!   empty `ModOps` documents are byte-identical to the C# output.
//! * **Tolerant parsing.** Inputs are parsed with the project's tolerant DOM,
//!   which accepts Anno's `</>` and recovers malformed markup; C# `XmlDocument`
//!   rejected those. Missing required elements still produce structured errors,
//!   never panics.
//! * **No original binaries at runtime.** Tests build synthetic fixtures and
//!   optionally read current retail XML under `target/retail-live` or
//!   `target/retail-current`; they skip gracefully when that data is absent.

pub mod assetfix;
pub mod beautify;
pub mod common;
pub mod pretty;
pub mod watchdog;
pub mod worldmap;
pub mod xpath;

pub use assetfix::{
    AssetFix, AssetFixLanguage, AssetFixLayout, AssetFixOutcome, AssetFixReport, AssetFixRequest,
};
pub use beautify::{BEAUTIFY_HELP, BeautifyReport, BeautifyXml};
pub use common::{CopyReport, ToolsError};
pub use watchdog::{
    AddAssetReport, AddModToPckReport, ComposeReport, CreateCollectionReport, CreateResultReport,
    FindItemsByTargetReport, OpenReport, PackStatus, ProcessOutcome, ShowAllReport, SortListReport,
    WATCHDOG_HELP, WatchDog, WatchDogLayout, WatchDogSplinesReport,
};
pub use worldmap::{
    CountSplinesReport, DeleteWorldMapReport, FixWorldMapReport, ReadSplinesReport,
    ReplaceSplinesReport, SplineVariant, calc_z, count_splines, delete_world_map, fix_world_map,
    read_splines, replace_splines_file,
};
