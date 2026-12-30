//! Quick-save / ModTool persistence helpers (Wave 5D).
//!
//! Source: `_research/autoit/AssetEditor.decoded.au3` (5.5; unchanged in
//! 5.55). Line ranges below refer to that file. This module ports the
//! data/workflow parts of the editor round-trip state — not a window:
//!
//! * **`<ModTool>` block** (`SAVEMODTOOLDATA` 48733–48851, `LOADMODTOOLDATA`
//!   48852–49039): persistent editor state stored as the `<ModTool>` child of
//!   the first `<ModOp>/<Asset>` in an exported `assets.xml`
//!   (`$G_MODTOOL_TAGROOT = "//ModOp[1]/Asset"`, 38472). Writing/rendering
//!   reuses `modtool_features::export::{ModToolData, modtool_xml,
//!   write_modtool_data}`; this module adds the missing **loader**
//!   ([`parse_modtool_data`], [`load_modtool_data`]), validated file writes
//!   ([`apply_modtool_data_to_xml`], [`write_modtool_data_file`]) and the
//!   combined restore helper ([`restore_editor_state`]).
//! * **Quick files** (`DEFSAVE` 72056–72072, `DEFLOAD` 72073–72089,
//!   `_WINCONTROLS_COMMON` 75076–75099, `_WINCONTROLS_SAVE` 75100–75134,
//!   `_WINCONTROLS_LOAD` 75135–75200, `LISTVIEWTOFILE` 48305–48318,
//!   `LISTVIEWFROMFILE` 48329–48338): transient per-editor UI state in
//!   `Temp\<editor>.quick` (`products.quick`, `farms.quick`,
//!   `factories.quick`, `items.quick`, `vehicles.quick`, `public.quick`) plus
//!   `*_SysListView32_<n>.quick` sidecars. `LOADMODTOOLDATA` ends with
//!   `DEFLOAD()` (49038), so importing an assets XML applies the `<ModTool>`
//!   block and then consumes the editor's quick file.
//! * **Startup cleanup** (`CLEANUP` 43318–43322, `_FILEDELETE` 65750–65811):
//!   [`cleanup_editor_files`] removes generated `EditorFiles\**_MOD].xml`
//!   wrappers (recursively, like `_FILEDELETE`'s folder loop), direct
//!   `Temp\*.quick` files and — only for an empty filter — direct
//!   `Temp\*.cache` files, and reports the counts in [`CleanupReport`].
//! * **Language files** (`ADDTHISTEXT` 53360–53364, `SAVELANGUAGES`
//!   53899–53907, `SAVELANGUAGE` 53908–53958, `OBJTOLANGDICT` 53875–53884):
//!   per-language `data/config/gui/texts_<lang>.xml` ModOps written from
//!   pending new/changed name/description texts ([`pending_text_entries`],
//!   [`save_languages`], [`load_languages`]). The renderer reuses
//!   `crate::packaging::texts_modops_xml` / [`TextEntry`]; `OBJTOLANGDICT`
//!   and `SAVETEXTTOLANGUAGEFILES` remain in
//!   `modtool_features::translation::GameTextDictionary::obj_to_lang_dict` /
//!   `translation::save_text_to_language_files`.
//!
//! There are no `MODTOOL_*` files in the 5.5 source: persistent state lives in
//! the `<ModTool>` block of `assets.xml`, transient state in `Temp\*.quick`,
//! and mod folder names use `SORTER()` (`_` while `$G_MODTOOL_FIRST` is
//! non-zero, 67472–67476; [`sorted_mod_folder_name`]).
//!
//! | AutoIt function / global | Lines | Rust entry point |
//! |---|---|---|
//! | `SAVEMODTOOLDATA` | 48733–48851 | [`apply_modtool_data_to_xml`], [`write_modtool_data_file`], [`ModToolData`], `modtool_features::export::modtool_xml` |
//! | `LOADMODTOOLDATA` | 48852–49039 | [`parse_modtool_data`], [`load_modtool_data`], [`ModToolBlock`], [`restore_editor_state`] |
//! | `LOADMODTOOLDATA` trailing `DEFLOAD()` | 49038 | [`restore_editor_state`] (uses [`consume_quick`]) |
//! | `GETCLASSNAME` / `_WINCONTROLS_COMMON` | 75076–75099, 75201–75205 | [`QuickControl`] (`class_name` + 1-based `instance`), [`capture_quick_controls`] |
//! | `_WINCONTROLS_SAVE` | 75100–75134 | [`save_quick`], [`capture_quick_state`], [`save_form_quick`], [`QuickControl::to_line`], [`QuickListView::render`] |
//! | `_WINCONTROLS_LOAD` | 75135–75200 | [`load_quick`], [`consume_quick`], [`apply_quick_state`], [`load_form_quick`], [`ApplyQuickReport`] |
//! | `LISTVIEWTOFILE` / `LISTVIEWFROMFILE` | 48305–48318, 48329–48338 | [`QuickListView::render`] / [`QuickListView::parse`]; live form adapter uses `NativeForm::listview_cells` / `listview_clear` + `listview_add_row` |
//! | `DEFSAVE` | 72056–72072 | [`save_quick`], [`save_form_quick`], [`QuickSaveKind`], [`quick_save_path`] |
//! | `DEFLOAD` | 72073–72089 | [`load_quick`], [`consume_quick`], [`load_form_quick`], [`QuickSaveKind`] |
//! | `CHECKDEFBUTTONS` (`BTRELOAD` clears `*.quick`) | 72185–72266 (72197–72201) | [`clear_quick_files`] |
//! | `CLEANUP` / `_FILEDELETE` (`*_MOD].xml`, `*.quick`, `*.cache` for empty filter) | 43318–43322, 65750–65811 | [`cleanup_editor_files`], [`CleanupReport`] |
//! | `DEFSAVE` callers (`DEFCANCEL`, editor switches, `CHECKGLOBALSWITCH`) | 52050–52066, 71757–71760, 72185–72263, 72416–72420, 73495–73499, 73848–73851, 74295–74298 | call [`save_quick`] before switching/closing; call [`consume_quick`] on load |
//! | `_ISCHECKED` / `$GUI_CHECKED` / `$GUI_UNCHECKED` | 44892–44902, 15616–15618 | [`GUI_CHECKED`], [`GUI_UNCHECKED`], [`quick_check_state`] |
//! | `ADDTHISTEXT` | 53360–53364 | [`pending_text_entries`], [`apply_add_this_text`] |
//! | `SAVELANGUAGES` / `SAVELANGUAGE` | 53899–53958 | [`save_languages`], [`SaveLanguagesReport`] |
//! | `OBJTOLANGDICT` / `SAVETEXTTOLANGUAGEFILES` | 53875–53898 | `translation::GameTextDictionary::obj_to_lang_dict`, `translation::save_text_to_language_files` (reused, not duplicated) |
//! | language round-trip read | — | [`load_language_file`], [`load_languages`], [`LoadedLanguages`] |
//! | `SORTER` | 67472–67476 | [`sorted_mod_folder_name`] + `modtool_features::export::sorter_prefix` |
//! | `$G_MODTOOL_TAGROOT`, `$G_VERSION`, `$G_MODTOOL_FIRST`, `$G_MOD_AUTHOR`, `$G_ASSETXML`, `$G_LANGUAGE_TEXTFILES` | 38452, 38472, 38564, 38954, 38960–38961 | [`ModToolBlock`], [`DEFAULT_LOADED_VERSION`], [`sorted_mod_folder_name`], `modtool_features::export::ExportLayout`, [`mod_texts_dir`] |
//!
//! # What the original saves
//!
//! * **Persistent (`<ModTool>` in `assets.xml`)**: always `ModToolVersion`
//!   (when non-empty), `ModToolMenu` (when non-empty), `ModToolTrigger`
//!   (`GETTRIGGERS()` + eight target fields), `ModToolRegions` (when
//!   non-empty), `ModToolAuthor`; then per editor: Product `ModToolProductList`
//!   (`guid;position;…`), Factory `ModToolTiers` (14 tier controls, empty →
//!   `0`), `ModToolProductionChain` (chain or object GUID),
//!   `ModToolEffectList`; Farm/Public `ModToolEffectList`; Item
//!   `ModToolItemHarbourActivity`, `ModToolItemOrigin` (`guid;weight;…`),
//!   `ModToolItemCraftable` (`treasure;arctic`); Vehicle no mode-specific
//!   fields.
//! * **Transient (`Temp\<editor>.quick`)** by `DEFSAVE`: first line =
//!   `$CURRENTICON` with `/` → `\`, then one line per control in window class
//!   order: `CLASS_INSTANCE|ControlGetText|state|tooltip`; each
//!   `SysListView32` instance also gets
//!   `<stem>_SysListView32_<instance>.quick` (`LISTVIEWTOFILE`: row count +
//!   rows joined with `|`). `state` is `_ISCHECKED()` (`1` / `2` / `4` =
//!   `$GUI_UNCHECKED`) for buttons, the selected index for `ComboBox`, and
//!   otherwise the unchecked constant. `LOADMODTOOLDATA` calls `DEFLOAD()`
//!   after applying the block; `DEFLOAD` restores the values and deletes the
//!   quick files (one-shot).
//! * **Language texts**: `ADDTHISTEXT` stores the object name under `$GUID`
//!   and the description under `$GUID_D`; `SAVELANGUAGES` writes all eleven
//!   `data/config/gui/texts_<lang>.xml` files (`$G_LANGUAGE_TEXTFILES`,
//!   38954) as one `Type="add" Path="/TextExport/Texts"` ModOp with `<Text>`
//!   entries for GUIDs in the mod range (`>= $G_BASEGUIDLOWEST =
//!   1400000000`), description only when non-empty, plus vehicle skin rows in
//!   the Vehicle editor (`vehicle_skin_language_entries`).
//!
//! # How editors should call it
//!
//! ```no_run
//! use std::path::Path;
//! use modtool_features::translation::Language;
//! use modtool_gui::packaging::TextEntry;
//! use modtool_gui::quicksave::{
//!     QuickControl, QuickListView, QuickSaveKind, QuickSaveRequest, QuickSaveWorkspace,
//!     pending_text_entries, save_languages, save_quick, restore_editor_state,
//! };
//! # fn demo(app_dir: &Path, assets_xml: &Path, mod_gui_dir: &Path) {
//! let workspace = QuickSaveWorkspace::new(app_dir);
//! // $DEFCANCEL / editor switch / CHECKGLOBALSWITCH (72056–72072):
//! let request = QuickSaveRequest {
//!     kind: QuickSaveKind::Product,
//!     current_icon: "C:/ModTool/res/icon_product.png".to_owned(),
//!     controls: vec![QuickControl::new("Edit", 1, "My Product", "4", "")],
//!     list_views: vec![QuickListView { instance: 1, rows: vec![vec!["row".into()]] }],
//! };
//! let _ = save_quick(&workspace, &request);
//! // Live NativeForm editors: capture/save and consume/apply in one call each.
//! # fn form_demo(form: &modtool_gui::native::NativeForm) {
//! use modtool_gui::quicksave::{QuickSave, apply_quick_state, capture_quick_state, load_form_quick, save_form_quick};
//! # let workspace = QuickSaveWorkspace::new("C:/ModTool");
//! let _ = capture_quick_state(form, QuickSaveKind::Product, "icon_product.png");
//! let _ = save_form_quick(form, &workspace, QuickSaveKind::Product, "icon_product.png");
//! let _ = load_form_quick(form, &workspace, QuickSaveKind::Product);
//! # let save = QuickSave { kind: QuickSaveKind::Product, path: Default::default(), current_icon: String::new(), controls: Vec::new(), list_views: Vec::new() };
//! let _ = apply_quick_state(form, &save);
//! # }
//! // SAVELANGUAGES after ADDTHISTEXT (53360–53364, 53899–53958):
//! let texts = pending_text_entries("1400000001", "My Product", "1400000002", "Description");
//! let _ = save_languages(mod_gui_dir, &texts, Some(&[Language::English, Language::German]));
//! // Loading an exported assets.xml (LOADMODTOOLDATA + DEFLOAD, 48852–49039):
//! let restored = restore_editor_state(&workspace, QuickSaveKind::Product, assets_xml);
//! # let _ = restored;
//! # }
//! ```
//!
//! # Deliberate deviations / fixed legacy defects
//!
//! 1. **Explicit snapshots plus a live-form adapter.** `_WINCONTROLS_SAVE`
//!    enumerated live child windows and read their text/state/tooltip. The
//!    core API keeps [`QuickSaveRequest`] with explicit [`QuickControl`] /
//!    [`QuickListView`] snapshots; [`capture_quick_controls`] /
//!    [`capture_quick_state`] / [`apply_quick_state`] bridge a live
//!    [`NativeForm`] (active `ControlSpec`s in creation order, canonical
//!    Win32 class names, all classes incl. hidden controls, 1-based instance
//!    per class) and [`save_form_quick`] / [`load_form_quick`] wrap the
//!    `DEFSAVE`/`DEFLOAD` file path. The file format (first icon line,
//!    `CLASS_INSTANCE|text|state|tip`, CRLF line endings, ListView sidecars)
//!    is preserved 1:1 and remains readable by the legacy format specification.
//! 2. **Stale sidecar cleanup fixed.** `_WINCONTROLS_SAVE` (75104) called
//!    `FileDelete($APPTEMP & $FILENAME & "*.quick")` where `$FILENAME`
//!    already contained `$APPTEMP` and the file name, so the old sidecars
//!    were never removed. [`save_quick`] removes stale
//!    `<stem>_*quick` sidecars of the same editor after writing the new
//!    files (and reports them in [`QuickSaveReport::removed_files`]).
//! 3. **Malformed quick files are errors.** A line without exactly four
//!    `|`-separated fields, a bad `CLASS_INSTANCE` key, an empty file, or a
//!    missing/truncated ListView sidecar returns `Err` with the file/line
//!    instead of aborting silently or loading an empty list
//!    (`_WINCONTROLS_LOAD` 75151–75154; `LISTVIEWFROMFILE` 48332–48337).
//!    [`save_quick`] rejects `|`, CR/LF inside fields, duplicate control keys,
//!    zero instances and orphan ListView entries, which used to corrupt the
//!    line format.
//! 4. **`LISTVIEWFROMFILE` `"].xml"` removal dropped.** 48335 stripped
//!    `"].xml"` from every loaded row; the port round-trips rows verbatim.
//! 5. **One-shot consumption.** `_WINCONTROLS_LOAD` deletes the main file
//!    and every sidecar after loading (75185–75197). [`consume_quick`]
//!    reproduces that only after a successful parse; on any error the files
//!    stay in place. [`load_quick`] is read-only for callers that want to
//!    inspect the state first.
//! 6. **`clear_quick_files`** (`BTRELOAD` 72197–72201 `FileDelete($APPTEMP &
//!    "*.quick")`) removes direct regular `*.quick` files only, refuses a
//!    symlink/reparse `Temp` directory, and leaves other files/subdirectories
//!    untouched.
//! 7. **Mode-agnostic `<ModTool>` reader.** `LOADMODTOOLDATA` branches on
//!    `$APPMODE` and only reads that editor's tags. [`parse_modtool_data`]
//!    reads every known `<ModTool>` child in one pass and records what was
//!    present; the writer still emits only the editor's tags via
//!    `modtool_features::export::modtool_xml`. List values (product list,
//!    effect list, origins, harbour activity, tiers) are returned exactly as
//!    stored; the source's `_GUICTRLLISTVIEW_FINDTEXT` duplicate filter is a
//!    presentation detail for the editor.
//! 8. **Malformed block values are errors.** Unknown `ModToolMenu` actions,
//!    a token count that is not a multiple of the menu width (3 for the old
//!    format, 4 otherwise), odd `ModToolProductList`/`ModToolItemOrigin`
//!    fields, and an invalid `ModToolTrigger` return `Err` instead of keeping
//!    a stale `$FLAG`, reading past the array, or leaving stale UI state.
//!    `ModToolTrigger` parsing reuses
//!    `modtool_features::triggers::parse_modtool_trigger_string`.
//! 9. **Version handling.** Missing `ModToolVersion` defaults to
//!    [`DEFAULT_LOADED_VERSION`] (`01.01.2020`, 48869); `DD.MM.YYYY` becomes
//!    [`ModToolVersionDate`] (48873–48880). The old-version warning
//!    (`< 2022/06/12` and mod-range asset GUID, 48886–48890) selects the
//!    3-field menu format; item origins use the weight-less format when the
//!    version is `< 2022/09/08` (48980). Unparseable versions make both date
//!    comparisons false, like a failing `_DATEDIFF`.
//! 10. **Validated `<ModTool>` writes.** [`apply_modtool_data_to_xml`] /
//!     [`write_modtool_data_file`] validate the result with
//!     `crate::packaging::validate_export_modops` before returning/writing,
//!     replace the file atomically, refuse symlink/reparse targets, and
//!     return `Err` instead of `SHOWINFOMSG("ERROR", "SaveModToolData: " &
//!     $OUTFILE)`. UTF-8 input is used as-is; a declared legacy encoding
//!     (ISO-8859-1 / Windows-1252) is decoded through the tolerant DOM and
//!     written back as UTF-8 with a normalized declaration, like the export
//!     pipeline (`export::write_modtool_data`). Undecodable bytes are an
//!     error.
//! 11. **Loader abort path.** A missing `//Values/Standard/GUID` returns
//!     `Err` (source 48857–48861 showed an empty info box and returned);
//!     [`restore_editor_state`] then does not consume the quick file, like
//!     the source skipping `DEFLOAD()` on that early return.
//! 12. **Legacy language ModOp vs. `validate_export_modops`.** `SAVELANGUAGE`
//!     writes `<ModOp Type="add" Path="/TextExport/Texts">` without a `GUID`
//!     attribute (53914). `crate::packaging::validate_export_modops` is
//!     called for every generated language file, but its asset-oriented
//!     validator reports `MissingGuid` for that exact legacy text operation.
//!     [`save_languages`] accepts only that documented shape (all `ModOp`s are
//!     `add` + `/TextExport/Texts` with valid `<Text>` children) and records
//!     the finding in [`SaveLanguagesReport::notes`]; any other validation
//!     error fails the save.
//! 13. **Language selection & atomic writes.** `SAVELANGUAGES` always wrote
//!     all eleven files; [`save_languages`] writes all eleven by default
//!     (`languages: None`) or a validated subset without duplicates; an empty
//!     subset writes nothing. Every file is validated and replaced atomically;
//!     a reparse/symlink `gui_dir` or target file is refused. Empty input
//!     still writes the legacy empty `TextExport/Texts` ModOp like 53913–53955
//!     (unlike `packaging::package_mod`, which skips empty text sets).
//! 14. **`ADDTHISTEXT`** (53360–53364) reads `$INAME`/`$IDESC`; the port takes
//!     explicit strings ([`apply_add_this_text`], [`pending_text_entries`])
//!     and delegates the dictionary update to
//!     `GameTextDictionary::add_this_text`.
//! 15. **UI-only side effects stay with the editor.** `HISTADDTHIS()`
//!     (48735), `$G_ACTIVEITEMTAB` (72066/72083), `UPDATEICON` (75146),
//!     `UPDATEHISTORYBUTTONS` / `UPDATEGUIDLABEL` (75198–75199) and the
//!     info boxes are not data and are left to the editor; `sorter_prefix`
//!     is re-exported through [`sorted_mod_folder_name`].
//! 16. **`NativeForm` adapter ordering/classes.** `_WINCONTROLS_COMMON`
//!     discovered classes through Win32 control enumeration and numbered
//!     instances per class; the adapter enumerates the form's active
//!     `ControlSpec`s in creation order (class order = first appearance,
//!     instances 1..N within each class) and includes hidden controls like
//!     the source. Canonical Win32 class names are used (`Static`, `Button`,
//!     `Edit`, `ComboBox`, `ComboBoxEx32`, `SysListView32`,
//!     `SysTabControl32`, `msctls_updown32`, ...); controls identified by
//!     unique inventory instance address anonymous/duplicate `$VAR` controls.
//!     Capture covers every active control class; apply restores `Button`
//!     (incl. Checkbox/Radio/Group/text), `Edit`/`Static`, `ComboBox`,
//!     `ComboBoxEx32` (extension: legacy saved state `4` and ignored it on
//!     load; the port stores/restores its selected index) and `SysListView32`.
//!     Other classes are skipped and reported (`skipped_unsupported`), like
//!     the legacy switch's no-op. Button states `1`/`2`/`4` map to
//!     checked/indeterminate/unchecked; invalid states skip the control
//!     (`skipped_invalid`); combo selections are bounds-checked and clear the
//!     selection for `-1`/out-of-range changed items. ListView sidecars store
//!     rows only (`LISTVIEWTOFILE`): apply clears items and refills rows using
//!     the target's existing columns (initializing from the target spec if a
//!     ListView has no header columns); checkbox style is preserved but check
//!     states, column widths and selection are not in the legacy format
//!     (`LISTVIEWFROMFILE` does not restore selection, so it is cleared after
//!     reset). `$TIP` is captured from native tooltips but not restored
//!     (`_WINCONTROLS_LOAD` reads and ignores it). Saved controls missing on
//!     the target form are skipped and reported (`skipped_unknown`); controls
//!     on the form that are absent from the save stay untouched.
//! 17. **`CLEANUP` / `_FILEDELETE` semantics.** [`cleanup_editor_files`]
//!     matches `*_MOD].xml` case-insensitively in `EditorFiles` and every
//!     subdirectory (the `_FILEDELETE` buffer loop recurses through all
//!     folders), deletes direct regular `Temp\*.quick` files
//!     unconditionally and direct `Temp\*.cache` files only when the filter is
//!     empty. A non-empty `$FILTER` is AutoIt's
//!     `StringInStr($SCP & $SCF, $FILTER)` with the default
//!     case-insensitive mode: a case-insensitive substring test against the
//!     full path (`<app_dir>\EditorFiles\...\name`), not a wildcard. The port
//!     skips link/reparse points instead of following them (the source's
//!     `FileGetAttrib` recursion followed junctions), refuses an `app_dir`
//!     inside the read-only shipped `ModTool_5.5/` tree, and reports failed
//!     deletions in [`CleanupReport::warnings`] instead of ignoring them.
//!     `CLEANUP` discarded `_FILEDELETE`'s return value; the port exposes the
//!     counts.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::export::{
    self, BASE_GUID_LOWEST, write_modtool_data as export_write_modtool_data,
};
use modtool_features::translation::{GameTextDictionary, Language};
use modtool_features::triggers::parse_modtool_trigger_string;
use modtool_mods::compiler::LegacyEditor;
use modtool_mods::{IssueCode, ModOpsDocument};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;

