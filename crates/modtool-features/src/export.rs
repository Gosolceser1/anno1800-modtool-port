//! AutoIt MOD export / output builder and splitter-export backend port.
//!
//! This module is the direct Rust port of the AutoIt save/export pipeline that
//! turns an editor's temporary ModOps XML into a complete mod folder, plus the
//! stand-alone output builders and the Asset Splitter backend.  The
//! authoritative source is `_research/autoit/AssetEditor.decoded.au3` (SHA-256
//! `0D2723C6…EF22F716`, 5.55 delta checked: none of these functions changed).
//! Every line number below refers to that file.
//!
//! # What the original does
//!
//! The six editors (`SAVEPRODUCT` 55985–56218, `SAVEFARM` 54004–54369,
//! `SAVEFACTORY7` 53413–53730, `SAVEITEM` 56331–57265, `SAVEVEHICLE`
//! 59389–59602, `SAVEPUBLIC` 60688–61082) follow the same pattern:
//!
//! 1. Compose the save `<ModOps>` document in `Temp\*.xml`: the edited
//!    `<Asset>` first, then `OUTPUTPRODUCTIONCHAIN`, `OUTPUTPOOLLISTS`,
//!    `OUTPUTBUILDMENU`, `OUTPUTTRIGGERS` and — after closing the document —
//!    `XML_OUTPUTTRIGGERRESET`.
//! 2. Call `CREATEMOD($PARENT, $SAVENAME, $MODEL)`: ask for the mod name and
//!    the install/model options, scan all existing `new_mods` folders for
//!    duplicate GUIDs, clean the name (`CLEANSTRING`), append the region suffix,
//!    confirm the overwrite (`ASKOVERWRITE`), replace the folder, copy the save
//!    XML to `data\config\export\main\asset\assets.xml`, copy the icon to
//!    `data\modgraphics\icons\icon_<clean name>.png` (and mirror it into the
//!    app's `modgraphics` preview cache) and fix/copy the model (`FIXMODEL`).
//! 3. Post-process the new folder: `SAVEMODTOOLDATA` inserts a `<ModTool>`
//!    child under the first `<ModOp>/<Asset>` (editor round-trip state),
//!    `modtool.tag` is copied from `res\modtool.tag` plus the content-type
//!    line, `SAVELANGUAGES` writes all eleven `data\config\gui\texts_*.xml`,
//!    `SAVEPUBLIC` additionally calls `MAKEJSON` (writes `modinfo.Json`), and
//!    `AUTOINSTALL` copies the folder into the game's `mods` directory (with
//!    optional `MODBACKUP`).
//!
//! [`build_mod`] ports that pipeline end to end: it renders the remaining
//! output pieces (chain, pools, build menu, triggers, reset trigger, ModTool
//! block), validates the result, writes the mod folder atomically and
//! optionally installs it.  [`plan_export`] is the non-dialog preflight that a
//! GUI shows before asking the overwrite question.
//!
//! # Function map
//!
//! | AutoIt function | Lines | Rust entry point |
//! |---|---|---|
//! | `CREATEMOD` | 53064–53283 | [`plan_export`], [`build_mod`], [`ExportRequest`], [`ExportResult`] |
//! | `GET2VAL` | 54408–54441 | [`get2_val`], [`ModelDimensions`] (dialog is GUI-only) |
//! | `OUTPUTPRODUCTIONCHAIN` | 54442–54473 | [`output_production_chain`] (re-exported from `buildmenu`), [`ExportOutputs::chain`] |
//! | `OUTPUTPOOLLISTS` | 54474–54493 | [`output_pool_lists`] (re-exported), [`ExportOutputs::pools`] |
//! | `OUTPUTBUILDMENU` | 54533–54612 | [`output_build_menu`] (re-exported), [`ExportOutputs::build_menu`] |
//! | `OUTPUTMODEL` | 54613–54642 | [`output_model`] |
//! | `XGETMODELSTRING` | 54643–54667 | [`xget_model_string`] |
//! | `XMLADDFILE` | 57266–57321 | [`add_file_documents`], [`add_file`] |
//! | `MERGEXML` | 67477–67503 | [`merge_xml`] (DOM kernel: `buildmenu::merge_modops_fragment`) |
//! | `ASSETTYPE` | 67514–67522 | [`asset_type`], [`AssetType`] |
//! | `MAKEJSON` | 68444–68538 | [`make_json`], [`build_modinfo`], [`write_modinfo_file`], [`build_mod`] (`modinfo`) |
//! | `EXPORTTEMPLATES` | 68539–68570 | [`export_templates`] |
//! | `SPLITASSETS` | 68691–68743 | [`split_assets`] (`modtool-anno::legacy_split` is the AssetSplit.exe port) |
//! | `ISASSETVALID` | 68744–68762 | [`is_asset_valid`] (dead in 5.5, kept for completeness) |
//! | `FIXMODEL` | 53284–53355 | [`fix_model`] (called by `CREATEMOD`) |
//! | `SAVEMODTOOLDATA` | 48733–48851 | [`modtool_xml`], [`write_modtool_data`], [`ModToolData`] |
//! | `XML_OUTPUTTRIGGERRESET` | 54668–54704 | `triggers::append_trigger_reset_xml` (reused) |
//! | `SAVELANGUAGES`/`SAVELANGUAGE` | 53899–53958 | `translation::GameTextDictionary::save_languages_in_dir` (reused) |
//! | `SORTER` | 67472–67476 | [`ExportLayout::sorter`] |
//! | `CLEANSTRING` | 44131–44182 | `buildmenu::clean_string` (reused) |
//! | `ASKOVERWRITE` | 61276–61289 | [`plan_export`], [`OverwritePolicy`] (YES/NO dialog is GUI-only) |
//! | `AUTOINSTALL`/`MODBACKUP` | 54380–54407 | [`InstallOptions`] + `modtool-mods` `ModStore` |
//! | `FILENAMEFROMID`/`FILENAMEWILD` | 48385–48444 | [`find_t_all_wrapper`] (deterministic subset) |
//! | `XMLCOMBINE` | 74883–74925 | dead in 5.5; intentionally not ported |
//! | `XML_OUTPUTPOOLLISTS` | 54494–54501 | dead no-op in 5.5; documented only |
//! | `CREATESPLITASSETSGUI` | 68571–68690 | GUI-only; data/workflow in [`split_assets`], [`export_templates`], [`restore_standard_template_filter`] |
//! | `COLORCTRL` | 67504–67513 | GUI-only colour mapping; data in [`asset_type`] |
//!
//! # Generated mod folder
//!
//! ```text
//! <new_mods>/<sorter><mod_name>/
//!   modtool.tag                                     [ModTool]\n<ContentType>\n
//!   modinfo.Json                                    only when MAKEJSON runs (Public saves)
//!   data/config/export/main/asset/assets.xml        final ModOps document (UTF-8)
//!   data/config/gui/texts_<language>.xml            all 11 languages (SAVELANGUAGES)
//!   data/modgraphics/icons/icon_<icon_name>.png     when an icon source is given
//!   <model folder>/<name>.cfg, <name>.ifo, ...      when a model is given (FIXMODEL)
//! ```
//!
//! `<sorter>` is `_` while `$G_MODTOOL_FIRST` is non-zero (default), else empty.
//! The final `assets.xml` contains, in order: the editor's `<ModOp>` (with the
//! `<ModTool>` block appended under `<Asset>`), the production-chain ModOp, the
//! pool-list ModOp, the build-menu ModOps, the trigger ModOps and the optional
//! reset-register trigger ModOp.  The chain wrapper
//! `EditorFiles/_tAll/<chainGUID> [ PC <name>_MOD].xml` is written by the
//! reused `buildmenu::output_production_chain`, exactly like the original.
//!
//! # Deliberate deviations (original defects fixed)
//!
//! 1. **`MAKEJSON` wrote into the wrong folder and could emit invalid JSON.**
//!    `SAVEPUBLIC` calls `MAKEJSON($GGTARGET, $MODNAME)` (61075) while
//!    `CREATEMOD` created `$GGTARGET\<SORTER><MODNAME>`; with the default
//!    `modtool_first=1` the `_` prefix made `MAKEJSON` fail silently and no
//!    `modinfo.Json` was ever written (68458/68484).  The port writes into the
//!    actual mod folder.  Strings are serialized with `serde_json` so quotes,
//!    backslashes and control characters in names/descriptions no longer
//!    produce malformed JSON, GUIDs are de-duplicated, and empty templates are
//!    skipped instead of creating a `,,` category.  Field order, the
//!    `modtool_<guid>…` ID scheme, the eleven language keys, `[null]`
//!    `IncompatibleIds` and null optional fields are preserved; template
//!    order and duplicates are preserved (the shipped `zzzTrigger` mod has
//!    `"TownhallItem,Trigger,Trigger"`).
//! 2. **`XMLADDFILE`** (57266–57321) was a line scanner: it matched any
//!    `//Standard/GUID` (including trigger/nested assets), deleted
//!    `//ModOp[//Standard/GUID=…]`, looped forever when the patch had no
//!    `<ModOps>`, and truncated the base at the first `</ModOps>` line.  The
//!    port merges with the tolerant DOM, keys replacement on each ModOp's own
//!    `Asset/Values/Standard/GUID`, appends the patch ModOps (and top-level
//!    comments), creates a missing base with `<!-- MENU -->`, and writes the
//!    base atomically only after a successful merge.
//! 3. **`MERGEXML`** (67477–67503) dropped every target ModOp when the patch
//!    contained no `<ModOp ` line, lost content after `</ModOps>`, and
//!    re-appended a closing tag through `_ARRAYADD`.  [`merge_xml`] uses the
//!    DOM kernel [`buildmenu::merge_modops_fragment`], never loses existing
//!    target operations and writes the target atomically.
//! 4. **`OUTPUTMODEL`/`XGETMODELSTRING`** (54613–54667) picked the first
//!    `_tAll` match in directory order (so a stale original wrapper could win
//!    over the mod wrapper), indexed `$TEMPARR[$T]` past the end of the file
//!    when `<Object>` had no closing line, and wrote the model filename into
//!    `<Filename>` without XML escaping.  [`find_t_all_wrapper`] is
//!    deterministic and prefers `_MOD].xml` for both functions, both read the
//!    DOM, and [`output_model`] escapes the value.  Both return structured
//!    errors instead of showing an info box.
//! 5. **`FIXMODEL`** (53284–53355) wrote an empty `.cfg` when the source was
//!    missing, discarded everything after `</Info>` while inserting the
//!    generated `<BuildBlocker>`, lost the line indentation of the replaced
//!    terrain marker, and treated non-numeric `GET2VAL` input as zero.  The
//!    port preserves the file encoding/BOM, replaces only the marker token,
//!    inserts the blocker before the original `</Info>` line (keeping the
//!    trailing lines), returns warnings instead of silently producing broken
//!    models, and validates the dimensions (empty fields fall back to 3×3).
//! 6. **`SPLITASSETS`** (68691–68743) passed `-u` to `AssetSplit.exe`; the C#
//!    program then read `used_templates.txt` and completely ignored the
//!    `bin\AssetSplit.txt` list that the splitter GUI edits and restores
//!    ("Standard", 68649–68654).  The port feeds the GUI filter file
//!    (`bin/assetsplit.txt`) to the Rust splitter and falls back to
//!    `used_templates.txt` and the bundled list only when it is absent, so
//!    "Edit…" and "Standard" actually affect extraction.  The restore also
//!    finds the shipped `assetsplit.Backup` on case-sensitive file systems.
//!    Like the original, `SPLITASSETS` replaces `<target>\Assets` and removes
//!    the post-run `BaseAssetGUID` folder; no external binary is started.
//! 7. **`CREATEMOD`** (53064–53283): the overwrite confirmation and the
//!    "scanning all GUIDs" warning dialog become [`plan_export`] /
//!    [`OverwritePolicy`]; the mod folder is staged and swapped atomically so
//!    a failed copy cannot destroy the previous mod (the original
//!    `DirRemove` first); an empty cleaned name is an error instead of a
//!    silent `""` return; the duplicate-GUID scan normalizes GUID text and
//!    does not report the export's own target folder as a duplicate; an icon
//!    copy failure is a warning instead of pointing `$CURRENTICON` at a
//!    missing file; `modtool.tag` gets a line break before the content-type
//!    line even when `res\modtool.tag` lacks one; and the source save XML and
//!    icon are read before the old folder is replaced, so saving from inside
//!    the target folder cannot overwrite its own input.
//! 8. **`EXPORTTEMPLATES`** (68539–68670): an unclosed `<Template>` block
//!    crashed the original array loop; names could escape the `Templates`
//!    directory or produce `.xml`; comments could contain `--`.  The port
//!    handles an unclosed block with a warning, sanitizes names, writes
//!    atomically, and always emits a legal comment.
//! 9. **`GET2VAL`** and `ASSETTYPE` validate/normalize their inputs instead of
//!    relying on AutoIt `Int()`/division quirks.
//! 10. **DOM canonicalization of generated fragments.**  The output builders
//!     emit XML text that is parsed and merged through the tolerant DOM; edited
//!     attributes are re-serialized canonically, so a single quote inside a
//!     double-quoted predicate is written as `&apos;` (e.g. the build-menu
//!     `Path="…/Item[Building=&apos;1010207&apos; or …]"`).  The decoded
//!     attribute value is byte-for-byte the original AutoIt predicate, and
//!     every XML parser (including Anno's ModOps patcher) reads it identically;
//!     only the source spelling differs from `BeautifyXML.exe`'s output.
//!     Indentation of appended fragments likewise follows the generated
//!     fragment instead of the external beautifier.
//! 11. **JSON formatting.**  `modinfo.Json` is pretty-printed with two-space
//!     indentation by `serde_json` instead of the original hand-written
//!     tab/space mix; the key order, values and nulls are identical, so every
//!     JSON reader (including the CreateCache/mod-manager parser) sees the same
//!     document.
//! 12. **Encoding / BOM.**  `XMLADDFILE` and `MERGEXML` write the base/target
//!     bytes in the document's original encoding and BOM flag
//!     (`Document::to_bytes`), so an ISO-8859-1 or UTF-16 source keeps its
//!     declaration and non-ASCII bytes.  The generated mod `assets.xml`
//!     (`render_export_outputs`, `write_modtool_data`, `build_mod`) is UTF-8
//!     without BOM and its XML declaration is normalized to `utf-8`, so a
//!     legacy save with `encoding="ISO-8859-1"` cannot produce mis-decoded
//!     text.  Model `.cfg`/`.ifo` files keep their original bytes (only ASCII
//!     tokens are replaced/inserted).
//!
//! # GUI-only / dead remainder
//!
//! * `CREATEMOD`'s dialog (`$SAVEGUI`, 53103–53163), the duplicate-GUID list
//!   view and the "Delete selected" button, `ASKOVERWRITE`'s `YESNO` prompt,
//!   the `GET2VAL` window (54411–54440), and `CREATESPLITASSETSGUI`
//!   (68571–68690: folder picker, progress bars, "Show target folder",
//!   `ShellExecute` of `assetsplit.txt`) are native Win32 GUI work, ported in
//!   `modtool-gui` (`createmod_ui.rs` F14 `CreateModDialog`/`open_create_mod`,
//!   `dialogs.rs` `get2val`/`yes_no`, `split_ui.rs` F50). Their data and
//!   decisions are exposed by [`plan_export`], [`ModelDimensions`],
//!   [`split_assets`], [`export_templates`] and
//!   [`restore_standard_template_filter`].
//! * `COLORCTRL` (67504–67513) only maps [`AssetType`] to three GUI colours
//!   and is left to the GUI.
//! * `XML_OUTPUTPOOLLISTS` (54494–54501) is a dead no-op; `XMLCOMBINE`
//!   (74883–74925) is dead in 5.5; `ISASSETVALID` (68744–68762) is dead and
//!   only kept as [`is_asset_valid`].
//! * `MODDELETE`/cache cleanup of `EditorFiles/_tAll` wrappers of a replaced
//!   mod is not part of this function set: overwriting a mod replaces its
//!   folder, and stale wrappers are left to the editor/cache layer.
//! * `SAVETRIGGERS` (63261, called from `SAVEPUBLIC` before `MAKEJSON`) belongs
//!   to the trigger/public-editor tasks and is not duplicated here.
//! * `SAVEITEM`'s post-save `XMLADDFILE` loop over `_lEffectsMODs` files and
//!   the `ADDGUITEXT` calls that follow it (57233–57249) are not run
//!   implicitly by [`build_mod`]; the editor calls [`add_file`] and
//!   `translation::add_gui_text` on the written mod folder (or composes the
//!   save XML with [`add_file_documents`] first).  `SAVEITEM`'s
//!   `modtool.data.itm` cleanup is likewise editor state.
//! * `BEAUTIFYXML.exe` is not invoked: the tolerant DOM serializes the final
//!   document directly, and every generated fragment is parsed and validated
//!   with `modtool-mods`' ModOps model before the folder is written.
//!
//! # Gaps
//!
//! * `EXPORTTEMPLATES` reproduces the original line-oriented output (raw
//!   template lines with localized comments, ` />` collapsed to `/>`) rather
//!   than re-indenting the DOM; XML semantics are identical.
//! * `MERGEXML`/`XMLADDFILE` use the tolerant DOM; an input whose root is not
//!   `<ModOps>` (or a bare `<ModOp>` patch) is rejected with a structured
//!   error instead of `xmltest.exe`-style patching.  Full XPath patch
//!   semantics of `xmltest.exe` are out of scope (see `buildmenu` docs).
//! * `SAVELANGUAGES` writes the same object/description text to all eleven
//!   language files, exactly like `SAVELANGUAGE`; only the vehicle skin rows
//!   and any `extra_entries` vary per user of this API, not per language.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use modtool_anno::legacy_split::{
    self, LegacySplitError, LegacySplitOptions, LegacySplitSummary, LocalSource,
    OverwritePolicy as SplitOverwritePolicy, TemplateList,
};
use modtool_core::asset_xml::{Document, NodeId, NodeKind, XmlError};
use modtool_core::path::SafeRelativePath;
use modtool_mods::compiler::LegacyEditor;
use modtool_mods::guid::{Guid, GuidError, GuidRegistry};
use modtool_mods::metadata::{MetadataError, ModMetadata};
use modtool_mods::modops::{ModOpsDocument, ModOpsError, summarize_issues};
use modtool_mods::store::{
    CollisionPolicy, InstallOutcome, InstallRequest, ModStore, StoreError, validate_mod_name,
};
use modtool_tools::beautify::beautify_modops;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::buildmenu::{
    self, BuildMenuError, BuildMenuLayout, BuildMenuList, BuildMenuOutput, ProductionChainExport,
};
pub use crate::buildmenu::{
    FactoryTierData, NameTable, PoolListRow, ProductionChainOutcome, output_build_menu,
    output_pool_lists, output_production_chain,
};
use crate::translation::{
    self, GameTextDictionary, SaveLanguageInput, SaveLanguagesReport, TranslationError,
};
use crate::triggers::{
    self, TriggerError, TriggerGeneration, TriggerNames, TriggerOutputOptions, TriggerResetOutcome,
    TriggerState,
};

// ---------------------------------------------------------------------------
// Constants and filesystem layout
// ---------------------------------------------------------------------------

/// Mod-relative path of the generated ModOps file (`$G_ASSETXML`, 38961).
pub const ASSETS_XML_RELATIVE_PATH: &str = "data/config/export/main/asset/assets.xml";

/// `modtool.tag` (`CREATEMODTAG` / `modtool-mods::MODTOOL_TAG_FILE`).
pub const MODTOOL_TAG_FILE: &str = "modtool.tag";

/// The `modinfo` file name written by `MAKEJSON` (68484).  The Anno mod loader
/// and the shipped mods use this exact spelling; Windows resolves it
/// case-insensitively as `modinfo.json`.  [`ModInfoRequest::file_name`] can
/// override it.
pub const MODINFO_FILE_NAME: &str = "modinfo.Json";

/// `$G_BASEGUIDLOWEST` / `$G_BASEGUID` default (38957–38958).
pub const BASE_GUID_LOWEST: u32 = 1_400_000_000;

/// `GET2VAL` default width and height (`$VAL1 = 3`, `$VAL2 = 3`, 54408).
pub const DEFAULT_MODEL_WIDTH: f64 = 3.0;
/// `GET2VAL` default height.
pub const DEFAULT_MODEL_HEIGHT: f64 = 3.0;

/// `ModOp GUID='130248'` anchor of `XML_OUTPUTTRIGGERRESET` (54678).
pub const RESET_TRIGGER_ANCHOR: &str = "130248";

/// Default content-type line of `modtool.tag` per editor (`CREATEMOD` callers).
pub const fn editor_tag_type(editor: LegacyEditor) -> &'static str {
    match editor {
        LegacyEditor::Product => "Product",
        LegacyEditor::Farm => "Farm",
        LegacyEditor::Factory => "Factory",
        LegacyEditor::Item => "Item",
        LegacyEditor::Vehicle => "Vehicle",
        LegacyEditor::Public => "Public",
    }
}

/// `GETREGIONSTRING()` (48226–48244) return value for a set of checked region
/// boxes: `Moderate`, `Colony01`, `Arctic`, `Africa` in that fixed order.
pub fn region_string(moderate: bool, colony01: bool, arctic: bool, africa: bool) -> String {
    let mut regions: Vec<&str> = Vec::new();
    if moderate {
        regions.push("Moderate");
    }
    if colony01 {
        regions.push("Colony01");
    }
    if arctic {
        regions.push("Arctic");
    }
    if africa {
        regions.push("Africa");
    }
    regions.join(";")
}

