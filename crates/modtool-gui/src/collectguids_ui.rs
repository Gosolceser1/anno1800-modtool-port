//! Native MOD collect-GUIDs form (`MODCOLLECTGUIDS`, form `F46`).
//!
//! Source: `_research/autoit/AssetEditor.decoded.au3` 67079–67175
//! (`MODCOLLECTGUIDS`, 500×600, `$FIXERGUI`), 67003–67078
//! (`MODCOLLECTSCANNER`) and 66953–67002 (`MODCOLLECTFIXMOD`).
//!
//! | AutoIt | Lines | Rust |
//! |---|---|---|
//! | `MODCOLLECTGUIDS` | 67079–67175 | [`CollectGuidsDialog`], [`mod_collect_guids`] |
//! | `MODCOLLECTSCANNER` | 67003–67078 | [`scan_mods`], [`CollectGuidsDialog::rescan`] |
//! | `MODCOLLECTFIXMOD` | 66953–67002 | `modtool_features::modmanager::mod_collect_fix_mod` |
//! | `CREATEWINDOW(500, 600)` | 67711–67744 | `form_data_extra::form("F46")` (16 controls + 2 runtime rows) |
//! | `GETUSERVALUE` base-GUID prompt | 67133–67140 | `crate::app::build_prompt` (embedded, non-blocking) |
//! | `YESNO` cache-purge question | 67161–67165 | `crate::dialogs::yes_no` (blocking helper) |
//! | `INFOBOX("#fixguids")` | 67131–67132 | native F49 `HtmlPanel` (`html_ui::show_info_box`) at `#fixguids` |
//!
//! # 5.5 reachability (honest status)
//!
//! `MODCOLLECTGUIDS` is **dead/unreachable in the recovered 5.5 script**: the
//! only references to it, `MODCOLLECTSCANNER` and `MODCOLLECTFIXMOD` are the
//! three definitions themselves (zero callers). `modmanager.rs` documents the
//! same and ports `MODCOLLECTFIXMOD` as [`mod_collect_fix_mod`]. This module
//! therefore ports the form 1:1 and reconstructs the intended workflow from
//! the dead code:
//!
//! * opens the native F46 window (title "Change Mod GUIDs" / "Mod-GUIDs
//!   ändern", `$BTOK` "Fix mods", `$BTCANCEL` "Cancel", `$LFIXERLIST`
//!   `Anno 1800\mods | Origin` with `LVS_EX_FULLROWSELECT + LVS_EX_CHECKBOXES`,
//!   column widths `$GUIW-128` / `$GUIW-64`, and the four side buttons
//!   `$BTIGNOREHELP` (#fixguids), `$BTIGNOREDISABLE` (base-GUID prompt),
//!   `$BTIGNORESELALL`, `$BTIGNORESELNONE` with the original bitmaps and
//!   tooltips from the spec table);
//! * runs the reconstructed `MODCOLLECTSCANNER`: every immediate
//!   sub-directory of `$MODROOT` that is not hidden/disabled (`.`/`-` prefix)
//!   and has no `modtool.tag` is listed as `<folder> | Alien`; its
//!   `data/config/export/main/asset/assets.xml` (`ModOp[@Type="addNextSibling"
//!   | "addPrevSibling"]/Asset/Values/Standard/{GUID,InfoDescription}`) and
//!   `data/config/gui/texts_<game language>.xml` (`ModOp[@Type="add"]/Text/GUID`)
//!   are scanned for numeric GUIDs `< $LOWEST`, `> 10` and not in
//!   `$ODICTORIGINALTEXTS`; each such GUID is mapped to a fresh free GUID
//!   starting at `$LOWEST`; the row is checked when any problem was found;
//! * `$BTOK` runs the ported `mod_collect_fix_mod` for every checked row and
//!   counts `ModFixOutcome::Fixed` results (the source returned 1 or 0 per
//!   mod; skipped mods are listed in [`CollectFixRecord`]). If at least one
//!   mod was fixed, the YESNO question "You should purge cache files now. Do
//!   it?" is asked; answering yes records `purge_requested` and an honest
//!   notice because `FileDelete($APPTEMP & "*.cache")` + `RELOADAPP()` is an
//!   app-wide restart step outside this dialog;
//! * `$BTIGNOREDISABLE` asks "Enter a valid GUID to start with" (default
//!   `$LOWEST`), clamps to `>= $G_BASEGUIDLOWEST` (1400000000) and rescans;
//! * `$BTIGNORESELALL` / `$BTIGNORESELNONE` check / uncheck all rows;
//! * `$BTCANCEL` cancels (returns 0 in the source; blocking helper returns
//!   `cancelled = true`).
//!
//! # Dead-code bugs fixed (documented deviations)
//!
//! 1. **Scanner listed plain files as "Alien" mods.** `__FILELISTTOARRAY($MODROOT)`
//!    defaults to `$FLTA_FILESFOLDERS`, so files in `mods/` became rows. Only
//!    directories are listed here.
//! 2. **AddPrevSibling `InfoDescription` skipped the original-text check**
//!    (67040–67046); the port applies the same condition to both fields.
//! 3. **Add texts branch tested `$ODICTORIGINALTEXTS.Exists($VAL[1])`** (the
//!    first entry) instead of `$VAL[$M]` (67064). Every GUID is tested.
//! 4. **GUID allocation order/collisions.** `GETFREEGUID($LOWEST)` allocated
//!    against the global `$G_USEDGUIDS` cache only, so a later mod's existing
//!    GUID could be handed out again. [`scan_mods`] first collects every GUID
//!    it sees (plus `$ODICTORIGINALTEXTS`, the hard-coded `GETUSEDGUIDS`
//!    values and already allocated replacements) and allocates against that
//!    set; the mapping is deterministic and never overwrites a seen GUID.
//! 5. **`MODCOLLECTFIXMOD` is the ported backend** (`mod_collect_fix_mod`),
//!    not the broken `.in` re-read; the unused `$LOWEST` argument is dropped.
//! 6. **Close/Esc/Enter.** The source loop had no `$GUI_EVENT_CLOSE`/Esc case
//!    and no Enter handler; the port cancels on close/Esc and runs `$BTOK` on
//!    Enter.
//! 7. **Progress strip / WatchDog / cache purge + RELOADAPP.** `_PROGRESSON` /
//!    `_PROGRESSSET` / `_PROGRESSOFF` (secondary 460×87 window) are not shown:
//!    scanning runs synchronously when the dialog opens and on each rescan.
//!    `RELOADAPP()` and deleting `Temp/*.cache` are reported as an honest
//!    notice ([`CollectGuidsDialog::notice`], message box in the blocking
//!    helper); no external process is started. `AUTOINSTALL`/WatchDog is not
//!    part of this dead flow and is not invoked.
//! 8. **Help** (`INFOBOX("#fixguids")`, 67131): the blocking helper and the
//!    default `open_help: None` path open the in-process native F49
//!    `HtmlPanel` (`html_ui::show_info_box`); the optional `open_help`
//!    callback remains as a test/embedding seam. Missing help HTML sets an
//!    honest `notice` (no browser fallback).
//! 9. **`DESATURATEGUI_ON/OFF`** (67087 / 67158 / 67169): adopted in the
//!    blocking [`mod_collect_guids`] helper when `options.modal` is `true` and
//!    the parent is a live window, through
//!    `dialogs::ModalDesaturation::on(parent, resources)` —
//!    `DESATURATEGUI_ON($PARENT, $G_DESATURATE_VALUE)` (default step `-20`),
//!    gated by the INI `desaturate_value` setting (0 = no-op like 74560). The
//!    guard is stored in [`CollectGuidsDialog::desaturation`] for the modal
//!    loop and released on every exit (OK, Cancel, Close/Esc, `WM_QUIT`,
//!    drop) before the parent is explicitly re-enabled; guard-only fallback
//!    when capture fails/blank (`painted() == false`, parent still
//!    disabled/restored). `options.modal = false` (test/embedding extension)
//!    skips both the parent disable and the guard, matching its existing
//!    non-modal contract. The purge `YESNO` (67160) runs after the guard is
//!    released, like the source's `DESATURATEGUI_OFF` at 67158. The
//!    non-blocking [`CollectGuidsDialog::open`] core creates no guard.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindow, PostQuitMessage, SetForegroundWindow};

