//! Native Emergency Trigger dialog (`CREATEEMERGENCYGUI`, F41, AutoIt
//! 64325-64453) with the `res/zzzTrigger` mod template workflow (64383-64403)
//! and the list helpers `ASSETSTOLISTVIEW` / `MENUASSETSTOLISTVIEW` /
//! `YARDASSETSTOLISTVIEW` (64254-64324).
//!
//! Source: `_research/autoit/AssetEditor.decoded.au3` (SHA-256
//! `0D2723C6…EF22F716`). Every line number below refers to that file.
//!
//! # AutoIt line map
//!
//! | AutoIt function / branch | Lines | Rust |
//! |---|---|---|
//! | `CREATEEMERGENCYGUI` window + controls | 64325-64378 | [`EmergencyDialog::open`], `form_data_extra::form("F41")` |
//! | `CREATEBACKGROUND` chrome + `$G_LBAUTHOR` | 67740-67783 (call 64332) | F41 rows `F41-I0001`..`F41-I0008` |
//! | `_WINAPI_SETLAYEREDWINDOWATTRIBUTES($MODMANGUI, …)` | 64375 | fixed: window spec colour key applies to `$EMERGENCYGUI` |
//! | `WinSetOnTop($EMERGENCYGUI, "", 1)` | 64378 | always-on-top applied at open |
//! | `$BTCREATEEMERGENCYTRIGGER` | 64383-64403 | [`create_emergency_trigger`], [`EmergencyDialog::handle_event`] |
//! | `$BTADDMANUAL` | 64404-64417 | manual GUID validation + add |
//! | `$BTADDASSET` | 64418-64424 | [`quickload_request_for`] + default `quickload::pick_quickload` (tag 1, mode 0, multi, [`FILTER_ADD_ASSET`]) or `quickload` seam |
//! | `$BTADDMOD` | 64425-64432 | [`quickload_request_for`] + default `quickload::pick_quickload` (tag 1, mode 0, multi, [`FILTER_ADD_MOD`]) + `YARDASSETSTOLISTVIEW` or `quickload` seam |
//! | `$BTADDGROUP` | 64433-64439 | [`quickload_request_for`] + default `quickload::pick_quickload` (tag 4, mode 0, single, [`FILTER_ADD_GROUP`]) or `quickload` seam |
//! | `QUICKLOAD` helper | 46485-46962 | [`QuickLoadPickerRequest`], [`quickload_request_for`], `quickload::pick_quickload` |
//! | `$BTCLEARASSET` | 64440-64441 | clear `$LASSETLIST` |
//! | `$BTDELETEASSET` | 64442-64443 | delete selected rows |
//! | `$BTHELPEMERGENCY` | 64444-64445 | `INFOBOX("#emergency_trigger")` |
//! | `$BTCLOSEMODMAN` | 64446-64450 | close / Esc / `WM_CLOSE` → finished |
//! | `ASSETSTOLISTVIEW` | 64254-64281 | asset rows `TEXTFORID|GUID|Template` (`ProdChain` fallback) |
//! | `MENUASSETSTOLISTVIEW` | 64282-64305 | menu group `//Building` expansion |
//! | `YARDASSETSTOLISTVIEW` | 64306-64324 | mod `//AssemblyOptions/Item/Vehicle` expansion |
//! | `TEXTFORID` | 44854-44868 | [`crate::texts::GameTexts::text_for_id`] |
//! | `FILENAMEWILD` / `FILENAMEFROMID` | 48385-48444 | `export::find_t_all_wrapper` (`EditorFiles/_tAll`) |
//! | `INFOBOX` | 68268-68274 | native F49 `HtmlPanel` (`html_ui::show_info_box`) at `#emergency_trigger` |
//! | `SHOWINFOMSG` | 55457 (calls 64399/64402) | [`EmergencyNotice`] + `notify` (default `message_box`) |
//!
//! # Entry points
//!
//! * [`EmergencyDialog::open`] + [`EmergencyDialog::handle_event`] — the
//!   non-blocking dialog core with real Win32 controls.
//! * [`open_emergency`] — blocking modal helper: creates the dialog hidden
//!   with `owner: Some(parent)` and the source's centred `owner_offset`
//!   (`(1600 - 420) / 2, (692 - 420) / 2`), disables the parent, pumps
//!   messages until Close / Esc / `WM_CLOSE` (a `WM_CLOSE` on the parent
//!   cancels and is re-posted), drops the dialog, re-enables and foregrounds
//!   the parent and returns the final [`EmergencyResult`].
//! * [`create_emergency_trigger`] — pure data workflow for
//!   `$BTCREATEEMERGENCYTRIGGER`: copies the `res/zzzTrigger` template mod to
//!   `<mods_dir>/<sorter>zzzTrigger` (overwriting, like `DirCopy(…, 1)`),
//!   appends one `<Item><Asset>GUID</Asset></Item>` per list row below
//!   `ActionUnlockAsset/UnlockAssets` in `assets.xml` (preserving the
//!   ISO-8859-1 encoding), validates the result with `ModOpsDocument` and
//!   returns the Anno 1800 lint notes of `validate_export_modops`.
//!
//! # Fixed legacy defects / deviations
//!
//! 1. **Wrong window handle in layered attributes** (64375): the source passed
//!    `$MODMANGUI` instead of `$EMERGENCYGUI`; the F41 window spec carries the
//!    magenta colour key and `NativeForm` applies it to the panel itself.
//! 2. **`Int($RES)` manual GUID check** (64405-64407): AutoIt accepted
//!    `"123abc"` as `123` and `" 42"` as `42`. The port accepts only a decimal
//!    integer in `1..=i32::MAX` (trimmed, leading zeros normalised), clears the
//!    input otherwise (source `GUICtrlSetData($IASSETMANUAL, "")`).
//! 3. **Duplicate rows**: `$BTADDMANUAL`, `MENUASSETSTOLISTVIEW` and
//!    `YARDASSETSTOLISTVIEW` never checked `_GUICtrlListView_FindInText`, so
//!    the same GUID could be listed (and unlocked) twice. The port deduplicates
//!    by GUID across every add path (matching `ASSETSTOLISTVIEW`).
//! 4. **`GUICtrlCreateListViewItem` list sorting**: the source style includes
//!    `LVS_SORTASCENDING`; rows are inserted with the same style and the
//!    model mirrors the displayed order.
//! 5. **Existing `UnlockAssets` items**: `DirCopy(..., 1)` overwrites the
//!    template `assets.xml` on every trigger click, so repeated clicks reset
//!    the file and never accumulate duplicates; the port copies the template
//!    files over the destination on every run (same behaviour).
//! 6. **`QUICKLOAD` pickers** (`$BTADDASSET` / `$BTADDMOD` / `$BTADDGROUP`,
//!    64420/64427/64435): [`quickload_request_for`] maps each button to its
//!    source `QUICKLOAD($TITLE, $FILEFILTER, $TAG, $MODE, $PARENT, $SHOWICON,
//!    $MULTI)` parameters as a [`QuickLoadPickerRequest`], and the default
//!    dispatch calls the real in-process blocking `quickload::pick_quickload`
//!    (`pick_quickload_with` with a no-op hook): `$TITLE = ""`, `$MODE = 0`
//!    (GUID result), `$SHOWICON = 1`, `$PARENT = GETPARENTGUI()` (the active
//!    Emergency Trigger dialog hwnd), `editor_files` from the dialog's
//!    `$APPSOURCE`, and the dialog's TEXTFORID dictionary. The
//!    [`EmergencyOptions::with_quickload`] callback remains a test/embedding
//!    seam and takes precedence over the default picker; every dispatched
//!    request is recorded in [`EmergencyDialog::last_picker_request`].
//!    Deviations: the blocking `pick_quickload` API has no `$MULTI` parameter
//!    and its QuickLoad dialog is single-select (`LVS_SINGLESEL`), so the
//!    multi-select asset/mod calls (`$MULTI = 1`, `numsel = -1`) add one GUID
//!    per pick while the seam still accepts `;`-joined lists; `$G_LASTQUICK`
//!    preselection is not carried (`initial = ""`) and `$G_SET_NO_DESAT = 1`
//!    has no effect because QuickLoad does not paint desaturation. The
//!    `$TITLE` argument is stored for diagnostics only (all three F41 calls
//!    pass `""`; the QuickLoad port ignores it). Opening failure is reported
//!    as an honest error notice instead of faking a selection.
//! 7. **`$ODICTPRODCHAINS`** is created empty and never populated in 5.5 (only
//!    read at 64270-64276). The branch is implemented through
//!    [`EmergencyOptions::prod_chains`] (empty by default).
//! 8. **`INFOBOX("#emergency_trigger")`** opens the in-process native F49
//!    `HtmlPanel` (`html_ui::show_info_box`) owned by the dialog, navigable via
//!    `handle_event` and closed by its Close button / `Esc`; a missing help
//!    file produces an honest error notice (no browser fallback).
//! 9. **`SHOWINFOMSG`** is replaced by a stock `message_box` by default
//!    (`notify` seam for tests/embedders).
//! 10. **Missing `mods_dir` / `res/zzzTrigger`**: reported as an honest error
//!     notice; the original concatenated an empty/false `$GGANNOPATH` into a
//!     broken path.
//! 11. **Keyboard**: Esc closes the dialog, Enter adds the manual GUID (the
//!     original had no explicit key handling).
//! 12. **Language switch**: no `RELOADAPP`; [`EmergencyDialog::set_language`]
//!     rebuilds the form in place preserving the rows and input text.
//! 13. **DOM editing instead of MSXML XPath**: the `<Item><Asset>` insertion
//!     uses the tolerant DOM (`modtool-core`) and keeps the template's
//!     `ISO-8859-1` declaration/bytes; the result is validated before writing
//!     (the source wrote the file unchecked and showed two error boxes on
//!     `_XMLCREATECHILDNODE` failures).

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::export::find_t_all_wrapper;
use modtool_mods::{ModOpsDocument, summarize_issues};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HWND_TOPMOST, IsChild, IsWindow, PostMessageW, PostQuitMessage, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SetForegroundWindow, SetWindowPos, WM_CLOSE,
};