/// `SORTER()` (67472–67476): `_` while `modtool_first` is non-zero.
pub fn sorter_prefix(modtool_first: bool) -> &'static str {
    if modtool_first { "_" } else { "" }
}

/// Paths and global switches used by the export pipeline.
///
/// The original reads these from process globals (`@ScriptDir`, `$GGTARGET`,
/// `$G_MODTOOL_FIRST`, `$G_BASEGUIDLOWEST`, `$G_MOD_AUTHOR`, `$G_VERSION`).
/// The port takes them from this struct so tests and the GUI can use any
/// directory; nothing consults the current working directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportLayout {
    /// Shared build-menu layout: `app_dir` (`@ScriptDir`), Anno `mods_root`,
    /// `$G_MODTOOL_FIRST` prefix, base GUID and language text files.
    pub build: BuildMenuLayout,
    /// `$GGTARGET`: the ModTool `new_mods` directory.
    pub new_mods_dir: PathBuf,
    /// `$G_MOD_AUTHOR` used for `ModToolAuthor` and `CreatorName`.
    pub author: String,
    /// `$G_VERSION` written as `ModToolVersion` when non-empty.
    pub version: String,
    /// Read-only folder `FIXMODEL` takes model files from; `None` uses the
    /// layout's own `modgraphics`.
    pub model_source_dir: Option<PathBuf>,
}

impl ExportLayout {
    /// Layout rooted at the ModTool directory `app_dir` (`@ScriptDir`):
    /// `new_mods` is `app_dir/new_mods`; `res`, `EditorFiles` and `modgraphics`
    /// are resolved through [`BuildMenuLayout`].  The Anno `mods` directory of
    /// the shared layout defaults to `app_dir/mods` and is not used unless the
    /// caller supplies an [`InstallOptions::target`].
    pub fn new(app_dir: impl Into<PathBuf>) -> Self {
        let app_dir = app_dir.into();
        Self {
            build: BuildMenuLayout::new(&app_dir, app_dir.join("mods")),
            new_mods_dir: app_dir.join("new_mods"),
            author: String::new(),
            version: String::new(),
            model_source_dir: None,
        }
    }

    /// Use a different `new_mods` directory (`$GGTARGET`).
    pub fn with_new_mods_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.new_mods_dir = dir.into();
        self
    }

    /// Set `$G_MOD_AUTHOR`.
    pub fn with_author(mut self, author: impl Into<String>) -> Self {
        self.author = author.into();
        self
    }

    /// Set `$G_VERSION`.
    pub fn with_version(mut self, version: impl Into<String>) -> Self {
        self.version = version.into();
        self
    }

    /// Set `$G_MODTOOL_FIRST` (affects `SORTER()` only).
    pub fn with_modtool_first(mut self, modtool_first: bool) -> Self {
        self.build = self.build.with_modtool_first(modtool_first);
        self
    }

    /// Set `$G_BASEGUIDLOWEST`.
    pub fn with_base_guid(mut self, base_guid_lowest: u32) -> Self {
        self.build = self.build.with_base_guid(base_guid_lowest);
        self
    }

    /// `SORTER()` for this layout.
    pub fn sorter(&self) -> &str {
        &self.build.sorter_prefix
    }

    /// `@ScriptDir`.
    pub fn app_dir(&self) -> &Path {
        &self.build.app_dir
    }

    /// `EditorFiles/`.
    pub fn editor_files(&self) -> PathBuf {
        self.build.editor_files()
    }

    /// `EditorFiles/_tAll/`.
    pub fn t_all_dir(&self) -> PathBuf {
        self.build.t_all_dir()
    }

    /// `res/`.
    pub fn res_dir(&self) -> PathBuf {
        self.build.res_dir()
    }

    /// `modgraphics/`.
    pub fn modgraphics_dir(&self) -> PathBuf {
        self.build.modgraphics_dir()
    }

    /// `bin/` (`$APPBIN`).
    pub fn bin_dir(&self) -> PathBuf {
        self.app_dir().join("bin")
    }

    /// `source_xml/` (`$GGTEMPLATES` lives here).
    pub fn source_xml_dir(&self) -> PathBuf {
        self.app_dir().join("source_xml")
    }
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Structured errors from export/output/splitter operations.
#[derive(Debug, Error)]
pub enum ExportError {
    /// A file system operation failed.
    #[error("I/O error at {path}: {source}")]
    Io {
        /// Path being accessed.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },
    /// XML could not be parsed from a named file.
    #[error("XML error in {path}: {source}")]
    Xml {
        /// Path being parsed.
        path: PathBuf,
        /// Underlying tolerant-DOM error.
        #[source]
        source: XmlError,
    },
    /// A DOM edit failed.
    #[error("XML DOM operation failed: {0}")]
    Dom(#[from] XmlError),
    /// The save document is not a valid ModOps document.
    #[error("ModOps validation failed: {0}")]
    ModOps(#[from] ModOpsError),
    /// A required input file or directory is missing.
    #[error("missing required input: {0}")]
    MissingInput(PathBuf),
    /// A caller-supplied value is invalid.
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// A generated or caller-supplied relative path is unsafe.
    #[error("unsafe relative path {path:?}: {reason}")]
    UnsafePath {
        /// The rejected path.
        path: String,
        /// Why it was rejected.
        reason: String,
    },
    /// The target mod folder exists and overwriting was not confirmed.
    #[error("mod folder already exists (overwrite was not confirmed): {0}")]
    ModExists(PathBuf),
    /// `modtool-mods` metadata validation failed.
    #[error(transparent)]
    Metadata(#[from] MetadataError),
    /// A build-menu/production-chain helper failed.
    #[error(transparent)]
    BuildMenu(#[from] BuildMenuError),
    /// A translation helper failed.
    #[error(transparent)]
    Translation(#[from] TranslationError),
    /// A trigger helper failed.
    #[error(transparent)]
    Trigger(#[from] TriggerError),
    /// The mod install store failed.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// GUID parsing or allocation failed.
    #[error(transparent)]
    Guid(#[from] GuidError),
    /// The Rust AssetSplit port failed.
    #[error(transparent)]
    Split(#[from] LegacySplitError),
    /// JSON serialization failed.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// The generated `assets.xml` failed ModOps validation.
    #[error("generated assets.xml is not a valid ModOps document: {0}")]
    InvalidSaveXml(String),
}

fn io_error(path: &Path, source: std::io::Error) -> ExportError {
    ExportError::Io {
        path: path.to_path_buf(),
        source,
    }
}

// ---------------------------------------------------------------------------
// Small shared helpers
// ---------------------------------------------------------------------------

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_sibling(path: &Path, tag: &str) -> PathBuf {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let stem = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    parent.join(format!(".{stem}.{tag}.{}.{counter}", std::process::id()))
}

/// Write `bytes` to `path` atomically (temp file in the same directory, then
/// rename over the destination).  Parent directories are created.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), ExportError> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
    let temp = temp_sibling(path, "tmp");
    fs::write(&temp, bytes).map_err(|source| {
        let _ = fs::remove_file(&temp);
        io_error(&temp, source)
    })?;
    if let Err(source) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(io_error(path, source));
    }
    Ok(())
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, ExportError> {
    fs::read(path).map_err(|source| {
        if source.kind() == std::io::ErrorKind::NotFound {
            ExportError::MissingInput(path.to_path_buf())
        } else {
            io_error(path, source)
        }
    })
}

fn parse_document_bytes(path: &Path, bytes: &[u8]) -> Result<Document, ExportError> {
    Document::parse_bytes(bytes).map_err(|source| ExportError::Xml {
        path: path.to_path_buf(),
        source,
    })
}

fn safe_relative(raw: &str, what: &str) -> Result<SafeRelativePath, ExportError> {
    SafeRelativePath::parse(raw).map_err(|source| ExportError::UnsafePath {
        path: what.to_owned(),
        reason: source.to_string(),
    })
}

/// AutoIt `Int()`-like normalization for GUID comparison: trim, decimal digits
/// lose leading zeros, anything else is returned trimmed.
fn normalize_guid_text(raw: &str) -> String {
    buildmenu::normalize_guid(raw)
}

/// Escape text for an XML element body.
fn escape_xml_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            other => out.push(other),
        }
    }
    out
}

/// Rewrite the XML declaration's `encoding` pseudo-attribute to `utf-8` so a
/// UTF-8 document serialized by `Document::to_string()` is self-consistent.
/// A declaration without `encoding` (or without a declaration at all) is left
/// untouched.
fn normalize_xml_declaration_utf8(xml: &str) -> String {
    let Some(start) = xml.find("<?xml") else {
        return xml.to_owned();
    };
    let Some(relative_end) = xml[start..].find("?>") else {
        return xml.to_owned();
    };
    let end = start + relative_end + 2;
    let declaration = &xml[start..end];
    let lower = declaration.to_ascii_lowercase();
    let Some(encoding_at) = lower.find("encoding") else {
        return xml.to_owned();
    };
    let after = &declaration[encoding_at + "encoding".len()..];
    let Some(quote_offset) = after.find(['"', '\'']) else {
        return xml.to_owned();
    };
    let quote = after.as_bytes()[quote_offset] as char;
    let value_start = encoding_at + "encoding".len() + quote_offset + 1;
    let Some(value_len) = declaration[value_start..].find(quote) else {
        return xml.to_owned();
    };
    let value = &declaration[value_start..value_start + value_len];
    if value.eq_ignore_ascii_case("utf-8") || value.eq_ignore_ascii_case("utf8") {
        return xml.to_owned();
    }
    let mut output = String::with_capacity(xml.len() + 4);
    output.push_str(&xml[..value_start]);
    output.push_str("utf-8");
    output.push_str(&xml[value_start + value_len..]);
    output
}

/// Sanitize text for an XML 1.0 comment (`--` and a trailing `-` are illegal).
fn comment_text(raw: &str) -> String {
    let mut text = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\t' | '\n' | '\r' => text.push(' '),
            '\u{0}'..='\u{1F}' | '\u{7F}' | '\u{FFFE}' | '\u{FFFF}' => {}
            _ => text.push(ch),
        }
    }
    while text.contains("--") {
        text = text.replace("--", "- -");
    }
    while text.ends_with('-') {
        text.push(' ');
    }
    text
}

/// Return the text of the first direct child element named `name`.
fn child_text(document: &Document, parent: NodeId, name: &str) -> Option<String> {
    document
        .child(parent, name)
        .and_then(|node| document.text_content(node))
        .map(|text| text.trim().to_owned())
}

/// Collect `Asset/Values/Standard/GUID` values in document order.
fn asset_guids_in_document(document: &Document) -> Vec<String> {
    let mut guids = Vec::new();
    for asset in document.descendants_named(document.root(), "Asset") {
        if let Some(text) = document.path_text(asset, &["Values", "Standard", "GUID"]) {
            let value = text.trim();
            if !value.is_empty() {
                guids.push(value.to_owned());
            }
        }
    }
    guids
}

/// Collect every `Standard/GUID` descendant (the original `//Standard/GUID`
/// XPath), in document order.
pub fn standard_guids_in_document(document: &Document) -> Vec<String> {
    let mut guids = Vec::new();
    for standard in document.descendants_named(document.root(), "Standard") {
        for guid in document.children_named(standard, "GUID") {
            if let Some(text) = document.text_content(guid) {
                let value = text.trim();
                if !value.is_empty() {
                    guids.push(value.to_owned());
                }
            }
        }
    }
    guids
}

/// Copy all files below `source` into `destination` (recursively, sorted).
/// Symlinks and reparse points are skipped with a warning; unsafe relative
/// names abort the copy.
fn copy_directory_tree(
    source: &Path,
    destination: &Path,
    warnings: &mut Vec<String>,
) -> Result<usize, ExportError> {
    let mut pending = vec![(source.to_path_buf(), PathBuf::new())];
    let mut copied = 0usize;
    while let Some((dir, relative)) = pending.pop() {
        let mut entries: Vec<_> = fs::read_dir(&dir)
            .map_err(|error| io_error(&dir, error))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| io_error(&dir, error))?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let child_relative = if relative.as_os_str().is_empty() {
                PathBuf::from(&name)
            } else {
                relative.join(&name)
            };
            let relative_slash = child_relative.to_string_lossy().replace('\\', "/");
            let _safe = safe_relative(&relative_slash, &relative_slash)?;
            let file_type = entry
                .file_type()
                .map_err(|error| io_error(&entry.path(), error))?;
            if file_type.is_symlink() {
                warnings.push(format!(
                    "skipped symbolic link in model folder: {}",
                    entry.path().display()
                ));
                continue;
            }
            if file_type.is_dir() {
                pending.push((entry.path(), child_relative));
            } else if file_type.is_file() {
                let target = destination.join(&child_relative);
                write_atomic(&target, &read_bytes(&entry.path())?)?;
                copied += 1;
            }
        }
    }
    Ok(copied)
}

/// Copy one [`ExtraResource`] into the staged mod folder and return the
/// mod-relative paths written (sorted).
fn copy_extra_resource(
    stage: &Path,
    resource: &ExtraResource,
    warnings: &mut Vec<String>,
) -> Result<Vec<String>, ExportError> {
    validate_extra_resource(resource)?;
    match resource {
        ExtraResource::File {
            source,
            relative_path,
        } => {
            let relative = safe_relative(relative_path, relative_path)?;
            let relative_slash = relative.as_slash_string();
            write_atomic(&stage.join(relative.as_path()), &read_bytes(source)?)?;
            Ok(vec![relative_slash])
        }
        ExtraResource::Directory {
            source,
            relative_path,
        } => {
            let relative = safe_relative(relative_path, relative_path)?;
            let destination = stage.join(relative.as_path());
            fs::create_dir_all(&destination).map_err(|error| io_error(&destination, error))?;
            let before = list_mod_files(stage)?;
            copy_directory_tree(source, &destination, warnings)?;
            let prefix = format!("{}/", relative.as_slash_string());
            let after = list_mod_files(stage)?;
            Ok(after
                .into_iter()
                .filter(|file| !before.contains(file) && file.starts_with(&prefix))
                .collect())
        }
    }
}

// ---------------------------------------------------------------------------
// GET2VAL / names / ASSETTYPE
// ---------------------------------------------------------------------------

/// `GET2VAL($VAL1 = 3, $VAL2 = 3)` (54408–54441): the model width and height
/// entered in the "Unknown model size" dialog.
///
/// The dialog itself is GUI-only.  The original prefilled the two inputs with
/// `3` and passed their raw strings to `FIXMODEL`, where a non-numeric value
/// silently became `0` in the `BuildBlocker` divisions.  This port parses the
/// values up front: an empty field keeps the default `3`, a positive finite
/// number is accepted, and anything else is an error so the GUI can ask again.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelDimensions {
    /// `$IMODELWIDTH` (`GET2VAL` `$ARR[0]`).
    pub width: f64,
    /// `$IMODELHEIGHT` (`GET2VAL` `$ARR[1]`).
    pub height: f64,
}

impl Default for ModelDimensions {
    fn default() -> Self {
        Self {
            width: DEFAULT_MODEL_WIDTH,
            height: DEFAULT_MODEL_HEIGHT,
        }
    }
}

impl ModelDimensions {
    /// Build from explicit numeric values.
    pub fn new(width: f64, height: f64) -> Result<Self, ExportError> {
        for (label, value) in [("width", width), ("height", height)] {
            if !value.is_finite() || value <= 0.0 {
                return Err(ExportError::InvalidInput(format!(
                    "model {label} must be a positive number, got {value}"
                )));
            }
        }
        Ok(Self { width, height })
    }

    /// `GET2VAL` result from the dialog's two text fields.  Empty fields use
    /// the original defaults (`3`); non-numeric, zero, negative or non-finite
    /// input is rejected.
    pub fn from_dialog_inputs(width: &str, height: &str) -> Result<Self, ExportError> {
        let parse = |raw: &str, default: f64, label: &str| -> Result<f64, ExportError> {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Ok(default);
            }
            let value: f64 = trimmed.parse().map_err(|_| {
                ExportError::InvalidInput(format!("model {label} {raw:?} is not a number"))
            })?;
            if !value.is_finite() || value <= 0.0 {
                return Err(ExportError::InvalidInput(format!(
                    "model {label} must be a positive number, got {raw:?}"
                )));
            }
            Ok(value)
        };
        let width = parse(width, DEFAULT_MODEL_WIDTH, "width")?;
        let height = parse(height, DEFAULT_MODEL_HEIGHT, "height")?;
        Ok(Self { width, height })
    }

    /// Format one dimension the way AutoIt converts the division result to a
    /// string: `1.5`, `2`, `-1.5`, `-2`.
    fn format_value(value: f64) -> String {
        if value == 0.0 {
            "0".to_owned()
        } else {
            value.to_string()
        }
    }
}

/// `GET2VAL` (54408–54441) non-dialog part: read the two model-size fields and
/// return the validated dimensions.  The original returned the raw input
/// strings; see [`ModelDimensions`] for the validation fixes.
pub fn get2_val(width: &str, height: &str) -> Result<ModelDimensions, ExportError> {
    ModelDimensions::from_dialog_inputs(width, height)
}

/// Cleaned names computed by `CREATEMOD` (53164–53175): the icon name is
/// `CLEANSTRING($ONAME)`; the default mod name adds the region suffix (except
/// for `Item` and `Vehicle`) and the dialog value is cleaned the same way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExportNames {
    /// `$ICONNAME`: `CLEANSTRING($ONAME)` without the region suffix.
    pub icon_name: String,
    /// Default value of `$IMODNAME_SAVE` (cleaned object name + suffix).
    pub default_mod_name: String,
    /// Final cleaned mod name that was or will be used.
    pub mod_name: String,
    /// Final mod folder name: `SORTER()` + `mod_name`.
    pub folder_name: String,
}

/// `GETREGIONSTRING` suffix appended to the default mod name (53169–53174):
/// `_aw` (Moderate), `_nw` (Colony01), `_ar` (Arctic), `_en` (Africa), in that
/// order and only when the region string contains the region name.
pub fn region_suffix(region: &str) -> String {
    let mut suffix = String::new();
    if region.contains("Moderate") {
        suffix.push_str("_aw");
    }
    if region.contains("Colony01") {
        suffix.push_str("_nw");
    }
    if region.contains("Arctic") {
        suffix.push_str("_ar");
    }
    if region.contains("Africa") {
        suffix.push_str("_en");
    }
    suffix
}

/// Compute the cleaned names of a mod export (`CREATEMOD` 53164–53175, 53230).
///
/// * `object_name` — `$ONAME`; `CLEANSTRING` is applied.
/// * `mod_name_override` — the dialog value (`$RESSAVE`); when `Some` it is
///   cleaned and used verbatim (the region suffix is *not* re-applied, exactly
///   like the original "Save" button, which only cleans the field value).
/// * `region` — `GETREGIONSTRING()`; the suffix is only added for editors other
///   than `Item` and `Vehicle`.
///
/// The original allowed an empty cleaned name (producing `icon_.png` and a
/// nameless folder on a crafted dialog input); the port rejects that.
pub fn derive_export_names(
    layout: &ExportLayout,
    editor: LegacyEditor,
    object_name: &str,
    mod_name_override: Option<&str>,
    region: &str,
) -> Result<ExportNames, ExportError> {
    let icon_name = buildmenu::clean_string(object_name);
    if icon_name.is_empty() {
        return Err(ExportError::InvalidInput(format!(
            "object name {object_name:?} produces an empty CLEANSTRING name"
        )));
    }
    let mut default_mod_name = icon_name.clone();
    if !matches!(editor, LegacyEditor::Item | LegacyEditor::Vehicle) {
        default_mod_name.push_str(&region_suffix(region));
    }
    let mod_name = match mod_name_override {
        Some(raw) => buildmenu::clean_string(raw),
        None => default_mod_name.clone(),
    };
    if mod_name.is_empty() {
        return Err(ExportError::InvalidInput(
            "mod name is empty after CLEANSTRING".to_owned(),
        ));
    }
    let folder_name = format!("{}{}", layout.sorter(), mod_name);
    validate_mod_name(&folder_name).map_err(|_| {
        ExportError::InvalidInput(format!("unsafe mod folder name {folder_name:?}"))
    })?;
    Ok(ExportNames {
        icon_name,
        default_mod_name,
        mod_name,
        folder_name,
    })
}

/// `ASSETTYPE` result values (67514–67522).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum AssetType {
    /// `0`: original game asset (no `_MOD].xml` wrapper and below the base GUID).
    Original = 0,
    /// `1`: original asset overridden by a ModTool `_MOD].xml` wrapper.
    ModifiedOriginal = 1,
    /// `2`: asset in the mod GUID range (`>= $G_BASEGUIDLOWEST`).
    ModAsset = 2,
}

impl AssetType {
    /// Raw AutoIt return value (`0`, `1` or `2`).
    pub const fn code(self) -> u8 {
        self as u8
    }
}