use modtool_core::asset_xml::Document;
use modtool_features::modmanager::{
    ModFixOutcome, ModFixSkip, ModManagerError, mod_collect_fix_mod,
};

use crate::app::{APP_TITLE, Prompt, build_prompt};
use crate::dialogs::{ModalDesaturation, YesNoOptions, YesNoResult, yes_no};
use crate::form::{Lang, translate};
use crate::form_data_extra;
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages};
use crate::resources::Resources;

/// Inventory id of the collect-GUIDs dialog (`MODCOLLECTGUIDS`).
pub const COLLECTGUIDS_FORM_ID: &str = "F46";
/// `$GUIW` (67089).
pub const COLLECTGUIDS_WIDTH: i32 = 500;
/// `$GUIH` (67090).
pub const COLLECTGUIDS_HEIGHT: i32 = 600;
/// `$G_BASEGUIDLOWEST` (38958).
pub const BASE_GUID_LOWEST: u32 = 1_400_000_000;
/// `$G_ASSETXML` relative path (38961), without leading backslash.
pub const ASSETS_XML_RELATIVE: &str = "data/config/export/main/asset/assets.xml";
/// `$G_GAME_LANGUAGE` default.
pub const DEFAULT_GAME_LANGUAGE: &str = "german";
/// `YESNO` text (67162).
pub const PURGE_QUESTION: &str = "You should purge cache files now. Do it?";
/// `GETUSERVALUE` prompt (67133).
pub const BASE_GUID_PROMPT: &str = "Enter a valid GUID to start with";
/// Help anchor passed to `INFOBOX` (67131).
pub const HELP_ANCHOR: &str = "#fixguids";
/// Centring offset relative to the 1600×692 editor.
pub const COLLECTGUIDS_OWNER_OFFSET: (i32, i32) = (
    (1600 - COLLECTGUIDS_WIDTH) / 2,
    (692 - COLLECTGUIDS_HEIGHT) / 2,
);
/// `GETUSEDGUIDS` hard-coded used GUIDs (57389–57400).
pub const RESERVED_USED_GUIDS: [u32; 18] = [
    1_700_009_001,
    1_700_009_002,
    1_700_009_003,
    1_700_009_004,
    1_700_009_005,
    1_700_009_006,
    1_700_009_007,
    1_700_009_008,
    1_700_009_009,
    1_700_009_010,
    1_700_009_011,
    1_700_009_012,
    2_000_006_000,
    2_000_006_004,
    1_620_000_100,
    1_620_000_101,
    1_620_000_102,
    1_620_000_103,
];