use crate::form::{ControlSpec, Kind};
use crate::native::NativeForm;
use crate::packaging::{self, TEXTS_RELATIVE_DIR, TextEntry};

pub use modtool_features::export::{FACTORY_TIER_FIELDS, ModToolData};
pub use modtool_features::triggers::{TriggerMode, TriggerState, TriggerTarget};

// ---------------------------------------------------------------------------
// Constants (AutoIt globals)
// ---------------------------------------------------------------------------

/// `$LOADEDVERSION` fallback when `ModToolVersion` is absent (48869).
pub const DEFAULT_LOADED_VERSION: &str = "01.01.2020";
/// Quick-save file extension (`$APPTEMP & "products.quick"`, 72059).
pub const QUICK_SAVE_EXTENSION: &str = "quick";
/// Wildcard of the generated wrappers removed by `CLEANUP` (43319).
pub const MOD_WRAPPER_PATTERN: &str = "*_MOD].xml";
/// Cache extension removed by `CLEANUP()` only for an empty filter (43321).
pub const CACHE_FILE_EXTENSION: &str = "cache";
/// Control class whose rows live in a sidecar file (75118–75121).
pub const LIST_VIEW_CLASS: &str = "SysListView32";
/// `$GUI_CHECKED` (15616): `_ISCHECKED()` result for a checked control.
pub const GUI_CHECKED: &str = "1";
/// `$GUI_UNCHECKED` (15618): state stored for every control that is not
/// checked (75114–75116).
pub const GUI_UNCHECKED: &str = "4";
/// Date before which a mod triggers the old-version warning (48886).
pub const OLD_VERSION_WARNING_CUTOFF: ModToolVersionDate = ModToolVersionDate::new(2022, 6, 12);
/// Date before which `ModToolItemOrigin` used the weight-less format (48980).
pub const ITEM_ORIGIN_WEIGHT_CUTOFF: ModToolVersionDate = ModToolVersionDate::new(2022, 9, 8);

// ---------------------------------------------------------------------------
// Generic helpers
// ---------------------------------------------------------------------------

fn is_link_or_reparse(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

fn ensure_regular_dir(path: &Path, what: &str) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if is_link_or_reparse(&metadata) {
                return Err(format!(
                    "refusing to use a link/reparse point as {what}: {}",
                    path.display()
                ));
            }
            if !metadata.is_dir() {
                return Err(format!("{what} is not a directory: {}", path.display()));
            }
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => fs::create_dir_all(path)
            .map_err(|error| format!("cannot create {what} {}: {error}", path.display())),
        Err(error) => Err(format!("cannot read {what} {}: {error}", path.display())),
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Ok(metadata) = fs::symlink_metadata(path) {
        if is_link_or_reparse(&metadata) {
            return Err(format!(
                "refusing to write through link/reparse point {}",
                path.display()
            ));
        }
        if !metadata.is_file() {
            return Err(format!(
                "{} exists and is not a regular file",
                path.display()
            ));
        }
    }
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_owned());
    let pid = std::process::id();
    let mut temp = path.with_file_name(format!(".{file_name}.tmp-{pid}"));
    let mut attempt = 0u32;
    while temp.exists() {
        attempt += 1;
        temp = path.with_file_name(format!(".{file_name}.tmp-{pid}-{attempt}"));
    }
    if let Err(error) = fs::write(&temp, bytes) {
        let _ = fs::remove_file(&temp);
        return Err(format!("cannot write {}: {error}", temp.display()));
    }
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(format!("cannot replace {}: {error}", path.display()));
    }
    Ok(())
}

/// Split text into lines, accepting LF and CRLF; a single trailing newline is
/// ignored.
fn normalized_lines(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    lines
}

/// Replace the `encoding="…"` value of an XML declaration with `utf-8`.
/// Used after decoding a legacy-encoded file through the tolerant DOM so the
/// decoded Unicode text is not decoded a second time as Latin-1.
fn normalize_declaration_encoding(xml: &str) -> String {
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
    let mut output = String::with_capacity(xml.len() + 4);
    output.push_str(&xml[..start + value_start]);
    output.push_str("utf-8");
    output.push_str(&xml[start + value_start + value_len..]);
    output
}

/// AutoIt `Int()`-style integer parsing (leading whitespace, optional sign,
/// leading ASCII digits; anything else is `0`).
fn autoit_int(value: &str) -> i64 {
    let trimmed = value.trim_start();
    let mut chars = trimmed.chars().peekable();
    let mut sign = 1i64;
    if let Some(&first) = chars.peek() {
        if first == '-' {
            sign = -1;
            chars.next();
        } else if first == '+' {
            chars.next();
        }
    }
    let digits: String = chars.take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return 0;
    }
    digits
        .parse::<i64>()
        .map(|value| value.saturating_mul(sign))
        .unwrap_or(if sign < 0 { i64::MIN } else { i64::MAX })
}

// ---------------------------------------------------------------------------
// SORTER / mod text location (67472–67476, $G_ASSETXML)
// ---------------------------------------------------------------------------

/// `SORTER()` applied to a mod name: `$SORTER & $MODNAME` (67472–67476;
/// `_` while `$G_MODTOOL_FIRST` is non-zero, empty otherwise).
pub fn sorted_mod_folder_name(modtool_first: bool, mod_name: &str) -> String {
    format!("{}{}", export::sorter_prefix(modtool_first), mod_name)
}

/// `<mod_root>/data/config/gui` (`$G_ASSETXML` sibling directory used by
/// `SAVELANGUAGE` / `SAVETEXTTOLANGUAGEFILES`).
pub fn mod_texts_dir(mod_root: &Path) -> PathBuf {
    mod_root.join(TEXTS_RELATIVE_DIR)
}

// ---------------------------------------------------------------------------
// Quick-save / quick-load (.quick files)
// ---------------------------------------------------------------------------

/// Editor families handled by `DEFSAVE` / `DEFLOAD` (72056–72089).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QuickSaveKind {
    /// `$APPMODE_PRODUCT` → `products.quick`.
    Product,
    /// `$APPMODE_FARM` → `farms.quick`.
    Farm,
    /// `$APPMODE_FACTORY` → `factories.quick`.
    Factory,
    /// `$APPMODE_ITEM` → `items.quick`.
    Item,
    /// `$APPMODE_VEHICLE` → `vehicles.quick`.
    Vehicle,
    /// `$APPMODE_PUBLIC` → `public.quick`.
    Public,
}

impl QuickSaveKind {
    /// All six editors in `DEFSAVE` switch order.
    pub const ALL: [QuickSaveKind; 6] = [
        QuickSaveKind::Product,
        QuickSaveKind::Farm,
        QuickSaveKind::Factory,
        QuickSaveKind::Item,
        QuickSaveKind::Vehicle,
        QuickSaveKind::Public,
    ];