use crate::app::APP_TITLE;
use crate::form::{Lang, translate};
use crate::form_data_extra::{self, ExtraFormSpec};
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages};
use crate::resources::Resources;
use crate::texts::GameTexts;

/// Inventory id of the emergency trigger dialog (`CREATEEMERGENCYGUI`).
pub const EMERGENCY_FORM_ID: &str = "F41";
/// `$GUIW = 420` (64328).
pub const EMERGENCY_WINDOW_WIDTH: i32 = 420;
/// `$GUIH = 420` (64329).
pub const EMERGENCY_WINDOW_HEIGHT: i32 = 420;
/// `$G_GUI_W` / `$G_GUI_H` fallback editor shell (55252-55253).
pub const DEFAULT_EDITOR_RECT: (i32, i32, i32, i32) = (0, 0, 1600, 692);
/// Template mod folder below `$APPRES` (`res/zzzTrigger`, 64386).
pub const TEMPLATE_MOD_FOLDER: &str = "zzzTrigger";
/// `data/config/export/main/asset/assets.xml` inside the mod folder (64387).
pub const ASSETS_XML_RELATIVE_PATH: &str = "data/config/export/main/asset/assets.xml";
/// `_tAll` wrapper folder below `EditorFiles` (`$APPSOURCE`, 38551).
pub const T_ALL_FOLDER: &str = "_tAll";
/// Column widths set by `_GUICtrlListView_SetColumnWidth` (64370-64372).
pub const ASSET_LIST_COLUMN_WIDTHS: [i32; 3] = [160, 70, 150];
/// `QUICKLOAD` tag for `$BTADDASSET` / `$BTADDMOD` (64420, 64427).
pub const QUICKLOAD_TAG_ASSET: i32 = 1;
/// `QUICKLOAD` tag for `$BTADDGROUP` (64435).
pub const QUICKLOAD_TAG_GROUP: i32 = 4;
/// `QUICKLOAD` `$MODE` for all three F41 calls (64420/64427/64435): 0 returns
/// GUIDs (`name->guid` is the non-zero mode).
pub const QUICKLOAD_MODE_GUID: i32 = 0;
/// `numsel` for the single-select `$BTADDGROUP` call (`$MULTI = 0`, 64435).
pub const QUICKLOAD_NUMSEL_SINGLE: i32 = 1;
/// `numsel` for the multi-select `$BTADDASSET`/`$BTADDMOD` calls
/// (`$MULTI = 1`, 64420/64427); `-1` = unlimited.
pub const QUICKLOAD_NUMSEL_MULTI: i32 = -1;
/// `$BTADDASSET` filter (64420).
pub const FILTER_ADD_ASSET: &str =
    "_pProductsAll;_tFarmsAll;_tFactoriesAll;_iItemsAll;_sShipsAll;_tPublicAll";
/// `$BTADDMOD` filter (64427).
pub const FILTER_ADD_MOD: &str =
    "_pProductsMODS;_tFarmsMODS;_tFactoriesMODS;_iItemsMODS;_sShipsMODS;_tPublicMODS";
/// `$BTADDGROUP` filter (64435).
pub const FILTER_ADD_GROUP: &str = "_lMenuAll;_lMenuConsumable;_lMenuGoods;_lMenuResidents;_lMenuTown;_lProdChainAll;_lProdChainMODs";

/// Kind of `SHOWINFOMSG` notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    Info,
    Success,
    Error,
}

/// One `SHOWINFOMSG` message shown by the dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmergencyNotice {
    pub kind: NoticeKind,
    pub text: String,
}

/// One row of `$LASSETLIST` (`Asset|GUID|Type`, 64367).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmergencyRow {
    /// `TEXTFORID(GUID)` (column 0).
    pub name: String,
    /// GUID / asset ID (column 1).
    pub guid: String,
    /// `//Template` from the `_tAll` wrapper, `ProdChain`, or empty (column 2).
    pub kind: String,
}

impl EmergencyRow {
    pub fn cells(&self) -> [&str; 3] {
        [&self.name, &self.guid, &self.kind]
    }
}

/// Data inputs of [`create_emergency_trigger`] (`$BTCREATEEMERGENCYTRIGGER`
/// 64383-64403).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmergencyTriggerOptions<'a> {
    /// `$APPRES` (`@ScriptDir\res`) containing the `zzzTrigger` template mod.
    pub res_dir: &'a Path,
    /// `$GGANNOPATH\mods` — the Anno 1800 mods folder receiving
    /// `<sorter>zzzTrigger`.
    pub mods_dir: &'a Path,
    /// `$G_MODTOOL_FIRST != 0` → `SORTER()` = `"_"` (`_zzzTrigger`, default).
    pub modtool_first: bool,
}