// ---------------------------------------------------------------------------
// Scanner (`MODCOLLECTSCANNER`, 67003–67078)
// ---------------------------------------------------------------------------

/// Inputs of [`scan_mods`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanOptions {
    /// `$LOWEST`: GUIDs below this value are considered problematic.
    pub lowest: u32,
    /// `$G_GAME_LANGUAGE` used for `texts_<language>.xml`.
    pub language: String,
    /// `$ODICTORIGINALTEXTS` keys: GUIDs that belong to the original game
    /// texts (never rewritten).
    pub original_texts: BTreeSet<u32>,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            lowest: BASE_GUID_LOWEST,
            language: DEFAULT_GAME_LANGUAGE.to_owned(),
            original_texts: BTreeSet::new(),
        }
    }
}

impl ScanOptions {
    /// Defaults with the original-text GUIDs loaded from the shipped
    /// `texts_<lang>.xml` of `$G_GAME_LANGUAGE`.
    pub fn from_resources(resources: &Resources, language: &str) -> Self {
        let lower = language.trim().to_ascii_lowercase();
        let lang = if lower == "german" {
            Lang::German
        } else {
            Lang::English
        };
        let original_texts = resources
            .texts_path(lang)
            .map(|path| original_texts_guids_from_xml(&path))
            .unwrap_or_default();
        Self {
            lowest: BASE_GUID_LOWEST,
            language: if language.trim().is_empty() {
                DEFAULT_GAME_LANGUAGE.to_owned()
            } else {
                language.trim().to_owned()
            },
            original_texts,
        }
    }
}

/// One row of `$LFIXERLIST` (`<mod folder> | Alien`, 67068).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanRow {
    /// Folder name below `$MODROOT` (ListView column 0).
    pub name: String,
    /// Origin column (`"Alien"`).
    pub origin: String,
    /// Row checked at insertion (`$IFOUND > 0`, 67069–67071).
    pub checked: bool,
    /// Number of problematic GUID occurrences found in this mod.
    pub problems: usize,
}

/// Result of [`scan_mods`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanResult {
    /// ListView rows in folder-name order.
    pub rows: Vec<ScanRow>,
    /// `$ODICTPROBLEMGUIDS` in insertion order: `(old GUID, new GUID)`.
    pub mapping: Vec<(u32, u32)>,
}

/// Parse a numeric XML value like AutoIt `Int(text)` (leading/trailing
/// whitespace ignored, decimal digits only; anything else yields `None`).
fn parse_guid_value(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<u32>().ok()
}