/// `ASSETTYPE($ID)` (67514–67522).
///
/// * `id` may be a GUID or an existing file path (`FILENAMEFROMID` returns the
///   path when it exists).
/// * A GUID below `$G_BASEGUIDLOWEST` is a modified original when
///   `FILENAMEFROMID($ID, True)` resolves to a wrapper whose name contains
///   `_MOD].xml`; otherwise it is an original.
/// * A GUID at or above `$G_BASEGUIDLOWEST` is always a mod asset.
///
/// `t_all_dir` is `EditorFiles/_tAll`.  When it is `None` or missing, no
/// wrapper can be found for an original GUID (returns [`AssetType::Original`]);
/// the GUI can pass `Some` once the cache exists.  Unlike the original the
/// lookup is deterministic: a sorted directory scan preferring `_MOD].xml`.
pub fn asset_type(id: &str, t_all_dir: Option<&Path>) -> AssetType {
    let raw = id.trim();
    let path = Path::new(raw);
    if path.is_file() && path.to_string_lossy().contains("_MOD].xml") {
        return AssetType::ModifiedOriginal;
    }
    let numeric = buildmenu::guid_number(raw);
    if numeric >= u64::from(BASE_GUID_LOWEST) {
        return AssetType::ModAsset;
    }
    if let Some(t_all_dir) = t_all_dir
        && let Ok(Some(wrapper)) = find_t_all_wrapper(t_all_dir, raw, true)
        && wrapper.to_string_lossy().contains("_MOD].xml")
    {
        return AssetType::ModifiedOriginal;
    }
    AssetType::Original
}

/// `ISASSETVALID($TEMPLATE, $FILTERARR, $EXCLUDE)` (68744–68762).
///
/// Dead in 5.5 (the splitter's C# `AssetSplit.exe` never used it), kept for
/// completeness.  A filter ending in `*` is a substring test on the prefix,
/// any other filter is an exact match.  The original `BitXOR($RET, $EXCLUDE)`
/// returns true when exactly one of "matched" and "exclude" is true; with an
/// empty filter list it returns `exclude`.  The port reproduces that logic
/// without AutoIt's truthiness coercion.
pub fn is_asset_valid(template: &str, filters: &[String], exclude: bool) -> bool {
    if filters.is_empty() {
        return exclude;
    }
    let mut matched = false;
    for filter in filters {
        if let Some(prefix) = filter.strip_suffix('*') {
            if template.contains(prefix) {
                matched = true;
                break;
            }
        } else if template == filter {
            matched = true;
            break;
        }
    }
    matched ^ exclude
}

/// `FILENAMEFROMID`/`FILENAMEWILD` subset (48385–48444): resolve the
/// `EditorFiles/_tAll/<GUID> [*.xml` wrapper of an asset.
///
/// * An existing file path is returned unchanged (the original `FileExists`
///   shortcut of `FILENAMEFROMID`).
/// * Otherwise `_tAll` is scanned for files whose name starts with
///   `<normalized GUID> [`.  Empty (zero-byte) files are ignored.
/// * With `prefer_mod` the `_MOD].xml` wrapper wins over an original wrapper,
///   matching `FILENAMEFROMID(..., True)` / `FILENAMEWILD`'s `_MOD` handling.
/// * The candidates are sorted before selection so the result is
///   deterministic (the original depended on directory order).
///
/// Returns `Ok(None)` when the directory or no matching wrapper exists.
pub fn find_t_all_wrapper(
    t_all_dir: &Path,
    guid: &str,
    prefer_mod: bool,
) -> Result<Option<PathBuf>, ExportError> {
    let raw = guid.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    let path = Path::new(raw);
    if path.is_file() {
        return Ok(Some(path.to_path_buf()));
    }
    let normalized = normalize_guid_text(raw);
    if normalized.is_empty() {
        return Ok(None);
    }
    let entries = match fs::read_dir(t_all_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(io_error(t_all_dir, error)),
    };
    let prefix = format!("{normalized} [");
    let mut names: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| io_error(t_all_dir, error))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with(&prefix) {
            continue;
        }
        let metadata = entry
            .metadata()
            .map_err(|error| io_error(&entry.path(), error))?;
        if metadata.is_file() && metadata.len() > 0 {
            names.push(name);
        }
    }
    names.sort();
    if names.is_empty() {
        return Ok(None);
    }
    let chosen = if prefer_mod {
        names
            .iter()
            .rev()
            .find(|name| name.contains("_MOD].xml"))
            .or_else(|| names.first())
            .cloned()
    } else {
        names.first().cloned()
    };
    Ok(chosen.map(|name| t_all_dir.join(name)))
}

fn first_object_filename(document: &Document) -> Option<String> {
    for object in document.descendants_named(document.root(), "Object") {
        let Some(variations) = document.child(object, "Variations") else {
            continue;
        };
        let Some(item) = document
            .child_elements(variations)
            .find(|&child| document.name(child) == Some("Item"))
        else {
            continue;
        };
        if let Some(filename) = document.child(item, "Filename") {
            let value = document
                .text_content(filename)
                .map(|text| text.trim().to_owned())
                .unwrap_or_default();
            if !value.is_empty() {
                return Some(value);
            }
        }
    }
    None
}

/// Read the model filename of the asset wrapper in `EditorFiles/_tAll`.
///
/// Both [`output_model`] and [`xget_model_string`] share this DOM lookup (the
/// original `XGETMODELSTRING` used XPath `//Object/Variations/Item[1]/Filename`
/// and `OUTPUTMODEL` scanned raw lines).  The first non-empty match wins.
fn model_filename_from_t_all(
    layout: &ExportLayout,
    guid: &str,
    fallback_guid: Option<&str>,
) -> Result<Option<(PathBuf, String)>, ExportError> {
    let t_all = layout.t_all_dir();
    let Some(wrapper) = find_t_all_wrapper(&t_all, guid, true)? else {
        if let Some(fallback) = fallback_guid
            .map(str::trim)
            .filter(|value| !value.is_empty())
            && fallback != guid
            && let Some(wrapper) = find_t_all_wrapper(&t_all, fallback, true)?
        {
            let bytes = read_bytes(&wrapper)?;
            let document = parse_document_bytes(&wrapper, &bytes)?;
            return Ok(first_object_filename(&document).map(|name| (wrapper, name)));
        }
        return Ok(None);
    };
    let bytes = read_bytes(&wrapper)?;
    let document = parse_document_bytes(&wrapper, &bytes)?;
    Ok(first_object_filename(&document).map(|name| (wrapper, name)))
}

/// `OUTPUTMODEL($OUTFILE, $GUID)` (54613–54642).
///
/// Finds the `_tAll` wrapper of `guid`, reads the first
/// `<Object>/<Variations>/<Item>/<Filename>` value and writes
/// `<Filename>value</Filename>` to `out_file` (the original's `tmp_model.xml` /
/// `tmp.tmp`), returning the value for the caller's `_XMLREPLACE`.  A missing
/// wrapper, `<Object>` without `<Filename>` or an empty value returns
/// `Ok(None)` without writing `out_file` (the original returned `""`; the
/// `While 1` loop that could read past the end of the file is replaced by the
/// DOM lookup).
///
/// Deviations: prefers the `_MOD].xml` wrapper like `XGETMODELSTRING`; the
/// written value is XML-escaped; parsing errors are returned instead of
/// showing an info box.
pub fn output_model(
    layout: &ExportLayout,
    guid: &str,
    out_file: &Path,
) -> Result<Option<String>, ExportError> {
    let Some((_wrapper, value)) = model_filename_from_t_all(layout, guid, None)? else {
        return Ok(None);
    };
    let line = format!("<Filename>{}</Filename>\n", escape_xml_text(&value));
    write_atomic(out_file, line.as_bytes())?;
    Ok(Some(value))
}

/// `XGETMODELSTRING($GUID)` (54643–54667).
///
/// Reads the model filename from `EditorFiles/_tAll` using `guid`, falling back
/// to `fallback_guid` (the original read `GUICtrlRead($IGUID)` when no wrapper
/// existed — the GUI passes the current asset GUID here).  Returns `Ok(None)`
/// when neither wrapper has an `<Object>/<Variations>/<Item>/<Filename>`
/// value.  Unlike the original, the fallback is only used when the primary
/// wrapper is missing, and a malformed wrapper is a structured error.
pub fn xget_model_string(
    layout: &ExportLayout,
    guid: &str,
    fallback_guid: Option<&str>,
) -> Result<Option<String>, ExportError> {
    Ok(model_filename_from_t_all(layout, guid, fallback_guid)?.map(|(_path, name)| name))
}

// ---------------------------------------------------------------------------
// MAKEJSON (modinfo.Json)
// ---------------------------------------------------------------------------

/// Localized string map used by `modinfo.Json`: the eleven language keys in
/// the exact order written by `MAKEJSON` (68492–68530).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModInfoLanguageMap<T> {
    /// `Chinese`
    #[serde(rename = "Chinese")]
    pub chinese: T,
    /// `English`
    #[serde(rename = "English")]
    pub english: T,
    /// `French`
    #[serde(rename = "French")]
    pub french: T,
    /// `German`
    #[serde(rename = "German")]
    pub german: T,
    /// `Italian`
    #[serde(rename = "Italian")]
    pub italian: T,
    /// `Japanese`
    #[serde(rename = "Japanese")]
    pub japanese: T,
    /// `Korean`
    #[serde(rename = "Korean")]
    pub korean: T,
    /// `Polish`
    #[serde(rename = "Polish")]
    pub polish: T,
    /// `Russian`
    #[serde(rename = "Russian")]
    pub russian: T,
    /// `Spanish`
    #[serde(rename = "Spanish")]
    pub spanish: T,
    /// `Taiwanese`
    #[serde(rename = "Taiwanese")]
    pub taiwanese: T,
}

impl<T: Clone> ModInfoLanguageMap<T> {
    /// The same value for all eleven languages (the original wrote the same
    /// `$CATEGORY`/`$MODNAME`/`$DESCRIPTION` value into every language key).
    pub fn uniform(value: T) -> Self {
        Self {
            chinese: value.clone(),
            english: value.clone(),
            french: value.clone(),
            german: value.clone(),
            italian: value.clone(),
            japanese: value.clone(),
            korean: value.clone(),
            polish: value.clone(),
            russian: value.clone(),
            spanish: value.clone(),
            taiwanese: value,
        }
    }

    /// All eleven `(language, value)` pairs in file order.
    pub fn entries(&self) -> [(&'static str, &T); 11] {
        [
            ("Chinese", &self.chinese),
            ("English", &self.english),
            ("French", &self.french),
            ("German", &self.german),
            ("Italian", &self.italian),
            ("Japanese", &self.japanese),
            ("Korean", &self.korean),
            ("Polish", &self.polish),
            ("Russian", &self.russian),
            ("Spanish", &self.spanish),
            ("Taiwanese", &self.taiwanese),
        ]
    }
}

/// `modinfo.Json` document written by `MAKEJSON` (68444–68538).
///
/// The field order, the eleven-language maps and the null defaults match the
/// original.  Serialization goes through `serde_json`, which fixes the
/// original string concatenation bugs (unescaped quotes/backslashes/control
/// characters) while keeping the intended JSON values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModInfo {
    /// `Version` (string `"1"` in the original).
    #[serde(rename = "Version")]
    pub version: String,
    /// `ModID`: `modtool` plus one `_<guid>` per localized GUID.
    #[serde(rename = "ModID")]
    pub mod_id: String,
    /// `IncompatibleIds`: the original always wrote `[null]`.
    #[serde(rename = "IncompatibleIds")]
    pub incompatible_ids: Vec<Option<String>>,
    /// `ModDependencies`: always `null` in the original.
    #[serde(rename = "ModDependencies")]
    pub mod_dependencies: Option<serde_json::Value>,
    /// `Category`: comma-joined `<Template>` values of every asset, or `null`
    /// when the document has no template.
    #[serde(rename = "Category")]
    pub category: ModInfoLanguageMap<Option<String>>,
    /// `ModName`: the cleaned mod name in all eleven languages.
    #[serde(rename = "ModName")]
    pub mod_name: ModInfoLanguageMap<String>,
    /// `Description`: comma-joined localized texts of the localized GUIDs, or
    /// `null` when no GUID has a dictionary text.
    #[serde(rename = "Description")]
    pub description: ModInfoLanguageMap<Option<String>>,
    /// `KnownIssues`: always `null` in the original.
    #[serde(rename = "KnownIssues")]
    pub known_issues: Option<serde_json::Value>,
    /// `DLCDependencies`: always `null` in the original.
    #[serde(rename = "DLCDependencies")]
    pub dlc_dependencies: Option<serde_json::Value>,
    /// `CreatorName`: `$G_MOD_AUTHOR`.
    #[serde(rename = "CreatorName")]
    pub creator_name: String,
    /// `CreatorContact`: always `null` in the original.
    #[serde(rename = "CreatorContact")]
    pub creator_contact: Option<String>,
    /// `Image`: always `null` in the original.
    #[serde(rename = "Image")]
    pub image: Option<String>,
}

impl ModInfo {
    /// The text `MAKEJSON` writes (68480-68536).
    pub fn to_json(&self) -> Result<String, ExportError> {
        fn map<T: Clone + Serialize>(
            name: &str,
            values: &ModInfoLanguageMap<T>,
        ) -> Result<String, ExportError> {
            let mut lines = Vec::new();
            for (language, value) in values.entries() {
                lines.push(format!(
                    "\t\"{language}\": {}",
                    serde_json::to_string(value)?
                ));
            }
            Ok(format!("\t\"{name}\": {{\n{}\n\t}}", lines.join(",\n")))
        }
        let ids: Vec<String> = self
            .incompatible_ids
            .iter()
            .map(serde_json::to_string)
            .collect::<Result<_, _>>()?;
        let field = |name: &str, value: String| format!("\t\"{name}\": {value}");
        let fields = [
            field("Version", serde_json::to_string(&self.version)?),
            field("ModID", serde_json::to_string(&self.mod_id)?),
            format!("\t\"IncompatibleIds\": [\n  {}]", ids.join(",")),
            field(
                "ModDependencies",
                serde_json::to_string(&self.mod_dependencies)?,
            ),
            map("Category", &self.category)?,
            map("ModName", &self.mod_name)?,
            map("Description", &self.description)?,
            field("KnownIssues", serde_json::to_string(&self.known_issues)?),
            field(
                "DLCDependencies",
                serde_json::to_string(&self.dlc_dependencies)?,
            ),
            field("CreatorName", serde_json::to_string(&self.creator_name)?),
            field(
                "CreatorContact",
                serde_json::to_string(&self.creator_contact)?,
            ),
            field("Image", serde_json::to_string(&self.image)?),
        ];
        Ok(format!("{{\n{}\n}}\n", fields.join(",\n")).replace('\n', "\r\n"))
    }

    /// Parse a `modinfo.Json` document (used by tests and by the mod manager).
    pub fn from_json(json: &str) -> Result<Self, ExportError> {
        Ok(serde_json::from_str(json)?)
    }
}

/// Report of a written `modinfo.Json`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModInfoReport {
    /// Path of the written file (normally `<mod>/modinfo.Json`).
    pub path: PathBuf,
    /// The serialized metadata.
    pub info: ModInfo,
    /// Number of bytes written.
    pub bytes: usize,
}

/// Options of the `MAKEJSON` step inside [`build_mod`].
#[derive(Debug, Clone, Default)]
pub struct ModInfoRequest {
    /// `$MOD`: defaults to the cleaned mod name of the export (without the
    /// sorter prefix), like `$MODNAME` in `SAVEPUBLIC`.
    pub mod_name: Option<String>,
    /// `$G_MOD_AUTHOR`: defaults to [`ExportLayout::author`].
    pub author: Option<String>,
    /// `Version` field; defaults to [`MODINFO_VERSION`].
    pub version: Option<String>,
    /// Output file name; defaults to [`MODINFO_FILE_NAME`] (`modinfo.Json`).
    pub file_name: Option<String>,
    /// Text dictionary used for the localized GUID scan; defaults to the
    /// dictionary of the [`LanguagesRequest`] (after `OBJTOLANGDICT`), or a
    /// dictionary containing only the object name/description of the export.
    pub dictionary: Option<GameTextDictionary>,
    /// Extra `(GUID, text)` dictionary entries applied before the scan (e.g.
    /// texts added by `ADDGUITEXT` or `SAVETRIGGERS`).
    pub extra_texts: Vec<(String, String)>,
}

/// Default `Version` string of `MAKEJSON` (68448).
pub const MODINFO_VERSION: &str = "1";

/// Build the `modinfo.Json` model from an `assets.xml` document (`MAKEJSON`,
/// 68444–68538).
///
/// The original read `//Standard/GUID` (every `Standard/GUID` descendant, in
/// document order) and `//Asset/Template`, resolved each GUID with `TEXTFORID`,
/// appended the localized texts of all GUIDs whose text differs from the GUID
/// to `$DESCRIPTION`, and appended `_<guid>` to `$MODID` for the same GUIDs.
/// `$CATEGORY` is the comma-joined list of asset templates in document order.
///
/// Fixes: GUIDs are de-duplicated (a repeated GUID no longer adds its text and
/// suffix twice), empty templates are skipped, and a document without any
/// `Standard/GUID` is a structured error instead of silently skipping the
/// file.  Duplicate templates are preserved because the original (and the
/// shipped `zzzTrigger/modinfo.Json`, `"TownhallItem,Trigger,Trigger"`) lists
/// one entry per asset.
pub fn build_modinfo(
    assets_xml: &str,
    mod_name: &str,
    author: &str,
    dictionary: &GameTextDictionary,
    version: &str,
) -> Result<ModInfo, ExportError> {
    let document = Document::parse(assets_xml)?;
    build_modinfo_from_document(&document, mod_name, author, dictionary, version)
}

fn build_modinfo_from_document(
    document: &Document,
    mod_name: &str,
    author: &str,
    dictionary: &GameTextDictionary,
    version: &str,
) -> Result<ModInfo, ExportError> {
    if document.root_element().is_none() {
        return Err(ExportError::InvalidInput(
            "assets.xml has no root element".to_owned(),
        ));
    }
    let mut templates: Vec<String> = Vec::new();
    for asset in document.descendants_named(document.root(), "Asset") {
        if let Some(template) = child_text(document, asset, "Template")
            && !template.is_empty()
        {
            templates.push(template);
        }
    }
    let category = if templates.is_empty() {
        None
    } else {
        Some(templates.join(","))
    };

    let mut guids: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for raw in standard_guids_in_document(document) {
        let key = normalize_guid_text(&raw);
        if key.is_empty() {
            continue;
        }
        if seen.insert(key) {
            guids.push(raw);
        }
    }
    if guids.is_empty() {
        return Err(ExportError::InvalidInput(
            "assets.xml has no Standard/GUID elements for MAKEJSON".to_owned(),
        ));
    }

    let mut mod_id = String::from("modtool");
    let mut description_parts: Vec<String> = Vec::new();
    for guid in &guids {
        let text = dictionary.text_for_id(guid);
        if text != *guid {
            mod_id.push('_');
            mod_id.push_str(guid);
            description_parts.push(text);
        }
    }
    let description = if description_parts.is_empty() {
        None
    } else {
        Some(description_parts.join(","))
    };

    Ok(ModInfo {
        version: version.to_owned(),
        mod_id,
        incompatible_ids: vec![None],
        mod_dependencies: None,
        category: ModInfoLanguageMap::uniform(category),
        mod_name: ModInfoLanguageMap::uniform(mod_name.to_owned()),
        description: ModInfoLanguageMap::uniform(description),
        known_issues: None,
        dlc_dependencies: None,
        creator_name: author.to_owned(),
        creator_contact: None,
        image: None,
    })
}

/// `MAKEJSON` model with the original defaults (`Version = "1"`).
pub fn make_json(
    assets_xml: &str,
    mod_name: &str,
    author: &str,
    dictionary: &GameTextDictionary,
) -> Result<ModInfo, ExportError> {
    build_modinfo(assets_xml, mod_name, author, dictionary, MODINFO_VERSION)
}

/// Write a `modinfo.Json` into `mod_dir`; the file name must be a single safe
/// path component (the original concatenated `modinfo.Json` directly).
pub fn write_modinfo_file(
    mod_dir: &Path,
    info: &ModInfo,
    file_name: &str,
) -> Result<ModInfoReport, ExportError> {
    let name = if file_name.trim().is_empty() {
        MODINFO_FILE_NAME
    } else {
        file_name.trim()
    };
    let safe = safe_relative(name, name)?;
    if safe.components().len() != 1 {
        return Err(ExportError::UnsafePath {
            path: name.to_owned(),
            reason: "modinfo file name must be a single path component".to_owned(),
        });
    }
    let path = mod_dir.join(safe.as_path());
    let json = info.to_json()?;
    write_atomic(&path, json.as_bytes())?;
    Ok(ModInfoReport {
        path,
        info: info.clone(),
        bytes: json.len(),
    })
}

/// `MAKEJSON($MODROOT, $MOD)` (68444–68538) as a file operation on an existing
/// mod folder: read `<mod_dir>/data/config/export/main/asset/assets.xml`,
/// build the metadata and write `<mod_dir>/modinfo.Json`.
///
/// Unlike the original, `mod_dir` is the actual mod folder (including the
/// `_` sorter prefix), which fixes the silent failure described in the module
/// docs.
pub fn make_json_file(
    mod_dir: &Path,
    mod_name: &str,
    author: &str,
    dictionary: &GameTextDictionary,
) -> Result<ModInfoReport, ExportError> {
    let assets_path = mod_dir.join(ASSETS_XML_RELATIVE_PATH);
    let bytes = read_bytes(&assets_path)?;
    let document = parse_document_bytes(&assets_path, &bytes)?;
    let info =
        build_modinfo_from_document(&document, mod_name, author, dictionary, MODINFO_VERSION)?;
    write_modinfo_file(mod_dir, &info, MODINFO_FILE_NAME)
}

// ---------------------------------------------------------------------------
// EXPORTTEMPLATES
// ---------------------------------------------------------------------------