/// Result of a successful `$BTCREATEEMERGENCYTRIGGER` run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmergencyTriggerReport {
    /// Final mod folder `<mods_dir>/<sorter>zzzTrigger`.
    pub mod_dir: PathBuf,
    /// Edited `data/config/export/main/asset/assets.xml`.
    pub assets_xml_path: PathBuf,
    /// GUIDs inserted into `UnlockAssets` in list order (deduplicated).
    pub assets: Vec<String>,
    /// Number of template files copied (`DirCopy`).
    pub files_copied: usize,
    /// `ModOpsDocument` accepted the generated XML without errors.
    pub valid_modops: bool,
    /// Anno 1800 ModOps lint notes from `validate_export_modops`.
    pub validation_notes: Vec<String>,
}

/// Errors of [`create_emergency_trigger`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmergencyTriggerError {
    /// `$BTCREATEEMERGENCYTRIGGER` with an empty list (source: "List is empty!").
    EmptyList,
    /// `<res_dir>/zzzTrigger` is missing.
    TemplateMissing(PathBuf),
    /// File system failure.
    Io { path: PathBuf, message: String },
    /// XML parse/validation failure.
    Xml { path: PathBuf, message: String },
    /// The template `assets.xml` has no `ActionUnlockAsset/UnlockAssets` node.
    MissingUnlockAssets(PathBuf),
}

impl fmt::Display for EmergencyTriggerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyList => write!(formatter, "List is empty!"),
            Self::TemplateMissing(path) => write!(
                formatter,
                "Emergency trigger template mod not found: {}",
                path.display()
            ),
            Self::Io { path, message } => {
                write!(formatter, "I/O error for {}: {message}", path.display())
            }
            Self::Xml { path, message } => {
                write!(formatter, "XML error in {}: {message}", path.display())
            }
            Self::MissingUnlockAssets(path) => write!(
                formatter,
                "No ActionUnlockAsset/UnlockAssets node in {}",
                path.display()
            ),
        }
    }
}

impl std::error::Error for EmergencyTriggerError {}

fn io_error(path: &Path, error: impl fmt::Display) -> EmergencyTriggerError {
    EmergencyTriggerError::Io {
        path: path.to_path_buf(),
        message: error.to_string(),
    }
}

fn copy_tree_overwrite(source: &Path, destination: &Path) -> Result<usize, EmergencyTriggerError> {
    fs::create_dir_all(destination).map_err(|error| io_error(destination, error))?;
    let mut entries: Vec<_> = fs::read_dir(source)
        .map_err(|error| io_error(source, error))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| io_error(source, error))?;
    entries.sort_by_key(|entry| entry.file_name());
    let mut copied = 0usize;
    for entry in entries {
        let file_type = entry
            .file_type()
            .map_err(|error| io_error(&entry.path(), error))?;
        let target = destination.join(entry.file_name());
        if file_type.is_dir() {
            copied += copy_tree_overwrite(&entry.path(), &target)?;
        } else if file_type.is_file() {
            fs::copy(entry.path(), &target).map_err(|error| io_error(&target, error))?;
            copied += 1;
        }
    }
    Ok(copied)
}

/// Locate the `UnlockAssets` container edited by `//UnlockAssets`
/// (64392-64397): prefer the one inside `ActionUnlockAsset`, fall back to the
/// first `UnlockAssets` descendant.
fn find_unlock_assets(document: &Document, root: NodeId) -> Option<NodeId> {
    for action in document.descendants_named(root, "ActionUnlockAsset") {
        if let Some(unlock) = document.child(action, "UnlockAssets") {
            return Some(unlock);
        }
    }
    document.descendants_named(root, "UnlockAssets").next()
}

/// `$BTCREATEEMERGENCYTRIGGER` (64383-64403): copy `<res_dir>/zzzTrigger` to
/// `<mods_dir>/<sorter>zzzTrigger` (`DirCopy(..., 1)` overwrite), append
/// `<Item><Asset>GUID</Asset></Item>` under `ActionUnlockAsset/UnlockAssets`
/// for every GUID in list order, validate with `ModOpsDocument` +
/// `validate_export_modops`, and write `assets.xml` in its original encoding.
pub fn create_emergency_trigger(
    options: &EmergencyTriggerOptions<'_>,
    guids: &[String],
) -> Result<EmergencyTriggerReport, EmergencyTriggerError> {
    let mut assets: Vec<String> = Vec::new();
    for raw in guids {
        let guid = raw.trim();
        if guid.is_empty() || assets.iter().any(|existing| existing == guid) {
            continue;
        }
        assets.push(guid.to_owned());
    }
    if assets.is_empty() {
        return Err(EmergencyTriggerError::EmptyList);
    }
    let template_dir = options.res_dir.join(TEMPLATE_MOD_FOLDER);
    if !template_dir.is_dir() {
        return Err(EmergencyTriggerError::TemplateMissing(template_dir));
    }
    let folder_name = format!(
        "{}{}",
        if options.modtool_first { "_" } else { "" },
        TEMPLATE_MOD_FOLDER
    );
    let mod_dir = options.mods_dir.join(folder_name);
    if mod_dir.is_file() {
        return Err(EmergencyTriggerError::Io {
            path: mod_dir,
            message: "destination mod path is a file".to_owned(),
        });
    }
    let files_copied = copy_tree_overwrite(&template_dir, &mod_dir)?;
    let assets_xml_path = mod_dir.join(ASSETS_XML_RELATIVE_PATH);
    let bytes = fs::read(&assets_xml_path).map_err(|error| io_error(&assets_xml_path, error))?;
    let mut document =
        Document::parse_bytes(&bytes).map_err(|error| EmergencyTriggerError::Xml {
            path: assets_xml_path.clone(),
            message: error.to_string(),
        })?;
    let root = document
        .root_element()
        .ok_or_else(|| EmergencyTriggerError::MissingUnlockAssets(assets_xml_path.clone()))?;
    let unlock = find_unlock_assets(&document, root)
        .ok_or_else(|| EmergencyTriggerError::MissingUnlockAssets(assets_xml_path.clone()))?;
    for guid in &assets {
        let item = document
            .new_element("Item")
            .map_err(|error| EmergencyTriggerError::Xml {
                path: assets_xml_path.clone(),
                message: error.to_string(),
            })?;
        let asset = document
            .new_element("Asset")
            .map_err(|error| EmergencyTriggerError::Xml {
                path: assets_xml_path.clone(),
                message: error.to_string(),
            })?;
        document
            .append_text(asset, guid)
            .map_err(|error| EmergencyTriggerError::Xml {
                path: assets_xml_path.clone(),
                message: error.to_string(),
            })?;
        document
            .append_child(item, asset)
            .map_err(|error| EmergencyTriggerError::Xml {
                path: assets_xml_path.clone(),
                message: error.to_string(),
            })?;
        document
            .append_child(unlock, item)
            .map_err(|error| EmergencyTriggerError::Xml {
                path: assets_xml_path.clone(),
                message: error.to_string(),
            })?;
    }
    let output = document.to_bytes();
    let parsed =
        ModOpsDocument::parse_bytes(&output).map_err(|error| EmergencyTriggerError::Xml {
            path: assets_xml_path.clone(),
            message: error.to_string(),
        })?;
    if parsed.has_errors() {
        let issues: Vec<_> = parsed.errors().cloned().collect();
        return Err(EmergencyTriggerError::Xml {
            path: assets_xml_path,
            message: summarize_issues(&issues),
        });
    }
    let validation_notes = std::str::from_utf8(&output)
        .ok()
        .and_then(|text| crate::packaging::validate_export_modops(text).ok())
        .unwrap_or_default();
    fs::write(&assets_xml_path, &output).map_err(|error| io_error(&assets_xml_path, error))?;
    Ok(EmergencyTriggerReport {
        mod_dir,
        assets_xml_path,
        assets,
        files_copied,
        valid_modops: true,
        validation_notes,
    })
}