fn modop_type(document: &Document, modop: modtool_core::asset_xml::NodeId) -> String {
    document
        .attr(modop, "Type")
        .map(|value| value.into_owned())
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

/// Extract the GUID-like values of `assets.xml` for `MODCOLLECTSCANNER`:
/// `/ModOps/ModOp[@Type="addNextSibling" or "addPrevSibling"]/Asset/Values/
/// Standard/{GUID,InfoDescription}` (67016–67047).
fn assets_xml_values(document: &Document) -> Vec<u32> {
    let mut values = Vec::new();
    let Some(root) = document.root_element() else {
        return values;
    };
    for modop in document.children_named(root, "ModOp") {
        let kind = modop_type(document, modop);
        if kind != "addnextsibling" && kind != "addprevsibling" {
            continue;
        }
        for asset in document.children_named(modop, "Asset") {
            let Some(values_node) = document.child(asset, "Values") else {
                continue;
            };
            let Some(standard) = document.child(values_node, "Standard") else {
                continue;
            };
            for field in ["GUID", "InfoDescription"] {
                if let Some(value) = document
                    .child_text(standard, field)
                    .and_then(|text| parse_guid_value(&text))
                {
                    values.push(value);
                }
            }
        }
    }
    values
}

/// Extract `//ModOp[@Type="add"]/Text/GUID` values of `texts_<lang>.xml`
/// (67057–67067).
fn texts_xml_values(document: &Document) -> Vec<u32> {
    let mut values = Vec::new();
    let Some(root) = document.root_element() else {
        return values;
    };
    for modop in document.children_named(root, "ModOp") {
        if modop_type(document, modop) != "add" {
            continue;
        }
        for text_node in document.children_named(modop, "Text") {
            if let Some(value) = document
                .child_text(text_node, "GUID")
                .and_then(|text| parse_guid_value(&text))
            {
                values.push(value);
            }
        }
    }
    values
}

/// Read an XML file's ModOp values with the tolerant DOM; `None` when the
/// file is missing or unreadable (the AutoIt `_XMLFILEOPEN(...) <> -1` guard).
fn read_document(path: &Path) -> Option<Document> {
    let bytes = fs::read(path).ok()?;
    Document::parse_bytes(&bytes).ok()
}

/// `$ODICTORIGINALTEXTS` keys from a game/mod `texts_<lang>.xml` file: every
/// `<Text><GUID>…</GUID><Text>…</Text></Text>` entry.
pub fn original_texts_guids_from_xml(path: &Path) -> BTreeSet<u32> {
    let mut guids = BTreeSet::new();
    let Some(document) = read_document(path) else {
        return guids;
    };
    let Some(root) = document.root_element() else {
        return guids;
    };
    for node in document.descendants_named(root, "Text") {
        if let Some(value) = document
            .child_text(node, "GUID")
            .and_then(|text| parse_guid_value(&text))
        {
            guids.insert(value);
        }
    }
    guids
}

struct RawMod {
    name: String,
    values: Vec<u32>,
}

fn find_modtool_tag(folder: &Path) -> bool {
    if folder.join("modtool.tag").is_file() {
        return true;
    }
    // Case-insensitive probe for case-sensitive filesystems / tests.
    let Ok(entries) = fs::read_dir(folder) else {
        return false;
    };
    entries.flatten().any(|entry| {
        entry
            .file_name()
            .to_string_lossy()
            .eq_ignore_ascii_case("modtool.tag")
            && entry.path().is_file()
    })
}

fn allocate_free_guid(lowest: u32, used: &mut BTreeSet<u32>) -> u32 {
    let mut candidate = lowest.max(BASE_GUID_LOWEST);
    loop {
        if used.insert(candidate) {
            return candidate;
        }
        match candidate.checked_add(1) {
            Some(next) => candidate = next,
            None => return candidate,
        }
    }
}

/// Reconstructed `MODCOLLECTSCANNER($MODROOT, $LFIXERLIST, $LOWEST)`
/// (67003–67078) as a pure data pass.
///
/// * Lists the immediate sub-directories of `mod_root` sorted by name
///   (deviation 1: plain files are ignored).
/// * Skips folders whose name starts with `.`/`-` and folders with
///   `modtool.tag`.
/// * Collects problem GUIDs from `assets.xml` and `texts_<language>.xml`
///   (fields above), allocates a replacement GUID for every numeric value
///   `10 < value < lowest` not in `original_texts`, and maps the first
///   occurrence only (`DICTADD` does not overwrite, 38194–38198).
pub fn scan_mods(mod_root: &Path, options: &ScanOptions) -> ScanResult {
    let mut result = ScanResult::default();
    let Ok(entries) = fs::read_dir(mod_root) else {
        return result;
    };
    let mut folders: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| {
            entry
                .file_name()
                .to_str()
                .map(|name| (name.to_owned(), entry.path()))
        })
        .collect();
    folders.sort_by(|a, b| a.0.cmp(&b.0));

    let language = if options.language.trim().is_empty() {
        DEFAULT_GAME_LANGUAGE
    } else {
        options.language.trim()
    };

    // Pass 1: read every candidate mod and collect all GUID values seen.
    let mut raw_mods: Vec<RawMod> = Vec::new();
    for (name, path) in &folders {
        if name.starts_with('.') || name.starts_with('-') {
            continue;
        }
        if find_modtool_tag(path) {
            continue;
        }
        let mut values = Vec::new();
        if let Some(document) = read_document(&path.join(ASSETS_XML_RELATIVE)) {
            values.extend(assets_xml_values(&document));
        }
        let texts_path = path
            .join("data")
            .join("config")
            .join("gui")
            .join(format!("texts_{language}.xml"));
        if let Some(document) = read_document(&texts_path) {
            values.extend(texts_xml_values(&document));
        }
        raw_mods.push(RawMod {
            name: name.clone(),
            values,
        });
    }

    // Used-GUID set: original texts, hard-coded GETUSEDGUIDS values and every
    // numeric value seen in the scanned files (deviation 4).
    let mut used: BTreeSet<u32> = options.original_texts.clone();
    used.extend(RESERVED_USED_GUIDS);
    for raw in &raw_mods {
        used.extend(raw.values.iter().copied());
    }

    // Pass 2: build the old -> new mapping and the row checks.
    let mut mapping_index: HashMap<u32, usize> = HashMap::new();
    for raw in &raw_mods {
        let mut problems = 0usize;
        for &value in &raw.values {
            if value <= 10 || value >= options.lowest || options.original_texts.contains(&value) {
                continue;
            }
            problems += 1;
            if let std::collections::hash_map::Entry::Vacant(entry) = mapping_index.entry(value) {
                let replacement = allocate_free_guid(options.lowest, &mut used);
                entry.insert(result.mapping.len());
                result.mapping.push((value, replacement));
            }
        }
        result.rows.push(ScanRow {
            name: raw.name.clone(),
            origin: "Alien".to_owned(),
            checked: problems > 0,
            problems,
        });
    }
    result
}

// ---------------------------------------------------------------------------
// Dialog
// ---------------------------------------------------------------------------

/// One `MODCOLLECTFIXMOD` result recorded by `$BTOK`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectFixRecord {
    /// Mod folder name (ListView column 0).
    pub mod_name: String,
    /// `Fixed(report)` / `Skipped(reason)` or the backend error text.
    pub outcome: Result<ModFixOutcome, String>,
}

/// Result returned by the blocking [`mod_collect_guids`] helper.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CollectGuidsResult {
    /// `true` when `$BTOK` finished the dialog (`Return 1`); `false` for
    /// `$BTCANCEL`/Esc/close (`Return 0`).
    pub accepted: bool,
    /// Number of mods whose outcome was `ModFixOutcome::Fixed`.
    pub fixed_mods: usize,
    /// Per-mod outcomes in row order.
    pub records: Vec<CollectFixRecord>,
    /// The old -> new GUID mapping used for the fixes.
    pub mapping: Vec<(u32, u32)>,
    /// The user answered yes to the cache-purge question.
    pub purge_requested: bool,
    /// Honest notice for the unported cache purge / `RELOADAPP()` step.
    pub notice: Option<String>,
    /// Last scanned `$LOWEST`.
    pub lowest: u32,
}