/// Options for [`export_templates`] (`EXPORTTEMPLATES`, 68539–68570).
#[derive(Debug, Clone)]
pub struct ExportTemplatesOptions<'a> {
    /// `$GGTEMPLATES`: normally `source_xml/templates.xml`.
    pub templates_xml: PathBuf,
    /// Folder selected in the splitter GUI; the templates are written to
    /// `<target_dir>/Templates`.
    pub target_dir: PathBuf,
    /// `$ODICTIONARY` used for `TEXTFORID` comments; no comments when `None`.
    pub dictionary: Option<&'a GameTextDictionary>,
}

impl<'a> ExportTemplatesOptions<'a> {
    /// Default paths used by `CREATESPLITASSETSGUI`:
    /// `<app_dir>/source_xml/templates.xml` → `<target_dir>/Templates`.
    pub fn new(app_dir: &Path, target_dir: &Path) -> Self {
        Self {
            templates_xml: app_dir.join("source_xml").join("templates.xml"),
            target_dir: target_dir.to_path_buf(),
            dictionary: None,
        }
    }
}

/// Result of [`export_templates`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExportTemplatesReport {
    /// `<target_dir>/Templates`.
    pub templates_dir: PathBuf,
    /// Number of template files written.
    pub templates_written: usize,
    /// Number of localized `<!-- ... -->` comments inserted.
    pub comments_inserted: usize,
    /// Written files, sorted.
    pub files: Vec<PathBuf>,
    /// Non-fatal conditions (unclosed blocks, duplicate/unsafe names, ...).
    pub warnings: Vec<String>,
}

fn sanitize_component(raw: &str, fallback: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars().take(96) {
        if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            out.push('_');
        } else {
            out.push(ch);
        }
    }
    let trimmed = out.trim().trim_end_matches(['.', ' ']).to_owned();
    if trimmed.is_empty() {
        return sanitize_component(fallback, "template");
    }
    if SafeRelativePath::parse(&trimmed).is_err() {
        return format!("_{trimmed}");
    }
    trimmed
}

/// `GETXMLVAL` (47416): the text between the first `>` and the next `<`.
fn line_element_text(line: &str) -> &str {
    let Some(open) = line.find('>') else {
        return "";
    };
    let rest = &line[open + 1..];
    match rest.find('<') {
        Some(close) => &rest[..close],
        None => "",
    }
}

fn tag_text(line: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = line.find(&open)? + open.len();
    let end = line[start..].find(&close)? + start;
    Some(line[start..end].trim().to_owned())
}

fn is_template_open(line: &str) -> bool {
    // `XMLISTAGOPEN($LINE, "Template")` (47425–47430): the line must contain
    // `<Template>` and must not also contain `</Template>`.  This is what keeps
    // the inline `<Template>CharacterNotification</Template>` references inside
    // `<Properties>` from being mistaken for template blocks.
    line.contains("<Template>") && !line.contains("</Template>")
}

fn is_template_close(line: &str) -> bool {
    // `XMLISTAGCLOSE($LINE, "Template")` (47431–47436).
    line.contains("</Template>") && !line.contains("<Template>")
}

/// `EXPORTTEMPLATES($TARGETDIR)` (68539–68570).
///
/// Reads `templates.xml`, and for every `<Template>` block writes
/// `<target_dir>/Templates/<Name>.xml` containing the block's raw lines (with
/// ` />` collapsed to `/>`); when a line's text is a known dictionary ID, the
/// localized text is inserted after it as `  <!-- … -->`.  Returns a report
/// instead of the original `1`/`0` and an error instead of silently doing
/// nothing when the source file is missing.
///
/// Fixes: an unclosed block is closed with a warning instead of indexing past
/// the source array; `<Name>` is looked up in the block (the original required
/// it on the line immediately after `<Template>`); unsafe/empty names are
/// sanitized or skipped; duplicate names keep the last block (the original
/// overwrote the earlier file); comment text is made XML-safe; no path can
/// escape the `Templates` folder.
pub fn export_templates(
    options: &ExportTemplatesOptions<'_>,
) -> Result<ExportTemplatesReport, ExportError> {
    let bytes = read_bytes(&options.templates_xml)?;
    let document = parse_document_bytes(&options.templates_xml, &bytes)?;
    let source = document.source().to_owned();
    let lines: Vec<&str> = source.lines().collect();
    let templates_dir = options.target_dir.join("Templates");
    fs::create_dir_all(&templates_dir).map_err(|source| io_error(&templates_dir, source))?;

    let mut blocks: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut comments_inserted = 0usize;
    let mut index = 0usize;
    while index < lines.len() {
        if !is_template_open(lines[index]) {
            index += 1;
            continue;
        }
        let start = index;
        let mut depth: i32 = 0;
        let end;
        loop {
            let line = lines[index];
            if is_template_open(line) {
                depth += 1;
            }
            if is_template_close(line) {
                depth -= 1;
            }
            if depth <= 0 {
                end = index;
                break;
            }
            index += 1;
            if index >= lines.len() {
                warnings.push(format!(
                    "unclosed <Template> block starting at line {}; wrote the remaining {} line(s)",
                    start + 1,
                    lines.len() - start
                ));
                end = lines.len() - 1;
                break;
            }
        }
        let block = &lines[start..=end];
        let name = block
            .get(1)
            .and_then(|line| tag_text(line, "Name"))
            .filter(|name| !name.is_empty())
            .or_else(|| block.iter().find_map(|line| tag_text(line, "Name")))
            .unwrap_or_default();
        if name.is_empty() {
            warnings.push(format!(
                "skipped <Template> block at line {} with no <Name>",
                start + 1
            ));
            index = end + 1;
            continue;
        }
        let safe_name = sanitize_component(&name, "template");
        if safe_name != name {
            warnings.push(format!(
                "template name {name:?} sanitized to {safe_name:?} for the output file name"
            ));
        }
        let mut output_lines: Vec<String> = Vec::with_capacity(block.len());
        for raw_line in block {
            let line = raw_line.replace(" />", "/>");
            output_lines.push(line.clone());
            if let Some(dictionary) = options.dictionary {
                let raw_text = line_element_text(&line);
                if !raw_text.is_empty() {
                    let localized = dictionary.text_for_id(raw_text);
                    if localized != raw_text {
                        output_lines.push(format!("  <!-- {} -->", comment_text(&localized)));
                        comments_inserted += 1;
                    }
                }
            }
        }
        if blocks.contains_key(&safe_name) {
            warnings.push(format!(
                "duplicate template name {safe_name:?}; the last block wins"
            ));
        }
        blocks.insert(safe_name, output_lines);
        index = end + 1;
    }

    let mut files = Vec::with_capacity(blocks.len());
    for (name, output_lines) in &blocks {
        let mut content = output_lines.join("\n");
        content.push('\n');
        let path = templates_dir.join(format!("{name}.xml"));
        write_atomic(&path, content.as_bytes())?;
        files.push(path);
    }
    files.sort();
    Ok(ExportTemplatesReport {
        templates_dir,
        templates_written: files.len(),
        comments_inserted,
        files,
        warnings,
    })
}

// ---------------------------------------------------------------------------
// SPLITASSETS / CREATESPLITASSETSGUI data workflow
// ---------------------------------------------------------------------------

/// The template filter list used by [`split_assets`].
#[derive(Debug, Clone, Default)]
pub enum SplitTemplateList {
    /// The fixed GUI workflow: use `bin/assetsplit.txt` when it exists (the list
    /// edited by "Edit…" and restored by "Standard"), otherwise
    /// `bin/used_templates.txt`, otherwise the bundled list.
    #[default]
    Default,
    /// Explicit list file.
    File(PathBuf),
    /// Bundled `res/used_templates.txt` (what the old C# read as `used_templates.txt`).
    Bundled,
    /// The 131-entry built-in list compiled into AssetSplit.
    Builtin,
}

/// Options for [`split_assets`] (`SPLITASSETS`, 68691–68743).
#[derive(Debug, Clone)]
pub struct SplitAssetsOptions {
    /// `@ScriptDir`; used to resolve `bin/assetsplit.txt` and
    /// `bin/used_templates.txt` for [`SplitTemplateList::Default`].
    pub app_dir: PathBuf,
    /// User-selected target folder; the output is written to
    /// `<target_dir>/Assets`.
    pub target_dir: PathBuf,
    /// The four local XML inputs (the old program read a `source_xml` folder
    /// prepared by RDA extraction / `CreateCache`).
    pub source: LocalSource,
    /// `-t`: move formatted assets into `<Template>/` subfolders.
    pub subfolders: bool,
    /// `-f`: complete assets with their base dependencies.
    pub fixes: bool,
    /// `-c`: insert translated GUID comments.
    pub comments: bool,
    /// Template filter list.
    pub template_list: SplitTemplateList,
    /// Delete a non-empty `<target_dir>/Assets` before writing (`DirRemove`,
    /// 68709).  Default `true`, matching the original unconditional delete.
    pub replace_output: bool,
}

impl SplitAssetsOptions {
    /// Options with the GUI defaults: subfolders, fixes and comments enabled,
    /// `bin/assetsplit.txt` filter and output replacement.
    pub fn new(
        app_dir: impl Into<PathBuf>,
        target_dir: impl Into<PathBuf>,
        source: LocalSource,
    ) -> Self {
        Self {
            app_dir: app_dir.into(),
            target_dir: target_dir.into(),
            source,
            subfolders: true,
            fixes: true,
            comments: true,
            template_list: SplitTemplateList::Default,
            replace_output: true,
        }
    }
}

/// Result of [`split_assets`].
#[derive(Debug, Clone, Serialize)]
pub struct SplitAssetsReport {
    /// `<target_dir>/Assets`.
    pub assets_dir: PathBuf,
    /// Detailed summary from the `AssetSplit.exe` port.
    pub summary: LegacySplitSummary,
    /// Template list file used, when one was read from disk.
    pub template_list_file: Option<PathBuf>,
    /// Number of template entries in the resolved list.
    pub template_count: usize,
    /// `true` when `<assets_dir>/BaseAssetGUID` no longer exists after the run
    /// (`DirRemove($TARGETDIR & "\BaseAssetGUID")`, 68741).
    pub base_asset_folder_removed: bool,
    /// Non-fatal conditions raised by this wrapper (base folder removal, ...).
    pub warnings: Vec<String>,
}

/// `bin/assetsplit.txt` — the template filter file edited by the splitter GUI.
pub fn split_template_filter_path(app_dir: &Path) -> PathBuf {
    app_dir.join("bin").join("assetsplit.txt")
}

/// "Standard" button of `CREATESPLITASSETSGUI` (68649–68654):
/// `FileCopy(bin\assetsplit.backup, bin\assetsplit.txt, 1)`.
///
/// The shipped file is named `assetsplit.Backup`; the lookup accepts the
/// common spellings so the restore also works on case-sensitive file systems.
/// Missing backup is a structured error (the GUI showed "Error restoring
/// backup.").
pub fn restore_standard_template_filter(app_dir: &Path) -> Result<PathBuf, ExportError> {
    let bin = app_dir.join("bin");
    let candidates = [
        "assetsplit.backup",
        "assetsplit.Backup",
        "AssetSplit.Backup",
        "AssetSplit.backup",
    ];
    let backup = candidates
        .iter()
        .map(|name| bin.join(name))
        .find(|path| path.is_file())
        .ok_or_else(|| ExportError::MissingInput(bin.join("assetsplit.backup")))?;
    let destination = split_template_filter_path(app_dir);
    let bytes = read_bytes(&backup)?;
    write_atomic(&destination, &bytes)?;
    Ok(destination)
}

/// `SPLITASSETS($TARGETDIR, $SUBFOLDERS = 1, $FIXES = 1, $COMMENTS = 1)`
/// (68691–68743), backed by the Rust `AssetSplit.exe` port
/// (`modtool_anno::legacy_split`).
///
/// The output goes to `<target_dir>/Assets`; an existing non-empty folder is
/// replaced (the original `DirRemove($TARGETDIR, 1)`); after the run the
/// `BaseAssetGUID` folder is deleted.  Template selection uses the splitter
/// GUI's `bin/assetsplit.txt` by default — see [`SplitTemplateList::Default`]
/// and deviation 6 in the module docs.  No external process is started, so the
/// `bin/fixer.txt` progress handshake and the progress bar are GUI-only.
pub fn split_assets(options: &SplitAssetsOptions) -> Result<SplitAssetsReport, ExportError> {
    let assets_dir = options.target_dir.join("Assets");
    if options.target_dir.is_file() {
        return Err(ExportError::InvalidInput(format!(
            "target folder is a file: {}",
            options.target_dir.display()
        )));
    }
    let (templates, template_list_file) = match &options.template_list {
        SplitTemplateList::Default => {
            let gui = split_template_filter_path(&options.app_dir);
            let used = options.app_dir.join("bin").join("used_templates.txt");
            if gui.is_file() {
                (TemplateList::File(gui.clone()), Some(gui))
            } else if used.is_file() {
                (TemplateList::File(used.clone()), Some(used))
            } else {
                (TemplateList::Bundled, None)
            }
        }
        SplitTemplateList::File(path) => (TemplateList::File(path.clone()), Some(path.clone())),
        SplitTemplateList::Bundled => (TemplateList::Bundled, None),
        SplitTemplateList::Builtin => (TemplateList::Builtin, None),
    };
    let template_count = templates.load()?.len();
    let legacy_options = LegacySplitOptions {
        source: options.source.clone(),
        out_dir: assets_dir.clone(),
        templates,
        comments: options.comments,
        fix: options.fixes,
        template_folders: options.subfolders,
        overwrite: if options.replace_output {
            SplitOverwritePolicy::ReplaceOutputRoot
        } else {
            SplitOverwritePolicy::FailIfNotEmpty
        },
        guid_only: None,
        modtool: None,
    };
    let summary = legacy_split::run_legacy_split(&legacy_options)?;

    let mut warnings = Vec::new();
    let base_folder = assets_dir.join(legacy_split::BASE_ASSET_FOLDER);
    if base_folder.exists()
        && let Err(error) = fs::remove_dir_all(&base_folder)
    {
        warnings.push(format!(
            "could not remove {}: {error}",
            base_folder.display()
        ));
    }
    Ok(SplitAssetsReport {
        base_asset_folder_removed: !base_folder.exists(),
        assets_dir,
        summary,
        template_list_file,
        template_count,
        warnings,
    })
}

// ---------------------------------------------------------------------------
// XMLADDFILE / MERGEXML
// ---------------------------------------------------------------------------

/// Report of [`add_file_documents`] / [`add_file`] (`XMLADDFILE`, 57266–57321).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AddFileReport {
    /// The base file did not exist and was created as `<ModOps><!-- MENU --></ModOps>`.
    pub created_base: bool,
    /// Base ModOps removed because their asset GUID is replaced by the patch.
    pub removed_modops: usize,
    /// Patch ModOps appended to the base.
    pub appended_modops: usize,
    /// Top-level comments of the patch copied along with the ModOps.
    pub appended_comments: usize,
    /// Asset GUIDs of the patch ModOps (replacement keys), sorted.
    pub patched_guids: Vec<String>,
    /// Complete resulting base XML text.
    pub base_xml: String,
}

/// Import one subtree from `source` into `target`.
fn import_node(
    source: &Document,
    node: NodeId,
    target: &mut Document,
) -> Result<Option<NodeId>, ExportError> {
    match source.node_kind(node) {
        Some(NodeKind::Element) => {
            let name = source.name(node).ok_or_else(|| {
                ExportError::InvalidInput("cannot import an unnamed element".to_owned())
            })?;
            let new = target.new_element(name)?;
            for attribute in source.attrs(node) {
                target.set_attr(new, attribute.name(), attribute.value().as_ref())?;
            }
            let children: Vec<NodeId> = source.children(node).collect();
            for child in children {
                if let Some(imported) = import_node(source, child, target)? {
                    target.append_child(new, imported)?;
                }
            }
            Ok(Some(new))
        }
        Some(NodeKind::Text) => {
            let text = source.text_content(node).unwrap_or_default();
            Ok(Some(target.new_text(&text)))
        }
        Some(NodeKind::CData) => {
            let text = source.text_content(node).unwrap_or_default();
            Ok(Some(target.new_cdata(&text)))
        }
        Some(NodeKind::Comment) => {
            let comment = source.comment(node).unwrap_or("");
            Ok(Some(target.new_comment(comment)?))
        }
        _ => Ok(None),
    }
}

fn last_trailing_whitespace(document: &Document, parent: NodeId) -> Option<NodeId> {
    let last = document.last_child(parent)?;
    if document.node_kind(last) == Some(NodeKind::Text)
        && document
            .text_content(last)
            .is_some_and(|text| text.trim().is_empty())
    {
        Some(last)
    } else {
        None
    }
}

/// Append `node` as the last child of `parent`, keeping the closing tag on its
/// own line and `indent` spaces before the node.
fn append_child_pretty(
    document: &mut Document,
    parent: NodeId,
    node: NodeId,
    indent: &str,
) -> Result<(), ExportError> {
    let prefix = document.new_text(&format!("\n{indent}"));
    if let Some(trailing) = last_trailing_whitespace(document, parent) {
        document.insert_before(parent, trailing, prefix)?;
        document.insert_before(parent, trailing, node)?;
    } else {
        document.append_child(parent, prefix)?;
        document.append_child(parent, node)?;
        let newline = document.new_text("\n");
        document.append_child(parent, newline)?;
    }
    Ok(())
}

/// Remove a node together with the indentation text that precedes it when it
/// sits between other child elements.
fn remove_node_with_indent(document: &mut Document, node: NodeId) -> Result<(), ExportError> {
    let previous = document.prev_sibling(node);
    document.remove(node)?;
    if let Some(previous) = previous
        && document.node_kind(previous) == Some(NodeKind::Text)
        && document
            .text_content(previous)
            .is_some_and(|text| text.trim().is_empty())
        && document
            .prev_sibling(previous)
            .is_some_and(|before| document.node_kind(before) == Some(NodeKind::Element))
    {
        document.remove(previous)?;
    }
    Ok(())
}

/// Shift the indentation of all whitespace-only text descendants by `extra`
/// spaces after every newline (used when a fragment is inserted one level
/// deeper).  Leaf text values are never whitespace-only, so data is untouched.
fn shift_indent(document: &mut Document, node: NodeId, extra: &str) -> Result<(), ExportError> {
    let descendants: Vec<NodeId> = document.descendants(node).collect();
    for descendant in descendants {
        if document.node_kind(descendant) != Some(NodeKind::Text) {
            continue;
        }
        let Some(text) = document.text_content(descendant) else {
            continue;
        };
        if !text.trim().is_empty() || !text.contains('\n') {
            continue;
        }
        let shifted = text.replace('\n', &format!("\n{extra}"));
        document.set_text_content(descendant, &shifted)?;
    }
    Ok(())
}

/// The asset GUID a ModOp defines: direct `Asset/Values/Standard/GUID`, with a
/// fallback to the first `Standard/GUID` descendant.
fn modop_asset_guid(document: &Document, modop: NodeId) -> Option<String> {
    if let Some(asset) = document.child(modop, "Asset")
        && let Some(text) = document.path_text(asset, &["Values", "Standard", "GUID"])
    {
        let value = text.trim();
        if !value.is_empty() {
            return Some(value.to_owned());
        }
    }
    for standard in document.descendants_named(modop, "Standard") {
        for guid in document.children_named(standard, "GUID") {
            if let Some(text) = document.text_content(guid) {
                let value = text.trim();
                if !value.is_empty() {
                    return Some(value.to_owned());
                }
            }
        }
    }
    None
}

fn modop_nodes(document: &Document, root: NodeId) -> Vec<NodeId> {
    if document.name(root) == Some("ModOp") {
        return vec![root];
    }
    document
        .child_elements(root)
        .filter(|&child| document.name(child) == Some("ModOp"))
        .collect()
}

fn root_named(document: &Document, expected: &str) -> Result<NodeId, ExportError> {
    let root = document.root_element().ok_or_else(|| {
        ExportError::InvalidInput(format!(
            "document has no root element; expected <{expected}>"
        ))
    })?;
    let name = document.name(root).unwrap_or("");
    if name != expected && !(expected == "ModOps" && name == "ModOp") {
        return Err(ExportError::InvalidInput(format!(
            "expected <{expected}> root, found <{name}>"
        )));
    }
    Ok(root)
}