    /// `$APPTEMP & "<file>"` basename for this editor (72059–72070).
    pub const fn file_name(self) -> &'static str {
        match self {
            QuickSaveKind::Product => "products.quick",
            QuickSaveKind::Farm => "farms.quick",
            QuickSaveKind::Factory => "factories.quick",
            QuickSaveKind::Item => "items.quick",
            QuickSaveKind::Vehicle => "vehicles.quick",
            QuickSaveKind::Public => "public.quick",
        }
    }

    /// File stem used for ListView sidecars (`products` for
    /// `products.quick`).
    pub const fn file_stem(self) -> &'static str {
        match self {
            QuickSaveKind::Product => "products",
            QuickSaveKind::Farm => "farms",
            QuickSaveKind::Factory => "factories",
            QuickSaveKind::Item => "items",
            QuickSaveKind::Vehicle => "vehicles",
            QuickSaveKind::Public => "public",
        }
    }

    /// The legacy editor family this quick file belongs to.
    pub const fn editor(self) -> LegacyEditor {
        match self {
            QuickSaveKind::Product => LegacyEditor::Product,
            QuickSaveKind::Farm => LegacyEditor::Farm,
            QuickSaveKind::Factory => LegacyEditor::Factory,
            QuickSaveKind::Item => LegacyEditor::Item,
            QuickSaveKind::Vehicle => LegacyEditor::Vehicle,
            QuickSaveKind::Public => LegacyEditor::Public,
        }
    }

    /// Quick-save family of a legacy editor.
    pub const fn from_editor(editor: LegacyEditor) -> Self {
        match editor {
            LegacyEditor::Product => QuickSaveKind::Product,
            LegacyEditor::Farm => QuickSaveKind::Farm,
            LegacyEditor::Factory => QuickSaveKind::Factory,
            LegacyEditor::Item => QuickSaveKind::Item,
            LegacyEditor::Vehicle => QuickSaveKind::Vehicle,
            LegacyEditor::Public => QuickSaveKind::Public,
        }
    }

    /// Match a quick file basename case-insensitively (`products.quick`, …).
    pub fn parse_file_name(name: &str) -> Option<Self> {
        let trimmed = name.trim();
        Self::ALL
            .into_iter()
            .find(|kind| kind.file_name().eq_ignore_ascii_case(trimmed))
    }
}

/// `@ScriptDir` layout used by the quick-save helpers (`$APPTEMP` is
/// `<app_dir>/Temp`).
///
/// Tests and callers pass a temporary/writable ModTool root; the shipped
/// `ModTool_5.5` tree is read-only and must never be used as `app_dir`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickSaveWorkspace {
    /// `@ScriptDir` (the ModTool root that contains `Temp`, `EditorFiles`,
    /// `res`, …).
    pub app_dir: PathBuf,
}

impl QuickSaveWorkspace {
    /// Workspace rooted at the ModTool directory (`@ScriptDir`).
    pub fn new(app_dir: impl Into<PathBuf>) -> Self {
        Self {
            app_dir: app_dir.into(),
        }
    }

    /// `@ScriptDir`.
    pub fn app_dir(&self) -> &Path {
        &self.app_dir
    }

    /// `$APPTEMP` = `<app_dir>/Temp`.
    pub fn temp_dir(&self) -> PathBuf {
        self.app_dir.join("Temp")
    }

    /// `$APPTEMP & "<editor>.quick"` (72059–72070).
    pub fn quick_path(&self, kind: QuickSaveKind) -> PathBuf {
        self.temp_dir().join(kind.file_name())
    }

    /// ListView sidecar for `kind` / `instance`
    /// (`<stem>_SysListView32_<instance>.quick`, 75119).
    pub fn list_view_path(&self, kind: QuickSaveKind, instance: u32) -> PathBuf {
        self.temp_dir()
            .join(list_view_file_name(kind.file_stem(), instance))
    }
}

/// `quick_save_path(app_dir, kind)` = `<app_dir>/Temp/<kind>.quick`.
pub fn quick_save_path(app_dir: &Path, kind: QuickSaveKind) -> PathBuf {
    QuickSaveWorkspace::new(app_dir).quick_path(kind)
}

/// Sidecar basename for a ListView instance (`<stem>_SysListView32_N.quick`).
pub fn list_view_file_name(stem: &str, instance: u32) -> String {
    format!("{stem}_{LIST_VIEW_CLASS}_{instance}.{QUICK_SAVE_EXTENSION}")
}

/// Sidecar path derived from the main quick file
/// (`StringReplace($FILENAME, ".quick", "_" & $CTYPE & "_" & $IINSTANCE &
/// ".quick")`, 75119/75184).
pub fn quick_listview_path(quick_path: &Path, instance: u32) -> PathBuf {
    let stem = quick_path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    quick_path.with_file_name(format!(
        "{stem}_{LIST_VIEW_CLASS}_{instance}.{QUICK_SAVE_EXTENSION}"
    ))
}

/// `_ISCHECKED()` state stored by `_WINCONTROLS_SAVE` (75114–75116): checked
/// → [`GUI_CHECKED`] (`1`), unchecked → [`GUI_UNCHECKED`] (`4`).
pub const fn quick_check_state(checked: bool) -> &'static str {
    if checked { GUI_CHECKED } else { GUI_UNCHECKED }
}

/// `$GUI_INDETERMINATE` (2), the third `_ISCHECKED()` state stored in quick
/// files for tri-state boxes (`BS_AUTO3STATE`/`BS_3STATE`).
pub const GUI_INDETERMINATE: &str = "2";

/// Canonical Win32 class name for an active [`ControlSpec`] (the names AutoIt
/// `_WINCONTROLS_SAVE` writes: `Static`, `Button`, `Edit`, `ComboBox`,
/// `ComboBoxEx32`, `SysListView32`, `SysTabControl32`, `msctls_updown32`).
fn live_quick_class(kind: Kind) -> &'static str {
    match kind {
        Kind::Label | Kind::Pic => "Static",
        Kind::Button | Kind::Checkbox | Kind::Radio | Kind::Group => "Button",
        Kind::Input | Kind::Edit => "Edit",
        Kind::Combo => "ComboBox",
        Kind::ComboBoxEx => "ComboBoxEx32",
        Kind::ListView => "SysListView32",
        Kind::Tab => "SysTabControl32",
        Kind::Updown => "msctls_updown32",
        Kind::TabItem | Kind::Dummy => "",
    }
}

/// One live control of a [`NativeForm`] in adapter enumeration order.
#[derive(Debug, Clone, Copy)]
struct LiveQuickControl {
    spec: ControlSpec,
    class_name: &'static str,
    instance: u32,
}

/// Enumerate active controls of `form` in creation order, grouped by class
/// first-appearance order and numbered 1..N per class (source
/// `_WINCONTROLS_COMMON` + `[CLASSNN:CLASSn]`, 75076–75131). Inactive
/// conditional specs (`controls[index] == None`) are skipped; hidden controls
/// are included like `_WINCONTROLS_SAVE`.
fn enumerate_live_controls(form: &NativeForm) -> Vec<LiveQuickControl> {
    let mut class_order: Vec<&'static str> = Vec::new();
    let mut counts: HashMap<&'static str, u32> = HashMap::new();
    let mut controls: Vec<LiveQuickControl> = Vec::new();
    for (index, spec) in form.specs.iter().enumerate() {
        if form.controls.get(index).copied().flatten().is_none() {
            continue;
        }
        let class_name = live_quick_class(spec.kind);
        if class_name.is_empty() {
            continue;
        }
        if !class_order.contains(&class_name) {
            class_order.push(class_name);
        }
        let count = counts.entry(class_name).or_insert(0);
        *count += 1;
        controls.push(LiveQuickControl {
            spec: *spec,
            class_name,
            instance: *count,
        });
    }
    // Source class discovery order: first appearance, then instances 1..N.
    let mut ordered = Vec::with_capacity(controls.len());
    for class_name in class_order {
        ordered.extend(
            controls
                .iter()
                .filter(|control| control.class_name == class_name)
                .copied(),
        );
    }
    ordered
}

const LVM_GETHEADER: u32 = 0x101F;
const HDM_GETITEMCOUNT: u32 = 0x1200;
const CB_GETCOUNT: u32 = 0x0146;
const CB_SETCURSEL: u32 = 0x014E;

/// Number of header columns currently attached to a ListView (AutoIt
/// `_GUICtrlListView_GetColumnCount`, 28320).
fn listview_header_column_count(form: &NativeForm, address: &str) -> usize {
    let Some(hwnd) = form.hwnd_by_var(address) else {
        return 0;
    };
    let header = unsafe { SendMessageW(hwnd, LVM_GETHEADER, 0, 0) } as HWND;
    if header.is_null() {
        return 0;
    }
    let count = unsafe { SendMessageW(header, HDM_GETITEMCOUNT, 0, 0) };
    count.max(0) as usize
}

/// Column count used by `LISTVIEWTOFILE` for `control` (header count with a
/// `ControlSpec` label fallback).
fn live_listview_column_count(form: &NativeForm, control: &LiveQuickControl) -> usize {
    let count = listview_header_column_count(form, control.spec.instance);
    if count > 0 {
        return count;
    }
    control.spec.text(form.lang).split('|').count().max(1)
}

fn quick_button_state(checked_state: u8) -> String {
    match checked_state {
        1 => GUI_CHECKED.to_owned(),
        2 => GUI_INDETERMINATE.to_owned(),
        _ => GUI_UNCHECKED.to_owned(),
    }
}

fn quick_combo_state(selected: Option<usize>) -> String {
    selected
        .map(|index| index.to_string())
        .unwrap_or_else(|| "-1".to_owned())
}

/// Capture active control snapshots of a live [`NativeForm`] (source
/// `_WINCONTROLS_SAVE`, 75100–75134): every active control in class/instance
/// order is written (`Static`, `Button`, `Edit`, `ComboBox`, `ComboBoxEx32`,
/// `SysListView32`, ...); `Button` keeps its 1/2/4 check state, `ComboBox` and
/// `ComboBoxEx32` store the selected index (`-1` when none), ListViews produce
/// a [`QuickListView`] with all cell columns (`LISTVIEWTOFILE`,
/// 48305–48318), and tooltip text is read from the form's native tooltips.
pub fn capture_quick_controls(
    form: &NativeForm,
) -> Result<(Vec<QuickControl>, Vec<QuickListView>), String> {
    let live = enumerate_live_controls(form);
    let mut controls = Vec::with_capacity(live.len());
    let mut list_views = Vec::new();
    for control in live {
        let address = control.spec.instance;
        let tip = form.tip_text(address).unwrap_or_default();
        let (text, state) = match control.class_name {
            "Edit" | "Static" => (form.text(address), GUI_UNCHECKED.to_owned()),
            "Button" => (
                form.text(address),
                quick_button_state(form.check_state(address)),
            ),
            "ComboBox" => (
                form.text(address),
                quick_combo_state(form.combo_selected(address)),
            ),
            "ComboBoxEx32" => (
                form.text(address),
                quick_combo_state(form.comboex_selected(address)),
            ),
            "SysListView32" => {
                let columns = live_listview_column_count(form, &control);
                let row_count = form.listview_count(address);
                let mut rows = Vec::with_capacity(row_count);
                for row in 0..row_count {
                    rows.push(form.listview_cells(address, row, columns));
                }
                list_views.push(QuickListView {
                    instance: control.instance,
                    rows,
                });
                (form.text(address), GUI_UNCHECKED.to_owned())
            }
            _ => (form.text(address), GUI_UNCHECKED.to_owned()),
        };
        let snapshot = QuickControl::new(control.class_name, control.instance, text, state, tip);
        snapshot
            .validate()
            .map_err(|error| format!("control {}: {error}", snapshot.key()))?;
        controls.push(snapshot);
    }
    for view in &list_views {
        view.render()
            .map_err(|error| format!("list-view {}: {error}", view.instance))?;
    }
    Ok((controls, list_views))
}

/// Capture a live [`NativeForm`] into a [`QuickSaveRequest`] ready for
/// [`save_quick`] / `DEFSAVE` (72056–72072).
pub fn capture_quick_state(
    form: &NativeForm,
    kind: QuickSaveKind,
    current_icon: impl Into<String>,
) -> Result<QuickSaveRequest, String> {
    let current_icon = current_icon.into();
    validate_field(&current_icon, "current icon")?;
    let (controls, list_views) = capture_quick_controls(form)?;
    Ok(QuickSaveRequest {
        kind,
        current_icon,
        controls,
        list_views,
    })
}

/// What [`apply_quick_state`] / [`load_form_quick`] restored
/// (`_WINCONTROLS_LOAD`, 75135–75200).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ApplyQuickReport {
    /// Editor family (`None` only for a default report).
    pub kind: Option<QuickSaveKind>,
    /// True when quick state was applied (or consumed by [`load_form_quick`]).
    pub loaded: bool,
    /// First quick-file line (`$CURRENTICON`), for the editor's `UPDATEICON`.
    pub current_icon: Option<String>,
    /// Total saved control lines applied to the form.
    pub applied_controls: usize,
    /// Total saved control lines skipped (see the three counters below).
    pub skipped_controls: usize,
    /// Applied `Edit` and `Static` text controls (`ControlSetText`).
    pub applied_edits: usize,
    /// Applied `Button` controls (incl. check/radio/group text + state).
    pub applied_buttons: usize,
    /// Applied `ComboBox` selection restores.
    pub applied_combos: usize,
    /// Applied `ComboBoxEx32` selection restores (port extension).
    pub applied_comboex: usize,
    /// Applied `SysListView32` row restores (`LISTVIEWFROMFILE`).
    pub applied_list_views: usize,
    /// Total ListView rows added across applied list views.
    pub rows_restored: usize,
    /// Saved controls whose class+instance is not present on the form.
    pub skipped_unknown: usize,
    /// Present controls whose class has no restore rule (Tab/Updown/...).
    pub skipped_unsupported: usize,
    /// Matched controls skipped due to invalid/unparseable state or duplicates.
    pub skipped_invalid: usize,
    /// Human-readable keys/reasons for skipped controls.
    pub skipped_keys: Vec<String>,
}

impl ApplyQuickReport {
    /// Report for `load_form_quick` when no quick file exists (`DEFLOAD`
    /// `FileOpen` failure returns 0, 75139–75140).
    pub fn missing(kind: QuickSaveKind) -> Self {
        Self {
            kind: Some(kind),
            ..Self::default()
        }
    }

    /// Total saved controls applied (alias for [`Self::applied_controls`]).
    pub fn applied(&self) -> usize {
        self.applied_controls
    }

    /// Total saved controls skipped (alias for [`Self::skipped_controls`]).
    pub fn skipped(&self) -> usize {
        self.skipped_controls
    }

    fn skip_invalid(&mut self, control: &QuickControl, reason: impl Into<String>) {
        self.skipped_controls += 1;
        self.skipped_invalid += 1;
        self.skipped_keys
            .push(format!("{} ({})", control.key(), reason.into()));
    }
}

fn parse_quick_button_state(state: &str) -> Option<u8> {
    match state.trim() {
        "1" => Some(1),
        "2" => Some(2),
        "4" | "0" => Some(0),
        _ => None,
    }
}