pub type HelpHandler = Box<dyn FnMut(&str)>;

/// Test/embedding hook run once by the blocking helper after opening.
pub type OpenedHook = Box<dyn FnMut(&mut CollectGuidsDialog)>;

/// Inputs of [`CollectGuidsDialog::open`] / [`mod_collect_guids`].
pub struct CollectGuidsOptions {
    /// `$MODROOT` (the Anno `mods` directory or a test temp dir).
    pub mod_root: PathBuf,
    /// `$LOWEST`; `0` uses [`BASE_GUID_LOWEST`].
    pub lowest: u32,
    /// `$G_GAME_LANGUAGE`; empty uses [`DEFAULT_GAME_LANGUAGE`].
    pub language: String,
    /// `$ODICTORIGINALTEXTS` keys; `None` loads them from the shipped game
    /// texts of [`lang`](Self::lang).
    pub original_texts: Option<BTreeSet<u32>>,
    /// Disable `parent` while the blocking helper runs (default `true`).
    pub modal: bool,
    /// Optional help callback (`INFOBOX("#fixguids")`, 67131) for tests or
    /// embedders; `None` opens the in-process native F49 `HtmlPanel`
    /// (`html_ui::show_info_box`, honest notice when the help file is missing).
    pub open_help: Option<HelpHandler>,
    /// Test/embedding hook run once by the blocking helper after opening.
    pub on_opened: Option<OpenedHook>,
}

impl Default for CollectGuidsOptions {
    fn default() -> Self {
        Self {
            mod_root: PathBuf::new(),
            lowest: BASE_GUID_LOWEST,
            language: DEFAULT_GAME_LANGUAGE.to_owned(),
            original_texts: None,
            modal: true,
            open_help: None,
            on_opened: None,
        }
    }
}

/// Native F46 `MODCOLLECTGUIDS` dialog.
pub struct CollectGuidsDialog {
    /// Native F46 form (16 controls + runtime ListView rows).
    pub form: NativeForm,
    lang: Lang,
    resources: Resources,
    mod_root: PathBuf,
    language: String,
    lowest: u32,
    original_texts: BTreeSet<u32>,
    rows: Vec<ScanRow>,
    mapping: Vec<(u32, u32)>,
    done: bool,
    accepted: bool,
    pending_purge: Option<String>,
    purge_requested: bool,
    notice: Option<String>,
    fix_records: Vec<CollectFixRecord>,
    prompt: Option<Prompt>,
    open_help: Option<HelpHandler>,
    last_help_anchor: Option<String>,
    on_opened: Option<OpenedHook>,
    /// In-process `INFOBOX` help panel (`#fixguids`), F49 `html_ui`.
    help_panel: Option<crate::html_ui::HtmlPanel>,
    /// `DESATURATEGUI_ON/OFF` guard (67087/67158/67169), created only by the
    /// blocking [`mod_collect_guids`] helper when `modal` and the parent is
    /// live.
    desaturation: Option<ModalDesaturation>,
}