/// `XMLADDFILE($BASEFILE, $PATCHFILE)` (57266–57321), in-memory DOM kernel.
///
/// * If `base` has no root, it is treated as a missing base: `<ModOps>` with a
///   leading `<!-- MENU -->` comment is created (the file API creates the file
///   on disk).
/// * Every patch ModOp replaces base ModOps that define the same asset GUID
///   (direct `Asset/Values/Standard/GUID`); base ModOps with other GUIDs are
///   kept.
/// * All patch ModOps and top-level comments are appended to the base.
///
/// Fixes: matching is keyed on each ModOp's own asset GUID instead of any
/// nested `//Standard/GUID`, so a trigger or nested Standard can no longer
/// delete unrelated operations; no line scanner, no infinite loop on a patch
/// without `<ModOps>`, no truncation at `</ModOps>`.
pub fn add_file_documents(
    base: &mut Document,
    patch: &Document,
) -> Result<AddFileReport, ExportError> {
    let mut report = AddFileReport::default();
    let base_root = match base.root_element() {
        Some(root) if base.name(root) == Some("ModOps") => root,
        Some(root) => {
            return Err(ExportError::InvalidInput(format!(
                "XMLADDFILE base root must be <ModOps>, found <{}>",
                base.name(root).unwrap_or("?")
            )));
        }
        None => {
            *base =
                Document::parse("<?xml version=\"1.0\"?>\n<ModOps>\n<!-- MENU -->\n</ModOps>\n")?;
            report.created_base = true;
            base.root_element().ok_or_else(|| {
                ExportError::InvalidInput("internal: base root missing".to_owned())
            })?
        }
    };
    let patch_root = root_named(patch, "ModOps")?;
    let patch_ops = modop_nodes(patch, patch_root);
    let mut patched: BTreeSet<String> = BTreeSet::new();
    for &op in &patch_ops {
        if let Some(guid) = modop_asset_guid(patch, op) {
            patched.insert(normalize_guid_text(&guid));
        }
    }

    // 1. Remove base ModOps replaced by the patch.
    let base_ops = modop_nodes(base, base_root);
    for op in base_ops {
        if let Some(guid) = modop_asset_guid(base, op)
            && patched.contains(&normalize_guid_text(&guid))
        {
            remove_node_with_indent(base, op)?;
            report.removed_modops += 1;
        }
    }

    // 2. Append the patch's ModOps and top-level comments in source order.
    let source_order: Vec<NodeId> = patch.children(patch_root).collect();
    for node in source_order {
        match patch.node_kind(node) {
            Some(NodeKind::Element) if patch.name(node) == Some("ModOp") => {
                if let Some(imported) = import_node(patch, node, base)? {
                    append_child_pretty(base, base_root, imported, "")?;
                    report.appended_modops += 1;
                }
            }
            Some(NodeKind::Comment) => {
                if let Some(imported) = import_node(patch, node, base)? {
                    append_child_pretty(base, base_root, imported, "")?;
                    report.appended_comments += 1;
                }
            }
            _ => {}
        }
    }
    report.patched_guids = patched.into_iter().collect();
    report.base_xml = base.to_string();
    Ok(report)
}

/// `XMLADDFILE($BASEFILE, $PATCHFILE)` (57266–57321) as a file operation.
///
/// The base is created (`<ModOps>` + `<!-- MENU -->`) when missing; the result
/// is written atomically over the base.  The patch file is only read, never
/// modified.
pub fn add_file(base_file: &Path, patch_file: &Path) -> Result<AddFileReport, ExportError> {
    let patch_bytes = read_bytes(patch_file)?;
    let patch_document = parse_document_bytes(patch_file, &patch_bytes)?;
    let existed = match fs::symlink_metadata(base_file) {
        Ok(_) => true,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => return Err(io_error(base_file, error)),
    };
    let mut base_document = if existed {
        let bytes = read_bytes(base_file)?;
        parse_document_bytes(base_file, &bytes)?
    } else {
        // `_XMLCREATEFILE($BASEFILE, "ModOps")` + `_XMLCREATECOMMENT("/ModOps", "MENU")`.
        Document::parse("<?xml version=\"1.0\"?>\n<ModOps>\n<!-- MENU -->\n</ModOps>\n")?
    };
    let mut report = add_file_documents(&mut base_document, &patch_document)?;
    report.created_base = !existed;
    // Preserve the base document's original encoding and BOM flag; the report
    // text is the UTF-8 view with the original declaration.
    write_atomic(base_file, &base_document.to_bytes())?;
    Ok(report)
}

/// Report of [`merge_xml`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MergeXmlReport {
    /// Patch ModOps appended to the target.
    pub appended_modops: usize,
    /// Number of ModOps the target has after the merge.
    pub target_modops: usize,
    /// Complete target XML text.
    pub target_xml: String,
}

/// `MERGEXML($PATCHXML, $TARGETXML)` (67477–67503).
///
/// Appends every `<ModOp>` of `patch_xml` to the end of `target_xml` and
/// writes the target atomically.  The target's existing operations are kept
/// (the original dropped them when the patch had no `<ModOp ` line), content
/// after `</ModOps>` is preserved by the DOM, and a patch without ModOps is a
/// no-op append (reported as zero) instead of corrupting the target.
///
/// The DOM merge kernel is `buildmenu::merge_modops_fragment`, which is itself
/// the port of this function's merge semantics used by the build-menu code.
/// Both files must have a `<ModOps>` root (a bare `<ModOp>` patch is accepted
/// and appended as one operation).
pub fn merge_xml(patch_xml: &Path, target_xml: &Path) -> Result<MergeXmlReport, ExportError> {
    let patch_bytes = read_bytes(patch_xml)?;
    let patch_document = parse_document_bytes(patch_xml, &patch_bytes)?;
    root_named(&patch_document, "ModOps")?;
    let target_bytes = read_bytes(target_xml)?;
    let mut target_document = parse_document_bytes(target_xml, &target_bytes)?;
    root_named(&target_document, "ModOps")?;

    // Reuse the build-menu port's MERGEXML kernel: it appends the patch's
    // ModOps to the end of the target without touching the existing ones.
    let patch_text = patch_document.to_string();
    let appended = buildmenu::merge_modops_fragment(&mut target_document, &patch_text)?;
    let target_root = target_document
        .root_element()
        .ok_or_else(|| ExportError::InvalidInput("target root disappeared".to_owned()))?;
    let target_modops = modop_nodes(&target_document, target_root).len();
    let target_text = target_document.to_string();
    // Preserve the target's original encoding and BOM flag.
    write_atomic(target_xml, &target_document.to_bytes())?;
    Ok(MergeXmlReport {
        appended_modops: appended,
        target_modops,
        target_xml: target_text,
    })
}

// ---------------------------------------------------------------------------
// FIXMODEL
// ---------------------------------------------------------------------------

/// Options for [`fix_model`] (`FIXMODEL`, 53284–53355).
#[derive(Debug, Clone)]
pub struct ModelRequest {
    /// `$MODEL`: the model path stored in `Standard/IconFilename`-style
    /// `Object/Variations/Item/Filename`, e.g.
    /// `data/graphics/buildings/foo/bar.cfg`.  Slashes or backslashes.
    pub model_path: String,
    /// `GET2VAL` result used when generating a `<BuildBlocker>`.
    pub dimensions: ModelDimensions,
    /// `$CBTERRAINTYPE` selection `> 0`: replace the empty
    /// `<ADJUST_TO_TERRAIN_HEIGHT>` marker with `0` in the `.cfg`.
    pub zero_terrain_height: bool,
    /// `$GINSTALLFLAG = 2` (install + model tickbox): copy the whole model
    /// source folder (`DirCopy($SRCFOLDER, $DSTFOLDER, 1)`), not only the
    /// `.cfg`/`.ifo`.
    pub copy_graphics_folder: bool,
    /// Insert `<BuildBlocker>` into a `.ifo` that has none.  `CREATEMOD` only
    /// does this for editors other than Vehicle; [`build_mod`] applies that
    /// rule automatically.
    pub add_build_blocker: bool,
}

impl ModelRequest {
    /// Model request with the original defaults: 3×3 dimensions, no terrain
    /// change, `.cfg`+`.ifo` only, BuildBlocker inserted.
    pub fn new(model_path: impl Into<String>) -> Self {
        Self {
            model_path: model_path.into(),
            dimensions: ModelDimensions::default(),
            zero_terrain_height: false,
            copy_graphics_folder: false,
            add_build_blocker: true,
        }
    }
}

/// Result of [`fix_model`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ModelCopyReport {
    /// `$MODEL` value from the request.
    pub model_path: String,
    /// Destination of the `.cfg` inside the mod (when written).
    pub cfg_destination: Option<PathBuf>,
    /// Destination of the `.ifo` inside the mod (when written).
    pub ifo_destination: Option<PathBuf>,
    /// `.cfg` was written.
    pub copied_cfg: bool,
    /// `.ifo` was copied.
    pub copied_ifo: bool,
    /// The model source folder was copied (`GINSTALLFLAG = 2`).
    pub copied_graphics_folder: bool,
    /// Number of files copied from the model source folder.
    pub graphics_files_copied: usize,
    /// Number of `<ADJUST_TO_TERRAIN_HEIGHT>` markers set to `0`.
    pub terrain_height_zeroed: usize,
    /// A `<BuildBlocker>` was inserted into the `.ifo`.
    pub build_blocker_added: bool,
    /// Non-fatal problems (missing `.cfg`/`.ifo`, missing `</Info>`, ...).
    pub warnings: Vec<String>,
}

fn replace_ascii_token(bytes: &mut Vec<u8>, from: &[u8], to: &[u8]) -> usize {
    let mut count = 0usize;
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index..].starts_with(from) {
            out.extend_from_slice(to);
            index += from.len();
            count += 1;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    if count > 0 {
        *bytes = out;
    }
    count
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn build_blocker_block(dimensions: ModelDimensions, newline: &str) -> String {
    let half_width = dimensions.width / 2.0;
    let half_height = dimensions.height / 2.0;
    let positions = [
        (half_width, half_height),
        (-half_width, half_height),
        (-half_width, -half_height),
        (half_width, -half_height),
    ];
    let mut lines = vec!["  <BuildBlocker>".to_owned()];
    for (xf, zf) in positions {
        lines.push("    <Position>".to_owned());
        lines.push(format!(
            "      <xf>{}</xf>",
            ModelDimensions::format_value(xf)
        ));
        lines.push(format!(
            "      <zf>{}</zf>",
            ModelDimensions::format_value(zf)
        ));
        lines.push("    </Position>".to_owned());
    }
    lines.push("  </BuildBlocker>".to_owned());
    lines.join(newline)
}

/// Insert the generated `<BuildBlocker>` block before the first `</Info>` in
/// `.ifo` bytes.  Returns `Ok(false)` (with a warning added by the caller) when
/// there is no `</Info>`.  Everything after `</Info>` is preserved, unlike the
/// original which dropped it.
fn insert_build_blocker(bytes: &mut Vec<u8>, dimensions: ModelDimensions) -> bool {
    let Some(info_close) = find_subslice(bytes, b"</Info>") else {
        return false;
    };
    let newline = if find_subslice(bytes, b"\r\n").is_some() {
        "\r\n"
    } else {
        "\n"
    };
    // If `</Info>` sits on its own line, insert at the start of that line.
    let line_start = bytes[..info_close]
        .iter()
        .rposition(|&byte| byte == b'\n')
        .map_or(0, |position| position + 1);
    let insertion_point = if bytes[line_start..info_close]
        .iter()
        .all(|&byte| byte == b' ' || byte == b'\t')
    {
        line_start
    } else {
        info_close
    };
    let block = build_blocker_block(dimensions, newline);
    let mut insertion = block.into_bytes();
    insertion.extend_from_slice(newline.as_bytes());
    bytes.splice(insertion_point..insertion_point, insertion);
    true
}

/// `FIXMODEL($MODELSTRING, $MODNAME)` (53284–53355): copy the model `.cfg`
/// (optionally zeroing the terrain-height marker) and `.ifo` (optionally
/// inserting a `<BuildBlocker>`) from `app/modgraphics/...` into the new mod
/// folder, and optionally copy the whole model folder (`GINSTALLFLAG = 2`).
///
/// `editor` matters for the BuildBlocker rule: the original only inserts it
/// when `$APPMODE <> $APPMODE_VEHICLE`; [`fix_model`] applies
/// `model.add_build_blocker && editor != Vehicle`.
///
/// Deviations are listed in the module docs (deviation 5): no empty `.cfg` on a
/// missing source, encoding/BOM of the model files preserved, indentation of
/// the replaced terrain marker kept, trailing `.ifo` lines kept, warnings for
/// missing inputs.  A missing model never aborts the export (the original
/// returned `$MODNAME` silently); the warnings are returned in the report and
/// added to [`ExportResult::warnings`] by [`build_mod`].
pub fn fix_model(
    layout: &ExportLayout,
    mod_dir: &Path,
    model: &ModelRequest,
    editor: LegacyEditor,
) -> Result<ModelCopyReport, ExportError> {
    let mut report = ModelCopyReport {
        model_path: model.model_path.clone(),
        ..ModelCopyReport::default()
    };
    let normalized = model.model_path.trim().replace('\\', "/");
    if normalized.is_empty() {
        report
            .warnings
            .push("model path is empty; model not copied".to_owned());
        return Ok(report);
    }
    let destination_relative = safe_relative(&normalized, &normalized)?;
    let destination_cfg = mod_dir.join(destination_relative.as_path());
    let source_relative_raw = normalized.replace("modgraphics", "graphics");
    let source_relative = match SafeRelativePath::parse(&source_relative_raw) {
        Ok(path) => path,
        Err(reason) => {
            report.warnings.push(format!(
                "model source path {normalized:?} resolves to unsafe path {source_relative_raw:?}: {reason}"
            ));
            return Ok(report);
        }
    };
    let source_cfg = layout
        .model_source_dir
        .clone()
        .unwrap_or_else(|| layout.modgraphics_dir())
        .join(source_relative.as_path());
    report.cfg_destination = Some(destination_cfg.clone());

    // 1. Optional graphics-folder copy (GINSTALLFLAG = 2).
    if model.copy_graphics_folder {
        let source_folder = source_cfg.parent().map(Path::to_path_buf);
        let destination_folder = destination_cfg.parent().map(Path::to_path_buf);
        match (source_folder, destination_folder) {
            (Some(source_folder), Some(destination_folder)) if source_folder.is_dir() => {
                report.graphics_files_copied =
                    copy_directory_tree(&source_folder, &destination_folder, &mut report.warnings)?;
                report.copied_graphics_folder = true;
            }
            _ => report.warnings.push(format!(
                "model graphics folder for {} was not found; only the .cfg/.ifo are copied",
                source_cfg.display()
            )),
        }
    }

    // 2. .cfg (terrain marker replacement).
    let cfg_bytes = match fs::read(&source_cfg) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            report.warnings.push(format!(
                "model source file is missing: {}; model not copied",
                source_cfg.display()
            ));
            return Ok(report);
        }
        Err(error) => return Err(io_error(&source_cfg, error)),
    };
    let mut cfg = cfg_bytes;
    if model.zero_terrain_height {
        let mut replaced = 0usize;
        for marker in [
            "<ADJUST_TO_TERRAIN_HEIGHT>",
            "<ADJUST_TO_TERRAIN_HEIGHT/>",
            "<ADJUST_TO_TERRAIN_HEIGHT />",
        ] {
            replaced += replace_ascii_token(
                &mut cfg,
                marker.as_bytes(),
                b"<ADJUST_TO_TERRAIN_HEIGHT>0</ADJUST_TO_TERRAIN_HEIGHT>",
            );
        }
        report.terrain_height_zeroed = replaced;
        if replaced == 0 {
            report.warnings.push(format!(
                "terrain height requested but no empty <ADJUST_TO_TERRAIN_HEIGHT> marker was found in {}",
                source_cfg.display()
            ));
        }
    }
    write_atomic(&destination_cfg, &cfg)?;
    report.copied_cfg = true;

    // 3. .ifo (copy + optional BuildBlocker).
    if !source_cfg
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("cfg"))
    {
        report.warnings.push(format!(
            "model file {} does not end in .cfg; no .ifo was copied",
            source_cfg.display()
        ));
        return Ok(report);
    }
    let source_ifo = source_cfg.with_extension("ifo");
    let destination_ifo = destination_cfg.with_extension("ifo");
    report.ifo_destination = Some(destination_ifo.clone());
    let ifo_bytes = match fs::read(&source_ifo) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            report.warnings.push(format!(
                "model .ifo is missing: {}; .cfg copied without .ifo",
                source_ifo.display()
            ));
            return Ok(report);
        }
        Err(error) => return Err(io_error(&source_ifo, error)),
    };
    let mut ifo = ifo_bytes;
    if model.add_build_blocker
        && editor != LegacyEditor::Vehicle
        && find_subslice(&ifo, b"<BuildBlocker").is_none()
    {
        if insert_build_blocker(&mut ifo, model.dimensions) {
            report.build_blocker_added = true;
        } else {
            report.warnings.push(format!(
                "model .ifo {} has no </Info>; BuildBlocker was not inserted",
                source_ifo.display()
            ));
        }
    }
    write_atomic(&destination_ifo, &ifo)?;
    report.copied_ifo = true;
    Ok(report)
}

// ---------------------------------------------------------------------------
// SAVEMODTOOLDATA / <ModTool> block
// ---------------------------------------------------------------------------

/// Editor round-trip state written by `SAVEMODTOOLDATA` (48733–48851) as a
/// `<ModTool>` child of the first `<ModOp>/<Asset>`.
///
/// Each field is written only in the editor mode the original used:
///
/// | Field | Element | Mode |
/// |---|---|---|
/// | `version` | `ModToolVersion` | all (when non-empty) |
/// | `menu_string` | `ModToolMenu` | all non-vehicle (`$MENUSTRING`); vehicle uses the shipyard string |
/// | `trigger_state` | `ModToolTrigger` | all (`GETTRIGGERS()` + eight fields) |
/// | `regions` | `ModToolRegions` | all (when non-empty) |
/// | `author` | `ModToolAuthor` | all (always written) |
/// | `product_lists` | `ModToolProductList` | Product |
/// | `tiers` | `ModToolTiers` | Factory (always written) |
/// | `production_chain` | `ModToolProductionChain` | Factory (always written) |
/// | `effect_lists` | `ModToolEffectList` | Farm, Factory, Public |
/// | `item_harbour_activity` | `ModToolItemHarbourActivity` | Item |
/// | `item_origins` | `ModToolItemOrigin` | Item |
/// | `item_craftable` | `ModToolItemCraftable` | Item (always written) |
#[derive(Debug, Clone, Default)]
pub struct ModToolData {
    /// `ModToolVersion` (`$G_VERSION`).
    pub version: Option<String>,
    /// `ModToolMenu` (`$MENUSTRING` from `OUTPUTBUILDMENU`, or `$YARDSTRING`).
    pub menu_string: Option<String>,
    /// `ModToolTrigger`: radio line + eight fields.  `None` uses the default
    /// always-true state, which is still written as `1;;;;;;;`.
    pub trigger_state: Option<TriggerState>,
    /// `ModToolRegions` (`GETREGIONSTRING()`).
    pub regions: Option<String>,
    /// `ModToolAuthor`; `None` uses the layout author.
    pub author: Option<String>,
    /// `(list GUID, position column)` pairs for `ModToolProductList`.
    pub product_lists: Vec<(String, String)>,
    /// First-column target list GUIDs for `ModToolEffectList`.
    pub effect_lists: Vec<String>,
    /// Fourteen factory tier values for `ModToolTiers` (`None` writes fourteen
    /// `0`s, the original default of the empty tier controls).
    pub tiers: Option<Vec<String>>,
    /// `ModToolProductionChain`; `None` uses the chain GUID or object GUID.
    pub production_chain: Option<String>,
    /// Passive-trade GUIDs for `ModToolItemHarbourActivity`.
    pub item_harbour_activity: Vec<String>,
    /// `(origin list GUID, weight)` pairs for `ModToolItemOrigin`.
    pub item_origins: Vec<(String, String)>,
    /// `(treasure map, Arctic)` flags for `ModToolItemCraftable`.
    pub item_craftable: Option<(bool, bool)>,
}

/// Number of `$BTTIER*` controls read by `SAVEMODTOOLDATA` (48734–48797).
pub const FACTORY_TIER_FIELDS: usize = 14;

fn push_modtool_element(lines: &mut Vec<String>, name: &str, value: &str) {
    lines.push(format!("    <{name}>{}</{name}>", escape_xml_text(value)));
}

/// Render the `<ModTool>` element as XML text (the DOM structure created by
/// `SAVEMODTOOLDATA`, 48744–48849).
///
/// The original wrote the author unconditionally and the other elements only
/// when their value was non-empty or their editor mode was active; the same
/// rules are applied here (a factory without `tiers` gets the original
/// fourteen-zero default, an item without `item_craftable` gets `0;0`).
pub fn modtool_xml(editor: LegacyEditor, data: &ModToolData, default_author: &str) -> String {
    let mut lines = vec!["<ModTool>".to_owned()];
    if let Some(version) = data.version.as_deref().filter(|value| !value.is_empty()) {
        push_modtool_element(&mut lines, "ModToolVersion", version);
    }
    if let Some(menu) = data
        .menu_string
        .as_deref()
        .filter(|value| !value.is_empty())
    {
        push_modtool_element(&mut lines, "ModToolMenu", menu);
    }
    let state = data.trigger_state.unwrap_or_default();
    push_modtool_element(
        &mut lines,
        "ModToolTrigger",
        &triggers::modtool_trigger_string(&state),
    );
    if let Some(regions) = data.regions.as_deref().filter(|value| !value.is_empty()) {
        push_modtool_element(&mut lines, "ModToolRegions", regions);
    }
    let author = data.author.as_deref().unwrap_or(default_author);
    push_modtool_element(&mut lines, "ModToolAuthor", author);
    match editor {
        LegacyEditor::Product => {
            if !data.product_lists.is_empty() {
                let mut value = String::new();
                for (list, position) in &data.product_lists {
                    value.push_str(list);
                    value.push(';');
                    value.push_str(position);
                    value.push(';');
                }
                let value = value.strip_suffix(';').unwrap_or(&value);
                push_modtool_element(&mut lines, "ModToolProductList", value);
            }
        }
        LegacyEditor::Factory => {
            let tiers = data
                .tiers
                .clone()
                .unwrap_or_else(|| vec!["0".to_owned(); FACTORY_TIER_FIELDS]);
            let normalized: Vec<String> = tiers
                .iter()
                .map(|value| {
                    if value.is_empty() {
                        "0".to_owned()
                    } else {
                        value.clone()
                    }
                })
                .collect();
            push_modtool_element(&mut lines, "ModToolTiers", &normalized.join(";"));
            if let Some(chain) = data
                .production_chain
                .as_deref()
                .filter(|value| !value.is_empty())
            {
                push_modtool_element(&mut lines, "ModToolProductionChain", chain);
            }
            if !data.effect_lists.is_empty() {
                push_modtool_element(
                    &mut lines,
                    "ModToolEffectList",
                    &data.effect_lists.join(";"),
                );
            }
        }
        LegacyEditor::Farm | LegacyEditor::Public => {
            if !data.effect_lists.is_empty() {
                push_modtool_element(
                    &mut lines,
                    "ModToolEffectList",
                    &data.effect_lists.join(";"),
                );
            }
        }
        LegacyEditor::Item => {
            if !data.item_harbour_activity.is_empty() {
                push_modtool_element(
                    &mut lines,
                    "ModToolItemHarbourActivity",
                    &data.item_harbour_activity.join(";"),
                );
            }
            if !data.item_origins.is_empty() {
                let mut value = String::new();
                for (origin, weight) in &data.item_origins {
                    value.push_str(origin);
                    value.push(';');
                    value.push_str(weight);
                    value.push(';');
                }
                let value = value.strip_suffix(';').unwrap_or(&value);
                push_modtool_element(&mut lines, "ModToolItemOrigin", value);
            }
            let (treasure, arctic) = data.item_craftable.unwrap_or((false, false));
            push_modtool_element(
                &mut lines,
                "ModToolItemCraftable",
                &format!("{};{}", u8::from(treasure), u8::from(arctic)),
            );
        }
        LegacyEditor::Vehicle => {}
    }
    lines.push("</ModTool>".to_owned());
    lines.join("\n")
}