fn parse_quick_combo_index(state: &str) -> Option<i64> {
    match state.trim().parse::<i64>() {
        Ok(index) if index >= -1 => Some(index),
        _ => None,
    }
}

fn combo_item_count(form: &NativeForm, address: &str) -> usize {
    let Some(hwnd) = form.hwnd_by_var(address) else {
        return 0;
    };
    let count = unsafe { SendMessageW(hwnd, CB_GETCOUNT, 0, 0) };
    count.max(0) as usize
}

fn combo_clear_selection(form: &NativeForm, address: &str) {
    if let Some(hwnd) = form.hwnd_by_var(address) {
        unsafe {
            SendMessageW(hwnd, CB_SETCURSEL, usize::MAX, 0);
        }
    }
}

fn apply_list_view(
    form: &NativeForm,
    control: &LiveQuickControl,
    save: &QuickSave,
    report: &mut ApplyQuickReport,
) {
    let address = control.spec.instance;
    form.listview_clear(address);
    // `LISTVIEWFROMFILE` resets items only; preserve existing columns unless
    // the target ListView was created without any header column.
    if listview_header_column_count(form, address) == 0 {
        let labels: Vec<&str> = control.spec.text(form.lang).split('|').collect();
        let columns: Vec<(&str, i32)> = labels.iter().map(|label| (*label, -2)).collect();
        form.listview_set_columns(address, &columns);
    }
    let rows = save
        .list_view(control.instance)
        .map(|view| view.rows.as_slice())
        .unwrap_or(&[]);
    for row in rows {
        form.listview_add_row(address, row);
    }
    report.rows_restored += rows.len();
    report.applied_list_views += 1;
    report.applied_controls += 1;
    // Checkbox style (if enabled on the target) and the target's columns stay
    // intact; legacy sidecars store row text only, so check states/selection
    // are not restored (`LISTVIEWFROMFILE` resets content and adds rows).
}

fn apply_matched_control(
    form: &NativeForm,
    control: &LiveQuickControl,
    saved: &QuickControl,
    save: &QuickSave,
    report: &mut ApplyQuickReport,
) {
    let address = control.spec.instance;
    match control.class_name {
        "Edit" | "Static" => {
            form.set_text(address, &saved.text);
            report.applied_edits += 1;
            report.applied_controls += 1;
        }
        "Button" => {
            let Some(state) = parse_quick_button_state(&saved.state) else {
                report.skip_invalid(saved, format!("invalid Button state {:?}", saved.state));
                return;
            };
            form.set_text(address, &saved.text);
            form.set_check_state(address, state);
            report.applied_buttons += 1;
            report.applied_controls += 1;
        }
        "ComboBox" => {
            let Some(index) = parse_quick_combo_index(&saved.state) else {
                report.skip_invalid(saved, format!("invalid ComboBox state {:?}", saved.state));
                return;
            };
            let count = combo_item_count(form, address);
            if index >= 0 && (index as usize) < count {
                form.combo_select(address, index as usize);
            } else {
                combo_clear_selection(form, address);
            }
            report.applied_combos += 1;
            report.applied_controls += 1;
        }
        "ComboBoxEx32" => {
            let Some(index) = parse_quick_combo_index(&saved.state) else {
                report.skip_invalid(
                    saved,
                    format!("invalid ComboBoxEx32 state {:?}", saved.state),
                );
                return;
            };
            let count = form.comboex_count(address);
            if index >= 0 && (index as usize) < count {
                form.comboex_select(address, index as usize);
            } else {
                form.comboex_clear_selection(address);
            }
            report.applied_comboex += 1;
            report.applied_controls += 1;
        }
        "SysListView32" => apply_list_view(form, control, save, report),
        _ => {
            report.skipped_controls += 1;
            report.skipped_unsupported += 1;
            report.skipped_keys.push(format!(
                "{} (class {} is not restorable)",
                saved.key(),
                control.class_name
            ));
        }
    }
}

/// Restore a parsed [`QuickSave`] onto a live [`NativeForm`] (source
/// `_WINCONTROLS_LOAD`, 75135–75200, and `LISTVIEWFROMFILE`, 48329–48338).
///
/// Controls are matched by class name (case-insensitive) + 1-based instance
/// against the form's active controls; saved controls with no matching live
/// control are skipped and reported. `Button` text/state, `Edit`/`Static`
/// text, `ComboBox`/`ComboBoxEx32` selection (bounds-checked; `-1`/out-of-range
/// clears) and `SysListView32` rows are restored; unsupported live classes
/// (Tab/Updown/...) are skipped and reported. The function never fails: all
/// problems are counted in the returned [`ApplyQuickReport`]. Quick files are
/// not touched here (see [`load_form_quick`] for consume semantics).
pub fn apply_quick_state(form: &NativeForm, save: &QuickSave) -> ApplyQuickReport {
    let mut report = ApplyQuickReport {
        kind: Some(save.kind),
        loaded: true,
        current_icon: Some(save.current_icon.clone()),
        ..ApplyQuickReport::default()
    };
    let live = enumerate_live_controls(form);
    let mut live_keys: HashMap<(String, u32), bool> = HashMap::new();
    for control in &live {
        live_keys.insert(
            (control.class_name.to_ascii_lowercase(), control.instance),
            true,
        );
    }

    // `_WINCONTROLS_LOAD` builds dictionaries keyed by CLASS_INSTANCE (last
    // duplicate wins); `load_quick` already rejects duplicate lines, but
    // direct callers get a reported skip for duplicates instead of silent loss.
    let mut saved_by_key: HashMap<(String, u32), &QuickControl> = HashMap::new();
    for control in &save.controls {
        let key = (control.class_name.to_ascii_lowercase(), control.instance);
        if saved_by_key.insert(key, control).is_some() {
            report.skip_invalid(control, "duplicate saved control key");
        }
    }

    // Apply in the current form's class/instance order, matching the source
    // loop over `_WINCONTROLS_COMMON` classes and `[CLASSNN:CLASSn]`.
    for control in &live {
        let key = (control.class_name.to_ascii_lowercase(), control.instance);
        let Some(saved) = saved_by_key.get(&key) else {
            continue;
        };
        apply_matched_control(form, control, saved, save, &mut report);
    }

    // Saved controls absent from the target form are ignored by the source
    // loop; report them so editors/tests can see missing-control handling.
    for saved in &save.controls {
        let key = (saved.class_name.to_ascii_lowercase(), saved.instance);
        if !live_keys.contains_key(&key) {
            report.skipped_controls += 1;
            report.skipped_unknown += 1;
            report
                .skipped_keys
                .push(format!("{} (not present on form)", saved.key()));
        }
    }
    report
}

/// `DEFSAVE` (72056–72072) from a live [`NativeForm`]: capture every active
/// control/list view and write `Temp\<editor>.quick` + sidecars via
/// [`save_quick`] (sandbox workspace paths, validation and stale-sidecar
/// cleanup unchanged).
pub fn save_form_quick(
    form: &NativeForm,
    workspace: &QuickSaveWorkspace,
    kind: QuickSaveKind,
    current_icon: impl Into<String>,
) -> Result<QuickSaveReport, String> {
    let request = capture_quick_state(form, kind, current_icon)?;
    save_quick(workspace, &request)
}

/// `DEFLOAD` (72073–72089) into a live [`NativeForm`]: consume the quick file
/// and its ListView sidecars after a successful parse ([`consume_quick`]) and
/// apply them with [`apply_quick_state`]. A missing quick file is not an
/// error: the returned report has `loaded == false` and zero counts. Malformed
/// quick/sidecar files return `Err` and remain on disk (consume semantics).
pub fn load_form_quick(
    form: &NativeForm,
    workspace: &QuickSaveWorkspace,
    kind: QuickSaveKind,
) -> Result<ApplyQuickReport, String> {
    match consume_quick(workspace, kind)? {
        Some(save) => Ok(apply_quick_state(form, &save)),
        None => Ok(ApplyQuickReport::missing(kind)),
    }
}

/// One control line of a `.quick` file:
/// `CLASS_INSTANCE|text|state|tooltip` (75126).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickControl {
    /// Win32 window class name (`Edit`, `Static`, `Button`, `ComboBox`,
    /// `SysListView32`, …).
    pub class_name: String,
    /// 1-based instance counter per class (75108–75131).
    pub instance: u32,
    /// `ControlGetText` value.
    pub text: String,
    /// Control state: `_ISCHECKED()` (`1`/`2`/`4`), ComboBox selected index,
    /// or `4` for other classes (75114–75124).
    pub state: String,
    /// Native tooltip text (`_GUITOOLTIP_GETTEXT`, 75115).
    pub tip: String,
}

fn validate_field(value: &str, what: &str) -> Result<(), String> {
    if value.contains('|') {
        return Err(format!(
            "{what} must not contain '|' (the quick-save field separator)"
        ));
    }
    if value.contains('\r') || value.contains('\n') {
        return Err(format!("{what} must not contain line breaks"));
    }
    Ok(())
}

fn validate_class_name(class_name: &str) -> Result<(), String> {
    if class_name.trim().is_empty() {
        return Err("quick-save control class name must not be empty".to_owned());
    }
    if class_name != class_name.trim() {
        return Err(format!(
            "quick-save control class name {class_name:?} must not start or end with whitespace"
        ));
    }
    validate_field(class_name, "quick-save control class name")
}

impl QuickControl {
    /// Build a control snapshot.
    pub fn new(
        class_name: impl Into<String>,
        instance: u32,
        text: impl Into<String>,
        state: impl Into<String>,
        tip: impl Into<String>,
    ) -> Self {
        Self {
            class_name: class_name.into(),
            instance,
            text: text.into(),
            state: state.into(),
            tip: tip.into(),
        }
    }

    /// `CLASS_INSTANCE` key used by the AutoIt dictionaries (75155–75165).
    pub fn key(&self) -> String {
        format!("{}_{}", self.class_name, self.instance)
    }

    /// True for a `SysListView32` control (rows stored in a sidecar).
    pub fn is_list_view(&self) -> bool {
        self.class_name == LIST_VIEW_CLASS
    }

    /// Validate this control before serializing it.
    pub fn validate(&self) -> Result<(), String> {
        validate_class_name(&self.class_name)?;
        if self.instance == 0 {
            return Err(format!(
                "quick-save control {} has instance 0 (instances start at 1)",
                self.class_name
            ));
        }
        validate_field(
            &self.text,
            &format!("quick-save control {} text", self.key()),
        )?;
        validate_field(
            &self.state,
            &format!("quick-save control {} state", self.key()),
        )?;
        validate_field(&self.tip, &format!("quick-save control {} tip", self.key()))?;
        Ok(())
    }

    /// Serialize the control line `CLASS_INSTANCE|text|state|tip` (75126).
    pub fn to_line(&self) -> Result<String, String> {
        self.validate()?;
        Ok(format!(
            "{}|{}|{}|{}",
            self.key(),
            self.text,
            self.state,
            self.tip
        ))
    }

    /// Parse a control line (`$SPLIT[0] <> 4` is an error, 75150–75154).
    pub fn parse_line(line: &str) -> Result<Self, String> {
        let parts: Vec<&str> = line.split('|').collect();
        if parts.len() != 4 {
            return Err(format!(
                "expected 4 '|'-separated fields (CLASS_INSTANCE|text|state|tip), found {}",
                parts.len()
            ));
        }
        let key = parts[0];
        let Some((class_name, instance_text)) = key.rsplit_once('_') else {
            return Err(format!(
                "control key {key:?} is not CLASS_INSTANCE (missing '_')"
            ));
        };
        validate_class_name(class_name)?;
        let instance: u32 = instance_text.parse().map_err(|_| {
            format!("control key {key:?} has a non-numeric instance {instance_text:?}")
        })?;
        if instance == 0 {
            return Err(format!("control key {key:?} has instance 0"));
        }
        Ok(Self {
            class_name: class_name.to_owned(),
            instance,
            text: parts[1].to_owned(),
            state: parts[2].to_owned(),
            tip: parts[3].to_owned(),
        })
    }
}

/// `SysListView32` rows stored in a sidecar file (`LISTVIEWTOFILE`
/// 48305–48318 / `LISTVIEWFROMFILE` 48329–48338).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickListView {
    /// 1-based ListView instance (matches the `SysListView32_<n>` control).
    pub instance: u32,
    /// Rows of cell strings; cells are joined with `|` in the sidecar.
    pub rows: Vec<Vec<String>>,
}

impl QuickListView {
    /// Empty list view for `instance`.
    pub fn empty(instance: u32) -> Self {
        Self {
            instance,
            rows: Vec::new(),
        }
    }

    /// Render the sidecar content: row count line + one `cell|cell` line per
    /// row (CRLF, `LISTVIEWTOFILE` 48308–48316).
    pub fn render(&self) -> Result<String, String> {
        if self.instance == 0 {
            return Err("list-view instance must be >= 1".to_owned());
        }
        let mut output = format!("{}\r\n", self.rows.len());
        for (row_index, row) in self.rows.iter().enumerate() {
            if row.is_empty() {
                return Err(format!(
                    "list-view row {} must contain at least one cell",
                    row_index + 1
                ));
            }
            let mut line = String::new();
            for (cell_index, cell) in row.iter().enumerate() {
                validate_field(
                    cell,
                    &format!("list-view row {} cell {}", row_index + 1, cell_index + 1),
                )?;
                if cell_index > 0 {
                    line.push('|');
                }
                line.push_str(cell);
            }
            output.push_str(&line);
            output.push_str("\r\n");
        }
        Ok(output)
    }

    /// Parse sidecar content (`LISTVIEWFROMFILE` 48332–48337): first line is
    /// the row count, followed by exactly that many row lines.
    pub fn parse(text: &str, instance: u32) -> Result<Self, String> {
        if instance == 0 {
            return Err("list-view instance must be >= 1".to_owned());
        }
        let lines = normalized_lines(text);
        let Some(first) = lines.first() else {
            return Err("list-view file is empty (missing row count)".to_owned());
        };
        let count: usize = first
            .trim()
            .parse()
            .map_err(|_| format!("invalid list-view row count {first:?}"))?;
        let row_lines = &lines[1..];
        if row_lines.len() < count {
            return Err(format!(
                "list-view file declares {count} rows but only {} rows are present",
                row_lines.len()
            ));
        }
        if row_lines.len() > count {
            return Err(format!(
                "list-view file declares {count} rows but has {} extra lines",
                row_lines.len() - count
            ));
        }
        let rows: Vec<Vec<String>> = row_lines
            .iter()
            .map(|line| line.split('|').map(str::to_owned).collect())
            .collect();
        Ok(Self { instance, rows })
    }
}