impl CollectGuidsDialog {
    /// Create the native F46 window, run `MODCOLLECTSCANNER` against
    /// `options.mod_root` and show the dialog.
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        mut options: CollectGuidsOptions,
    ) -> Result<Self, String> {
        let spec = form_data_extra::form(COLLECTGUIDS_FORM_ID)
            .ok_or_else(|| "form spec F46 (MODCOLLECTGUIDS) is missing".to_owned())?;
        let owner = if parent.is_null() { None } else { Some(parent) };
        let form = NativeForm::create(
            &spec.window,
            spec.controls,
            spec.menus,
            resources,
            lang,
            CreateOptions {
                position: None,
                owner,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: Some(COLLECTGUIDS_OWNER_OFFSET),
            },
        )?;
        // 67098–67111: ListView checkboxes + column widths.
        form.listview_enable_checkboxes("$LFIXERLIST");
        form.listview_set_column_width("$LFIXERLIST", 0, COLLECTGUIDS_WIDTH - 128);
        form.listview_set_column_width("$LFIXERLIST", 1, COLLECTGUIDS_WIDTH - 64);
        let language = if options.language.trim().is_empty() {
            DEFAULT_GAME_LANGUAGE.to_owned()
        } else {
            options.language.trim().to_owned()
        };
        let original_texts = options
            .original_texts
            .take()
            .unwrap_or_else(|| ScanOptions::from_resources(resources, &language).original_texts);
        let lowest = if options.lowest == 0 {
            BASE_GUID_LOWEST
        } else {
            options.lowest.max(BASE_GUID_LOWEST)
        };
        let mut dialog = Self {
            form,
            lang,
            resources: resources.clone(),
            mod_root: options.mod_root.clone(),
            language,
            lowest,
            original_texts,
            rows: Vec::new(),
            mapping: Vec::new(),
            done: false,
            accepted: false,
            pending_purge: None,
            purge_requested: false,
            notice: None,
            fix_records: Vec::new(),
            prompt: None,
            open_help: options.open_help.take(),
            last_help_anchor: None,
            on_opened: options.on_opened.take(),
            help_panel: None,
            desaturation: None,
        };
        dialog.rescan(lowest);
        dialog.form.show();
        Ok(dialog)
    }

    fn take_opened_hook(&mut self) -> Option<OpenedHook> {
        self.on_opened.take()
    }

    /// `MODCOLLECTSCANNER($MODROOT, $LFIXERLIST, $LOWEST)`: run [`scan_mods`],
    /// repopulate `$LFIXERLIST` (`name | Alien`) and check rows with problems.
    pub fn rescan(&mut self, lowest: u32) {
        self.lowest = lowest.max(BASE_GUID_LOWEST);
        let result = scan_mods(
            &self.mod_root,
            &ScanOptions {
                lowest: self.lowest,
                language: self.language.clone(),
                original_texts: self.original_texts.clone(),
            },
        );
        self.rows = result.rows;
        self.mapping = result.mapping;
        self.populate_rows(None);
    }

    fn populate_rows(&self, checked_override: Option<&[bool]>) {
        self.form.listview_clear("$LFIXERLIST");
        for (index, row) in self.rows.iter().enumerate() {
            self.form
                .listview_add_row("$LFIXERLIST", &[row.name.clone(), row.origin.clone()]);
            let checked = checked_override
                .and_then(|states| states.get(index).copied())
                .unwrap_or(row.checked);
            if checked {
                self.form.listview_set_checked("$LFIXERLIST", index, true);
            }
        }
        self.form
            .listview_set_column_width("$LFIXERLIST", 0, COLLECTGUIDS_WIDTH - 128);
        self.form
            .listview_set_column_width("$LFIXERLIST", 1, COLLECTGUIDS_WIDTH - 64);
    }

    fn checked_states(&self) -> Vec<bool> {
        (0..self.form.listview_count("$LFIXERLIST"))
            .map(|index| self.form.listview_is_checked("$LFIXERLIST", index))
            .collect()
    }

    /// Re-create the form in another language preserving rows, check states,
    /// `$LOWEST` and mapping (not an AutoIt event; convenience for the port's
    /// F7 convention and language tests).
    pub fn set_language(&mut self, parent: HWND, lang: Lang) -> Result<(), String> {
        if lang == self.lang {
            return Ok(());
        }
        let states = self.checked_states();
        let spec = form_data_extra::form(COLLECTGUIDS_FORM_ID)
            .ok_or_else(|| "form spec F46 (MODCOLLECTGUIDS) is missing".to_owned())?;
        let owner = if parent.is_null() { None } else { Some(parent) };
        let form = NativeForm::create(
            &spec.window,
            spec.controls,
            spec.menus,
            &self.resources,
            lang,
            CreateOptions {
                position: None,
                owner,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: Some(COLLECTGUIDS_OWNER_OFFSET),
            },
        )?;
        form.listview_enable_checkboxes("$LFIXERLIST");
        let old = std::mem::replace(&mut self.form, form);
        drop(old);
        self.lang = lang;
        self.populate_rows(Some(&states));
        self.form.show();
        Ok(())
    }

    /// `$LOWEST` currently used by the scanner.
    pub fn lowest(&self) -> u32 {
        self.lowest
    }

    /// Current scan rows.
    pub fn rows(&self) -> &[ScanRow] {
        &self.rows
    }

    /// Current `$ODICTPROBLEMGUIDS` (`old -> new`) in insertion order.
    pub fn mapping(&self) -> &[(u32, u32)] {
        &self.mapping
    }

    /// `MODCOLLECTFIXMOD` records produced by `$BTOK`.
    pub fn fix_records(&self) -> &[CollectFixRecord] {
        &self.fix_records
    }

    /// `true` after `$BTOK`, `$BTCANCEL`, Esc or close.
    pub fn is_finished(&self) -> bool {
        self.done
    }

    /// `true` when finished through `$BTOK` (source `Return 1`).
    pub fn is_accepted(&self) -> bool {
        self.accepted
    }

    /// Pending YESNO question after a successful fix run.
    pub fn pending_purge_question(&self) -> Option<&str> {
        self.pending_purge.as_deref()
    }

    /// The user answered yes to the purge question.
    pub fn purge_requested(&self) -> bool {
        self.purge_requested
    }

    /// Honest notice for steps not ported (cache purge / `RELOADAPP()`).
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// Last `INFOBOX` anchor requested through `$BTIGNOREHELP`.
    pub fn last_help_anchor(&self) -> Option<&str> {
        self.last_help_anchor.as_deref()
    }

    /// Active native `INFOBOX` help panel (F49), when open.
    pub fn help_panel(&self) -> Option<&crate::html_ui::HtmlPanel> {
        self.help_panel.as_ref()
    }

    /// Whether the embedded base-GUID prompt is open.
    pub fn prompt_active(&self) -> bool {
        self.prompt.is_some()
    }

    /// Active `DESATURATEGUI_ON` guard while the blocking helper runs
    /// (`options.modal` and a live parent); `None` in the non-blocking core.
    pub fn desaturation(&self) -> Option<&ModalDesaturation> {
        self.desaturation.as_ref()
    }

    /// Whether the modal desaturation guard currently holds the parent
    /// disabled/desaturated (`DESATURATEGUI_ON` active).
    pub fn desaturation_active(&self) -> bool {
        self.desaturation
            .as_ref()
            .is_some_and(ModalDesaturation::active)
    }

    /// Take the dialog's result (after [`Self::is_finished`]).
    pub fn result(&self) -> CollectGuidsResult {
        let fixed_mods = self
            .fix_records
            .iter()
            .filter(|record| matches!(record.outcome, Ok(ModFixOutcome::Fixed(_))))
            .count();
        CollectGuidsResult {
            accepted: self.accepted,
            fixed_mods,
            records: self.fix_records.clone(),
            mapping: self.mapping.clone(),
            purge_requested: self.purge_requested,
            notice: self.notice.clone(),
            lowest: self.lowest,
        }
    }

    /// Check or uncheck every row (`$BTIGNORESELALL` / `$BTIGNORESELNONE`).
    pub fn set_all_checked(&self, checked: bool) {
        for index in 0..self.form.listview_count("$LFIXERLIST") {
            self.form
                .listview_set_checked("$LFIXERLIST", index, checked);
        }
    }

    /// MB_YESNO outcome for the pending purge question.
    pub fn answer_purge(&mut self, yes: bool) {
        if self.pending_purge.take().is_none() {
            return;
        }
        if yes {
            self.purge_requested = true;
            self.notice = Some(
                "Cache purge (Temp/*.cache) and RELOADAPP() are not ported; delete the ModTool Temp cache files manually and restart."
                    .to_owned(),
            );
        }
        self.accepted = true;
        self.done = true;
    }

    fn cancel(&mut self) {
        crate::html_ui::close_info_box(&mut self.help_panel);
        if let Some(prompt) = self.prompt.take() {
            drop(prompt);
            self.form.enable(true);
            self.form.foreground();
        }
        self.pending_purge = None;
        self.accepted = false;
        self.done = true;
    }

    fn open_base_prompt(&mut self) {
        let message = translate(self.lang, BASE_GUID_PROMPT);
        let default = self.lowest.to_string();
        match build_prompt(
            &self.resources,
            self.lang,
            self.form.hwnd,
            &message,
            &default,
        ) {
            Ok(prompt) => {
                self.form.enable(false);
                self.prompt = Some(prompt);
            }
            Err(error) => {
                self.notice = Some(format!("Could not open the input dialog: {error}"));
            }
        }
    }

    fn handle_prompt_event(&mut self, event: UiEvent) {
        let main_close = matches!(
            event,
            UiEvent::Close { window } if window == self.form.hwnd as isize
        );
        let Some(prompt) = self.prompt.as_mut() else {
            return;
        };
        prompt.handle_event(event);
        if main_close && !prompt.done {
            prompt.done = true;
            prompt.accepted = false;
        }
        if prompt.done {
            let prompt = self.prompt.take().expect("prompt");
            let accepted = prompt.accepted;
            let value = prompt.value.clone();
            drop(prompt);
            self.form.enable(true);
            self.form.foreground();
            if main_close {
                self.cancel();
                return;
            }
            self.finish_prompt(accepted, value);
        }
    }

    fn finish_prompt(&mut self, accepted: bool, value: String) {
        if !accepted {
            return;
        }
        if let Ok(parsed) = value.trim().parse::<u32>() {
            let lowest = parsed.max(BASE_GUID_LOWEST);
            self.rescan(lowest);
        }
    }

    /// Test/embedding helper: accept the open base-GUID prompt with `value`
    /// (same path as pressing Enter in the prompt). Returns `false` when no
    /// prompt is open.
    #[doc(hidden)]
    pub fn submit_base_guid(&mut self, value: &str) -> bool {
        let Some(mut prompt) = self.prompt.take() else {
            return false;
        };
        prompt.value = value.to_owned();
        prompt.done = true;
        prompt.accepted = true;
        drop(prompt);
        self.form.enable(true);
        self.form.foreground();
        self.finish_prompt(true, value.to_owned());
        true
    }

    /// Cancel the open base-GUID prompt without rescanning.
    #[doc(hidden)]
    pub fn cancel_base_guid_prompt(&mut self) -> bool {
        let Some(prompt) = self.prompt.take() else {
            return false;
        };
        drop(prompt);
        self.form.enable(true);
        self.form.foreground();
        true
    }

    fn run_fix(&mut self) {
        let mapping: Vec<(String, String)> = self
            .mapping
            .iter()
            .map(|(old, new)| (old.to_string(), new.to_string()))
            .collect();
        let count = self.form.listview_count("$LFIXERLIST");
        self.fix_records.clear();
        for index in 0..count {
            if !self.form.listview_is_checked("$LFIXERLIST", index) {
                continue;
            }
            let name = self
                .rows
                .get(index)
                .map(|row| row.name.clone())
                .unwrap_or_else(|| self.form.listview_cell("$LFIXERLIST", index, 0));
            // 67155: names starting with "-" or "." are skipped by the original
            // before calling MODCOLLECTFIXMOD.
            if name.starts_with('-') || name.starts_with('.') {
                continue;
            }
            let outcome = match mod_collect_fix_mod(&self.mod_root, &name, &mapping, &self.language)
            {
                Ok(outcome) => Ok(outcome),
                Err(error) => Err(format_modmanager_error(&error)),
            };
            self.fix_records.push(CollectFixRecord {
                mod_name: name,
                outcome,
            });
        }
        let fixed = self
            .fix_records
            .iter()
            .filter(|record| matches!(record.outcome, Ok(ModFixOutcome::Fixed(_))))
            .count();
        if fixed > 0 {
            self.pending_purge = Some(translate(self.lang, PURGE_QUESTION));
        } else {
            self.accepted = true;
            self.done = true;
        }
    }

    fn request_help(&mut self) {
        self.last_help_anchor = Some(HELP_ANCHOR.to_owned());
        if let Some(handler) = self.open_help.as_mut() {
            handler(HELP_ANCHOR);
            return;
        }
        if let Err(error) = crate::html_ui::show_info_box(
            &mut self.help_panel,
            &self.resources,
            self.lang,
            HELP_ANCHOR,
            self.form.hwnd,
        ) {
            self.notice = Some(format!("Help {HELP_ANCHOR} is not available: {error}"));
        }
    }

    /// Feed one event. Returns `true` when the dialog finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.done {
            return true;
        }
        if crate::html_ui::dispatch_info_box(&mut self.help_panel, event) {
            return false;
        }
        if self.prompt.is_some() {
            self.handle_prompt_event(event);
            return self.done;
        }
        if self.pending_purge.is_some() {
            match event {
                UiEvent::Close { .. } | UiEvent::Destroyed { .. } => self.answer_purge(false),
                UiEvent::Key { vk: 0x1B, .. } => self.answer_purge(false),
                UiEvent::Key { vk: 0x0D, .. } => self.answer_purge(true),
                _ => {}
            }
            return self.done;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } | UiEvent::Destroyed { window } if window == hwnd => {
                self.cancel();
            }
            UiEvent::Key { vk, .. } => match vk {
                0x1B => self.cancel(),
                0x0D => self.run_fix(),
                _ => {}
            },
            UiEvent::Command { window, id, code } if window == hwnd && code == 0 => {
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                match var {
                    "$BTOK" => self.run_fix(),
                    "$BTCANCEL" => self.cancel(),
                    "$BTIGNOREHELP" => self.request_help(),
                    "$BTIGNOREDISABLE" => self.open_base_prompt(),
                    "$BTIGNORESELALL" => self.set_all_checked(true),
                    "$BTIGNORESELNONE" => self.set_all_checked(false),
                    _ => {}
                }
            }
            _ => {}
        }
        self.done
    }
}