// ---------------------------------------------------------------------------
// List cache helpers (`EditorFiles/_tAll` wrappers)
// ---------------------------------------------------------------------------

fn load_wrapper(t_all_dir: &Path, guid: &str) -> Option<Document> {
    let wrapper = find_t_all_wrapper(t_all_dir, guid, false).ok().flatten()?;
    let bytes = fs::read(wrapper).ok()?;
    Document::parse_bytes(&bytes).ok()
}

/// `_XMLGETVALUEFILE(FILENAMEWILD($APPSOURCE & "_tAll\" & $GUID), "//Template")`:
/// outer `Some` = wrapper file exists, inner `Some` = `//Template` text found.
fn wrapper_template(t_all_dir: &Path, guid: &str) -> Option<Option<String>> {
    let document = load_wrapper(t_all_dir, guid)?;
    let template = document
        .descendants_named(document.root(), "Template")
        .find_map(|node| {
            document
                .text_content(node)
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty())
        });
    Some(template)
}

/// `//Building` values of a menu / group wrapper (64290-64298).
fn wrapper_buildings(t_all_dir: &Path, guid: &str) -> Vec<String> {
    let Some(document) = load_wrapper(t_all_dir, guid) else {
        return Vec::new();
    };
    let root = document.root();
    document
        .descendants_named(root, "Building")
        .filter_map(|node| document.text_content(node))
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
        .collect()
}

/// `//AssemblyOptions/Item/Vehicle` values of a mod wrapper (64314-64318).
fn wrapper_vehicles(t_all_dir: &Path, guid: &str) -> Vec<String> {
    let Some(document) = load_wrapper(t_all_dir, guid) else {
        return Vec::new();
    };
    let root = document.root();
    let mut vehicles = Vec::new();
    for assembly in document.descendants_named(root, "AssemblyOptions") {
        for item in document.children_named(assembly, "Item") {
            for vehicle in document.children_named(item, "Vehicle") {
                if let Some(text) = document.text_content(vehicle) {
                    let value = text.trim();
                    if !value.is_empty() {
                        vehicles.push(value.to_owned());
                    }
                }
            }
        }
    }
    vehicles
}

/// Manual GUID validation (`$RES = Int($RES)`, `If $RES > 0`, 64405-64407):
/// trimmed decimal digits in `1..=i32::MAX`, normalised (`"0042"` → `"42"`).
pub fn parse_manual_guid(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let value = trimmed.parse::<u32>().ok()?;
    if value == 0 || value > i32::MAX as u32 {
        return None;
    }
    Some(value.to_string())
}

// ---------------------------------------------------------------------------
// Options / types
// ---------------------------------------------------------------------------

/// `QUICKLOAD(tag, filter) -> Option<String>` seam: returns the selected GUIDs
/// joined with `;` (AutoIt `$MULTI = 1` mode 0 return, 46946-46956) or `None`
/// when cancelled. When present it takes precedence over the default
/// in-process blocking `quickload::pick_quickload` picker.
pub type QuickLoadPickerFn = Box<dyn Fn(i32, &str) -> Option<String>>;
/// `SHOWINFOMSG` sink.
pub type EmergencyNotifyFn = Box<dyn Fn(&EmergencyNotice)>;
/// Test/embedding hook run by [`open_emergency`] after opening and disabling
/// the parent.
pub type EmergencyOpenedHook = Box<dyn FnMut(&mut EmergencyDialog)>;

/// One resolved F41 `QUICKLOAD` picker request, mirroring the AutoIt
/// arguments `QUICKLOAD($TITLE, $FILEFILTER, $TAG, $MODE, $PARENT, $SHOWICON,
/// $MULTI)` at 64420 / 64427 / 64435.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickLoadPickerRequest {
    /// `$TAG` (3rd argument): 1 for assets/mods, 4 for asset groups.
    pub tag: i32,
    /// `$FILEFILTER` (2nd argument).
    pub filter: String,
    /// `$TITLE` (1st argument); `""` in all three F41 calls.
    pub title: String,
    /// Selection limit derived from `$MULTI` (7th argument): `1` for
    /// single-select (`$MULTI = 0`, `$BTADDGROUP`) and `-1` for unlimited
    /// multi-select (`$MULTI = 1`, `$BTADDASSET`/`$BTADDMOD`).
    pub numsel: i32,
}

/// Map one F41 button variable to its `QUICKLOAD` parameters:
/// `"$BTADDASSET"` (64418-64424), `"$BTADDMOD"` (64425-64432) or
/// `"$BTADDGROUP"` (64433-64439). All three pass `$TITLE = ""`, `$MODE = 0`,
/// `$SHOWICON = 1`, `$MENU = 0` and `$PARENT = GETPARENTGUI()` (the active
/// Emergency Trigger dialog at dispatch time); the source calls differ only in
/// filter, tag and `$MULTI` (1, 1, 0). Returns `None` for any other variable.
pub fn quickload_request_for(button_var: &str) -> Option<QuickLoadPickerRequest> {
    match button_var {
        "$BTADDASSET" => Some(QuickLoadPickerRequest {
            tag: QUICKLOAD_TAG_ASSET,
            filter: FILTER_ADD_ASSET.to_owned(),
            title: String::new(),
            numsel: QUICKLOAD_NUMSEL_MULTI,
        }),
        "$BTADDMOD" => Some(QuickLoadPickerRequest {
            tag: QUICKLOAD_TAG_ASSET,
            filter: FILTER_ADD_MOD.to_owned(),
            title: String::new(),
            numsel: QUICKLOAD_NUMSEL_MULTI,
        }),
        "$BTADDGROUP" => Some(QuickLoadPickerRequest {
            tag: QUICKLOAD_TAG_GROUP,
            filter: FILTER_ADD_GROUP.to_owned(),
            title: String::new(),
            numsel: QUICKLOAD_NUMSEL_SINGLE,
        }),
        _ => None,
    }
}

/// Opening options for [`EmergencyDialog::open`] / [`open_emergency`].
pub struct EmergencyOptions {
    /// `@ScriptDir` (`EditorFiles/`, `res/`, `html/`). Default: resources
    /// ModTool directory.
    pub app_dir: Option<PathBuf>,
    /// `$APPRES` (`res/`) override (default `<app_dir>/res`).
    pub res_dir: Option<PathBuf>,
    /// `EditorFiles/` override (default `<app_dir>/EditorFiles`).
    pub editor_files_dir: Option<PathBuf>,
    /// `$GGANNOPATH\mods` — target Anno 1800 mods folder receiving
    /// `<sorter>zzzTrigger`.
    pub mods_dir: Option<PathBuf>,
    /// `$G_MODTOOL_FIRST` (default `true` → `SORTER()` = `"_"`).
    pub modtool_first: bool,
    /// Help root containing `html/<lang>/modtool.htm` (default
    /// `resources.modtool_dir` / `app_dir`).
    pub help_dir: Option<PathBuf>,
    /// `TEXTFORID` dictionary; default loaded from `resources.load_texts(lang)`.
    pub texts: Option<GameTexts>,
    /// `$ODICTPRODCHAINS` (created empty in 5.5; exposed for the branch).
    pub prod_chains: HashMap<String, Vec<String>>,
    /// `QUICKLOAD` picker seam (test/embedding override; when present it takes
    /// precedence over the default in-process blocking `pick_quickload`).
    pub quickload: Option<QuickLoadPickerFn>,
    /// `SHOWINFOMSG` sink; default `message_box`.
    pub notify: Option<EmergencyNotifyFn>,
    /// Editor rectangle `(x, y, w, h)` for centring.
    pub editor_rect: Option<(i32, i32, i32, i32)>,
    /// Hook used by [`open_emergency`] (tests/embedding).
    pub on_opened: Option<EmergencyOpenedHook>,
}