/// Parsed `.quick` file (`_WINCONTROLS_SAVE` output, 75100–75134).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickSave {
    /// Editor family (`DEFSAVE`/`DEFLOAD` switch, 72057–72088).
    pub kind: QuickSaveKind,
    /// Main quick file path (`$APPTEMP & "<editor>.quick"`).
    pub path: PathBuf,
    /// First line: `$CURRENTICON` with `/` replaced by `\` (75106).
    pub current_icon: String,
    /// Control snapshots in file order.
    pub controls: Vec<QuickControl>,
    /// ListView rows (one entry per `SysListView32` control).
    pub list_views: Vec<QuickListView>,
}

impl QuickSave {
    /// Control snapshot by class name and 1-based instance.
    pub fn control(&self, class_name: &str, instance: u32) -> Option<&QuickControl> {
        self.controls
            .iter()
            .find(|control| control.class_name == class_name && control.instance == instance)
    }

    /// ListView rows for a `SysListView32` instance.
    pub fn list_view(&self, instance: u32) -> Option<&QuickListView> {
        self.list_views
            .iter()
            .find(|view| view.instance == instance)
    }

    /// Sidecar paths for every loaded ListView.
    pub fn sidecar_paths(&self) -> Vec<PathBuf> {
        self.list_views
            .iter()
            .map(|view| quick_listview_path(&self.path, view.instance))
            .collect()
    }

    /// Serialize the main `.quick` file content (icon line + control lines,
    /// CRLF).
    pub fn render_main_file(&self) -> Result<String, String> {
        validate_field(&self.current_icon, "current icon")?;
        let mut output = String::new();
        output.push_str(&self.current_icon.replace('/', "\\"));
        output.push_str("\r\n");
        let mut seen = BTreeSet::new();
        for control in &self.controls {
            control.validate()?;
            if !seen.insert((control.class_name.as_str(), control.instance)) {
                return Err(format!("duplicate quick-save control {}", control.key()));
            }
            output.push_str(&control.to_line()?);
            output.push_str("\r\n");
        }
        Ok(output)
    }
}

/// Input for [`save_quick`] (`DEFSAVE`, 72056–72072 / `_WINCONTROLS_SAVE`,
/// 75100–75134).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickSaveRequest {
    /// Editor family.
    pub kind: QuickSaveKind,
    /// `$CURRENTICON` (slashes are normalized to `\` when written).
    pub current_icon: String,
    /// Control snapshots in the order they should be written (the source
    /// enumerates classes in window discovery order, then instances 1..N).
    pub controls: Vec<QuickControl>,
    /// Rows for each `SysListView32` control. A `SysListView32` control
    /// without an entry gets an empty sidecar (`0` rows).
    pub list_views: Vec<QuickListView>,
}

impl QuickSaveRequest {
    /// Empty request for `kind` with the given `$CURRENTICON`.
    pub fn new(kind: QuickSaveKind, current_icon: impl Into<String>) -> Self {
        Self {
            kind,
            current_icon: current_icon.into(),
            controls: Vec::new(),
            list_views: Vec::new(),
        }
    }

    /// Append a control snapshot.
    pub fn with_control(mut self, control: QuickControl) -> Self {
        self.controls.push(control);
        self
    }

    /// Append ListView rows.
    pub fn with_list_view(mut self, list_view: QuickListView) -> Self {
        self.list_views.push(list_view);
        self
    }

    /// Control snapshot by class name and 1-based instance.
    pub fn control(&self, class_name: &str, instance: u32) -> Option<&QuickControl> {
        self.controls
            .iter()
            .find(|control| control.class_name == class_name && control.instance == instance)
    }

    /// ListView rows for a `SysListView32` instance.
    pub fn list_view(&self, instance: u32) -> Option<&QuickListView> {
        self.list_views
            .iter()
            .find(|view| view.instance == instance)
    }
}

/// What [`save_quick`] wrote (`DEFSAVE` / `_WINCONTROLS_SAVE`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickSaveReport {
    /// Editor family.
    pub kind: QuickSaveKind,
    /// Main `.quick` file.
    pub path: PathBuf,
    /// ListView sidecar files written.
    pub list_view_files: Vec<PathBuf>,
    /// Number of control lines in the main file.
    pub controls: usize,
    /// Total bytes written (main file + sidecars).
    pub bytes: u64,
    /// Stale sidecar files of the same editor removed after the successful
    /// write (fixed defect 2).
    pub removed_files: usize,
}

fn is_sidecar_of(name: &str, stem: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let prefix = format!("{}_", stem.to_ascii_lowercase());
    lower.starts_with(&prefix) && lower.ends_with(&format!(".{QUICK_SAVE_EXTENSION}"))
}

/// `DEFSAVE` / `_WINCONTROLS_SAVE` (72056–72072, 75100–75134): write
/// `Temp\<editor>.quick` and its ListView sidecars.
pub fn save_quick(
    workspace: &QuickSaveWorkspace,
    request: &QuickSaveRequest,
) -> Result<QuickSaveReport, String> {
    let temp_dir = workspace.temp_dir();

    // Validate controls (keys, fields, instances).
    let mut seen_keys: BTreeSet<(&str, u32)> = BTreeSet::new();
    let mut list_view_instances: Vec<u32> = Vec::new();
    for control in &request.controls {
        control.validate()?;
        if !seen_keys.insert((control.class_name.as_str(), control.instance)) {
            return Err(format!("duplicate quick-save control {}", control.key()));
        }
        if control.is_list_view() && !list_view_instances.contains(&control.instance) {
            list_view_instances.push(control.instance);
        }
    }
    let mut views: BTreeMap<u32, &QuickListView> = BTreeMap::new();
    for view in &request.list_views {
        if view.instance == 0 {
            return Err("list-view instance must be >= 1".to_owned());
        }
        if views.insert(view.instance, view).is_some() {
            return Err(format!(
                "duplicate quick-save list view instance {}",
                view.instance
            ));
        }
        if !list_view_instances.contains(&view.instance) {
            return Err(format!(
                "quick-save list view instance {} has no SysListView32_ control",
                view.instance
            ));
        }
    }
    validate_field(&request.current_icon, "current icon")?;

    let save = QuickSave {
        kind: request.kind,
        path: workspace.quick_path(request.kind),
        current_icon: request.current_icon.clone(),
        controls: request.controls.clone(),
        list_views: list_view_instances
            .iter()
            .map(|&instance| {
                views
                    .get(&instance)
                    .map_or_else(|| QuickListView::empty(instance), |view| (*view).clone())
            })
            .collect(),
    };
    let main_content = save.render_main_file()?;
    // Render and validate every sidecar before touching the filesystem.
    let mut rendered_sidecars: Vec<(PathBuf, String)> = Vec::with_capacity(save.list_views.len());
    for list_view in &save.list_views {
        let rendered = list_view
            .render()
            .map_err(|error| format!("list-view {}: {error}", list_view.instance))?;
        rendered_sidecars.push((
            quick_listview_path(&save.path, list_view.instance),
            rendered,
        ));
    }
    ensure_regular_dir(&temp_dir, "quick-save Temp directory")?;

    // Remember existing same-editor sidecars (removed after a successful write).
    let stale_candidates: Vec<PathBuf> = fs::read_dir(&temp_dir)
        .map_err(|error| format!("cannot list {}: {error}", temp_dir.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| is_sidecar_of(name, request.kind.file_stem()))
        })
        .collect();

    // Sidecars first, main file last: a present main file then always has its
    // sidecars.
    let mut written_sidecars: Vec<PathBuf> = Vec::new();
    let mut list_view_files: Vec<PathBuf> = Vec::new();
    let mut total_bytes = 0u64;
    let cleanup_written = |paths: &[PathBuf]| {
        for path in paths {
            let _ = fs::remove_file(path);
        }
    };
    for (path, rendered) in &rendered_sidecars {
        if let Err(error) = write_atomic(path, rendered.as_bytes()) {
            cleanup_written(&written_sidecars);
            return Err(error);
        }
        total_bytes += rendered.len() as u64;
        written_sidecars.push(path.clone());
        list_view_files.push(path.clone());
    }
    if let Err(error) = write_atomic(&save.path, main_content.as_bytes()) {
        cleanup_written(&written_sidecars);
        return Err(error);
    }
    total_bytes += main_content.len() as u64;

    // Remove stale sidecars that are not part of the new snapshot.
    let new_names: BTreeSet<String> = list_view_files
        .iter()
        .filter_map(|path| path.file_name())
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .collect();
    let mut removed_files = 0usize;
    for path in stale_candidates {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if new_names.contains(&name) {
            continue;
        }
        fs::remove_file(&path)
            .map_err(|error| format!("cannot remove stale sidecar {}: {error}", path.display()))?;
        removed_files += 1;
    }

    Ok(QuickSaveReport {
        kind: request.kind,
        path: save.path,
        list_view_files,
        controls: save.controls.len(),
        bytes: total_bytes,
        removed_files,
    })
}

/// `DEFLOAD` / `_WINCONTROLS_LOAD` read part (75135–75200): parse
/// `Temp\<editor>.quick` and its ListView sidecars without deleting them.
///
/// Returns `Ok(None)` when the main quick file does not exist (source
/// `FileOpen` failure returns 0, 75139–75140). All other I/O or format
/// problems are `Err`.
pub fn load_quick(
    workspace: &QuickSaveWorkspace,
    kind: QuickSaveKind,
) -> Result<Option<QuickSave>, String> {
    let path = workspace.quick_path(kind);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
    };
    let text = String::from_utf8(bytes)
        .map_err(|error| format!("{} is not valid UTF-8: {error}", path.display()))?;
    let lines = normalized_lines(&text);
    let Some((icon_line, control_lines)) = lines.split_first() else {
        return Err(format!(
            "{} is empty (missing current icon line)",
            path.display()
        ));
    };
    validate_field(icon_line, "current icon")?;
    let mut controls = Vec::with_capacity(control_lines.len());
    let mut seen_keys: BTreeSet<(String, u32)> = BTreeSet::new();
    for (index, line) in control_lines.iter().enumerate() {
        let line_number = index + 2;
        let control = QuickControl::parse_line(line)
            .map_err(|error| format!("{} line {line_number}: {error}", path.display()))?;
        if !seen_keys.insert((control.class_name.clone(), control.instance)) {
            return Err(format!(
                "{} line {line_number}: duplicate control {}",
                path.display(),
                control.key()
            ));
        }
        controls.push(control);
    }
    let mut list_views = Vec::new();
    for control in &controls {
        if !control.is_list_view() {
            continue;
        }
        let sidecar = quick_listview_path(&path, control.instance);
        let sidecar_text = fs::read_to_string(&sidecar).map_err(|error| {
            format!(
                "cannot read list-view sidecar {} for {}: {error}",
                sidecar.display(),
                control.key()
            )
        })?;
        let view = QuickListView::parse(&sidecar_text, control.instance)
            .map_err(|error| format!("{}: {error}", sidecar.display()))?;
        list_views.push(view);
    }
    Ok(Some(QuickSave {
        kind,
        path,
        current_icon: (*icon_line).to_owned(),
        controls,
        list_views,
    }))
}

/// `DEFLOAD` consume semantics (75185–75197): load the quick state and delete
/// the main file plus every ListView sidecar after a successful parse.
///
/// On any load error the files stay untouched (source returns before
/// `FileDelete` on malformed lines, 75151–75154).
pub fn consume_quick(
    workspace: &QuickSaveWorkspace,
    kind: QuickSaveKind,
) -> Result<Option<QuickSave>, String> {
    let Some(save) = load_quick(workspace, kind)? else {
        return Ok(None);
    };
    let mut paths = save.sidecar_paths();
    paths.push(save.path.clone());
    for path in paths {
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "quick state was loaded but {} cannot be removed: {error}",
                    path.display()
                ));
            }
        }
    }
    Ok(Some(save))
}

/// Delete every direct `*.quick` file below `Temp` (`BTRELOAD`,
/// 72197–72201: `FileDelete($APPTEMP & "*.quick")`).
///
/// Only regular files directly inside `Temp` are removed; a missing `Temp`
/// directory returns `Ok(0)`. Symlink/reparse entries are refused.
pub fn clear_quick_files(workspace: &QuickSaveWorkspace) -> Result<usize, String> {
    let temp_dir = workspace.temp_dir();
    let metadata = match fs::symlink_metadata(&temp_dir) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(format!("cannot read {}: {error}", temp_dir.display())),
    };
    if is_link_or_reparse(&metadata) {
        return Err(format!(
            "refusing to clear quick files through link/reparse point {}",
            temp_dir.display()
        ));
    }
    if !metadata.is_dir() {
        return Err(format!(
            "quick-save Temp path is not a directory: {}",
            temp_dir.display()
        ));
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(&temp_dir)
        .map_err(|error| format!("cannot list {}: {error}", temp_dir.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    let mut removed = 0usize;
    for path in entries {
        let is_quick = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.rsplit_once('.'))
            .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case(QUICK_SAVE_EXTENSION));
        if !is_quick {
            continue;
        }
        let metadata = fs::symlink_metadata(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        if is_link_or_reparse(&metadata) {
            return Err(format!(
                "refusing to remove link/reparse point {}",
                path.display()
            ));
        }
        if !metadata.is_file() {
            continue;
        }
        fs::remove_file(&path)
            .map_err(|error| format!("cannot remove {}: {error}", path.display()))?;
        removed += 1;
    }
    Ok(removed)
}

// ---------------------------------------------------------------------------
// Startup cleanup (CLEANUP 43318–43322 / _FILEDELETE 65750–65811)
// ---------------------------------------------------------------------------

/// Report of [`cleanup_editor_files`] (`CLEANUP` 43318–43322).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CleanupReport {
    /// Generated `EditorFiles\**_MOD].xml` wrappers deleted by
    /// `_FILEDELETE` (43319).
    pub mod_wrappers_deleted: usize,
    /// Direct `Temp\*.quick` files deleted (43320).
    pub quick_files_deleted: usize,
    /// Direct `Temp\*.cache` files deleted; only non-zero for an empty filter
    /// (43321).
    pub cache_files_deleted: usize,
    /// Refusals, skipped link/reparse points and failed deletions.
    pub warnings: Vec<String>,
}

impl CleanupReport {
    /// Total files deleted by the cleanup.
    pub fn total_deleted(&self) -> usize {
        self.mod_wrappers_deleted + self.quick_files_deleted + self.cache_files_deleted
    }
}