fn format_modmanager_error(error: &ModManagerError) -> String {
    error.to_string()
}

/// Skip description for tests/docs (`ModFixSkip` is re-exported here so
/// callers only import this module).
pub fn describe_skip(skip: ModFixSkip) -> &'static str {
    match skip {
        ModFixSkip::HiddenOrDisabled => "hidden or disabled folder name",
        ModFixSkip::HasModToolTag => "has modtool.tag",
        ModFixSkip::MissingTexts => "missing texts file",
    }
}

/// Blocking `MODCOLLECTGUIDS($MODROOT, $LOWEST)` helper (67079–67175).
///
/// Creates the dialog centred on the editor, disables `parent` when
/// `options.modal`, pumps messages, delegates the YESNO purge question to
/// `crate::dialogs::yes_no`, drops the form, re-enables/focuses `parent` and
/// returns the [`CollectGuidsResult`] (`accepted = Return 1`). An honest
/// message box reports the unported cache purge / `RELOADAPP()` step when the
/// user answered yes.
pub fn mod_collect_guids(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: CollectGuidsOptions,
) -> CollectGuidsResult {
    let modal = options.modal;
    let mut dialog = match CollectGuidsDialog::open(parent, lang, resources, options) {
        Ok(dialog) => dialog,
        Err(error) => {
            message_box(
                parent,
                &format!("Could not open the collect-GUIDs dialog: {error}"),
                APP_TITLE,
                0x30,
            );
            return CollectGuidsResult {
                notice: Some(format!("Could not open the collect-GUIDs dialog: {error}")),
                ..CollectGuidsResult::default()
            };
        }
    };
    let has_parent = !parent.is_null() && unsafe { IsWindow(parent) != 0 };
    let disable_parent = modal && has_parent;
    if disable_parent {
        // DESATURATEGUI_ON($PARENT, $G_DESATURATE_VALUE) (67087), gated by the
        // INI desaturate_value setting (0 = no-op like 74560).
        dialog.desaturation = Some(ModalDesaturation::on(parent, resources));
        unsafe {
            EnableWindow(parent, 0);
        }
    }
    if let Some(mut hook) = dialog.take_opened_hook() {
        hook(&mut dialog);
    }
    loop {
        if dialog.is_finished() {
            break;
        }
        if let Some(question) = dialog.pending_purge_question().map(str::to_owned) {
            let answer = yes_no(
                parent,
                lang,
                resources,
                &YesNoOptions {
                    header: "",
                    text: &question,
                    mode: 1,
                    close: 0,
                    fmt: 0,
                },
            );
            dialog.answer_purge(answer == YesNoResult::Yes);
            continue;
        }
        if !pump_messages(10) {
            unsafe {
                PostQuitMessage(0);
            }
            break;
        }
        for event in drain_events() {
            if dialog.handle_event(event) {
                break;
            }
        }
    }
    let result = dialog.result();
    // DESATURATEGUI_OFF($ISDESAT, 1, $PARENT) (67158/67169) before the purge
    // YESNO / explicit parent re-enable fallback.
    if let Some(desaturation) = dialog.desaturation.take() {
        desaturation.off();
    }
    drop(dialog);
    if disable_parent {
        unsafe {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
        }
    }
    if result.purge_requested {
        if let Some(notice) = &result.notice {
            message_box(parent, notice, APP_TITLE, 0x40);
        }
    }
    result
}