impl Default for EmergencyOptions {
    fn default() -> Self {
        Self {
            app_dir: None,
            res_dir: None,
            editor_files_dir: None,
            mods_dir: None,
            modtool_first: true,
            help_dir: None,
            texts: None,
            prod_chains: HashMap::new(),
            quickload: None,
            notify: None,
            editor_rect: None,
            on_opened: None,
        }
    }
}

impl EmergencyOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_app_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.app_dir = Some(dir.into());
        self
    }

    pub fn with_res_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.res_dir = Some(dir.into());
        self
    }

    pub fn with_editor_files_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.editor_files_dir = Some(dir.into());
        self
    }

    pub fn with_mods_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.mods_dir = Some(dir.into());
        self
    }

    pub fn with_modtool_first(mut self, modtool_first: bool) -> Self {
        self.modtool_first = modtool_first;
        self
    }

    pub fn with_help_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.help_dir = Some(dir.into());
        self
    }

    pub fn with_texts(mut self, texts: GameTexts) -> Self {
        self.texts = Some(texts);
        self
    }

    pub fn with_prod_chain(mut self, guid: impl Into<String>, buildings: Vec<String>) -> Self {
        self.prod_chains.insert(guid.into(), buildings);
        self
    }

    pub fn with_quickload(
        mut self,
        picker: impl Fn(i32, &str) -> Option<String> + 'static,
    ) -> Self {
        self.quickload = Some(Box::new(picker));
        self
    }

    pub fn with_notify(mut self, notify: impl Fn(&EmergencyNotice) + 'static) -> Self {
        self.notify = Some(Box::new(notify));
        self
    }

    pub fn with_editor_rect(mut self, x: i32, y: i32, width: i32, height: i32) -> Self {
        self.editor_rect = Some((x, y, width, height));
        self
    }

    pub fn with_on_opened(mut self, hook: impl FnMut(&mut EmergencyDialog) + 'static) -> Self {
        self.on_opened = Some(Box::new(hook));
        self
    }
}

/// Final state returned by [`open_emergency`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmergencyResult {
    /// GUIDs in final `$LASSETLIST` order (column 1).
    pub guids: Vec<String>,
    /// Last successfully created `zzzTrigger` mod.
    pub trigger: Option<EmergencyTriggerReport>,
    /// Every notice shown during the session.
    pub notices: Vec<EmergencyNotice>,
}

fn form_spec() -> &'static ExtraFormSpec {
    form_data_extra::form(EMERGENCY_FORM_ID).expect("F41 CREATEEMERGENCYGUI is in form_data_extra")
}

fn emergency_controls() -> &'static [crate::form::ControlSpec] {
    form_spec().controls
}

fn default_app_dir(resources: &Resources) -> PathBuf {
    if let Some(dir) = &resources.modtool_dir {
        return dir.clone();
    }
    if let Some(root) = &resources.workspace_root {
        return root.clone();
    }
    PathBuf::from(".")
}

/// `(position, owner_offset)` for `NativeForm::create`: either an absolute
/// screen position or an offset relative to the owner window.
type Placement = (Option<(i32, i32)>, Option<(i32, i32)>);

/// Position / owner-offset for the dialog: source formulas centre it over the
/// editor (`$GUIX = $G_GUI_X + ($G_GUI_W - $GUIW) / 2`,
/// `$GUIY = $G_GUI_Y + ($G_GUI_H - $GUIH) / 2`).
fn placement(
    owner: Option<HWND>,
    editor_rect: Option<(i32, i32, i32, i32)>,
    width: i32,
    height: i32,
) -> Placement {
    if let Some((x, y, editor_w, editor_h)) = editor_rect {
        return (
            Some((x + (editor_w - width) / 2, y + (editor_h - height) / 2)),
            None,
        );
    }
    let offset = ((1600 - width) / 2, (692 - height) / 2);
    if owner.is_some() {
        (None, Some(offset))
    } else {
        (Some(offset), None)
    }
}

/// Native Emergency Trigger dialog state + real Win32 form.
pub struct EmergencyDialog {
    pub form: NativeForm,
    pub lang: Lang,
    /// Set when Close / Esc / `WM_CLOSE` finished the dialog.
    done: bool,
    res_dir: PathBuf,
    editor_files_dir: PathBuf,
    mods_dir: Option<PathBuf>,
    modtool_first: bool,
    help_dir: PathBuf,
    texts: GameTexts,
    texts_explicit: bool,
    prod_chains: HashMap<String, Vec<String>>,
    quickload: Option<QuickLoadPickerFn>,
    notify: Option<EmergencyNotifyFn>,
    resources: Resources,
    owner: Option<HWND>,
    editor_rect: Option<(i32, i32, i32, i32)>,
    window: crate::form::WindowSpec,
    rows: Vec<EmergencyRow>,
    last_trigger: Option<EmergencyTriggerReport>,
    last_notice: Option<EmergencyNotice>,
    notices: Vec<EmergencyNotice>,
    last_picker_request: Option<QuickLoadPickerRequest>,
    /// In-process `INFOBOX` help panel (`#emergency_trigger`), F49 `html_ui`.
    help_panel: Option<crate::html_ui::HtmlPanel>,
}