/// `CLEANUP($FILTER = "")` (43318–43322).
///
/// * `_FILEDELETE(<app_dir>\EditorFiles\*_MOD].xml, filter)` — deletes regular
///   files whose name matches [`MOD_WRAPPER_PATTERN`] case-insensitively in
///   `EditorFiles` and every subdirectory. For a non-empty `filter` a file is
///   deleted only when its full path (`<app_dir>\EditorFiles\...\name`)
///   contains `filter` as a case-insensitive substring (`StringInStr($SCP &
///   $SCF, $FILTER)` with AutoIt's default case-insensitive mode).
/// * `FileDelete(Temp\*.quick)` — always deletes direct regular `*.quick`
///   files (not recursive).
/// * `If $FILTER = "" Then FileDelete(Temp\*.cache)` — direct regular
///   `*.cache` files are deleted only for an empty filter.
///
/// Directories, symlinks and reparse points are never followed or deleted;
/// entries below `<app_dir>/EditorFiles` and `<app_dir>/Temp` are the only
/// candidates. An `app_dir` inside the read-only shipped `ModTool_5.5/` tree
/// is refused with a warning and nothing is deleted.
pub fn cleanup_editor_files(app_dir: &Path, filter: &str) -> CleanupReport {
    let mut report = CleanupReport::default();
    let app_dir = absolute_cleanup_path(app_dir);
    if cleanup_refuses_shipped_tree(&app_dir) {
        report.warnings.push(format!(
            "cleanup: refusing to delete inside the read-only shipped ModTool_5.5 tree (resolved {})",
            app_dir.display()
        ));
        return report;
    }
    let metadata = match fs::symlink_metadata(&app_dir) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return report,
        Err(error) => {
            report.warnings.push(format!(
                "cleanup: cannot read {}: {error}",
                app_dir.display()
            ));
            return report;
        }
    };
    if is_link_or_reparse(&metadata) {
        report.warnings.push(format!(
            "cleanup: refusing to clean link/reparse app dir {}",
            app_dir.display()
        ));
        return report;
    }
    if !metadata.is_dir() {
        report.warnings.push(format!(
            "cleanup: app dir is not a directory: {}",
            app_dir.display()
        ));
        return report;
    }
    cleanup_mod_wrappers(&app_dir.join("EditorFiles"), filter, &mut report);
    cleanup_temp_files(&app_dir.join("Temp"), filter.is_empty(), &mut report);
    report
}

fn absolute_cleanup_path(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Case-insensitive component-wise containment (also handles canonical
/// junctions when both paths exist).
fn cleanup_path_is_within(path: &Path, base: &Path) -> bool {
    let path_abs = absolute_cleanup_path(path);
    let base_abs = absolute_cleanup_path(base);
    if let (Ok(path_real), Ok(base_real)) =
        (fs::canonicalize(&path_abs), fs::canonicalize(&base_abs))
        && path_real.starts_with(&base_real)
    {
        return true;
    }
    let components = |value: &Path| -> Vec<String> {
        value
            .components()
            .map(|component| component.as_os_str().to_string_lossy().to_lowercase())
            .collect()
    };
    let path_parts = components(&path_abs);
    let base_parts = components(&base_abs);
    !base_parts.is_empty()
        && path_parts.len() >= base_parts.len()
        && path_parts[..base_parts.len()] == base_parts[..]
}

/// Refuse any `app_dir` inside the shipped distribution tree: either the
/// structural `<...>\ModTool_5.5\ModTool\res` layout, or the paths discovered
/// by [`crate::resources::Resources`] (`modtool_dir` and
/// `workspace_root/ModTool_5.5`, mirroring `startup::guard_writable_app_dir`).
fn cleanup_refuses_shipped_tree(app_dir: &Path) -> bool {
    let absolute = absolute_cleanup_path(app_dir);
    for ancestor in absolute.ancestors() {
        let named_distribution = ancestor
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("ModTool_5.5"));
        if named_distribution && ancestor.join("ModTool").join("res").is_dir() {
            return true;
        }
    }
    let resources = crate::resources::Resources::discover(None, None, None, None, None);
    if let Some(modtool_dir) = &resources.modtool_dir
        && cleanup_path_is_within(&absolute, modtool_dir)
    {
        return true;
    }
    if let Some(workspace) = &resources.workspace_root
        && cleanup_path_is_within(&absolute, &workspace.join("ModTool_5.5"))
    {
        return true;
    }
    false
}

/// Windows-style case-insensitive wildcard match (`*` and `?`); every other
/// character (including `[` / `]`) is literal, like `FileFindFirstFile`.
fn cleanup_wildcard_matches(name: &str, pattern: &str) -> bool {
    let name: Vec<char> = name.to_lowercase().chars().collect();
    let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
    let (mut ni, mut pi) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut star_name = 0usize;
    while ni < name.len() {
        if pi < pattern.len() && (pattern[pi] == '?' || pattern[pi] == name[ni]) {
            ni += 1;
            pi += 1;
        } else if pi < pattern.len() && pattern[pi] == '*' {
            star = Some(pi);
            pi += 1;
            star_name = ni;
        } else if let Some(star_index) = star {
            pi = star_index + 1;
            star_name += 1;
            ni = star_name;
        } else {
            return false;
        }
    }
    while pi < pattern.len() && pattern[pi] == '*' {
        pi += 1;
    }
    pi == pattern.len()
}

fn sorted_directory_entries(
    directory: &Path,
    report: &mut CleanupReport,
) -> Vec<(String, PathBuf)> {
    let read_dir = match fs::read_dir(directory) {
        Ok(read_dir) => read_dir,
        Err(error) => {
            report.warnings.push(format!(
                "cleanup: cannot list {}: {error}",
                directory.display()
            ));
            return Vec::new();
        }
    };
    let mut entries: Vec<(String, PathBuf)> = read_dir
        .filter_map(Result::ok)
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            )
        })
        .collect();
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    entries
}

fn cleanup_mod_wrappers(editor_files: &Path, filter: &str, report: &mut CleanupReport) {
    let metadata = match fs::symlink_metadata(editor_files) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
        Err(error) => {
            report.warnings.push(format!(
                "cleanup: cannot read {}: {error}",
                editor_files.display()
            ));
            return;
        }
    };
    if is_link_or_reparse(&metadata) {
        report.warnings.push(format!(
            "cleanup: refusing to traverse link/reparse point {}",
            editor_files.display()
        ));
        return;
    }
    if !metadata.is_dir() {
        report.warnings.push(format!(
            "cleanup: {} is not a directory",
            editor_files.display()
        ));
        return;
    }
    let filter_needle = filter.replace('/', "\\").to_lowercase();
    let mut pending = vec![editor_files.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for (name, path) in sorted_directory_entries(&directory, report) {
            let metadata = match fs::symlink_metadata(&path) {
                Ok(metadata) => metadata,
                Err(error) => {
                    report
                        .warnings
                        .push(format!("cleanup: cannot read {}: {error}", path.display()));
                    continue;
                }
            };
            if is_link_or_reparse(&metadata) {
                report.warnings.push(format!(
                    "cleanup: skipping link/reparse entry {}",
                    path.display()
                ));
                continue;
            }
            if metadata.is_dir() {
                pending.push(path);
                continue;
            }
            if !metadata.is_file() || !cleanup_wildcard_matches(&name, MOD_WRAPPER_PATTERN) {
                continue;
            }
            if !filter_needle.is_empty() {
                let full_path = path.to_string_lossy().replace('/', "\\").to_lowercase();
                if !full_path.contains(&filter_needle) {
                    continue;
                }
            }
            match fs::remove_file(&path) {
                Ok(()) => report.mod_wrappers_deleted += 1,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => report.warnings.push(format!(
                    "cleanup: cannot remove {}: {error}",
                    path.display()
                )),
            }
        }
    }
}

fn cleanup_temp_files(temp_dir: &Path, delete_cache: bool, report: &mut CleanupReport) {
    let metadata = match fs::symlink_metadata(temp_dir) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
        Err(error) => {
            report.warnings.push(format!(
                "cleanup: cannot read {}: {error}",
                temp_dir.display()
            ));
            return;
        }
    };
    if is_link_or_reparse(&metadata) {
        report.warnings.push(format!(
            "cleanup: refusing to clean through link/reparse point {}",
            temp_dir.display()
        ));
        return;
    }
    if !metadata.is_dir() {
        report.warnings.push(format!(
            "cleanup: {} is not a directory",
            temp_dir.display()
        ));
        return;
    }
    let quick_suffix = format!(".{}", QUICK_SAVE_EXTENSION);
    let cache_suffix = format!(".{}", CACHE_FILE_EXTENSION);
    for (name, path) in sorted_directory_entries(temp_dir, report) {
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) => {
                report
                    .warnings
                    .push(format!("cleanup: cannot read {}: {error}", path.display()));
                continue;
            }
        };
        if is_link_or_reparse(&metadata) {
            report.warnings.push(format!(
                "cleanup: skipping link/reparse entry {}",
                path.display()
            ));
            continue;
        }
        if !metadata.is_file() {
            continue;
        }
        let lower = name.to_lowercase();
        let is_quick = lower.ends_with(&quick_suffix);
        let is_cache = delete_cache && lower.ends_with(&cache_suffix);
        if !is_quick && !is_cache {
            continue;
        }
        match fs::remove_file(&path) {
            Ok(()) => {
                if is_quick {
                    report.quick_files_deleted += 1;
                } else {
                    report.cache_files_deleted += 1;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => report.warnings.push(format!(
                "cleanup: cannot remove {}: {error}",
                path.display()
            )),
        }
    }
}

// ---------------------------------------------------------------------------
// <ModTool> block: loader (LOADMODTOOLDATA 48852–49039)
// ---------------------------------------------------------------------------

/// Parsed `ModToolVersion` (48867–48880).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ModToolVersionDate {
    /// Four-digit year (`$YEAR`).
    pub year: i32,
    /// Month `1..=12` (`$MONTH`).
    pub month: u32,
    /// Day `1..=31` (`$DAY`).
    pub day: u32,
}

impl ModToolVersionDate {
    /// Build a version date.
    pub const fn new(year: i32, month: u32, day: u32) -> Self {
        Self { year, month, day }
    }

    /// Convert `DD.MM.YYYY` (exactly three dot-separated numeric parts) to a
    /// date (48873–48880). Anything else returns `None`, which makes the date
    /// comparisons false like a failing `_DATEDIFF`.
    pub fn from_dot_version(version: &str) -> Option<Self> {
        let parts: Vec<&str> = version.split('.').collect();
        if parts.len() != 3 {
            return None;
        }
        let day: u32 = parts[0].trim().parse().ok()?;
        let month: u32 = parts[1].trim().parse().ok()?;
        let year: i32 = parts[2].trim().parse().ok()?;
        if year <= 0 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return None;
        }
        Some(Self { year, month, day })
    }
}

/// `ModToolMenu` action token (48900–48907).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuAction {
    /// `"prev"` → `$FLAG = 0`.
    Prev,
    /// `"next"` → `$FLAG = 1`.
    Next,
    /// `"replace"` → `$FLAG = 2`.
    Replace,
}

impl MenuAction {
    /// Source token written into `$MENUSTRING` (`prev`/`next`/`replace`).
    pub const fn token(self) -> &'static str {
        match self {
            MenuAction::Prev => "prev",
            MenuAction::Next => "next",
            MenuAction::Replace => "replace",
        }
    }

    /// Parse a `$MENUSTRING` action token (AutoIt `Switch` is
    /// case-insensitive).
    pub fn parse(token: &str) -> Option<Self> {
        let trimmed = token.trim();
        if trimmed.eq_ignore_ascii_case("prev") {
            Some(MenuAction::Prev)
        } else if trimmed.eq_ignore_ascii_case("next") {
            Some(MenuAction::Next)
        } else if trimmed.eq_ignore_ascii_case("replace") {
            Some(MenuAction::Replace)
        } else {
            None
        }
    }
}

/// One parsed `ModToolMenu` entry (`prev;MENUGUID;ENTRYGUID[;DEFPOS]`,
/// 48900–48916).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModToolMenuEntry {
    /// Action flag (`$FLAG`).
    pub action: MenuAction,
    /// Menu GUID (`$MENUGUID`).
    pub menu_guid: String,
    /// Entry GUID (`$ENTRYGUID`).
    pub entry_guid: String,
    /// Default position (`$DEFPOS`; `"1"` when the 3-field legacy format has
    /// no position column, 48910).
    pub default_position: String,
}

/// Parse a `ModToolMenu` string (`48900–48916`).
///
/// `fields` is 4 for current mods or 3 for old mods (`MENUITEMCOUNT = 3`).
/// Unlike the original, a token count that is not a multiple of `fields` and
/// an unknown action are errors instead of silently dropping data / keeping
/// the previous `$FLAG`.
pub fn parse_menu_string(menu: &str, fields: usize) -> Result<Vec<ModToolMenuEntry>, String> {
    if fields != 3 && fields != 4 {
        return Err(format!("menu field count must be 3 or 4, got {fields}"));
    }
    if menu.is_empty() {
        return Ok(Vec::new());
    }
    let tokens: Vec<&str> = menu.split(';').collect();
    if !tokens.len().is_multiple_of(fields) {
        return Err(format!(
            "ModToolMenu {menu:?} has {} fields, not a multiple of {fields}",
            tokens.len()
        ));
    }
    let mut entries = Vec::with_capacity(tokens.len() / fields);
    for (index, chunk) in tokens.chunks(fields).enumerate() {
        let action_token = chunk[0].trim();
        let Some(action) = MenuAction::parse(action_token) else {
            return Err(format!(
                "ModToolMenu entry {}: unknown action {action_token:?}",
                index + 1
            ));
        };
        let menu_guid = chunk[1].trim().to_owned();
        let entry_guid = chunk[2].trim().to_owned();
        let default_position = if fields == 4 {
            chunk[3].trim().to_owned()
        } else {
            "1".to_owned()
        };
        entries.push(ModToolMenuEntry {
            action,
            menu_guid,
            entry_guid,
            default_position,
        });
    }
    Ok(entries)
}

/// Parsed `<ModTool>` block of an exported `assets.xml` (`LOADMODTOOLDATA`,
/// 48852–49039).
///
/// `data` uses the same [`ModToolData`] type as the writer
/// (`SAVEMODTOOLDATA`), so a loaded block can be passed back to
/// [`apply_modtool_data_to_xml`] / [`write_modtool_data_file`].
#[derive(Debug, Clone)]
pub struct ModToolBlock {
    /// `//Values/Standard/GUID` of the asset (48857–48862).
    pub asset_guid: String,
    /// Parsed `<ModTool>` children (absent optional tags stay `None`/empty).
    pub data: ModToolData,
    /// Effective `$LOADEDVERSION`: `ModToolVersion` or
    /// [`DEFAULT_LOADED_VERSION`] (48867–48872).
    pub loaded_version: String,
    /// Parsed `DD.MM.YYYY` version date (48873–48880), if any.
    pub version_date: Option<ModToolVersionDate>,
    /// True when the old-version warning condition holds (`< 2022/06/12` and
    /// mod-range asset GUID, 48886–48890).
    pub old_version_warning: bool,
    /// Number of `;`-separated fields per `ModToolMenu` entry (`3` when
    /// [`old_version_warning`](Self::old_version_warning), else `4`).
    pub menu_fields: usize,
    /// Parsed `ModToolMenu` entries in order.
    pub menu: Vec<ModToolMenuEntry>,
    /// True when `ModToolItemOrigin` uses the weight-less legacy format
    /// (version `< 2022/09/08`, 48980).
    pub origins_legacy_format: bool,
}