fn apply_modtool_data(
    document: &mut Document,
    editor: LegacyEditor,
    data: &ModToolData,
    default_author: &str,
) -> Result<(), ExportError> {
    let root = root_named(document, "ModOps")?;
    let first_modop = document
        .child_elements(root)
        .find(|&child| document.name(child) == Some("ModOp"))
        .ok_or_else(|| {
            ExportError::InvalidInput("save XML has no <ModOp> for the ModTool block".to_owned())
        })?;
    let asset = document.child(first_modop, "Asset").ok_or_else(|| {
        ExportError::InvalidInput("first <ModOp> has no <Asset> for the ModTool block".to_owned())
    })?;
    let existing: Vec<NodeId> = document.children_named(asset, "ModTool").collect();
    for node in existing {
        remove_node_with_indent(document, node)?;
    }
    let xml = modtool_xml(editor, data, default_author);
    let fragment = Document::parse(&xml)?;
    let fragment_root = fragment.root_element().ok_or_else(|| {
        ExportError::InvalidInput("internal: ModTool fragment has no root".to_owned())
    })?;
    let imported = import_node(&fragment, fragment_root, document)?
        .ok_or_else(|| ExportError::InvalidInput("internal: ModTool import failed".to_owned()))?;
    shift_indent(document, imported, "  ")?;
    append_child_pretty(document, asset, imported, "  ")?;
    Ok(())
}

/// `SAVEMODTOOLDATA($OUTFILE, $MENUSTRING)` (48733–48851) on XML text: replace
/// (or create) the `<ModTool>` child of the first `<ModOp>/<Asset>` and return
/// the updated document.
///
/// The original read the editor controls, wrote `ModToolVersion`, `ModToolMenu`
/// (when non-empty), `ModToolTrigger`, `ModToolRegions` (when non-empty),
/// `ModToolAuthor` and the mode-specific elements, then beautified the file.
/// The port mirrors those rules in [`modtool_xml`]; the file is not touched,
/// the caller writes the returned text (or lets [`build_mod`] do it).
pub fn write_modtool_data(
    assets_xml: &str,
    editor: LegacyEditor,
    data: &ModToolData,
    default_author: &str,
) -> Result<String, ExportError> {
    let mut document = Document::parse(assets_xml)?;
    apply_modtool_data(&mut document, editor, data, default_author)?;
    Ok(normalize_xml_declaration_utf8(&document.to_string()))
}

// ---------------------------------------------------------------------------
// Export assembly: request, outputs, plan, result, build_mod
// ---------------------------------------------------------------------------

/// Source of the editor's save XML (`$SAVENAME`).
#[derive(Debug, Clone)]
pub enum SaveXml {
    /// Path to a temporary save file (`Temp\tmpproduct.xml`, `Temp\tmp.xml`, ...).
    File(PathBuf),
    /// In-memory `<ModOps>` document (what the new Rust editors produce).
    Inline(String),
}

impl Default for SaveXml {
    fn default() -> Self {
        Self::Inline("<ModOps>\n</ModOps>\n".to_owned())
    }
}

impl SaveXml {
    fn load(&self) -> Result<Vec<u8>, ExportError> {
        match self {
            Self::File(path) => read_bytes(path),
            Self::Inline(text) => Ok(text.as_bytes().to_vec()),
        }
    }
}

/// How [`build_mod`] handles an existing `<new_mods>/<sorter><mod_name>` folder
/// (`ASKOVERWRITE`, 61276–61289).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OverwritePolicy {
    /// `ASKOVERWRITE` would answer "No", or the preflight was not confirmed:
    /// fail with [`ExportError::ModExists`] and keep the existing mod.
    #[default]
    Fail,
    /// `ASKOVERWRITE` answered "Yes": replace the folder atomically.
    Replace,
}

/// `AUTOINSTALL` options (54390–54407).
#[derive(Debug, Clone, Default)]
pub struct InstallOptions {
    /// `$GGANNOPATH\mods`: the game's mods directory.  `None` disables
    /// auto-install (the original `$GINSTALLFLAG = 0`).
    pub target: Option<PathBuf>,
    /// `$G_BACKUPMODS`: move an existing installed mod to `-<name>.NNNN`
    /// (`MODBACKUP`) instead of deleting it (`CollisionPolicy::Backup` vs
    /// `CollisionPolicy::Replace`).
    pub backup_existing: bool,
    /// Ask the store for a dry-run plan only; nothing is copied.
    pub dry_run: bool,
}

/// An extra file or directory copied into the mod folder before the atomic
/// swap and install.
///
/// The original save routines copy such resources themselves after
/// `CREATEMOD` (for example `SAVESKINS` copies skin graphics; other editors
/// write scripts/resources).  The port keeps those extra copies inside the
/// staged folder so the mod folder is still published atomically and installed
/// with the same content.  Paths are mod-relative and validated with
/// `SafeRelativePath`; an explicit resource is copied after the generated
/// files (so it may deliberately override a generated file) and a missing
/// source is a structured error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtraResource {
    /// Copy one file to `<mod>/<relative_path>`.
    File {
        /// Source file (read-only).
        source: PathBuf,
        /// Mod-relative destination with `/` or `\` separators.
        relative_path: String,
    },
    /// Recursively copy a directory to `<mod>/<relative_path>`.
    Directory {
        /// Source directory (read-only).
        source: PathBuf,
        /// Non-empty mod-relative destination root.
        relative_path: String,
    },
}

impl ExtraResource {
    /// Convenience constructor for [`ExtraResource::File`].
    pub fn file(source: impl Into<PathBuf>, relative_path: impl Into<String>) -> Self {
        Self::File {
            source: source.into(),
            relative_path: relative_path.into(),
        }
    }

    /// Convenience constructor for [`ExtraResource::Directory`].
    pub fn directory(source: impl Into<PathBuf>, relative_path: impl Into<String>) -> Self {
        Self::Directory {
            source: source.into(),
            relative_path: relative_path.into(),
        }
    }
}

/// Validate the relative destination of an [`ExtraResource`].
fn validate_extra_resource(resource: &ExtraResource) -> Result<(), ExportError> {
    match resource {
        ExtraResource::File {
            source,
            relative_path,
        } => {
            safe_relative(relative_path, relative_path)?;
            if !source.is_file() {
                return Err(ExportError::MissingInput(source.clone()));
            }
        }
        ExtraResource::Directory {
            source,
            relative_path,
        } => {
            if relative_path.trim().is_empty() {
                return Err(ExportError::InvalidInput(
                    "extra resource directory needs a non-empty relative path".to_owned(),
                ));
            }
            safe_relative(relative_path, relative_path)?;
            if !source.is_dir() {
                return Err(ExportError::MissingInput(source.clone()));
            }
        }
    }
    Ok(())
}

/// `OUTPUTPRODUCTIONCHAIN` input (`$ICON`, `$T_GUID` and the factory tier data).
#[derive(Debug, Clone)]
pub struct ChainOutputRequest {
    /// `$ICON`: icon filename written to `Standard/IconFilename`.
    pub icon: String,
    /// `$T_GUID`: chain GUID allocated by the caller.  When it equals the
    /// object GUID, [`output_production_chain`] allocates a fresh GUID from the
    /// shared registry.
    pub chain_guid: String,
    /// `CREATETIERDATA` tier tree.
    pub tiers: FactoryTierData,
}

/// `OUTPUTTRIGGERS` input: trigger editor state, rendering options and names.
#[derive(Debug, Clone)]
pub struct TriggerExportRequest {
    /// Radio mode and the eight target fields.
    pub state: TriggerState,
    /// Anchor GUID, passive-trade GUID and production-chain GUID.
    pub options: TriggerOutputOptions,
    /// `TEXTFORID` names used for XML comments.
    pub names: TriggerNames,
}

/// The save-time output builders appended after the editor's asset ModOp.
///
/// The order of the fields mirrors the original save routines: chain, pool
/// lists, build menu, triggers, trigger reset.  They are rendered by the
/// reused `buildmenu`/`triggers` ports (the production-chain wrapper
/// `EditorFiles/_tAll/<chainGUID> [ PC <name>_MOD].xml` is written as a side
/// effect of [`output_production_chain`], exactly like the original).
#[derive(Debug, Clone, Default)]
pub struct ExportOutputs {
    /// `OUTPUTPRODUCTIONCHAIN` request; `None` when the editor has no
    /// production-chain inputs.
    pub chain: Option<ChainOutputRequest>,
    /// `OUTPUTPOOLLISTS` rows (`LTARGETLIST`, third column GUID); their
    /// first-column names also feed `ModToolEffectList` for Farm/Factory/Public
    /// unless [`ModToolData::effect_lists`] is set.
    pub pools: Vec<PoolListRow>,
    /// `OUTPUTBUILDMENU` rows (`LBUILDMENULIST`); its `$MENUSTRING` feeds
    /// `ModToolMenu` unless [`ModToolData::menu_string`] is set.
    pub build_menu: Option<BuildMenuList>,
    /// `$LASTBUTTONPRESSED + $G_MENUBUTTONSTART` stored in `$MENUSTRING`.
    pub cursor_position: i64,
    /// `OUTPUTTRIGGERS` request; `None` when the editor did not configure
    /// triggers (the original always called it; a state-less request still
    /// emits the always-true trigger).
    pub triggers: Option<TriggerExportRequest>,
    /// `$G_CREATE_RESET_TRIGGER != 0`: append `XML_OUTPUTTRIGGERRESET`.
    pub create_reset_trigger: bool,
}

/// `SAVELANGUAGES` inputs (53908–53958).
///
/// Empty text fields are filled from the [`ExportRequest`] (object name,
/// description, GUIDs, chain GUID), so a caller can provide only the
/// dictionary or extra entries.  `dictionary` is the `$ODICTIONARY` used for
/// the chain text (`TEXTFORID($IOUTPUTGUID)`) and for `MAKEJSON`.
#[derive(Debug, Clone, Default)]
pub struct LanguagesRequest {
    /// `$ODICTIONARY` (and `$ODICTORIGINALTEXTS`); cloned before the save.
    pub dictionary: GameTextDictionary,
    /// `$DESC`.
    pub desc: String,
    /// `$ONAME`.
    pub object_name: String,
    /// `$CHAINGUID`; defaults to the final chain GUID of the export.
    pub chain_guid: String,
    /// `$IOUTPUTGUID` used for the chain text lookup.
    pub output_guid: String,
    /// `$GUID`.
    pub guid: String,
    /// `$GUID_D`.
    pub desc_guid: String,
    /// Extra `(GUID, text)` entries appended after the standard ones.
    pub extra_entries: Vec<(String, String)>,
    /// `$LSKINS` GUIDs (Vehicle): resolved through `_tAll` with
    /// [`vehicle_skin_language_entries`] and appended after `extra_entries`.
    pub skin_guids: Vec<String>,
}

impl LanguagesRequest {
    /// Request with a dictionary; the text/GUID fields are auto-filled from
    /// the export request.
    pub fn new(dictionary: GameTextDictionary) -> Self {
        Self {
            dictionary,
            ..Self::default()
        }
    }
}

/// Complete description of one MOD export.
///
/// Use [`ExportRequest::new`] and the `with_*` builders; every field is public
/// for GUI binding.  Defaults mirror the non-dialog choices of `CREATEMOD`:
/// overwrite fails unless confirmed, auto-install is disabled, no icon/model,
/// only the always-true trigger state in `ModToolTrigger`.
#[derive(Debug, Clone)]
pub struct ExportRequest {
    /// Paths and global switches (`@ScriptDir`, `new_mods`, author, version).
    pub layout: ExportLayout,
    /// Editor family (`$APPMODE`).
    pub editor: LegacyEditor,
    /// `$ONAME`: object display name before cleaning.
    pub object_name: String,
    /// `$GUID`: object GUID.
    pub object_guid: String,
    /// `$GUID_D`: description text GUID (`"0"` when unused).
    pub description_guid: String,
    /// `$DESC`: description text.
    pub description: String,
    /// `GETREGIONSTRING()` value (e.g. `Moderate;Colony01`).
    pub region: String,
    /// Dialog override of the mod name (`$IMODNAME_SAVE`); cleaned with
    /// `CLEANSTRING` and used verbatim.  `None` derives the name from the
    /// object name plus the region suffix.
    pub mod_name: Option<String>,
    /// `$SAVENAME`: the editor's ModOps document.
    pub save: SaveXml,
    /// `OUTPUT*` pieces appended to the save document.
    pub outputs: ExportOutputs,
    /// `SAVEMODTOOLDATA` values; fields not set here are filled from the
    /// export (region, author, build-menu string, chain GUID, pool names).
    pub modtool: ModToolData,
    /// `TEXTFORID` names for the production-chain wrapper label and tier
    /// comments (`output_production_chain`).
    pub names: NameTable,
    /// `$CURRENTICON`: icon source (PNG).  `None` = no icon.
    pub icon_source: Option<PathBuf>,
    /// Mirror the icon into `@ScriptDir\modgraphics\data\modgraphics\icons`
    /// (the original does this for editor previews).  Default `true`.
    pub mirror_icon_to_app: bool,
    /// `$MODEL` + `FIXMODEL` options.  `None` = no model.
    pub model: Option<ModelRequest>,
    /// `SAVELANGUAGES` override; `None` writes the eleven default files from
    /// the request's object/description data with an empty dictionary.
    pub languages: Option<LanguagesRequest>,
    /// `MAKEJSON` options.  `None` still writes `modinfo.Json` for
    /// [`LegacyEditor::Public`] (like `SAVEPUBLIC`); set `Some` for other
    /// editors or to override the defaults.
    pub modinfo: Option<ModInfoRequest>,
    /// `modtool.tag` content-type line; defaults to [`editor_tag_type`].
    pub tag_type: Option<String>,
    /// Existing-folder policy (`ASKOVERWRITE` result).
    pub overwrite: OverwritePolicy,
    /// `AUTOINSTALL` options.
    pub install: InstallOptions,
    /// GUID allocator used for the chain re-allocation, trigger and reset
    /// trigger GUIDs (`GETFREEGUID`).  The caller should pre-populate it with
    /// all used GUIDs; the updated copy is returned in
    /// [`ExportResult::rendered`].  The default starts at
    /// `BuildMenuLayout::base_guid_lowest` and reserves the legacy
    /// `GETUSEDGUIDS` built-ins.
    pub guid_registry: GuidRegistry,
    /// Extra GUIDs for the duplicate-GUID scan (the original
    /// `$GGUIDCOLLECTOR` also contained GUIDs allocated by the editor).  The
    /// object, description, chain and trigger GUIDs are added automatically.
    pub guid_collector: Vec<String>,
    /// Extra files/directories copied into the mod folder before the swap and
    /// install (see [`ExtraResource`]).
    pub extra_resources: Vec<ExtraResource>,
}

impl ExportRequest {
    /// Request with defaults for the given editor and object.
    pub fn new(
        layout: ExportLayout,
        editor: LegacyEditor,
        object_name: impl Into<String>,
        object_guid: impl Into<String>,
    ) -> Self {
        let mut guid_registry = GuidRegistry::with_base(layout.build.base_guid_lowest);
        guid_registry.reserve_legacy_builtin_guids();
        Self {
            layout,
            editor,
            object_name: object_name.into(),
            object_guid: object_guid.into(),
            description_guid: "0".to_owned(),
            description: String::new(),
            region: String::new(),
            mod_name: None,
            save: SaveXml::default(),
            outputs: ExportOutputs::default(),
            modtool: ModToolData::default(),
            names: NameTable::new(),
            icon_source: None,
            mirror_icon_to_app: true,
            model: None,
            languages: None,
            modinfo: None,
            tag_type: None,
            overwrite: OverwritePolicy::Fail,
            install: InstallOptions::default(),
            guid_registry,
            guid_collector: Vec::new(),
            extra_resources: Vec::new(),
        }
    }

    /// Set `$DESC` and `$GUID_D`.
    pub fn with_description(
        mut self,
        description: impl Into<String>,
        description_guid: impl Into<String>,
    ) -> Self {
        self.description = description.into();
        self.description_guid = description_guid.into();
        self
    }

    /// Set `GETREGIONSTRING()`.
    pub fn with_region(mut self, region: impl Into<String>) -> Self {
        self.region = region.into();
        self
    }

    /// Set the dialog mod-name override.
    pub fn with_mod_name(mut self, mod_name: impl Into<String>) -> Self {
        self.mod_name = Some(mod_name.into());
        self
    }

    /// Use a save file (`$SAVENAME`).
    pub fn with_save_file(mut self, path: impl Into<PathBuf>) -> Self {
        self.save = SaveXml::File(path.into());
        self
    }

    /// Use in-memory save XML.
    pub fn with_save_xml(mut self, xml: impl Into<String>) -> Self {
        self.save = SaveXml::Inline(xml.into());
        self
    }

    /// Confirm (`Replace`) or refuse (`Fail`) replacing an existing mod folder.
    pub fn with_overwrite(mut self, policy: OverwritePolicy) -> Self {
        self.overwrite = policy;
        self
    }

    /// Configure `AUTOINSTALL`.
    pub fn with_install(mut self, install: InstallOptions) -> Self {
        self.install = install;
        self
    }

    /// Set the `TEXTFORID` names.
    pub fn with_names(mut self, names: NameTable) -> Self {
        self.names = names;
        self
    }

    /// Use a pre-populated GUID registry.
    pub fn with_guid_registry(mut self, registry: GuidRegistry) -> Self {
        self.guid_registry = registry;
        self
    }

    /// Set the icon source (`$CURRENTICON`).
    pub fn with_icon(mut self, icon_source: impl Into<PathBuf>) -> Self {
        self.icon_source = Some(icon_source.into());
        self
    }

    /// Set the model request (`$MODEL`).
    pub fn with_model(mut self, model: ModelRequest) -> Self {
        self.model = Some(model);
        self
    }

    /// Set the `ModTool` values.
    pub fn with_modtool(mut self, modtool: ModToolData) -> Self {
        self.modtool = modtool;
        self
    }

    /// Set the tag content-type line.
    pub fn with_tag_type(mut self, tag_type: impl Into<String>) -> Self {
        self.tag_type = Some(tag_type.into());
        self
    }

    /// Enable `MAKEJSON` with explicit options.
    pub fn with_modinfo(mut self, modinfo: ModInfoRequest) -> Self {
        self.modinfo = Some(modinfo);
        self
    }

    /// Set the `SAVELANGUAGES` inputs.
    pub fn with_languages(mut self, languages: LanguagesRequest) -> Self {
        self.languages = Some(languages);
        self
    }

    /// Add extra files/directories copied into the mod folder.
    pub fn with_extra_resources(
        mut self,
        resources: impl IntoIterator<Item = ExtraResource>,
    ) -> Self {
        self.extra_resources = resources.into_iter().collect();
        self
    }
}

/// Non-dialog result of the `CREATEMOD` preparation: what a GUI shows in the
/// export dialog before the overwrite question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExportPlan {
    /// Editor family.
    pub editor: LegacyEditor,
    /// `CLEANSTRING($ONAME)` (icon file base name; no region suffix).
    pub icon_name: String,
    /// Default name shown in the "Mod name" field.
    pub default_mod_name: String,
    /// Final cleaned mod name.
    pub mod_name: String,
    /// Final folder name (`SORTER()` + mod name).
    pub folder_name: String,
    /// `<new_mods>/<folder_name>`.
    pub mod_dir: PathBuf,
    /// The folder already exists (`ASKOVERWRITE` would ask).
    pub exists: bool,
    /// Content-type line of `modtool.tag`.
    pub tag_type: String,
    /// Final `assets.xml` path.
    pub assets_xml_path: PathBuf,
    /// Icon destination inside the mod folder (when an icon was given).
    pub icon_destination: Option<PathBuf>,
    /// Preview-cache icon destination inside the app `modgraphics` folder.
    pub mirror_icon_destination: Option<PathBuf>,
    /// Model `.cfg` destination (when a model was given).
    pub model_cfg_destination: Option<PathBuf>,
    /// Model `.ifo` destination (when a model was given).
    pub model_ifo_destination: Option<PathBuf>,
    /// `data/config/gui` (always written by `SAVELANGUAGES`).
    pub language_dir: PathBuf,
    /// `modinfo.Json` destination when `MAKEJSON` runs.
    pub modinfo_path: Option<PathBuf>,
    /// Installed folder path when `AUTOINSTALL` is enabled.
    pub install_path: Option<PathBuf>,
    /// Existing mod folders that already contain one of the used GUIDs
    /// (`$DBLARR` / "Double GUIDs found."); the export's own target folder is
    /// excluded.
    pub duplicate_guids: Vec<String>,
    /// GUIDs used for the duplicate scan (for display in the dialog).
    pub collector_guids: Vec<String>,
}