impl EmergencyDialog {
    /// Create the dialog hidden (`CREATEEMERGENCYGUI` 64325-64378), set the
    /// list column widths, show it and pin it on top (`WinSetOnTop(..., 1)`).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        options: EmergencyOptions,
    ) -> Result<Self, String> {
        let table = form_spec();
        let app_dir = options
            .app_dir
            .unwrap_or_else(|| default_app_dir(resources));
        // `$APPRES = @ScriptDir & "\res\"` and `$APPSOURCE = @ScriptDir &
        // "\EditorFiles\"` (38543/38547): both follow `app_dir` (which itself
        // defaults to the resources ModTool directory).
        let res_dir = options.res_dir.unwrap_or_else(|| app_dir.join("res"));
        let editor_files_dir = options
            .editor_files_dir
            .unwrap_or_else(|| app_dir.join("EditorFiles"));
        let help_dir = options
            .help_dir
            .or_else(|| resources.modtool_dir.clone())
            .unwrap_or_else(|| app_dir.clone());
        let texts_explicit = options.texts.is_some();
        let texts = options
            .texts
            .unwrap_or_else(|| resources.load_texts(lang).unwrap_or_default());
        let owner = if parent.is_null() { None } else { Some(parent) };
        let (position, owner_offset) = placement(
            owner,
            options.editor_rect,
            EMERGENCY_WINDOW_WIDTH,
            EMERGENCY_WINDOW_HEIGHT,
        );
        let window = table.window;
        let form = NativeForm::create(
            &window,
            emergency_controls(),
            &[],
            resources,
            lang,
            CreateOptions {
                position,
                owner,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset,
            },
        )?;
        let dialog = Self {
            form,
            lang,
            done: false,
            res_dir,
            editor_files_dir,
            mods_dir: options.mods_dir,
            modtool_first: options.modtool_first,
            help_dir,
            texts,
            texts_explicit,
            prod_chains: options.prod_chains,
            quickload: options.quickload,
            notify: options.notify,
            resources: resources.clone(),
            owner,
            editor_rect: options.editor_rect,
            window,
            rows: Vec::new(),
            last_trigger: None,
            last_notice: None,
            notices: Vec::new(),
            last_picker_request: None,
            help_panel: None,
        };
        dialog.initialise_controls();
        dialog.form.show();
        dialog.apply_on_top();
        Ok(dialog)
    }

    fn initialise_controls(&self) {
        for (column, width) in ASSET_LIST_COLUMN_WIDTHS.iter().enumerate() {
            self.form
                .listview_set_column_width("$LASSETLIST", column, *width);
        }
    }

    /// `WinSetOnTop($EMERGENCYGUI, "", 1)` (64378).
    fn apply_on_top(&self) {
        if self.form.hwnd.is_null() {
            return;
        }
        unsafe {
            SetWindowPos(
                self.form.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    fn t_all_dir(&self) -> PathBuf {
        self.editor_files_dir.join(T_ALL_FOLDER)
    }

    fn is_dialog_window(&self, window: isize) -> bool {
        if window == 0 {
            return false;
        }
        if window == self.form.hwnd as isize {
            return true;
        }
        let hwnd = window as HWND;
        unsafe { IsWindow(hwnd) != 0 && IsChild(self.form.hwnd, hwnd) != 0 }
    }

    /// Process one UI event directed at the dialog. Returns `true` when the
    /// dialog finished (`$BTCLOSEMODMAN`, Esc, `WM_CLOSE`, destroyed).
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if crate::html_ui::dispatch_info_box(&mut self.help_panel, event) {
            return false;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.finish();
                true
            }
            UiEvent::Destroyed { window } if window == hwnd => {
                self.done = true;
                true
            }
            UiEvent::Key { vk, window, .. }
                if self.form.is_visible() && self.is_dialog_window(window) =>
            {
                match vk {
                    // Esc = $BTCLOSEMODMAN (64446-64450).
                    0x1B => {
                        self.finish();
                        true
                    }
                    // Enter = $BTADDMANUAL (confirm the manual GUID input).
                    0x0D => {
                        self.add_manual();
                        false
                    }
                    _ => false,
                }
            }
            UiEvent::Command { window, id, .. } if window == hwnd && self.form.is_visible() => {
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                match var {
                    "$BTCREATEEMERGENCYTRIGGER" => {
                        self.create_trigger();
                        false
                    }
                    "$BTADDMANUAL" => {
                        self.add_manual();
                        false
                    }
                    "$BTADDASSET" => {
                        if let Some(request) = quickload_request_for("$BTADDASSET") {
                            self.pick_assets(request, false);
                        }
                        false
                    }
                    "$BTADDMOD" => {
                        if let Some(request) = quickload_request_for("$BTADDMOD") {
                            self.pick_assets(request, true);
                        }
                        false
                    }
                    "$BTADDGROUP" => {
                        if let Some(request) = quickload_request_for("$BTADDGROUP") {
                            self.pick_assets(request, false);
                        }
                        false
                    }
                    "$BTCLEARASSET" => {
                        self.clear_list();
                        false
                    }
                    "$BTDELETEASSET" => {
                        self.delete_selected();
                        false
                    }
                    "$BTHELPEMERGENCY" => {
                        self.open_help();
                        false
                    }
                    "$BTCLOSEMODMAN" => {
                        self.finish();
                        true
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    fn finish(&mut self) {
        crate::html_ui::close_info_box(&mut self.help_panel);
        self.done = true;
        if self.form.is_alive() {
            self.form.hide();
        }
    }

    fn show_notice(&mut self, kind: NoticeKind, text: impl Into<String>) {
        let notice = EmergencyNotice {
            kind,
            text: text.into(),
        };
        self.last_notice = Some(notice.clone());
        self.notices.push(notice.clone());
        match &self.notify {
            Some(notify) => notify(&notice),
            None => {
                let flags = match kind {
                    NoticeKind::Error => 0x10,                      // MB_ICONERROR
                    NoticeKind::Info | NoticeKind::Success => 0x40, // MB_ICONINFORMATION
                };
                message_box(self.form.hwnd, &notice.text, APP_TITLE, flags);
            }
        }
    }

    /// `$BTADDMANUAL` (64404-64417).
    fn add_manual(&mut self) {
        let raw = self.form.text("$IASSETMANUAL");
        let Some(guid) = parse_manual_guid(&raw) else {
            // GUICtrlSetData($IASSETMANUAL, "") when Int($RES) <= 0.
            self.form.set_text("$IASSETMANUAL", "");
            return;
        };
        let kind = match wrapper_template(&self.t_all_dir(), &guid) {
            Some(Some(template)) => template,
            Some(None) | None => String::new(),
        };
        let row = EmergencyRow {
            name: self.texts.text_for_id(&guid),
            guid,
            kind,
        };
        self.insert_row(row);
    }

    /// `ASSETSTOLISTVIEW($LINE, $LASSETLIST)` (64254-64281).
    fn asset_list_to_view(&mut self, line: &str) {
        let t_all = self.t_all_dir();
        for raw in line.split(';') {
            let guid = raw.trim().to_owned();
            if guid.is_empty() {
                continue;
            }
            let kind = match wrapper_template(&t_all, &guid) {
                Some(Some(template)) => template,
                Some(None) => "ProdChain".to_owned(),
                None => String::new(),
            };
            self.insert_row(EmergencyRow {
                name: self.texts.text_for_id(&guid),
                guid: guid.clone(),
                kind,
            });
            let buildings = self.prod_chains.get(&guid).cloned().unwrap_or_default();
            for building in &buildings {
                let building = building.trim();
                if building.is_empty() {
                    continue;
                }
                self.insert_row(EmergencyRow {
                    name: self.texts.text_for_id(building),
                    guid: building.to_owned(),
                    kind: "ProdChain".to_owned(),
                });
            }
        }
    }

    /// `MENUASSETSTOLISTVIEW($LINE, $LASSETLIST)` (64282-64305).
    fn menu_asset_list_to_view(&mut self, line: &str) {
        let t_all = self.t_all_dir();
        for raw in line.split(';') {
            let group = raw.trim();
            if group.is_empty() {
                continue;
            }
            for building in wrapper_buildings(&t_all, group) {
                // If FileExists($ZFILE): add with //Template when found.
                let Some(template) = wrapper_template(&t_all, &building) else {
                    continue;
                };
                self.insert_row(EmergencyRow {
                    name: self.texts.text_for_id(&building),
                    guid: building,
                    kind: template.unwrap_or_default(),
                });
            }
        }
    }

    /// `YARDASSETSTOLISTVIEW($LINE, $LASSETLIST)` (64306-64324).
    fn yard_asset_list_to_view(&mut self, line: &str) {
        let t_all = self.t_all_dir();
        for raw in line.split(';') {
            let asset = raw.trim();
            if asset.is_empty() {
                continue;
            }
            for vehicle in wrapper_vehicles(&t_all, asset) {
                self.insert_row(EmergencyRow {
                    name: self.texts.text_for_id(&vehicle),
                    guid: vehicle,
                    kind: String::new(),
                });
            }
        }
    }

    /// `$BTADDASSET` / `$BTADDMOD` / `$BTADDGROUP` (64418-64439). The
    /// `with_quickload` seam is preferred; without it the request runs through
    /// the real in-process blocking `quickload::pick_quickload` dialog.
    fn pick_assets(&mut self, request: QuickLoadPickerRequest, include_yard: bool) {
        self.last_picker_request = Some(request.clone());
        let result = if let Some(picker) = self.quickload.take() {
            let result = picker(request.tag, &request.filter);
            self.quickload = Some(picker);
            result
        } else {
            match self.run_default_quickload(&request) {
                Ok(result) => result,
                Err(error) => {
                    self.show_notice(
                        NoticeKind::Error,
                        format!("QuickLoad asset picker could not be opened: {error}"),
                    );
                    None
                }
            }
        };
        let Some(result) = result else {
            return;
        };
        let trimmed = result.trim();
        if trimmed.is_empty() {
            return;
        }
        match request.tag {
            QUICKLOAD_TAG_GROUP => self.menu_asset_list_to_view(trimmed),
            _ => {
                self.asset_list_to_view(trimmed);
                if include_yard {
                    self.yard_asset_list_to_view(trimmed);
                }
            }
        }
    }

    /// Default F41 picker: blocking in-process `QUICKLOAD` through
    /// [`crate::quickload::pick_quickload`] (which delegates to
    /// `pick_quickload_with` with a no-op hook). Source parameters:
    /// `$MODE = 0`, `$TITLE = ""` (ignored by the ported QuickLoad anyway),
    /// `$SHOWICON = 1` (QuickLoad default), `$PARENT = GETPARENTGUI()` — while
    /// the Emergency Trigger dialog is active that is this dialog's hwnd, so
    /// QuickLoad is owned by and modal to it. `editor_files` follows the
    /// dialog's `$APPSOURCE` override, `texts` is its TEXTFORID dictionary and
    /// `loaded` is `None` (EmergencyOptions carries no catalog; QuickLoad then
    /// lists the EditorFiles caches, matching QREFRESHLIST's cache scan).
    /// `$G_LASTQUICK` preselection is not carried (`initial = ""`) and the
    /// blocking API cannot express `$MULTI` (its dialog is single-select).
    fn run_default_quickload(
        &self,
        request: &QuickLoadPickerRequest,
    ) -> Result<Option<String>, String> {
        crate::quickload::pick_quickload(
            self.form.hwnd,
            self.lang,
            &self.resources,
            Some(self.editor_files_dir.as_path()),
            None,
            &self.texts,
            &request.filter,
            request.tag,
            QUICKLOAD_MODE_GUID,
            "",
        )
    }

    /// `$BTCREATEEMERGENCYTRIGGER` (64383-64403).
    fn create_trigger(&mut self) {
        let guids = self.collect_list_guids();
        if guids.is_empty() {
            // Else SHOWINFOMSG("", GUI_TRANSLATE("List is empty!"), 800, $COL_GREEN).
            self.show_notice(NoticeKind::Info, translate(self.lang, "List is empty!"));
            return;
        }
        let Some(mods_dir) = self.mods_dir.clone() else {
            self.show_notice(
                NoticeKind::Error,
                "Anno 1800 mods directory is not configured (pass EmergencyOptions::with_mods_dir); the zzzTrigger mod was not created.".to_owned(),
            );
            return;
        };
        let options = EmergencyTriggerOptions {
            res_dir: &self.res_dir,
            mods_dir: &mods_dir,
            modtool_first: self.modtool_first,
        };
        match create_emergency_trigger(&options, &guids) {
            Ok(report) => {
                let text = format!(
                    "{}\r\n\r\n{}",
                    translate(self.lang, "Trigger created and activated."),
                    translate(
                        self.lang,
                        "Now run Anno 1800, load your savegame and the objects should be unlocked."
                    )
                );
                self.last_trigger = Some(report);
                self.show_notice(NoticeKind::Success, text);
            }
            Err(error) => self.show_notice(NoticeKind::Error, error.to_string()),
        }
    }

    /// `$BTCLEARASSET` (64440-64441).
    fn clear_list(&mut self) {
        self.form.listview_clear("$LASSETLIST");
        self.rows.clear();
    }

    /// `$BTDELETEASSET` (64442-64443).
    fn delete_selected(&mut self) {
        self.form.listview_delete_selected("$LASSETLIST");
        self.sync_rows_from_list();
    }

    /// `$BTHELPEMERGENCY` → `INFOBOX("#emergency_trigger")` (64444-64445):
    /// native F49 `HtmlPanel` (exclusive/topmost), resolved under `help_dir`
    /// (default `resources.modtool_dir`, fallback `app_dir`).
    fn open_help(&mut self) {
        let mut help_resources = self.resources.clone();
        help_resources.modtool_dir = Some(self.help_dir.clone());
        if let Err(error) = crate::html_ui::show_info_box(
            &mut self.help_panel,
            &help_resources,
            self.lang,
            "#emergency_trigger",
            self.form.hwnd,
        ) {
            self.show_notice(NoticeKind::Error, format!("Help page not found ({error})."));
        }
    }

    /// Active native `INFOBOX` help panel (F49), when open.
    pub fn help_panel(&self) -> Option<&crate::html_ui::HtmlPanel> {
        self.help_panel.as_ref()
    }

    /// Insert a row unless its GUID is already listed (column 1 dedupe, fixed
    /// for the manual/menu/yard paths). The ListView sorts ascending, so the
    /// model is resynchronised from the displayed rows.
    fn insert_row(&mut self, row: EmergencyRow) {
        if self.rows.iter().any(|existing| existing.guid == row.guid) {
            return;
        }
        let cells = [row.name.clone(), row.guid.clone(), row.kind.clone()];
        self.form.listview_add_row("$LASSETLIST", &cells);
        self.sync_rows_from_list();
    }

    fn sync_rows_from_list(&mut self) {
        let count = self.form.listview_count("$LASSETLIST");
        self.rows = (0..count)
            .map(|index| EmergencyRow {
                name: self.form.listview_cell("$LASSETLIST", index, 0),
                guid: self.form.listview_cell("$LASSETLIST", index, 1),
                kind: self.form.listview_cell("$LASSETLIST", index, 2),
            })
            .collect();
    }

    fn collect_list_guids(&self) -> Vec<String> {
        let count = self.form.listview_count("$LASSETLIST");
        (0..count)
            .map(|index| self.form.listview_cell("$LASSETLIST", index, 1))
            .filter(|guid| !guid.trim().is_empty())
            .collect()
    }

    /// Rebuild the native form in `lang` (`GUISWITCHLANG`/`RELOADAPP`),
    /// preserving the list rows and the manual input text; reloads the
    /// `TEXTFORID` names when the texts were not passed explicitly.
    pub fn set_language(&mut self, lang: Lang) -> Result<(), String> {
        if lang == self.lang {
            return Ok(());
        }
        let input = self.form.text("$IASSETMANUAL");
        let visible = self.form.is_visible();
        let (position, owner_offset) = placement(
            self.owner,
            self.editor_rect,
            EMERGENCY_WINDOW_WIDTH,
            EMERGENCY_WINDOW_HEIGHT,
        );
        let form = NativeForm::create(
            &self.window,
            emergency_controls(),
            &[],
            &self.resources,
            lang,
            CreateOptions {
                position,
                owner: self.owner,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset,
            },
        )?;
        let old_form = std::mem::replace(&mut self.form, form);
        drop(old_form);
        self.lang = lang;
        if !self.texts_explicit
            && let Some(texts) = self.resources.load_texts(lang)
        {
            self.texts = texts;
            for row in &mut self.rows {
                row.name = self.texts.text_for_id(&row.guid);
            }
        }
        self.initialise_controls();
        for row in &self.rows {
            let cells = [row.name.clone(), row.guid.clone(), row.kind.clone()];
            self.form.listview_add_row("$LASSETLIST", &cells);
        }
        self.form.set_text("$IASSETMANUAL", &input);
        if visible {
            self.form.show();
        }
        // WinSetOnTop(..., 1) after showing (a hidden window does not keep the
        // WS_EX_TOPMOST bit reliably).
        self.apply_on_top();
        Ok(())
    }

    /// Toggle between [`Lang::English`] and [`Lang::German`].
    pub fn toggle_language(&mut self) -> Result<(), String> {
        let next = match self.lang {
            Lang::English => Lang::German,
            Lang::German => Lang::English,
        };
        self.set_language(next)
    }

    // ---- getters -------------------------------------------------------

    /// `true` once Close / Esc / close finished the dialog.
    pub fn is_finished(&self) -> bool {
        self.done
    }

    /// Rows in displayed ListView order (`Asset|GUID|Type`).
    pub fn rows(&self) -> &[EmergencyRow] {
        &self.rows
    }

    /// GUID column of the current list in displayed order.
    pub fn list_guids(&self) -> Vec<String> {
        self.collect_list_guids()
    }

    pub fn last_trigger(&self) -> Option<&EmergencyTriggerReport> {
        self.last_trigger.as_ref()
    }

    pub fn last_notice(&self) -> Option<&EmergencyNotice> {
        self.last_notice.as_ref()
    }

    pub fn notices(&self) -> &[EmergencyNotice] {
        &self.notices
    }

    /// Last `QUICKLOAD` request dispatched (through the `with_quickload` seam
    /// or the default blocking `pick_quickload` picker).
    pub fn last_picker_request(&self) -> Option<&QuickLoadPickerRequest> {
        self.last_picker_request.as_ref()
    }

    pub fn mods_dir(&self) -> Option<&Path> {
        self.mods_dir.as_deref()
    }

    pub fn editor_files_dir(&self) -> &Path {
        &self.editor_files_dir
    }

    pub fn res_dir(&self) -> &Path {
        &self.res_dir
    }

    /// Window spec used for creation (420x420 F41 table window).
    pub fn window(&self) -> &crate::form::WindowSpec {
        &self.window
    }

    /// Snapshot of the dialog state for [`open_emergency`].
    pub fn result(&self) -> EmergencyResult {
        EmergencyResult {
            guids: self.list_guids(),
            trigger: self.last_trigger.clone(),
            notices: self.notices.clone(),
        }
    }
}

/// Blocking modal Emergency Trigger dialog (`CREATEEMERGENCYGUI`
/// 64325-64453).
///
/// Creates the dialog hidden with `owner: Some(parent)` and the source's
/// centred `owner_offset` (or explicit [`EmergencyOptions::editor_rect`]),
/// disables the parent, pumps messages until the dialog is closed
/// (`$BTCLOSEMODMAN`, Esc, `WM_CLOSE`; a `WM_CLOSE` on the parent cancels and
/// is re-posted), drops the dialog, re-enables and foregrounds the parent and
/// returns the final [`EmergencyResult`]. Returns `None` only when the window
/// could not be created.
pub fn open_emergency(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    mut options: EmergencyOptions,
) -> Option<EmergencyResult> {
    let mut hook = options.on_opened.take();
    let mut dialog = match EmergencyDialog::open(parent, lang, resources, options) {
        Ok(dialog) => dialog,
        Err(error) => {
            message_box(
                parent,
                &format!("Could not open the Emergency Trigger dialog: {error}"),
                APP_TITLE,
                0x30,
            );
            return None;
        }
    };
    let has_parent = !parent.is_null() && unsafe { IsWindow(parent) != 0 };
    if has_parent {
        unsafe {
            EnableWindow(parent, 0);
        }
    }
    if let Some(hook) = hook.as_mut() {
        hook(&mut dialog);
    }
    let mut parent_close = false;
    while !dialog.is_finished() {
        if !pump_messages(15) {
            // WM_QUIT was consumed by pump_messages; forward it to the caller.
            unsafe {
                PostQuitMessage(0);
            }
            break;
        }
        for event in drain_events() {
            if has_parent && matches!(event, UiEvent::Close { window } if window == parent as isize)
            {
                parent_close = true;
                dialog.handle_event(UiEvent::Close {
                    window: dialog.form.hwnd as isize,
                });
                break;
            }
            if dialog.handle_event(event) {
                break;
            }
        }
        if !dialog.is_finished() && !dialog.form.is_alive() {
            break;
        }
    }
    let result = dialog.result();
    drop(dialog);
    if has_parent {
        unsafe {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
            if parent_close {
                PostMessageW(parent, WM_CLOSE, 0, 0);
            }
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_guid_validation_is_strict() {
        assert_eq!(parse_manual_guid("15000000").as_deref(), Some("15000000"));
        assert_eq!(parse_manual_guid(" 0042 ").as_deref(), Some("42"));
        assert_eq!(
            parse_manual_guid("2147483647").as_deref(),
            Some("2147483647")
        );
        assert_eq!(parse_manual_guid("0"), None);
        assert_eq!(parse_manual_guid("000"), None);
        assert_eq!(parse_manual_guid("2147483648"), None);
        assert_eq!(parse_manual_guid("-5"), None);
        assert_eq!(parse_manual_guid("123abc"), None);
        assert_eq!(parse_manual_guid(""), None);
        assert_eq!(parse_manual_guid("12 34"), None);
    }

    #[test]
    fn placement_follows_source_centring_formulas() {
        assert_eq!(placement(None, None, 420, 420), (Some((590, 136)), None));
        assert_eq!(
            placement(None, Some((100, 50, 1600, 692)), 420, 420),
            (Some((690, 186)), None)
        );
        let owner = 0x1234 as HWND;
        assert_eq!(
            placement(Some(owner), None, 420, 420),
            (None, Some((590, 136)))
        );
    }

    #[test]
    fn f41_table_is_the_source_shape() {
        let spec = form_spec();
        assert_eq!(spec.id, "F41");
        assert_eq!(spec.function, "CREATEEMERGENCYGUI");
        assert_eq!(spec.inventory_total, 30);
        assert_eq!(spec.controls.len(), 21);
        assert_eq!(spec.skipped.len(), 9);
        assert!(spec.menus.is_empty());
        assert_eq!(spec.window.width, EMERGENCY_WINDOW_WIDTH);
        assert_eq!(spec.window.height, EMERGENCY_WINDOW_HEIGHT);
        assert_eq!(spec.window.source_line, 64331);
        for skipped in spec.skipped {
            assert_eq!(skipped.kind, "ListViewItem");
        }
    }
}