fn modtool_data_eq(left: &ModToolData, right: &ModToolData) -> bool {
    left.version == right.version
        && left.menu_string == right.menu_string
        && left.trigger_state == right.trigger_state
        && left.regions == right.regions
        && left.author == right.author
        && left.product_lists == right.product_lists
        && left.effect_lists == right.effect_lists
        && left.tiers == right.tiers
        && left.production_chain == right.production_chain
        && left.item_harbour_activity == right.item_harbour_activity
        && left.item_origins == right.item_origins
        && left.item_craftable == right.item_craftable
}

impl PartialEq for ModToolBlock {
    fn eq(&self, other: &Self) -> bool {
        self.asset_guid == other.asset_guid
            && modtool_data_eq(&self.data, &other.data)
            && self.loaded_version == other.loaded_version
            && self.version_date == other.version_date
            && self.old_version_warning == other.old_version_warning
            && self.menu_fields == other.menu_fields
            && self.menu == other.menu
            && self.origins_legacy_format == other.origins_legacy_format
    }
}

impl Eq for ModToolBlock {}

impl ModToolBlock {
    /// A mod without the `<ModTool>` block (48867-48890).
    pub(crate) fn without_data(guid: &str) -> Self {
        let own = autoit_int(guid) >= i64::from(BASE_GUID_LOWEST);
        Self {
            asset_guid: guid.to_owned(),
            data: ModToolData::default(),
            loaded_version: DEFAULT_LOADED_VERSION.to_owned(),
            version_date: ModToolVersionDate::from_dot_version(DEFAULT_LOADED_VERSION),
            old_version_warning: own,
            menu_fields: if own { 3 } else { 4 },
            menu: Vec::new(),
            origins_legacy_format: true,
        }
    }
}

fn child_text_trimmed(doc: &Document, parent: NodeId, name: &str) -> Option<String> {
    doc.child(parent, name).map(|node| {
        doc.text_content(node)
            .map(|text| text.trim().to_owned())
            .unwrap_or_default()
    })
}

fn parse_pairs(value: &str, tag: &str) -> Result<Vec<(String, String)>, String> {
    if value.is_empty() {
        return Ok(Vec::new());
    }
    let tokens: Vec<&str> = value.split(';').map(str::trim).collect();
    if !tokens.len().is_multiple_of(2) {
        return Err(format!(
            "{tag} has an odd number of ';'-separated fields ({}): {value:?}",
            tokens.len()
        ));
    }
    Ok(tokens
        .chunks(2)
        .map(|pair| (pair[0].to_owned(), pair[1].to_owned()))
        .collect())
}

fn parse_list(value: &str) -> Vec<String> {
    if value.is_empty() {
        return Vec::new();
    }
    value
        .split(';')
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .collect()
}

/// First `//Values/Standard/GUID` value in document order (48857).
fn first_values_guid(doc: &Document, root: NodeId) -> Option<String> {
    let mut candidates: Vec<NodeId> = Vec::new();
    if doc.name(root) == Some("Values") {
        candidates.push(root);
    }
    candidates.extend(doc.descendants_named(root, "Values"));
    for values in candidates {
        let Some(node) = doc.find_path(values, &["Standard", "GUID"]) else {
            continue;
        };
        let guid = doc
            .text_content(node)
            .map(|text| text.trim().to_owned())
            .unwrap_or_default();
        if !guid.is_empty() {
            return Some(guid);
        }
    }
    None
}

fn first_modop_node(doc: &Document, root: NodeId) -> Option<NodeId> {
    if doc.name(root) == Some("ModOp") {
        Some(root)
    } else {
        doc.descendants_named(root, "ModOp").next()
    }
}

fn parse_modtool_document(document: &Document) -> Result<Option<ModToolBlock>, String> {
    let Some(root) = document.root_element() else {
        return Err("assets XML has no root element".to_owned());
    };
    let Some(asset_guid) = first_values_guid(document, root) else {
        return Err(
            "assets XML has no //Values/Standard/GUID (LOADMODTOOLDATA abort path, 48857–48861)"
                .to_owned(),
        );
    };
    let modtool = first_modop_node(document, root)
        .and_then(|modop| document.child(modop, "Asset"))
        .and_then(|asset| document.child(asset, "ModTool"));
    let Some(modtool) = modtool else {
        return Ok(None);
    };

    let mut data = ModToolData::default();
    let version_tag = child_text_trimmed(document, modtool, "ModToolVersion");
    let loaded_version = version_tag
        .clone()
        .unwrap_or_else(|| DEFAULT_LOADED_VERSION.to_owned());
    data.version = version_tag;
    let version_date = ModToolVersionDate::from_dot_version(&loaded_version);
    let gte_base = autoit_int(&asset_guid) >= i64::from(BASE_GUID_LOWEST);
    let old_version_warning =
        version_date.is_some_and(|date| date < OLD_VERSION_WARNING_CUTOFF) && gte_base;
    let origins_legacy_format = version_date.is_some_and(|date| date < ITEM_ORIGIN_WEIGHT_CUTOFF);
    let menu_fields = if old_version_warning { 3 } else { 4 };

    if let Some(menu_string) = child_text_trimmed(document, modtool, "ModToolMenu") {
        data.menu_string = Some(menu_string.clone());
    }
    if let Some(trigger) = child_text_trimmed(document, modtool, "ModToolTrigger") {
        let state = parse_modtool_trigger_string(&trigger)
            .map_err(|error| format!("ModToolTrigger {trigger:?}: {error}"))?;
        data.trigger_state = Some(state);
    }
    if let Some(regions) = child_text_trimmed(document, modtool, "ModToolRegions") {
        data.regions = Some(regions);
    }
    if let Some(author) = child_text_trimmed(document, modtool, "ModToolAuthor") {
        data.author = Some(author);
    }
    if let Some(value) = child_text_trimmed(document, modtool, "ModToolProductList") {
        data.product_lists = parse_pairs(&value, "ModToolProductList")?;
    }
    if let Some(value) = child_text_trimmed(document, modtool, "ModToolEffectList") {
        data.effect_lists = parse_list(&value);
    }
    if let Some(value) = child_text_trimmed(document, modtool, "ModToolTiers") {
        let tiers: Vec<String> = if value.is_empty() {
            Vec::new()
        } else {
            value
                .split(';')
                .map(|tier| tier.trim().to_owned())
                .collect()
        };
        data.tiers = Some(tiers);
    }
    if let Some(chain) = child_text_trimmed(document, modtool, "ModToolProductionChain") {
        data.production_chain = Some(chain);
    }
    if let Some(value) = child_text_trimmed(document, modtool, "ModToolItemHarbourActivity") {
        data.item_harbour_activity = parse_list(&value);
    }
    if let Some(value) = child_text_trimmed(document, modtool, "ModToolItemOrigin") {
        if origins_legacy_format {
            data.item_origins = parse_list(&value)
                .into_iter()
                .map(|guid| (guid, String::new()))
                .collect();
        } else {
            data.item_origins = parse_pairs(&value, "ModToolItemOrigin")?;
        }
    }
    if let Some(value) = child_text_trimmed(document, modtool, "ModToolItemCraftable") {
        let parts: Vec<&str> = value.split(';').map(str::trim).collect();
        if parts.len() == 2 {
            data.item_craftable = Some((parts[0] == "1", parts[1] == "1"));
        }
    }
    let menu = match data.menu_string.as_deref() {
        Some(menu_string) if !menu_string.is_empty() => {
            parse_menu_string(menu_string, menu_fields)?
        }
        _ => Vec::new(),
    };

    Ok(Some(ModToolBlock {
        asset_guid,
        data,
        loaded_version,
        version_date,
        old_version_warning,
        menu_fields,
        menu,
        origins_legacy_format,
    }))
}

/// Parse the `<ModTool>` block of an exported `assets.xml` text
/// (`LOADMODTOOLDATA`, 48852–49039).
///
/// * `Ok(None)`: the XML is well formed and has `//Values/Standard/GUID`, but
///   the first `<ModOp>/<Asset>` has no `<ModTool>` child (nothing to
///   restore).
/// * `Err`: invalid XML, no `//Values/Standard/GUID` (source abort path
///   48857–48861), or a malformed known `<ModTool>` child.
pub fn parse_modtool_data(xml: &str) -> Result<Option<ModToolBlock>, String> {
    let document = Document::parse(xml).map_err(|error| format!("invalid assets XML: {error}"))?;
    parse_modtool_document(&document)
}

/// Load and parse the `<ModTool>` block of an `assets.xml` file
/// (`LOADMODTOOLDATA($INFILE)`, 48852–49039).
pub fn load_modtool_data(path: &Path) -> Result<Option<ModToolBlock>, String> {
    let bytes =
        fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let document = Document::parse_bytes(&bytes)
        .map_err(|error| format!("invalid assets XML {}: {error}", path.display()))?;
    parse_modtool_document(&document)
}

/// Render the `<ModTool>` block for `editor` (reuses
/// `modtool_features::export::modtool_xml`, 48744–48849).
pub fn modtool_block_xml(editor: LegacyEditor, data: &ModToolData, default_author: &str) -> String {
    export::modtool_xml(editor, data, default_author)
}

/// `SAVEMODTOOLDATA($OUTFILE, $MENUSTRING)` (48733–48851) in memory: replace
/// (or create) the `<ModTool>` child of the first `<ModOp>/<Asset>` in
/// `assets_xml`, validate the result with
/// `crate::packaging::validate_export_modops` and return the updated XML plus
/// the compatibility lint notes.
pub fn apply_modtool_data_to_xml(
    assets_xml: &str,
    editor: LegacyEditor,
    data: &ModToolData,
    default_author: &str,
) -> Result<(String, Vec<String>), String> {
    let updated = export_write_modtool_data(assets_xml, editor, data, default_author)
        .map_err(|error| format!("SAVEMODTOOLDATA failed: {error}"))?;
    let notes = packaging::validate_export_modops(&updated)
        .map_err(|error| format!("SAVEMODTOOLDATA result is invalid: {error}"))?;
    Ok((updated, notes))
}

/// Report from [`write_modtool_data_file`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModToolWriteReport {
    /// File that was replaced (`$OUTFILE`).
    pub path: PathBuf,
    /// Bytes written (UTF-8).
    pub bytes: u64,
    /// Compatibility lint notes from `validate_export_modops` (non-fatal).
    pub notes: Vec<String>,
    /// The rendered `<ModTool>` fragment returned by
    /// [`modtool_block_xml`] (the copy inserted into the file is re-indented
    /// by the DOM writer, so its whitespace may differ).
    pub block_xml: String,
}

/// `SAVEMODTOOLDATA($OUTFILE, $MENUSTRING)` on an `assets.xml` file
/// (48733–48851): replace the `<ModTool>` block of the existing file,
/// validate the document (`crate::packaging::validate_export_modops`) and
/// replace the file atomically.
///
/// * `path` must be an existing regular file (the source opens it with
///   `_XMLFILEOPEN`; missing files were reported with `SHOWINFOMSG("ERROR",
///   "SaveModToolData: " & $OUTFILE)`). UTF-8 input is used directly; a
///   declared legacy encoding (ISO-8859-1 / Windows-1252) is decoded through
///   the tolerant DOM and rewritten as UTF-8.
/// * Symlink/reparse targets are refused.
/// * `data.trigger_state = None` writes the always-true default
///   (`3;;;;;;;;`), `data.author = None` uses `default_author`, factory
///   `tiers = None` writes fourteen zeros and item `item_craftable = None`
///   writes `0;0`, exactly like `export::modtool_xml`.
pub fn write_modtool_data_file(
    path: &Path,
    editor: LegacyEditor,
    data: &ModToolData,
    default_author: &str,
) -> Result<ModToolWriteReport, String> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    if is_link_or_reparse(&metadata) {
        return Err(format!(
            "refusing to write through link/reparse point {}",
            path.display()
        ));
    }
    if !metadata.is_file() {
        return Err(format!(
            "{} is not a regular file (SaveModToolData needs an existing assets.xml)",
            path.display()
        ));
    }
    let bytes =
        fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => {
            // Declared legacy encodings (ISO-8859-1 / Windows-1252) decode
            // through the tolerant DOM; undecodable bytes are an error.
            let bytes = error.into_bytes();
            let document = Document::parse_bytes(&bytes).map_err(|parse_error| {
                format!(
                    "cannot decode {} (not UTF-8 and not a declared legacy encoding): {parse_error}",
                    path.display()
                )
            })?;
            normalize_declaration_encoding(document.source())
        }
    };
    let (updated, notes) = apply_modtool_data_to_xml(&text, editor, data, default_author)?;
    write_atomic(path, updated.as_bytes())?;
    Ok(ModToolWriteReport {
        path: path.to_path_buf(),
        bytes: updated.len() as u64,
        notes,
        block_xml: modtool_block_xml(editor, data, default_author),
    })
}

// ---------------------------------------------------------------------------
// Combined LOADMODTOOLDATA + DEFLOAD restore (48852–49039, 49038)
// ---------------------------------------------------------------------------

/// Combined restore result of `LOADMODTOOLDATA` plus its trailing `DEFLOAD()`
/// (48852–49039, 49038).
#[derive(Debug, Clone, PartialEq)]
pub struct QuickSaveState {
    /// Quick-save family (`$APPMODE`) used for the `DEFLOAD()` step.
    pub kind: QuickSaveKind,
    /// Parsed `<ModTool>` block of the assets XML, if present.
    pub block: Option<ModToolBlock>,
    /// Consumed `Temp\<editor>.quick` state, if one was pending.
    pub quick: Option<QuickSave>,
}

impl Eq for QuickSaveState {}

/// `LOADMODTOOLDATA($INFILE)` + trailing `DEFLOAD()` (48852–49039): parse
/// the `<ModTool>` block of `assets_xml` and consume the pending quick file
/// of `kind`.
///
/// If `assets_xml` cannot be read/parsed or has no `//Values/Standard/GUID`,
/// `Err` is returned and the quick file is left untouched (the source returns
/// before reaching `DEFLOAD()`). A missing `<ModTool>` block still consumes
/// the quick file, exactly like `LOADMODTOOLDATA` (which only returns early
/// on the GUID check).
pub fn restore_editor_state(
    workspace: &QuickSaveWorkspace,
    kind: QuickSaveKind,
    assets_xml: &Path,
) -> Result<QuickSaveState, String> {
    let block = load_modtool_data(assets_xml)?;
    let quick = consume_quick(workspace, kind)?;
    Ok(QuickSaveState { kind, block, quick })
}

/// In-memory variant of [`restore_editor_state`] for editors that hold the
/// exported `assets.xml` text instead of a file path.
pub fn restore_editor_state_from_xml(
    workspace: &QuickSaveWorkspace,
    kind: QuickSaveKind,
    assets_xml: &str,
) -> Result<QuickSaveState, String> {
    let block = parse_modtool_data(assets_xml)?;
    let quick = consume_quick(workspace, kind)?;
    Ok(QuickSaveState { kind, block, quick })
}