/// Result of [`render_export_outputs`]: the final `assets.xml` plus the reports
/// of every output builder.
#[derive(Debug, Clone)]
pub struct RenderedExport {
    /// Final, validated ModOps text (what becomes `assets.xml`).
    pub assets_xml: String,
    /// Resolved `ModTool` values (after defaults and auto-fills).
    pub modtool: ModToolData,
    /// `OUTPUTBUILDMENU` result, including `$MENUSTRING`.
    pub build_menu: Option<BuildMenuOutput>,
    /// `OUTPUTPRODUCTIONCHAIN` result (chain GUID, XML, `_tAll` wrapper).
    pub chain: Option<ProductionChainOutcome>,
    /// `OUTPUTTRIGGERS` result.
    pub trigger_generation: Option<TriggerGeneration>,
    /// `XML_OUTPUTTRIGGERRESET` result.
    pub reset_trigger: Option<TriggerResetOutcome>,
    /// Updated GUID registry (chain, trigger and reset trigger GUIDs reserved).
    pub registry: GuidRegistry,
    /// GUIDs allocated while rendering, in allocation order.
    pub allocated_guids: Vec<Guid>,
    /// `$GGUIDCOLLECTOR` GUIDs used for the duplicate scan.
    pub collector: Vec<String>,
    /// Existing mod folders with a duplicate GUID.
    pub duplicate_guids: Vec<String>,
    /// Non-fatal conditions.
    pub warnings: Vec<String>,
}

/// Result of [`build_mod`].
#[derive(Debug, Clone)]
pub struct ExportResult {
    /// Preflight computed before writing; `duplicate_guids`/`collector_guids`
    /// are the final values after all outputs were rendered.
    pub plan: ExportPlan,
    /// Final cleaned mod name (without the sorter prefix).
    pub mod_name: String,
    /// Final folder name (with the sorter prefix).
    pub folder_name: String,
    /// Final mod folder path in `new_mods`.
    pub mod_dir: PathBuf,
    /// Rendered output and the updated GUID registry.
    pub rendered: RenderedExport,
    /// All mod-relative files written, sorted with `/` separators.
    pub files: Vec<String>,
    /// Mod-relative paths written from [`ExportRequest::extra_resources`].
    pub extra_resources: Vec<String>,
    /// Written `modtool.tag` content.
    pub tag_contents: String,
    /// Icon copy report.
    pub icon: Option<IconReport>,
    /// Model copy report.
    pub model: Option<ModelCopyReport>,
    /// Language files written by `SAVELANGUAGES`.
    pub languages: SaveLanguagesReport,
    /// `modinfo.Json` report.
    pub modinfo: Option<ModInfoReport>,
    /// `AUTOINSTALL` result.
    pub install: Option<InstallOutcome>,
    /// `AUTOINSTALL` error message when the mod folder was created but the
    /// install failed (the original showed "Error installing MOD!").
    pub install_error: Option<String>,
    /// An existing mod folder was replaced.
    pub replaced_existing: bool,
    /// Old-content folders that could not be removed after a successful swap.
    pub leftover_paths: Vec<PathBuf>,
    /// Non-fatal conditions.
    pub warnings: Vec<String>,
    /// Duplicate GUIDs found in other mod folders.
    pub duplicate_guids: Vec<String>,
    /// `true` when the mod folder was written.
    pub created: bool,
}

impl ExportResult {
    /// Final `assets.xml` text.
    pub fn assets_xml(&self) -> &str {
        &self.rendered.assets_xml
    }

    /// Updated GUID registry (callers should replace their registry with it).
    pub fn registry(&self) -> &GuidRegistry {
        &self.rendered.registry
    }

    /// GUIDs allocated during the export.
    pub fn allocated_guids(&self) -> &[Guid] {
        &self.rendered.allocated_guids
    }

    /// Build-menu output (including the `$MENUSTRING` for `ModToolMenu`).
    pub fn build_menu(&self) -> Option<&BuildMenuOutput> {
        self.rendered.build_menu.as_ref()
    }

    /// Final `assets.xml` path.
    pub fn assets_xml_path(&self) -> PathBuf {
        self.mod_dir.join(ASSETS_XML_RELATIVE_PATH)
    }
}

/// Icon copy report (part of [`ExportResult`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct IconReport {
    /// `$CURRENTICON` source path.
    pub source: Option<PathBuf>,
    /// Icon inside the mod folder.
    pub destination: Option<PathBuf>,
    /// Preview-cache icon in the app `modgraphics` folder.
    pub mirror_destination: Option<PathBuf>,
    /// The icon was written to the mod folder.
    pub copied: bool,
    /// The preview-cache icon was written.
    pub mirrored: bool,
    /// Number of icon bytes copied.
    pub bytes: u64,
}

fn remap_path(path: &Path, stage: &Path, final_dir: &Path) -> PathBuf {
    match path.strip_prefix(stage) {
        Ok(relative) => final_dir.join(relative),
        Err(_) => path.to_path_buf(),
    }
}

fn push_collector(collector: &mut Vec<String>, seen: &mut BTreeSet<String>, raw: &str) {
    let key = normalize_guid_text(raw);
    if key.is_empty() || key == "0" {
        return;
    }
    if seen.insert(key) {
        collector.push(raw.trim().to_owned());
    }
}

/// `//Values/Standard/GUID` values of a mod `assets.xml` for the duplicate scan.
fn values_standard_guids(document: &Document) -> Vec<String> {
    let mut guids = Vec::new();
    for standard in document.descendants_named(document.root(), "Standard") {
        if document
            .parent(standard)
            .and_then(|parent| document.name(parent))
            != Some("Values")
        {
            continue;
        }
        for guid in document.children_named(standard, "GUID") {
            if let Some(text) = document.text_content(guid) {
                let value = text.trim();
                if !value.is_empty() {
                    guids.push(value.to_owned());
                }
            }
        }
    }
    guids
}

/// `CREATEMOD` duplicate-GUID scan (53068–53098): for every folder in
/// `new_mods`, open its `assets.xml` and report folders that contain any GUID
/// of `guids` (`$DBLARR`).
///
/// * Folders without an `assets.xml` and unreadable/malformed files are
///   skipped, like the original's `_XMLFILEOPEN(...) = -1` / `_XMLGETVALUE = -1`
///   `ContinueLoop`.
/// * GUID text is normalized before comparison (the original compared raw
///   strings and could miss `01400000001` vs `1400000001`).
/// * `exclude_folder` skips the folder being exported, so re-exporting a mod
///   with the same GUID no longer reports itself as a duplicate (the original
///   scanned the old target folder before deleting it).
/// * Hidden staging/temp folders (names starting with `.`) are ignored.
///
/// Returns the affected folder names sorted alphabetically (the original used
/// the OS directory order).
pub fn scan_duplicate_guids(
    mods_root: &Path,
    guids: &[String],
    exclude_folder: Option<&str>,
) -> Result<Vec<String>, ExportError> {
    let wanted: BTreeSet<String> = guids
        .iter()
        .map(|guid| normalize_guid_text(guid))
        .filter(|guid| !guid.is_empty() && guid != "0")
        .collect();
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let entries = match fs::read_dir(mods_root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(io_error(mods_root, error)),
    };
    let mut names: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| io_error(mods_root, error))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if exclude_folder.is_some_and(|excluded| excluded == name) {
            continue;
        }
        let file_type = entry
            .file_type()
            .map_err(|error| io_error(&entry.path(), error))?;
        if !file_type.is_dir() {
            continue;
        }
        names.push(name);
    }
    names.sort();
    let mut affected = Vec::new();
    for name in names {
        let assets = mods_root.join(&name).join(ASSETS_XML_RELATIVE_PATH);
        if !assets.is_file() {
            continue;
        }
        let bytes = match fs::read(&assets) {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };
        let document = match Document::parse_bytes(&bytes) {
            Ok(document) => document,
            Err(_) => continue,
        };
        if values_standard_guids(&document)
            .iter()
            .any(|guid| wanted.contains(&normalize_guid_text(guid)))
        {
            affected.push(name);
        }
    }
    Ok(affected)
}

/// Resolve the `SAVELANGUAGES` inputs from the request.
fn resolve_languages(request: &ExportRequest, chain_guid: Option<&str>) -> LanguagesRequest {
    let mut languages = request.languages.clone().unwrap_or_default();
    if languages.object_name.is_empty() {
        languages.object_name = request.object_name.clone();
    }
    if languages.desc.is_empty() {
        languages.desc = request.description.clone();
    }
    if languages.guid.is_empty() {
        languages.guid = request.object_guid.clone();
    }
    if languages.desc_guid.is_empty() {
        languages.desc_guid = request.description_guid.clone();
    }
    if languages.chain_guid.is_empty()
        && let Some(chain) = chain_guid
    {
        languages.chain_guid = chain.to_owned();
    }
    if languages.output_guid.is_empty() {
        languages.output_guid = request.object_guid.clone();
    }
    languages
}

fn skin_field(document: &Document, field: &str) -> Option<String> {
    let root = document.root_element()?;
    let mut skins: Vec<NodeId> = Vec::new();
    if document.name(root) == Some("Skin") {
        skins.push(root);
    }
    skins.extend(document.descendants_named(root, "Skin"));
    for skin in skins {
        if let Some(node) = document.child(skin, field) {
            let value = document
                .text_content(node)
                .map(|text| text.trim().to_owned())
                .unwrap_or_default();
            if !value.is_empty() {
                return Some(value);
            }
        }
    }
    None
}

/// `SAVELANGUAGE` vehicle-skin branch (53933–53953): for every `$LSKINS` GUID
/// read `//Skin/SkinName` and `//Skin/SkinDescription` from its `_tAll`
/// wrapper and return the `(text GUID, text)` language entries.
///
/// `SkinName` maps to `TEXTFORID(skin GUID)`; `SkinDescription` maps to
/// `TEXTFORID(description GUID)`.  A missing wrapper or `SkinName` is skipped
/// (the original `ContinueLoop`); a missing `SkinDescription` is skipped
/// instead of crashing on an undefined array (fixed).
pub fn vehicle_skin_language_entries(
    layout: &ExportLayout,
    skin_guids: &[String],
    dictionary: &GameTextDictionary,
) -> Result<Vec<(String, String)>, ExportError> {
    let mut entries = Vec::new();
    for skin_guid in skin_guids {
        let skin_guid = skin_guid.trim();
        if skin_guid.is_empty() {
            continue;
        }
        let Some(wrapper) = find_t_all_wrapper(&layout.t_all_dir(), skin_guid, true)? else {
            continue;
        };
        let bytes = read_bytes(&wrapper)?;
        let document = parse_document_bytes(&wrapper, &bytes)?;
        let Some(name_guid) = skin_field(&document, "SkinName") else {
            continue;
        };
        entries.push((name_guid, dictionary.text_for_id(skin_guid)));
        if let Some(desc_guid) = skin_field(&document, "SkinDescription") {
            let text = dictionary.text_for_id(&desc_guid);
            entries.push((desc_guid, text));
        }
    }
    Ok(entries)
}

/// Append a rendered ModOps fragment (`<ModOp>` or `<ModOps>`) to `document`.
fn append_modops_xml(document: &mut Document, fragment_xml: &str) -> Result<usize, ExportError> {
    let trimmed = fragment_xml.trim();
    if trimmed.is_empty() {
        return Ok(0);
    }
    let wrapped = if trimmed.contains("<ModOps") {
        trimmed.to_owned()
    } else {
        format!("<ModOps>{trimmed}</ModOps>")
    };
    let fragment = Document::parse(&wrapped)?;
    let fragment_root = fragment.root_element().ok_or_else(|| {
        ExportError::InvalidInput("output fragment has no root element".to_owned())
    })?;
    let operations = modop_nodes(&fragment, fragment_root);
    let mut appended = 0usize;
    for operation in operations {
        let Some(imported) = import_node(&fragment, operation, document)? else {
            continue;
        };
        let target_root = root_named(document, "ModOps")?;
        append_child_pretty(document, target_root, imported, "")?;
        appended += 1;
    }
    Ok(appended)
}

// ---------------------------------------------------------------------------
// SAVEPRODUCT warehouse list ModOps (56135–56175)
// ---------------------------------------------------------------------------

/// Fixed storage-list GUID written by `SAVEPRODUCT` (56164–56175).
pub const PRODUCT_STORAGE_LIST_GUID: &str = "120055";

/// `Standard/IconFilename` value written by `SAVEPRODUCT` (56050–56056):
/// `data/modgraphics/icons/icon_<clean lower name>.png`.
pub fn product_icon_filename(display_name: &str) -> String {
    format!(
        "data/modgraphics/icons/icon_{}.png",
        buildmenu::clean_string(display_name)
    )
}

/// `SAVEPRODUCT` 56135–56175 warehouse-list ModOps: for each `(list_guid,
/// position)` row of `$LPRODUCTLISTS` (column 1 = list GUID, column 2 =
/// insertion position) emit the three ModOps of the source — `add` to
/// `/Values/ProductList/List`, `remove` of
/// `/Values/ProductList/List/Item[Product=<guid>]`, then `add` (empty position)
/// or `addprevsibling` at `/Values/ProductList/List/Item[Product='<pos>']` —
/// followed by the fixed `120055` `ProductStorageList/ProductList` triple.
///
/// The returned string is indented for insertion inside `<ModOps>` (2-space
/// indentation like the AutoIt file writes). Returns an empty string when
/// `guid` is blank. The caller inserts it after `OUTPUTTRIGGERS` and before
/// `SAVEDEMANDDATA` (Product `app.rs::prepare_product_export`), matching the
/// original `SAVEPRODUCT` order 56041 → 56135–56175 → 56176.
pub fn product_list_modops(guid: &str, rows: &[(String, String)]) -> String {
    let guid = guid.trim();
    if guid.is_empty() {
        return String::new();
    }
    let guid_attr = escape_xml_text(guid);
    let mut out = String::new();
    let push_item_add = |out: &mut String, op_type: &str, list: &str, path: &str| {
        let list = escape_xml_text(list);
        let path = escape_xml_text(path);
        out.push_str(&format!(
            "  <ModOp Type=\"{op_type}\" GUID=\"{list}\" Path=\"{path}\">\n    <Item>\n      <Product>{guid_attr}</Product>\n    </Item>\n  </ModOp>\n"
        ));
    };
    for (list, position) in rows {
        let list = list.trim();
        if list.is_empty() {
            continue;
        }
        push_item_add(&mut out, "add", list, "/Values/ProductList/List");
        out.push_str(&format!(
            "  <ModOp Type=\"remove\" GUID=\"{}\" Path=\"/Values/ProductList/List/Item[Product={guid_attr}]\" />\n",
            escape_xml_text(list)
        ));
        let position = position.trim();
        if position.is_empty() {
            push_item_add(&mut out, "add", list, "/Values/ProductList/List");
        } else {
            push_item_add(
                &mut out,
                "addprevsibling",
                list,
                &format!("/Values/ProductList/List/Item[Product='{position}']"),
            );
        }
    }
    push_item_add(
        &mut out,
        "add",
        PRODUCT_STORAGE_LIST_GUID,
        "/Values/ProductStorageList/ProductList",
    );
    out.push_str(&format!(
        "  <ModOp Type=\"remove\" GUID=\"{PRODUCT_STORAGE_LIST_GUID}\" Path=\"/Values/ProductStorageList/ProductList/Item[Product={guid_attr}]\" />\n"
    ));
    push_item_add(
        &mut out,
        "add",
        PRODUCT_STORAGE_LIST_GUID,
        "/Values/ProductStorageList/ProductList",
    );
    out
}