// ---------------------------------------------------------------------------
// SAVELANGUAGES / ADDTHISTEXT (53360–53364, 53899–53958)
// ---------------------------------------------------------------------------

/// Empty `SAVELANGUAGE` document (53913–53955 when no mod-range entry exists).
fn empty_language_modops_xml() -> String {
    "<ModOps>\n  <ModOp Type=\"add\" Path=\"/TextExport/Texts\">\n\t</ModOp>\n</ModOps>\n"
        .to_owned()
}

/// `ADDTHISTEXT($GUID, $GUID_D)` (53360–53364): pending name/description
/// [texts](TextEntry) in source order (name under `name_guid`, description
/// under `description_guid`).
pub fn pending_text_entries(
    name_guid: &str,
    name: &str,
    description_guid: &str,
    description: &str,
) -> Vec<TextEntry> {
    vec![
        TextEntry::new(name_guid, name),
        TextEntry::new(description_guid, description),
    ]
}

/// `ADDTHISTEXT($GUID, $GUID_D)` dictionary update (53360–53364): store the
/// object name under `name_guid` and the description under
/// `description_guid` in `$ODICTIONARY`
/// (`GameTextDictionary::add_this_text`).
pub fn apply_add_this_text(
    dictionary: &mut GameTextDictionary,
    name_guid: &str,
    name: &str,
    description_guid: &str,
    description: &str,
) {
    dictionary.add_this_text(name_guid, description_guid, name, description);
}

/// True when `document` is exactly the legacy `SAVELANGUAGE` text patch:
/// `<ModOps>` with one or more `<ModOp Type="add" Path="/TextExport/Texts">`
/// children, each containing only `<Text><GUID>…</GUID><Text>…</Text></Text>`
/// entries with numeric GUIDs. Only this shape is allowed to carry
/// `validate_export_modops`' `MissingGuid` finding (deviation 12).
fn is_legacy_text_modops(document: &ModOpsDocument) -> bool {
    let doc = document.document();
    let Some(root) = doc.root_element() else {
        return false;
    };
    if doc.name(root) != Some("ModOps") {
        return false;
    }
    let mut ops = 0usize;
    for child in doc.child_elements(root) {
        if doc.name(child) != Some("ModOp") {
            return false;
        }
        ops += 1;
        if doc.attr(child, "Type").as_deref() != Some("add") {
            return false;
        }
        if doc.attr(child, "Path").as_deref() != Some("/TextExport/Texts") {
            return false;
        }
        for node in doc.child_elements(child) {
            if doc.name(node) != Some("Text") {
                return false;
            }
            let (Some(guid_node), Some(text_node)) =
                (doc.child(node, "GUID"), doc.child(node, "Text"))
            else {
                return false;
            };
            if doc
                .child_elements(node)
                .any(|entry| Some(entry) != Some(guid_node) && Some(entry) != Some(text_node))
            {
                return false;
            }
            let guid = doc.text_content(guid_node).unwrap_or_default();
            if guid.trim().parse::<u64>().is_err() {
                return false;
            }
        }
    }
    ops > 0
}

/// Validate a generated `texts_<lang>.xml` document with
/// `crate::packaging::validate_export_modops`.
///
/// The legacy `SAVELANGUAGE` ModOp has no `GUID` attribute (53914), which the
/// asset-oriented validator reports as `MissingGuid`; that single finding is
/// accepted for the exact legacy text-patch shape and returned as a note.
/// Any other finding is an error.
fn validate_language_modops(xml: &str) -> Result<Vec<String>, String> {
    match packaging::validate_export_modops(xml) {
        Ok(notes) => Ok(notes),
        Err(error) => {
            let Ok(document) = ModOpsDocument::parse(xml) else {
                return Err(error);
            };
            let errors: Vec<_> = document.errors().collect();
            if document.root_name() == Some("ModOps")
                && !errors.is_empty()
                && errors
                    .iter()
                    .all(|issue| issue.code == IssueCode::MissingGuid)
                && is_legacy_text_modops(&document)
            {
                Ok(vec![format!(
                    "SAVELANGUAGE text ModOp has no GUID attribute (legacy format, 53914); validate_export_modops reports MissingGuid ({error}) and the legacy /TextExport/Texts patch shape is accepted"
                )])
            } else {
                Err(error)
            }
        }
    }
}

/// Report from [`save_languages`] (`SAVELANGUAGES`, 53899–53907).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveLanguagesReport {
    /// Directory that received `texts_<lang>.xml`.
    pub gui_dir: PathBuf,
    /// Written files in language-list order.
    pub files: Vec<PathBuf>,
    /// Number of `<Text>` entries written into each file (mod-range GUIDs
    /// with non-empty text).
    pub entries_written: usize,
    /// Input entries filtered out (GUID below `$G_BASEGUIDLOWEST` or empty
    /// text, 53921–53932 / packaging rule).
    pub skipped_entries: usize,
    /// Validation notes (includes the legacy `MissingGuid` note of the
    /// GUID-less SAVELANGUAGE ModOp).
    pub notes: Vec<String>,
}

fn requested_languages(languages: Option<&[Language]>) -> Result<Vec<Language>, String> {
    let list: Vec<Language> = match languages {
        Some(selected) => selected.to_vec(),
        None => Language::ALL.to_vec(),
    };
    let mut seen = BTreeSet::new();
    for language in &list {
        if !seen.insert(language.text_file_name()) {
            return Err(format!(
                "duplicate language {} in SAVELANGUAGES request",
                language.text_file_name()
            ));
        }
    }
    Ok(list)
}

/// Render the `SAVELANGUAGE` ModOps body for `entries` without writing
/// (`texts_modops_xml`, or the empty legacy document when no mod-range entry
/// exists).
pub fn render_language_modops(entries: &[TextEntry]) -> String {
    packaging::texts_modops_xml(entries).unwrap_or_else(empty_language_modops_xml)
}

/// `SAVELANGUAGES` / `SAVELANGUAGE` (53899–53958): write
/// `texts_<lang>.xml` for the selected languages (`None` = all eleven
/// `$G_LANGUAGE_TEXTFILES`) into `gui_dir` (created when missing).
///
/// Entries follow the `SAVELANGUAGE` rules enforced by
/// `packaging::texts_modops_xml`: GUIDs at or above `$G_BASEGUIDLOWEST`
/// (`1400000000`) with non-empty text are written as `<Text>` children of
/// `Type="add" Path="/TextExport/Texts"`. Every file is validated with
/// [`validate_language_modops`] (which calls
/// `crate::packaging::validate_export_modops`) and replaced atomically.
///
/// `languages = Some(&[])` writes nothing and returns an empty report;
/// duplicate languages are rejected. The Vehicle editor's skin rows
/// (`SAVELANGUAGE` 53933–53953) are computed by
/// `modtool_features::export::vehicle_skin_language_entries` and passed as
/// extra `entries`.
pub fn save_languages(
    gui_dir: &Path,
    entries: &[TextEntry],
    languages: Option<&[Language]>,
) -> Result<SaveLanguagesReport, String> {
    let selected = requested_languages(languages)?;
    let written = packaging::mod_text_entries(entries).len();
    let skipped_entries = entries.len().saturating_sub(written);
    let xml = render_language_modops(entries);
    let notes = validate_language_modops(&xml)?;
    let mut report = SaveLanguagesReport {
        gui_dir: gui_dir.to_path_buf(),
        files: Vec::with_capacity(selected.len()),
        entries_written: written,
        skipped_entries,
        notes,
    };
    if selected.is_empty() {
        return Ok(report);
    }
    ensure_regular_dir(gui_dir, "language text directory")?;
    for language in selected {
        let target = gui_dir.join(language.text_file_name());
        write_atomic(&target, xml.as_bytes())?;
        report.files.push(target);
    }
    Ok(report)
}

/// One loaded `texts_<lang>.xml` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedLanguageFile {
    /// Basename (`texts_english.xml`, …).
    pub file_name: String,
    /// Full path that was read.
    pub path: PathBuf,
    /// `<Text>` entries in document order.
    pub entries: Vec<TextEntry>,
}

/// Result of [`load_languages`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoadedLanguages {
    /// Loaded files in requested language order.
    pub files: Vec<LoadedLanguageFile>,
}

impl LoadedLanguages {
    /// Loaded file by basename (`texts_english.xml`).
    pub fn file(&self, file_name: &str) -> Option<&LoadedLanguageFile> {
        self.files.iter().find(|file| file.file_name == file_name)
    }

    /// Entries of the first requested file (`languages[0]` or English for
    /// `None`).
    pub fn first(&self) -> Option<&LoadedLanguageFile> {
        self.files.first()
    }
}

/// Parse one `texts_<lang>.xml` written in the `SAVELANGUAGE` ModOps format
/// (`<ModOps><ModOp Type="add" Path="/TextExport/Texts"><Text><GUID>…</GUID>
/// <Text>…</Text></Text></ModOp></ModOps>`).
///
/// Missing/unreadable files, invalid XML, a root other than `<ModOps>`, and
/// `<Text>` entries without a `<GUID>`/`<Text>` child are errors.
pub fn load_language_file(path: &Path) -> Result<Vec<TextEntry>, String> {
    let bytes =
        fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let document = Document::parse_bytes(&bytes)
        .map_err(|error| format!("invalid language XML {}: {error}", path.display()))?;
    let Some(root) = document.root_element() else {
        return Err(format!("{} has no root element", path.display()));
    };
    if document.name(root) != Some("ModOps") {
        return Err(format!(
            "{} root is <{}>, expected <ModOps> (SAVELANGUAGE format)",
            path.display(),
            document.name(root).unwrap_or("")
        ));
    }
    let mut entries = Vec::new();
    for modop in document.children_named(root, "ModOp") {
        for node in document.children_named(modop, "Text") {
            let Some(guid_node) = document.child(node, "GUID") else {
                return Err(format!(
                    "{}: <Text> entry has no <GUID> child",
                    path.display()
                ));
            };
            let Some(text_node) = document.child(node, "Text") else {
                return Err(format!(
                    "{}: <Text> entry has no inner <Text> child",
                    path.display()
                ));
            };
            let guid = document
                .text_content(guid_node)
                .map(|text| text.trim().to_owned())
                .unwrap_or_default();
            if guid.is_empty() {
                return Err(format!(
                    "{}: <Text> entry has an empty <GUID>",
                    path.display()
                ));
            }
            let text = document
                .text_content(text_node)
                .map(|text| text.into_owned())
                .unwrap_or_default();
            entries.push(TextEntry::new(guid, text));
        }
    }
    Ok(entries)
}

/// Load `texts_<lang>.xml` for the selected languages (`None` = all eleven
/// `$G_LANGUAGE_TEXTFILES`) from `gui_dir`.
///
/// Every requested file must exist and parse; missing or malformed files
/// return `Err` naming the file. `Some(&[])` returns an empty report.
pub fn load_languages(
    gui_dir: &Path,
    languages: Option<&[Language]>,
) -> Result<LoadedLanguages, String> {
    let selected = requested_languages(languages)?;
    let mut files = Vec::with_capacity(selected.len());
    for language in selected {
        let file_name = language.text_file_name().to_owned();
        let path = gui_dir.join(&file_name);
        let entries = load_language_file(&path)?;
        files.push(LoadedLanguageFile {
            file_name,
            path,
            entries,
        });
    }
    Ok(LoadedLanguages { files })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_date_parses_dot_versions_and_orders_like_datediff() {
        let date = ModToolVersionDate::from_dot_version("24.10.2022").unwrap();
        assert_eq!(date, ModToolVersionDate::new(2022, 10, 24));
        assert!(date > OLD_VERSION_WARNING_CUTOFF);
        assert!(date > ITEM_ORIGIN_WEIGHT_CUTOFF);
        let default = ModToolVersionDate::from_dot_version(DEFAULT_LOADED_VERSION).unwrap();
        assert_eq!(default, ModToolVersionDate::new(2020, 1, 1));
        assert!(default < OLD_VERSION_WARNING_CUTOFF);
        assert_eq!(
            ModToolVersionDate::from_dot_version("2022/06/12"),
            None,
            "slash dates are not dot versions"
        );
        assert_eq!(ModToolVersionDate::from_dot_version("31.13.2022"), None);
        assert_eq!(ModToolVersionDate::from_dot_version("24.10.2022.1"), None);
    }

    #[test]
    fn quick_control_and_list_view_round_trip_lines() {
        let control = QuickControl::new("Edit", 2, "Name", "4", "Name tip");
        assert_eq!(control.key(), "Edit_2");
        let line = control.to_line().unwrap();
        assert_eq!(line, "Edit_2|Name|4|Name tip");
        assert_eq!(QuickControl::parse_line(&line).unwrap(), control);
        assert!(QuickControl::parse_line("Edit_2|Name|4").is_err());
        assert!(QuickControl::parse_line("Edit_x|Name|4|tip").is_err());
        assert!(
            QuickControl::new("Edit", 1, "A|B", "4", "")
                .to_line()
                .is_err()
        );
        assert!(
            QuickControl::new("Edit", 1, "A", "4", "x\ny")
                .to_line()
                .is_err()
        );

        let view = QuickListView {
            instance: 1,
            rows: vec![
                vec!["Name".to_owned(), "GUID".to_owned()],
                vec!["Other".to_owned(), "2".to_owned()],
            ],
        };
        let rendered = view.render().unwrap();
        assert_eq!(rendered, "2\r\nName|GUID\r\nOther|2\r\n");
        assert_eq!(QuickListView::parse(&rendered, 1).unwrap(), view);
        assert!(QuickListView::parse("2\r\nOnly one row\r\n", 1).is_err());
        assert!(
            QuickListView {
                instance: 1,
                rows: vec![vec!["A|B".to_owned()]],
            }
            .render()
            .is_err()
        );
    }

    #[test]
    fn derived_names_follow_the_source_tables() {
        assert_eq!(
            QuickSaveKind::Product.editor(),
            modtool_mods::compiler::LegacyEditor::Product
        );
        assert_eq!(
            QuickSaveKind::from_editor(modtool_mods::compiler::LegacyEditor::Public).file_name(),
            "public.quick"
        );
        assert_eq!(
            QuickSaveKind::parse_file_name("PRODUCTS.QUICK"),
            Some(QuickSaveKind::Product)
        );
        assert_eq!(sorted_mod_folder_name(true, "MyMod"), "_MyMod");
        assert_eq!(sorted_mod_folder_name(false, "MyMod"), "MyMod");
        let path = quick_save_path(Path::new("C:/ModTool"), QuickSaveKind::Factory);
        assert!(path.ends_with("Temp/factories.quick") || path.ends_with("Temp\\factories.quick"));
        assert_eq!(
            quick_listview_path(&path, 2)
                .file_name()
                .unwrap()
                .to_string_lossy(),
            "factories_SysListView32_2.quick"
        );
    }
}