/// Render every `OUTPUT*` piece and the `ModTool` block onto the save XML.
///
/// This is the in-memory part of the save pipeline: it reads `$SAVENAME`,
/// appends the production chain, pool lists, build menu, triggers and reset
/// trigger in the original order, resolves and writes the `ModTool` values
/// (`SAVEMODTOOLDATA`), validates the resulting document with
/// `modtool-mods` and scans for duplicate GUIDs.  It does not write the mod
/// folder; [`build_mod`] does.  The one file side effect is the production
/// chain wrapper in `EditorFiles/_tAll`, written by the reused
/// [`output_production_chain`] exactly like the original.
pub fn render_export_outputs(request: &ExportRequest) -> Result<RenderedExport, ExportError> {
    let names = derive_export_names(
        &request.layout,
        request.editor,
        &request.object_name,
        request.mod_name.as_deref(),
        &request.region,
    )?;
    let save_bytes = request.save.load()?;
    let modops = ModOpsDocument::parse_bytes(&save_bytes)?;
    if modops.has_errors() {
        return Err(ExportError::InvalidSaveXml(summarize_issues(
            modops.issues(),
        )));
    }
    let mut document = modops.document().clone();
    root_named(&document, "ModOps")?;
    let mut registry = request.guid_registry.clone();
    let mut allocated: Vec<Guid> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    // 1. OUTPUTPRODUCTIONCHAIN.
    let mut chain_outcome: Option<ProductionChainOutcome> = None;
    let mut chain_guid: Option<String> = None;
    if let Some(chain) = &request.outputs.chain {
        let mut effective_chain_guid = chain.chain_guid.trim().to_owned();
        if effective_chain_guid == request.object_guid.trim() {
            let fresh = registry.allocate_for("production chain")?;
            allocated.push(fresh);
            effective_chain_guid = fresh.to_string();
        }
        let export = ProductionChainExport {
            icon: &chain.icon,
            object_guid: &request.object_guid,
            chain_guid: &effective_chain_guid,
            tiers: &chain.tiers,
        };
        let mut unexpected_allocation = || {
            Err(BuildMenuError::Invalid(
                "unexpected production chain GUID re-allocation".to_owned(),
            ))
        };
        let outcome = output_production_chain(
            &request.layout.build,
            &export,
            &request.names,
            &mut unexpected_allocation,
        )?;
        append_modops_xml(&mut document, &outcome.modop_xml)?;
        chain_guid = Some(outcome.chain_guid.clone());
        chain_outcome = Some(outcome);
    }

    // 2. OUTPUTPOOLLISTS.
    if !request.outputs.pools.is_empty()
        && let Some(xml) = output_pool_lists(&request.outputs.pools, &request.object_guid)
    {
        append_modops_xml(&mut document, &xml)?;
    }

    // 3. OUTPUTBUILDMENU.
    let build_menu = match &request.outputs.build_menu {
        Some(list) => {
            let output = output_build_menu(
                list,
                &request.object_guid,
                chain_guid.as_deref(),
                request.outputs.cursor_position,
                &request.layout.build,
            )?;
            if !output.xml.trim().is_empty() {
                append_modops_xml(&mut document, &output.xml)?;
            }
            Some(output)
        }
        None => None,
    };

    // 4. OUTPUTTRIGGERS.
    let mut trigger_generation: Option<TriggerGeneration> = None;
    let mut trigger_guids: Vec<Guid> = Vec::new();
    if let Some(trigger_request) = &request.outputs.triggers {
        let asset_guid = Guid::parse(request.object_guid.trim()).map_err(|_| {
            ExportError::InvalidInput(format!(
                "trigger output requires a numeric object GUID, got {:?}",
                request.object_guid
            ))
        })?;
        let generation = triggers::generate_triggers(
            &mut registry,
            asset_guid,
            &trigger_request.state,
            &trigger_request.options,
            &trigger_request.names,
        )?;
        append_modops_xml(&mut document, &generation.modops_xml())?;
        trigger_guids = generation.guids().collect();
        allocated.extend(trigger_guids.iter().copied());
        trigger_generation = Some(generation);
    }

    // 5. XML_OUTPUTTRIGGERRESET.
    let mut reset_trigger: Option<TriggerResetOutcome> = None;
    if request.outputs.create_reset_trigger {
        let outcome = triggers::append_trigger_reset_xml(&document.to_string(), &mut registry)?;
        if let TriggerResetOutcome::Appended { reset_guid, xml } = &outcome {
            allocated.push(*reset_guid);
            document = Document::parse(xml)?;
            root_named(&document, "ModOps")?;
        }
        reset_trigger = Some(outcome);
    }

    // 6. SAVEMODTOOLDATA: resolve defaults and insert <ModTool>.
    let mut modtool = request.modtool.clone();
    if modtool
        .menu_string
        .as_deref()
        .is_none_or(|value| value.is_empty())
        && let Some(menu) = &build_menu
        && !menu.menu_string.is_empty()
    {
        modtool.menu_string = Some(menu.menu_string.clone());
    }
    if modtool.version.is_none() && !request.layout.version.is_empty() {
        modtool.version = Some(request.layout.version.clone());
    }
    if modtool.regions.is_none() && !request.region.is_empty() {
        modtool.regions = Some(request.region.clone());
    }
    if modtool.author.is_none() && !request.layout.author.is_empty() {
        modtool.author = Some(request.layout.author.clone());
    }
    if modtool.trigger_state.is_none() {
        modtool.trigger_state = Some(TriggerState::default());
    }
    if matches!(
        request.editor,
        LegacyEditor::Farm | LegacyEditor::Factory | LegacyEditor::Public
    ) && modtool.effect_lists.is_empty()
        && !request.outputs.pools.is_empty()
    {
        modtool.effect_lists = request
            .outputs
            .pools
            .iter()
            .map(|row| row.name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .collect();
    }
    if request.editor == LegacyEditor::Factory
        && modtool
            .production_chain
            .as_deref()
            .is_none_or(|value| value.is_empty())
    {
        modtool.production_chain = Some(
            chain_guid
                .clone()
                .unwrap_or_else(|| request.object_guid.clone()),
        );
    }
    if request.editor == LegacyEditor::Item && modtool.item_craftable.is_none() {
        modtool.item_craftable = Some((false, false));
    }
    apply_modtool_data(
        &mut document,
        request.editor,
        &modtool,
        &request.layout.author,
    )?;

    // 7. Validate and collect GUIDs.
    // BEAUTIFYXML (48850)
    let assets_xml = beautify_modops(&document.to_string())
        .map_err(|error| ExportError::InvalidInput(error.to_string()))?;
    let validated = ModOpsDocument::parse(&assets_xml)?;
    if validated.has_errors() {
        return Err(ExportError::InvalidSaveXml(summarize_issues(
            validated.issues(),
        )));
    }
    let mut collector: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for guid in &request.guid_collector {
        push_collector(&mut collector, &mut seen, guid);
    }
    push_collector(&mut collector, &mut seen, &request.object_guid);
    push_collector(&mut collector, &mut seen, &request.description_guid);
    if let Some(chain) = &chain_guid {
        push_collector(&mut collector, &mut seen, chain);
    }
    for guid in &trigger_guids {
        push_collector(&mut collector, &mut seen, &guid.to_string());
    }
    let duplicate_guids = scan_duplicate_guids(
        &request.layout.new_mods_dir,
        &collector,
        Some(&names.folder_name),
    )?;
    if !duplicate_guids.is_empty() {
        warnings.push(format!(
            "double GUIDs found in: {}",
            duplicate_guids.join(", ")
        ));
    }
    Ok(RenderedExport {
        assets_xml,
        modtool,
        build_menu,
        chain: chain_outcome,
        trigger_generation,
        reset_trigger,
        registry,
        allocated_guids: allocated,
        collector,
        duplicate_guids,
        warnings,
    })
}

/// Non-writing preflight of [`build_mod`]: resolves the names, validates the
/// save XML and `modtool.tag` content type, and reports whether the target
/// folder exists and which other mods already use the export's GUIDs.
///
/// This replaces the dialog-only parts of `CREATEMOD` (duplicate-GUID list,
/// default name, overwrite prompt): the GUI shows the plan and asks
/// "Mod exists. Overwrite?" when [`ExportPlan::exists`] is true, then sets
/// [`OverwritePolicy::Replace`].
pub fn plan_export(request: &ExportRequest) -> Result<ExportPlan, ExportError> {
    let names = derive_export_names(
        &request.layout,
        request.editor,
        &request.object_name,
        request.mod_name.as_deref(),
        &request.region,
    )?;
    let tag_type = request
        .tag_type
        .clone()
        .unwrap_or_else(|| editor_tag_type(request.editor).to_owned());
    ModMetadata::new(tag_type.clone()).validate()?;
    let mod_dir = request.layout.new_mods_dir.join(&names.folder_name);
    let exists = match fs::symlink_metadata(&mod_dir) {
        Ok(_) => true,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => return Err(io_error(&mod_dir, error)),
    };

    let save_bytes = request.save.load()?;
    let modops = ModOpsDocument::parse_bytes(&save_bytes)?;
    if modops.has_errors() {
        return Err(ExportError::InvalidSaveXml(summarize_issues(
            modops.issues(),
        )));
    }
    let document = modops.document();
    let mut collector: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for guid in &request.guid_collector {
        push_collector(&mut collector, &mut seen, guid);
    }
    for guid in asset_guids_in_document(document) {
        push_collector(&mut collector, &mut seen, &guid);
    }
    push_collector(&mut collector, &mut seen, &request.object_guid);
    push_collector(&mut collector, &mut seen, &request.description_guid);
    if let Some(chain) = &request.outputs.chain {
        push_collector(&mut collector, &mut seen, &chain.chain_guid);
    }
    let duplicate_guids = scan_duplicate_guids(
        &request.layout.new_mods_dir,
        &collector,
        Some(&names.folder_name),
    )?;

    let icon_destination = request.icon_source.as_ref().map(|_| {
        mod_dir
            .join(ICON_RELATIVE_DIR)
            .join(format!("icon_{}.png", names.icon_name))
    });
    let mirror_icon_destination = if request.mirror_icon_to_app && request.icon_source.is_some() {
        Some(
            request
                .layout
                .modgraphics_dir()
                .join("data")
                .join("modgraphics")
                .join("icons")
                .join(format!("icon_{}.png", names.icon_name)),
        )
    } else {
        None
    };
    let (model_cfg_destination, model_ifo_destination) = match &request.model {
        Some(model) => {
            let normalized = model.model_path.trim().replace('\\', "/");
            if normalized.is_empty() {
                (None, None)
            } else {
                let relative = safe_relative(&normalized, &normalized)?;
                let cfg = mod_dir.join(relative.as_path());
                let ifo = cfg.with_extension("ifo");
                (Some(cfg), Some(ifo))
            }
        }
        None => (None, None),
    };
    let language_dir = mod_dir.join(translation::MOD_GUI_DIR);
    let modinfo_enabled = request.modinfo.is_some() || request.editor == LegacyEditor::Public;
    let modinfo_path = if modinfo_enabled {
        let file_name = request
            .modinfo
            .as_ref()
            .and_then(|info| info.file_name.clone())
            .unwrap_or_else(|| MODINFO_FILE_NAME.to_owned());
        let file_name = if file_name.trim().is_empty() {
            MODINFO_FILE_NAME.to_owned()
        } else {
            file_name
        };
        let safe = safe_relative(&file_name, &file_name)?;
        if safe.components().len() != 1 {
            return Err(ExportError::UnsafePath {
                path: file_name,
                reason: "modinfo file name must be a single path component".to_owned(),
            });
        }
        Some(mod_dir.join(safe.as_path()))
    } else {
        None
    };
    let install_path = request
        .install
        .target
        .as_ref()
        .map(|target| target.join(&names.folder_name));
    for resource in &request.extra_resources {
        validate_extra_resource(resource)?;
    }
    let assets_xml_path = mod_dir.join(ASSETS_XML_RELATIVE_PATH);
    Ok(ExportPlan {
        editor: request.editor,
        icon_name: names.icon_name,
        default_mod_name: names.default_mod_name,
        mod_name: names.mod_name,
        folder_name: names.folder_name,
        mod_dir,
        exists,
        tag_type,
        assets_xml_path,
        icon_destination,
        mirror_icon_destination,
        model_cfg_destination,
        model_ifo_destination,
        language_dir,
        modinfo_path,
        install_path,
        duplicate_guids,
        collector_guids: collector,
    })
}

const ICON_RELATIVE_DIR: &str = "data/modgraphics/icons";

/// Staging directory guard: an incomplete export never leaves a partial mod
/// folder in `new_mods`.
struct StageGuard {
    path: PathBuf,
    armed: bool,
}

impl StageGuard {
    fn create(parent: &Path) -> Result<Self, ExportError> {
        fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
        for _ in 0..64 {
            let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!(
                ".modtool-export-stage-{}-{counter}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => {
                    return Ok(Self { path, armed: true });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(io_error(&path, error)),
            }
        }
        Err(ExportError::InvalidInput(
            "could not create a staging directory in new_mods".to_owned(),
        ))
    }
}

impl Drop for StageGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

struct SwapOutcome {
    replaced_existing: bool,
    leftover_paths: Vec<PathBuf>,
}

/// Move the finished staging folder into place.  An existing target folder is
/// moved aside first and deleted only after the new folder is in place; if the
/// swap fails, the old folder is restored.
fn swap_into_place(
    stage: &mut StageGuard,
    target: &Path,
    overwrite: bool,
) -> Result<SwapOutcome, ExportError> {
    let existing = match fs::symlink_metadata(target) {
        Ok(metadata) => Some(metadata),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(io_error(target, error)),
    };
    match existing {
        Some(metadata) => {
            if metadata.file_type().is_symlink() {
                return Err(ExportError::InvalidInput(format!(
                    "refusing to replace a symbolic link: {}",
                    target.display()
                )));
            }
            if !metadata.is_dir() {
                return Err(ExportError::InvalidInput(format!(
                    "mod path exists and is not a directory: {}",
                    target.display()
                )));
            }
            if !overwrite {
                return Err(ExportError::ModExists(target.to_path_buf()));
            }
            let stale = temp_sibling(target, "old");
            fs::rename(target, &stale).map_err(|error| io_error(target, error))?;
            match fs::rename(&stage.path, target) {
                Ok(()) => {
                    stage.armed = false;
                    let mut leftover_paths = Vec::new();
                    if fs::remove_dir_all(&stale).is_err() {
                        leftover_paths.push(stale);
                    }
                    Ok(SwapOutcome {
                        replaced_existing: true,
                        leftover_paths,
                    })
                }
                Err(error) => {
                    let _ = fs::rename(&stale, target);
                    Err(io_error(target, error))
                }
            }
        }
        None => {
            fs::rename(&stage.path, target).map_err(|error| io_error(target, error))?;
            stage.armed = false;
            Ok(SwapOutcome {
                replaced_existing: false,
                leftover_paths: Vec::new(),
            })
        }
    }
}

/// `modtool.tag` content: `res/modtool.tag` (normally `[ModTool]\n`) plus the
/// content-type line.  When the resource is missing, `[ModTool]` is written as
/// the first line so the tag is still valid (fixed: the original's failed
/// `FileCopy` left only the type on line 1).  Line endings match the resource
/// when it uses CRLF.
fn build_tag_contents(layout: &ExportLayout, tag_type: &str) -> Result<Vec<u8>, ExportError> {
    ModMetadata::new(tag_type).validate()?;
    let resource = layout.res_dir().join(MODTOOL_TAG_FILE);
    let mut bytes = match fs::read(&resource) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => b"[ModTool]\n".to_vec(),
        Err(error) => return Err(io_error(&resource, error)),
    };
    let newline = if bytes.windows(2).any(|window| window == b"\r\n") {
        b"\r\n".as_slice()
    } else {
        b"\n".as_slice()
    };
    if !bytes.is_empty() && !bytes.ends_with(b"\n") && !bytes.ends_with(b"\r") {
        bytes.extend_from_slice(newline);
    }
    bytes.extend_from_slice(tag_type.as_bytes());
    bytes.extend_from_slice(newline);
    Ok(bytes)
}

fn list_mod_files(root: &Path) -> Result<Vec<String>, ExportError> {
    let mut stack = vec![root.to_path_buf()];
    let mut files = Vec::new();
    while let Some(dir) = stack.pop() {
        let entries = fs::read_dir(&dir).map_err(|error| io_error(&dir, error))?;
        let mut entries: Vec<_> = entries
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| io_error(&dir, error))?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let file_type = entry
                .file_type()
                .map_err(|error| io_error(&entry.path(), error))?;
            if file_type.is_dir() {
                stack.push(entry.path());
            } else if file_type.is_file()
                && let Ok(relative) = entry.path().strip_prefix(root)
            {
                files.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    files.sort();
    Ok(files)
}

/// `CREATEMOD($PARENT, $SAVENAME, $MODEL)` (53064–53283) plus the post-save
/// pipeline of the six editors, with the GUI dialogs hoisted into
/// [`ExportRequest`]:
///
/// 1. Preflight ([`plan_export`]) and overwrite check (`OverwritePolicy`).
/// 2. Render the outputs and the `ModTool` block ([`render_export_outputs`]).
/// 3. Stage the mod folder: `assets.xml`, icon (and preview mirror), model
///    (`FIXMODEL`), `modtool.tag`, eleven `texts_*.xml`, `modinfo.Json`
///    (`MAKEJSON`, Public or explicitly requested) and any
///    [`ExtraResource`] files/directories.
/// 4. Validate the final `assets.xml` with `modtool-mods` and swap the staged
///    folder into `new_mods/<sorter><mod_name>` atomically.
/// 5. Mirror the icon into the app preview cache and optionally install the
///    folder with `ModStore` (`AUTOINSTALL`/`MODBACKUP`).
///
/// Nothing is written when the preflight or render fails; an existing mod
/// folder is kept until the new one is fully staged.  Install failures do not
/// discard the successfully written mod folder: they are reported in
/// [`ExportResult::install_error`] and `warnings`.
pub fn build_mod(request: &ExportRequest) -> Result<ExportResult, ExportError> {
    let mut plan = plan_export(request)?;
    if plan.exists && request.overwrite != OverwritePolicy::Replace {
        return Err(ExportError::ModExists(plan.mod_dir.clone()));
    }
    let rendered = render_export_outputs(request)?;
    plan.duplicate_guids = rendered.duplicate_guids.clone();
    plan.collector_guids = rendered.collector.clone();
    let mut warnings = rendered.warnings.clone();

    let mut stage = StageGuard::create(&request.layout.new_mods_dir)?;

    // 1. assets.xml
    write_atomic(
        &stage.path.join(ASSETS_XML_RELATIVE_PATH),
        rendered.assets_xml.as_bytes(),
    )?;

    // 2. icon (read before the swap, so an icon inside the replaced folder is safe)
    let mut icon_report: Option<IconReport> = None;
    let mut icon_bytes: Option<Vec<u8>> = None;
    if let (Some(source), Some(final_destination)) = (&request.icon_source, &plan.icon_destination)
    {
        let relative = final_destination
            .strip_prefix(&plan.mod_dir)
            .map_err(|_| {
                ExportError::InvalidInput(format!(
                    "icon destination {} is outside the mod folder",
                    final_destination.display()
                ))
            })?
            .to_path_buf();
        let mut report = IconReport {
            source: Some(source.clone()),
            destination: Some(final_destination.clone()),
            mirror_destination: plan.mirror_icon_destination.clone(),
            copied: false,
            mirrored: false,
            bytes: 0,
        };
        match fs::read(source) {
            Ok(bytes) => {
                write_atomic(&stage.path.join(&relative), &bytes)?;
                report.bytes = bytes.len() as u64;
                report.copied = true;
                icon_bytes = Some(bytes);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                warnings.push(format!(
                    "icon source is missing: {}; icon not copied",
                    source.display()
                ));
            }
            Err(error) => return Err(io_error(source, error)),
        }
        icon_report = Some(report);
    }

    // 3. model (FIXMODEL)
    let mut model_report = match &request.model {
        Some(model) => {
            let report = fix_model(&request.layout, &stage.path, model, request.editor)?;
            warnings.extend(report.warnings.iter().cloned());
            Some(report)
        }
        None => None,
    };

    // 4. modtool.tag
    let tag_bytes = build_tag_contents(&request.layout, &plan.tag_type)?;
    write_atomic(&stage.path.join(MODTOOL_TAG_FILE), &tag_bytes)?;
    let tag_contents = String::from_utf8_lossy(&tag_bytes).into_owned();

    // 5. SAVELANGUAGES
    let chain_guid_final = rendered
        .chain
        .as_ref()
        .map(|chain| chain.chain_guid.as_str());
    let languages_request = resolve_languages(request, chain_guid_final);
    let mut dictionary = languages_request.dictionary.clone();
    let skin_entries = if languages_request.skin_guids.is_empty() {
        Vec::new()
    } else {
        vehicle_skin_language_entries(&request.layout, &languages_request.skin_guids, &dictionary)?
    };
    let mut extra_entries: Vec<(&str, &str)> = languages_request
        .extra_entries
        .iter()
        .map(|(guid, text)| (guid.as_str(), text.as_str()))
        .collect();
    extra_entries.extend(
        skin_entries
            .iter()
            .map(|(guid, text)| (guid.as_str(), text.as_str())),
    );
    let language_input = SaveLanguageInput {
        desc: &languages_request.desc,
        object_name: &languages_request.object_name,
        chain_guid: &languages_request.chain_guid,
        output_guid: &languages_request.output_guid,
        guid: &languages_request.guid,
        desc_guid: &languages_request.desc_guid,
        extra_entries: &extra_entries,
    };
    let mut languages_report = dictionary
        .save_languages_in_dir(&stage.path.join(translation::MOD_GUI_DIR), &language_input)?;

    // 6. MAKEJSON (SAVEPUBLIC always calls it; other editors only on request)
    let modinfo_request = request
        .modinfo
        .clone()
        .or_else(|| (request.editor == LegacyEditor::Public).then(ModInfoRequest::default));
    let mut modinfo_report = if let Some(info_request) = modinfo_request {
        let mut info_dictionary = info_request
            .dictionary
            .clone()
            .unwrap_or_else(|| dictionary.clone());
        if info_request.dictionary.is_some() {
            info_dictionary.obj_to_lang_dict(
                &languages_request.desc,
                &languages_request.object_name,
                chain_guid_final.unwrap_or(""),
                &languages_request.guid,
                &languages_request.desc_guid,
            );
        }
        for (guid, text) in &info_request.extra_texts {
            info_dictionary.add_text(guid, text);
        }
        let mod_name = info_request
            .mod_name
            .clone()
            .unwrap_or_else(|| plan.mod_name.clone());
        let author = info_request
            .author
            .clone()
            .unwrap_or_else(|| request.layout.author.clone());
        let version = info_request
            .version
            .clone()
            .unwrap_or_else(|| MODINFO_VERSION.to_owned());
        let file_name = info_request
            .file_name
            .clone()
            .unwrap_or_else(|| MODINFO_FILE_NAME.to_owned());
        let info = build_modinfo(
            &rendered.assets_xml,
            &mod_name,
            &author,
            &info_dictionary,
            &version,
        )?;
        Some(write_modinfo_file(&stage.path, &info, &file_name)?)
    } else {
        None
    };

    // 7. Extra resources (SAVESKINS and other editor-specific files) are
    //    copied last so they participate in the atomic swap and install.
    let mut extra_resource_files: Vec<String> = Vec::new();
    for resource in &request.extra_resources {
        extra_resource_files.extend(copy_extra_resource(&stage.path, resource, &mut warnings)?);
    }
    extra_resource_files.sort();
    extra_resource_files.dedup();

    // 8. Record files, then swap the staged folder into place.
    let files = list_mod_files(&stage.path)?;
    let stage_path = stage.path.clone();
    let swap = swap_into_place(
        &mut stage,
        &plan.mod_dir,
        request.overwrite == OverwritePolicy::Replace,
    )?;

    // 9. Remap report paths from the staging folder to the final folder.
    if let Some(report) = model_report.as_mut() {
        report.cfg_destination = report
            .cfg_destination
            .as_deref()
            .map(|path| remap_path(path, &stage_path, &plan.mod_dir));
        report.ifo_destination = report
            .ifo_destination
            .as_deref()
            .map(|path| remap_path(path, &stage_path, &plan.mod_dir));
    }
    for file in &mut languages_report.files {
        *file = remap_path(file, &stage_path, &plan.mod_dir);
    }
    if let Some(report) = modinfo_report.as_mut() {
        report.path = remap_path(&report.path, &stage_path, &plan.mod_dir);
    }
    if let Some(report) = icon_report.as_mut()
        && let Some(destination) = &report.destination
    {
        report.destination = Some(remap_path(destination, &stage_path, &plan.mod_dir));
    }

    // 10. Mirror the icon into the app preview cache (original: before the
    //    model fix; after a successful swap is safer and has the same result).
    if let (Some(report), Some(bytes), Some(mirror)) = (
        icon_report.as_mut(),
        icon_bytes.as_deref(),
        plan.mirror_icon_destination.as_deref(),
    ) {
        match write_atomic(mirror, bytes) {
            Ok(()) => report.mirrored = true,
            Err(error) => warnings.push(format!(
                "could not mirror icon to {}: {error}",
                mirror.display()
            )),
        }
    }

    // 11. AUTOINSTALL.
    let mut install = None;
    let mut install_error = None;
    if let Some(target) = &request.install.target {
        let store = ModStore::new(target);
        let collision = if request.install.backup_existing {
            CollisionPolicy::Backup
        } else {
            CollisionPolicy::Replace
        };
        let mut install_request = InstallRequest::new(&plan.mod_dir)
            .with_name(&plan.folder_name)
            .with_collision(collision);
        if request.install.dry_run {
            install_request = install_request.dry_run();
        }
        match store.install(&install_request) {
            Ok(outcome) => install = Some(outcome),
            Err(error) => {
                let message = format!("MOD NOT installed: {error}");
                warnings.push(message.clone());
                install_error = Some(message);
            }
        }
    }

    let duplicate_guids = rendered.duplicate_guids.clone();
    let mod_name = plan.mod_name.clone();
    let folder_name = plan.folder_name.clone();
    let mod_dir = plan.mod_dir.clone();
    Ok(ExportResult {
        plan,
        mod_name,
        folder_name,
        mod_dir,
        rendered,
        files,
        extra_resources: extra_resource_files,
        tag_contents,
        icon: icon_report,
        model: model_report,
        languages: languages_report,
        modinfo: modinfo_report,
        install,
        install_error,
        replaced_existing: swap.replaced_existing,
        leftover_paths: swap.leftover_paths,
        warnings,
        duplicate_guids,
        created: true,
    })
}
