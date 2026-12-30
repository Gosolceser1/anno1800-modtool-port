//! Native port of the "GUID Manager" dialog (`CREATEGUIDMGR`, form **F47**).
//!
//! Source of truth: `_research/autoit/AssetEditor.decoded.au3` (ModTool 5.5,
//! SHA-256 `0D2723C6…EF22F716`). Every line reference below is to that file.
//!
//! | AutoIt function | Lines | Rust entry point |
//! |---|---|---|
//! | `CREATEGUIDMGR` | 67854–67975 | [`GuidManagerDialog`], [`create_guid_manager`] |
//! | `REFRESHGUIDLISTVIEW` | 67813–67848 | [`GuidManagerDialog::refresh_guid_listview`] |
//! | `SCANDOUBLEGUIDS` | 68018–68053 | [`modtool_features::guid::scan_double_guids`] |
//! | `FIXDOUBLEGUIDS` | 67993–68017 | [`modtool_features::guid::fix_double_guids`] |
//! | `REPLACESTRINGINFILE` | 67976–67992 | [`modtool_features::guid::replace_guid_references`] |
//! | `MODREADTAG` | 67849–67853 | [`modtool_features::modmanager::mod_read_tag`] |
//! | `GETUSERGUID` | 55898–55943 | [`crate::dialogs::get_user_guid`] (F23) |
//! | `YESNO` | 55523–55645 | [`crate::dialogs::yes_no`] (F18) |
//! | `INFOBOX("#guidmanager")` | 67931–67932 | native F49 `HtmlPanel` (`html_ui::show_info_box`) |
//!
//! # Behaviour
//!
//! * Native 740×460 layered popup (owned by the parent at the source offset
//!   `((1600-740)/2, (692-460)/2) = (430, 116)`): `CREATEWINDOW(740, 460, 1)`
//!   border pictures plus the extra `top_clear.bmp` picture at 67861, yellow
//!   "GUID Manager" title (20 pt bold Bookman), help bitmap button at
//!   `(690, 0, 50, 40)`, labels "MODs in .\new_mods", "GUIDs used in" and
//!   "Double GUIDs found" (each also its tooltip), the three ListViews
//!   `$LVMODS` (`MOD|Type`), `$LVGUIDS` (`GUID|Used`), `$LVDBLGUIDS`
//!   (`Mod|GUID|Used in`) with source column widths (170 each first column) and
//!   the four text buttons (Change selected GUID, Help, Fix double GUIDs,
//!   Close). `$BTFIXMODS` starts disabled (67815 / 67879).
//! * `$LVMODS` lists every folder of `new_mods` that has a `modtool.tag`;
//!   the Type column is line 2 (`MODREADTAG`, 67897–67902); row 0 is selected.
//! * `REFRESHGUIDLISTVIEW` reads the selected mod's
//!   `data\config\export\main\asset\assets.xml`, fills `$LVGUIDS` with every
//!   `//Standard/GUID` (`GUID`) and `//Standard/InfoDescription` (`Desc`) in
//!   `[GUID_MIN, GUID_MAX]` that is not a separator-mod value (`ISSEPMOD`),
//!   scans the target folder for double GUIDs (`SCANDOUBLEGUIDS`) into
//!   `$LVDBLGUIDS` (`Mod|GUID|Used in` rows) and enables `$BTFIXMODS` only
//!   when duplicates exist.
//! * `$BTCHANGEGUID` (and double-click on `$LVGUIDS`) prompts with
//!   `GETUSERGUID(GUI_TRANSLATE("New GUID:"))`; a value in
//!   `[GUID_MIN, GUID_MAX]` rewrites the selected GUID in the selected mod's
//!   `assets.xml` and every `texts_<lang>.xml` under `data\config\gui`
//!   (`REPLACESTRINGINFILE`), then refreshes the lists. Out-of-range values
//!   show `"Invalid GUID. Must be in <MIN>-<MAX>"`.
//! * `$BTFIXMODS` confirms with YESNO (`"Correct all double GUIDs? This will
//!   change files in new_mods!"`), runs `FIXDOUBLEGUIDS` on `new_mods` with a
//!   GUID registry seeded from the cache and every mod (so fresh GUIDs never
//!   collide), shows `"<N> double GUIDs fixed"` and refreshes.
//! * Double-click on `$LVMODS` refreshes the GUID lists.
//! * `$BTCLOSEMODMAN` / Esc / window close ends the dialog (the original also
//!   restored its global XML file handle; the Rust port keeps no global XML
//!   handle).
//!
//! # Fixed legacy defects / deviations
//!
//! 1. **`REPLACESTRINGINFILE`** (67976–67992) rewrote text lines through a
//!    shared temp file with a case-insensitive single-occurrence replacement,
//!    corrupting XML when a GUID appeared in comments/CDATA, on the same line
//!    twice, or in the last line without a newline. The port uses the XML-aware
//!    [`replace_guid_references`] (text/CDATA nodes and attribute values only)
//!    and writes atomically to a sibling temp file.
//! 2. **`FIXDOUBLEGUIDS`** (67993–68017) allocated new GUIDs through
//!    `GETFREEGUID($G_BASEGUID)` which only consulted `$G_USEDGUIDS` from the
//!    cache; a cache miss could allocate a GUID that already exists in a mod.
//!    The port seeds the Rust registry (`load_used_guids` + legacy
//!    reservations + every GUID found in `new_mods` assets and texts) before
//!    calling [`fix_double_guids`], which also fixes same-mod duplicates and
//!    values in attributes/comments (see the `guid.rs` module docs).
//! 3. **`Number($VAL)` range checks** (67825, 67832, 67952) accepted trailing
//!    garbage, leading/trailing whitespace and float notation. The port uses
//!    strict ASCII-decimal parsing in `[GUID_MIN, GUID_MAX]`.
//! 4. **Stale lists on early return** — the original returned from
//!    `REFRESHGUIDLISTVIEW` when `//Standard/GUID` was missing (67823), leaving
//!    the previous mod's used-GUID and duplicate rows on screen, and returned
//!    before refreshing the duplicate list when a mod had no GUIDs. The port
//!    clears the stale rows and always scans the double GUIDs.
//! 5. **`ISSEPMOD($VAL)` on GUID values** — the original called the folder
//!    prefix helper on numeric GUID strings (always empty); the port keeps the
//!    call for parity (numeric values never match a prefix).
//! 6. **Invalid-GUID message spacing** — the original concatenated the
//!    translation key `"Invalid GUID. Must be in"` directly with the range
//!    (`"...in1400000000-..."`); the port inserts the missing space.
//! 7. **Per-row mod icons** (`GUICtrlSetImage($NEWITEM, $APPRES & "lv_mod.bmp")`,
//!    67901) — painted on each `$LVMODS` row through a 16×16 `LVSIL_SMALL`
//!    image list (`listview_enable_icons` + `listview_set_item_icon` /
//!    `listview_set_item_icon_index`) using the filename in [`ModRow::icon`],
//!    in display order after the list is populated and after a language
//!    rebuild; all generic rows share one cached `lv_mod.bmp` image index.
//!    On top of the generic bitmap, each mod row resolves an asset GUID and
//!    uses a per-GUID blended icon when the dialog's `IconLibrary`
//!    (`<app_dir>/Temp/icons.cache`, loaded once per dialog from the
//!    app directory derived from `cache_path`= `<app>/Temp/guids.cache` or
//!    `new_mods_dir`= `<app>/new_mods`; an empty cache skips all GUID
//!    scanning) maps it (`ADDTOIMAGELIST` 43185–43200 / `_CREATEIMAGELIST`
//!    43201–43254 / `ICONFORID` 44885–44891): the GUID comes from a
//!    `GUID [Name]` folder name (`MODNAMEGUID` 66940–66947) or the first
//!    `//Standard/GUID` of `assets.xml` (`MODGETGUID` 64238–64241) with a
//!    mapped icon file, the icon is blended over `res/icon_empty.bmp` at
//!    16×16 (`_GDIBLENDIMAGESGETBITMAP` 43666–43681) and cached per
//!    `$LVMODS` control (`GUID -> image index`), so duplicate GUIDs reuse one
//!    image. Rows without a GUID, without a mapped icon or whose icon fails
//!    to decode/blend keep `lv_mod.bmp`. This per-GUID icon is an enhancement
//!    over the source's uniform `lv_mod.bmp` (the source only used
//!    `$G_LVICONLIST`/`ADDTOIMAGELIST` in the editor pickers,
//!    `UPDATELVICONS` 43104–43121 / `CREATEIMAGELIST` 43256–43271).
//!    Deviations: blended at the list's 16×16 `LVSIL_SMALL` size instead of
//!    the picker list's 32×32; blended lazily on first paint instead of a
//!    background `_CREATEIMAGELIST` thread; `SHOWINFO("re-creating icons...")`
//!    (43192) is not shown (the row falls back to `lv_mod.bmp` on failure);
//!    `open_with_icon_library` lets tests/embedders inject a synthetic
//!    dictionary. The language switch recreates the form/image list and
//!    repaints every row in display order (indices are re-added to the new
//!    image list because the per-control cache is keyed by ListView handle).
//! 8. **Help** (`INFOBOX("#guidmanager")`, 67931–67932) — opens the in-process
//!    native F49 `HtmlPanel` (`html_ui::show_info_box`) at `#guidmanager`,
//!    owned by the dialog and routed through `handle_event` (Close button /
//!    `Esc`); a missing help file records an honest notice naming
//!    `settings::HelpAnchor::GuidManager` (no browser fallback).
//! 9. **Language switch** — F7 recreates the form in the other language while
//!    preserving the selected mod/GUID and the scanned rows.
//! 10. **Window close / Esc** — the original loop has no `$GUI_EVENT_CLOSE`
//!     case and only exits through `$BTCLOSEMODMAN`; the port also closes on
//!     `WM_CLOSE` and Esc.
//! 11. **`$OLDXML` / `_XMLFILEOPEN($OLDXML)`** (67890 / 67969) — the AutoIt
//!     global XML file handle is replaced by per-operation Rust DOM parsing, so
//!     Close has no global handle to restore.
//! 12. **`DESATURATEGUI_ON/OFF`** (67858 / 67970) — adopted in the blocking
//!     [`GuidManagerDialog::run`] loop through
//!     `dialogs::ModalDesaturation::on(parent, resources)`:
//!     `DESATURATEGUI_ON($PARENT, $G_DESATURATE_VALUE)` (default step `-20`),
//!     gated by the INI `desaturate_value` setting (0 = no-op like 74560).
//!     The guard covers the modal loop and is released on every exit (Close,
//!     Esc, the added window-close handling, parent close, `WM_QUIT`, drop)
//!     before the parent is explicitly re-enabled; guard-only fallback when
//!     capture fails/blank (`painted() == false`, parent still
//!     disabled/restored). Non-blocking [`GuidManagerDialog::open`] creates no
//!     guard.

use std::fs;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IsWindow, PostMessageW, SetForegroundWindow, WM_CLOSE,
};

use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::guid::{
    ASSETS_XML_RELATIVE, CACHE_FILE_NAME, FixReport, GUI_TEXTS_RELATIVE, GUID_MAX, GUID_MIN,
    LANGUAGE_TEXT_FILES, add_guids_from_texts_file, fix_double_guids, is_sep_mod, load_used_guids,
    replace_guid_references, scan_double_guids,
};
use modtool_features::icons::IconLibrary;
use modtool_features::modmanager::mod_read_tag;
use modtool_features::settings::HelpAnchor;
use modtool_mods::guid::{DEFAULT_BASE_GUID, Guid, GuidRegistry};

use crate::APP_TITLE;
use crate::dialogs::{
    GetUserGuidOptions, ModalDesaturation, YesNoOptions, YesNoResult, get_user_guid, yes_no,
};
use crate::form::{Lang, translate};
use crate::form_data_extra;
use crate::modman_ui::{GuidIconPainter, icon_compatibility};
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages};
use crate::resources::Resources;

/// Inventory form id of `CREATEGUIDMGR`.
pub const FORM_ID: &str = "F47";
/// Source window geometry (67856–67857).
pub const WINDOW_W: i32 = 740;
pub const WINDOW_H: i32 = 460;
/// Owner offset (`$G_GUI_X + (1600-740)/2`, `$G_GUI_Y + (692-460)/2`).
pub const OWNER_OFFSET: (i32, i32) = ((1600 - WINDOW_W) / 2, (692 - WINDOW_H) / 2);
/// ListView first-column width set for all three lists (67887–67889).
pub const COL0_WIDTH: i32 = 170;
/// `$APPRES & "lv_mod.bmp"` per-row icon (67901).
pub const MOD_ROW_ICON: &str = "lv_mod.bmp";

/// One row of `$LVMODS` (`MOD|Type`, 67896–67903).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModRow {
    pub folder: String,
    /// Line 2 of `<folder>\modtool.tag` (`MODREADTAG`).
    pub content_type: String,
    /// Generic per-row bitmap (`lv_mod.bmp`), painted on the `$LVMODS` row
    /// through `listview_set_item_icon` (67901) when no per-GUID blended icon
    /// is available.
    pub icon: &'static str,
    /// Asset GUID resolved for the per-GUID blended icon
    /// (`MODGETGUID` 64238–64241 / `MODNAMEGUID` 66940–66947); `None` when
    /// the row has no GUID or the dialog's icon dictionary has no mapped
    /// icon for it (the generic [`Self::icon`] bitmap is painted then).
    pub guid: Option<String>,
}

/// One row of `$LVGUIDS` (`GUID|Used`, 67824–67835).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsedGuidRow {
    /// GUID text exactly as written in the XML (trimmed).
    pub guid: String,
    /// `"GUID"` for `//Standard/GUID`, `"Desc"` for `//Standard/InfoDescription`.
    pub field: &'static str,
}

/// One row of `$LVDBLGUIDS` (`Mod|GUID|Used in`, 67836–67841).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoubleGuidRow {
    pub mod_name: String,
    pub guid: String,
    pub first_mod: String,
}

impl From<&modtool_features::guid::DuplicateGuid> for DoubleGuidRow {
    fn from(duplicate: &modtool_features::guid::DuplicateGuid) -> Self {
        Self {
            mod_name: duplicate.mod_name.clone(),
            guid: duplicate.guid.to_string(),
            first_mod: duplicate.first_mod.clone(),
        }
    }
}

/// Result of the `$BTCHANGEGUID` rewrite (67947–67967).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeGuidReport {
    pub old_guid: String,
    pub new_guid: String,
    pub mod_folder: String,
    /// Number of XML text/CDATA/attribute values replaced in `assets.xml`.
    pub asset_references: usize,
    /// Language files whose GUID references were rewritten.
    pub text_files_changed: Vec<String>,
}

/// Outcome of [`GuidManagerDialog::change_selected_guid`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeGuidOutcome {
    /// The GUID was rewritten and the lists refreshed.
    Changed(ChangeGuidReport),
    /// `$NEWVAL` was empty (GETUSERGUID cancelled / whitespace): no action.
    Cancelled,
    /// `$NEWVAL` was outside `[GUID_MIN, GUID_MAX]` or not numeric.
    Invalid(String),
    /// No GUID or no mod row selected.
    NoSelection,
    /// `$NEWVAL` equals the selected GUID; nothing to do.
    Unchanged,
    /// The selected mod's `assets.xml` could not be read or parsed.
    Failed(String),
}

/// Inputs of [`GuidManagerDialog::open`] / [`create_guid_manager`].
#[derive(Debug, Clone)]
pub struct GuidManagerOptions {
    /// Parent window (`GETPARENTGUI()` in `CREATEGUIDMGR`).
    pub parent: HWND,
    pub lang: Lang,
    /// `$GGTARGET` — `<ModTool>\new_mods` (67893).
    pub new_mods_dir: PathBuf,
    /// `$APPTEMP\guids.cache` (`CACHE_FILE_NAME`) used to seed the GUID
    /// registry before `FIXDOUBLEGUIDS`.
    pub cache_path: PathBuf,
    /// Test/automation option: no blocking YESNO/GETUSERGUID dialogs; combo
    /// boxes use [`GuidManagerDialog::queued_guid_input`] / `queued_confirm`.
    pub suppress_dialogs: bool,
}

impl GuidManagerOptions {
    /// Writable sandbox used by the Rust GUI: `<workspace>/target/modtool-work`
    /// stands in for the read-only `ModTool_5.5/ModTool` tree.
    pub fn sandbox(parent: HWND, lang: Lang, resources: &Resources) -> Self {
        let workspace = resources
            .workspace_root
            .clone()
            .unwrap_or_else(|| PathBuf::from("."));
        let app_dir = workspace
            .join("target")
            .join("modtool-work")
            .join("ModTool");
        Self {
            parent,
            lang,
            new_mods_dir: app_dir.join("new_mods"),
            cache_path: app_dir.join("Temp").join(CACHE_FILE_NAME),
            suppress_dialogs: false,
        }
    }

    /// App directory used to load the per-GUID icon dictionary
    /// (`<app_dir>/Temp/icons.cache` via `IconLibrary::load_modtool_caches`).
    /// Derived from `cache_path` (`<app>/Temp/guids.cache`) or, when the cache
    /// path is elsewhere, from `new_mods_dir` (`<app>/new_mods`).
    pub fn app_dir(&self) -> Option<PathBuf> {
        let cache_is_guids_cache = self
            .cache_path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(CACHE_FILE_NAME));
        if cache_is_guids_cache
            && let Some(temp) = self.cache_path.parent()
            && temp
                .file_name()
                .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("Temp"))
            && let Some(app) = temp.parent()
            && !app.as_os_str().is_empty()
        {
            return Some(app.to_path_buf());
        }
        self.new_mods_dir
            .parent()
            .filter(|app| !app.as_os_str().is_empty())
            .map(Path::to_path_buf)
    }
}

fn strict_mod_guid(value: &str) -> Option<u32> {
    let trimmed = value.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let parsed = trimmed.parse::<u32>().ok()?;
    if (GUID_MIN..=GUID_MAX).contains(&parsed) {
        Some(parsed)
    } else {
        None
    }
}

fn parse_assets(path: &Path) -> Result<Document, String> {
    let text = fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    Document::parse(&text).map_err(|error| format!("cannot parse {}: {error}", path.display()))
}

/// Collect `//Standard/GUID` (`GUID`) and `//Standard/InfoDescription`
/// (`Desc`) values in `[GUID_MIN, GUID_MAX]` in document order, like
/// `_XMLGETVALUE("//Standard/GUID")` / `("//Standard/InfoDescription")`
/// (67822–67835).
pub fn used_guids_in_document(doc: &Document) -> Vec<UsedGuidRow> {
    let root = doc.root();
    let standards: Vec<NodeId> = doc.descendants_named(root, "Standard").collect();
    let mut rows = Vec::new();
    for (field, tag) in [("GUID", "GUID"), ("Desc", "InfoDescription")] {
        for standard in &standards {
            let Some(text) = doc.child_text(*standard, tag) else {
                continue;
            };
            let value = text.trim();
            if strict_mod_guid(value).is_none() {
                continue;
            }
            // 67825 / 67832: `ISSEPMOD($VAL[$S]) = ""` (always true for
            // numeric GUIDs, kept for literal parity).
            if is_sep_mod(value).is_some() {
                continue;
            }
            rows.push(UsedGuidRow {
                guid: value.to_owned(),
                field,
            });
        }
    }
    rows
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("{} has no parent directory", path.display()))?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    let tmp = path.with_extension("guid_tmp");
    fs::write(&tmp, bytes).map_err(|error| format!("cannot write {}: {error}", tmp.display()))?;
    if path.exists() {
        fs::remove_file(path)
            .map_err(|error| format!("cannot replace {}: {error}", path.display()))?;
    }
    fs::rename(&tmp, path).map_err(|error| format!("cannot rename {}: {error}", path.display()))
}

/// Build the `$G_USEDGUIDS` registry for `FIXDOUBLEGUIDS` (67993–68017):
/// reserved GUIDs + `guids.cache` + every GUID found in `new_mods` assets and
/// localized text files, so `fix_double_guids` never allocates a GUID that is
/// already used (fix of the original cache-only allocation, see module docs).
pub fn seed_guid_registry(new_mods_dir: &Path, cache_path: &Path) -> GuidRegistry {
    let report = load_used_guids(cache_path, None, DEFAULT_BASE_GUID);
    let mut registry = report.registry;
    let mut folders: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir(new_mods_dir) {
        for entry in entries.flatten() {
            if !entry.path().is_dir() {
                continue;
            }
            folders.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    folders.sort_by_key(|name| name.to_lowercase());
    for name in folders {
        let root = new_mods_dir.join(&name);
        let assets = root.join(ASSETS_XML_RELATIVE);
        if let Ok(doc) = parse_assets(&assets) {
            for row in used_guids_in_document(&doc) {
                if let Ok(value) = row.guid.parse::<u32>() {
                    registry.insert(Guid::new(value), assets.display().to_string());
                }
            }
            // Also keep non-mod-range GUIDs from the assets in the registry so
            // collision reporting stays truthful.
            for standard in doc.descendants_named(doc.root(), "Standard") {
                for tag in ["GUID", "InfoDescription"] {
                    if let Some(text) = doc.child_text(standard, tag)
                        && let Ok(value) = text.trim().parse::<u32>()
                    {
                        registry.insert(Guid::new(value), assets.display().to_string());
                    }
                }
            }
        }
        let gui_dir = root.join(GUI_TEXTS_RELATIVE);
        for file in LANGUAGE_TEXT_FILES {
            let path = gui_dir.join(file);
            if path.is_file() {
                let _ = add_guids_from_texts_file(&mut registry, &path, DEFAULT_BASE_GUID);
            }
        }
    }
    registry
}

/// Non-blocking core of the native GUID Manager dialog (F47).
pub struct GuidManagerDialog {
    pub form: NativeForm,
    pub lang: Lang,
    resources: Resources,
    opts: GuidManagerOptions,
    /// Rows of `$LVMODS` (`MOD|Type`) in insertion order.
    pub mods: Vec<ModRow>,
    /// Rows of `$LVGUIDS` (`GUID|Used`) for the selected mod.
    pub guids: Vec<UsedGuidRow>,
    /// Rows of `$LVDBLGUIDS` (`Mod|GUID|Used in`).
    pub doubles: Vec<DoubleGuidRow>,
    /// Last notice / error / confirmation message (tests avoid modal dialogs).
    pub last_notice: Option<String>,
    /// Report of the last successful `$BTCHANGEGUID`.
    pub last_change: Option<ChangeGuidReport>,
    /// Report of the last successful `$BTFIXMODS`.
    pub last_fix: Option<FixReport>,
    /// Test hook: value returned by the GETUSERGUID prompt when
    /// `suppress_dialogs` is set (`None` = user cancelled the prompt).
    pub queued_guid_input: Option<String>,
    /// Test hook: answer for the `$BTFIXMODS` YESNO confirmation when
    /// `suppress_dialogs` is set (`None` = Yes, the source default for tests).
    pub queued_confirm: Option<bool>,
    pub done: bool,
    pub warnings: Vec<String>,
    /// Per-GUID blended `$LVMODS` row icons (`$ODICTICONS` + per-list image
    /// index cache); empty dictionary → generic `lv_mod.bmp` only.
    icon_painter: GuidIconPainter,
    /// In-process `INFOBOX` help panel (`#guidmanager`), F49 `html_ui`.
    help_panel: Option<crate::html_ui::HtmlPanel>,
}

impl GuidManagerDialog {
    /// Create the hidden native form, populate `$LVMODS`, run
    /// `REFRESHGUIDLISTVIEW` and select row 0 of `$LVGUIDS` (67854–67908).
    ///
    /// The per-GUID icon dictionary is loaded once from
    /// `<app_dir>/Temp/icons.cache` (`IconLibrary::load_modtool_caches`,
    /// app dir derived from `cache_path` / `new_mods_dir`); a missing cache
    /// yields an empty dictionary and every `$LVMODS` row keeps `lv_mod.bmp`.
    pub fn open(resources: &Resources, options: GuidManagerOptions) -> Result<Self, String> {
        let library = match options.app_dir() {
            Some(app_dir) => {
                IconLibrary::load_modtool_caches(&app_dir, &icon_compatibility(resources))
            }
            None => IconLibrary::new(),
        };
        Self::open_with_icon_library(resources, options, library)
    }

    /// [`Self::open`] with an explicit per-GUID icon dictionary
    /// (tests/embedders).
    pub fn open_with_icon_library(
        resources: &Resources,
        options: GuidManagerOptions,
        icon_library: IconLibrary,
    ) -> Result<Self, String> {
        let spec = form_data_extra::form(FORM_ID)
            .ok_or_else(|| format!("{FORM_ID} missing from form_data_extra"))?;
        let form = NativeForm::create(
            &spec.window,
            spec.controls,
            spec.menus,
            resources,
            options.lang,
            CreateOptions {
                position: None,
                owner: if options.parent.is_null() {
                    None
                } else {
                    Some(options.parent)
                },
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: Some(OWNER_OFFSET),
            },
        )?;
        let mut dialog = Self {
            form,
            lang: options.lang,
            resources: resources.clone(),
            opts: options,
            mods: Vec::new(),
            guids: Vec::new(),
            doubles: Vec::new(),
            last_notice: None,
            last_change: None,
            last_fix: None,
            queued_guid_input: None,
            queued_confirm: None,
            done: false,
            warnings: Vec::new(),
            icon_painter: GuidIconPainter::from_library(icon_library),
            help_panel: None,
        };
        dialog.install_listviews();
        dialog.populate_mods();
        dialog.refresh_guid_listview();
        if dialog.form.listview_count("$LVGUIDS") > 0 {
            dialog.form.listview_select("$LVGUIDS", 0);
        }
        dialog.form.show();
        Ok(dialog)
    }

    /// Per-GUID icon dictionary in use (`$ODICTICONS`; empty when the derived
    /// app directory has no `Temp/icons.cache`).
    pub fn icon_library(&self) -> &IconLibrary {
        self.icon_painter.library()
    }

    fn install_listviews(&self) {
        for var in ["$LVMODS", "$LVGUIDS", "$LVDBLGUIDS"] {
            self.form.listview_set_column_width(var, 0, COL0_WIDTH);
        }
        // 16×16 image list for the per-row mod icon (67901).
        self.form.listview_enable_icons("$LVMODS", 16);
    }

    /// Paint every `$LVMODS` row in current display order: the per-GUID
    /// blended icon (`ADDTOIMAGELIST` 43185–43200, from [`ModRow::guid`])
    /// when available, otherwise the generic [`ModRow::icon`] (`lv_mod.bmp`,
    /// `GUICtrlSetImage($NEWITEM, $APPRES & "lv_mod.bmp")`, 67901). The icon
    /// list must already be enabled; rows are matched by their column-0 folder
    /// name because `$LVMODS` uses `LVS_SORTASCENDING`, and image indices are
    /// cached per ListView control + GUID (or per generic filename).
    fn paint_mod_icons(&mut self) {
        let count = self.form.listview_count("$LVMODS");
        for row in 0..count {
            let folder = self.form.listview_cell("$LVMODS", row, 0);
            let Some(mod_row) = self.mods.iter().find(|mod_row| mod_row.folder == folder) else {
                continue;
            };
            let icon = mod_row.icon;
            let guid = mod_row.guid.clone();
            let mut painted = false;
            if let Some(guid) = guid.as_deref() {
                painted = self.icon_painter.paint_guid_icon(
                    &self.form,
                    "$LVMODS",
                    row,
                    guid,
                    &self.resources,
                );
            }
            if !painted {
                let _ = self
                    .form
                    .listview_set_item_icon("$LVMODS", row, icon, &self.resources);
            }
        }
    }

    /// List `<new_mods>\<folder>` with `modtool.tag` into `$LVMODS`
    /// (67893–67904), select row 0 (67905).
    fn populate_mods(&mut self) {
        self.form.listview_clear("$LVMODS");
        self.mods.clear();
        let mut folders: Vec<String> = Vec::new();
        match fs::read_dir(&self.opts.new_mods_dir) {
            Ok(entries) => {
                for entry in entries.flatten() {
                    if !entry.path().is_dir() {
                        continue;
                    }
                    folders.push(entry.file_name().to_string_lossy().into_owned());
                }
            }
            Err(error) => {
                if self.opts.new_mods_dir.exists() {
                    self.warnings.push(format!(
                        "cannot read {}: {error}",
                        self.opts.new_mods_dir.display()
                    ));
                }
            }
        }
        folders.sort_by_key(|name| name.to_lowercase());
        for folder in folders {
            let dir = self.opts.new_mods_dir.join(&folder);
            if !dir.join("modtool.tag").is_file() {
                continue;
            }
            let content_type = mod_read_tag(&dir);
            self.form
                .listview_add_row("$LVMODS", &[folder.clone(), content_type.clone()]);
            // Per-GUID blended icon when the dialog's dictionary maps one of
            // the mod's GUIDs (folder name `GUID [Name]` or assets.xml).
            let guid = if self.icon_painter.is_empty() {
                None
            } else {
                self.icon_painter.resolve_guid(&dir, &folder)
            };
            self.mods.push(ModRow {
                folder,
                content_type,
                icon: MOD_ROW_ICON,
                guid,
            });
        }
        self.paint_mod_icons();
        if self.form.listview_count("$LVMODS") > 0 {
            self.form.listview_select("$LVMODS", 0);
        }
    }

    /// Selected mod folder (`_LVGETSELTEXT($LVMODS, 0)`).
    pub fn selected_mod(&self) -> Option<String> {
        let row = self.form.listview_selected("$LVMODS")?;
        let name = self.form.listview_cell("$LVMODS", row, 0);
        if name.is_empty() { None } else { Some(name) }
    }

    /// Selected used-GUID value (`_LVGETSELTEXT($LVGUIDS, 0)`).
    pub fn selected_guid(&self) -> Option<String> {
        let row = self.form.listview_selected("$LVGUIDS")?;
        let value = self.form.listview_cell("$LVGUIDS", row, 0);
        if value.is_empty() { None } else { Some(value) }
    }

    fn mod_folder(&self, name: &str) -> Option<PathBuf> {
        if name.is_empty()
            || name == "."
            || name == ".."
            || name.contains(['/', '\\'])
            || name.contains(':')
        {
            return None;
        }
        Some(self.opts.new_mods_dir.join(name))
    }

    /// `REFRESHGUIDLISTVIEW` (67813–67848).
    pub fn refresh_guid_listview(&mut self) {
        // Keep the per-row mod icons applied in current display order.
        self.paint_mod_icons();
        self.form.set_enabled_var("$BTFIXMODS", false);
        let Some(selmod) = self.selected_mod() else {
            return;
        };
        let title = translate(self.lang, "GUIDs used in");
        self.form
            .set_text("$LBLGUIDS", &format!("{title} {selmod}"));

        let used_rows = match self.mod_folder(&selmod) {
            Some(folder) => {
                let assets = folder.join(ASSETS_XML_RELATIVE);
                match parse_assets(&assets) {
                    Ok(doc) => Some(used_guids_in_document(&doc)),
                    Err(error) => {
                        // Deviation 4: clear stale rows instead of returning
                        // with the previous mod's data on screen.
                        if assets.exists() {
                            self.warnings.push(error);
                        }
                        None
                    }
                }
            }
            None => None,
        };
        self.form.listview_clear("$LVGUIDS");
        self.guids = used_rows.unwrap_or_default();
        for row in &self.guids {
            self.form
                .listview_add_row("$LVGUIDS", &[row.guid.clone(), row.field.to_owned()]);
        }

        // 67836–67846: always rescan double GUIDs across new_mods (deviation
        // 4: also when the mod has no used GUID rows).
        let scan = scan_double_guids(&self.opts.new_mods_dir);
        self.warnings.extend(scan.warnings.iter().cloned());
        self.form.listview_clear("$LVDBLGUIDS");
        self.doubles = scan
            .duplicate_guids
            .iter()
            .map(DoubleGuidRow::from)
            .collect();
        for row in &self.doubles {
            self.form.listview_add_row(
                "$LVDBLGUIDS",
                &[
                    row.mod_name.clone(),
                    row.guid.clone(),
                    row.first_mod.clone(),
                ],
            );
        }
        let has_doubles = !self.doubles.is_empty();
        self.form.set_enabled_var("$BTFIXMODS", has_doubles);
    }

    /// `Case $BTCHANGEGUID` (67947–67967) core: validate `new_value`, rewrite
    /// the selected GUID in the selected mod's assets and language files and
    /// refresh `$LVGUIDS` / `$LVDBLGUIDS`.
    pub fn change_selected_guid(&mut self, new_value: &str) -> ChangeGuidOutcome {
        let Some(old_guid) = self.selected_guid() else {
            return ChangeGuidOutcome::NoSelection;
        };
        let new_guid = new_value.trim();
        if new_guid.is_empty() {
            return ChangeGuidOutcome::Cancelled;
        }
        if strict_mod_guid(new_guid).is_none() {
            return ChangeGuidOutcome::Invalid(format!(
                "{} {GUID_MIN}-{GUID_MAX}",
                translate(self.lang, "Invalid GUID. Must be in")
            ));
        }
        let Some(selmod) = self.selected_mod() else {
            return ChangeGuidOutcome::NoSelection;
        };
        if new_guid == old_guid {
            return ChangeGuidOutcome::Unchanged;
        }
        let Some(folder) = self.mod_folder(&selmod) else {
            return ChangeGuidOutcome::NoSelection;
        };
        let assets = folder.join(ASSETS_XML_RELATIVE);
        if !assets.is_file() {
            return ChangeGuidOutcome::Failed(format!("selected mod has no {}", assets.display()));
        }
        let mut doc = match parse_assets(&assets) {
            Ok(doc) => doc,
            Err(error) => return ChangeGuidOutcome::Failed(error),
        };
        let asset_references = replace_guid_references(&mut doc, &old_guid, new_guid);
        if asset_references > 0 {
            if let Err(error) = write_atomic(&assets, &doc.to_bytes()) {
                return ChangeGuidOutcome::Failed(error);
            }
        }
        let mut text_files_changed = Vec::new();
        let gui_dir = folder.join(GUI_TEXTS_RELATIVE);
        for file in LANGUAGE_TEXT_FILES {
            let path = gui_dir.join(file);
            if !path.is_file() {
                continue;
            }
            let mut doc = match parse_assets(&path) {
                Ok(doc) => doc,
                Err(error) => {
                    self.warnings.push(error);
                    continue;
                }
            };
            let replaced = replace_guid_references(&mut doc, &old_guid, new_guid);
            if replaced > 0 {
                match write_atomic(&path, &doc.to_bytes()) {
                    Ok(()) => text_files_changed.push(file.to_owned()),
                    Err(error) => self.warnings.push(error),
                }
            }
        }
        let report = ChangeGuidReport {
            old_guid,
            new_guid: new_guid.to_owned(),
            mod_folder: selmod,
            asset_references,
            text_files_changed,
        };
        self.last_change = Some(report.clone());
        self.refresh_guid_listview();
        ChangeGuidOutcome::Changed(report)
    }

    /// `Case $BTFIXMODS` (67933–67946) core: run `FIXDOUBLEGUIDS` on
    /// `new_mods`, show the count and refresh the lists.
    pub fn fix_double_guids(&mut self) -> Result<FixReport, String> {
        let mut registry = seed_guid_registry(&self.opts.new_mods_dir, &self.opts.cache_path);
        let report = fix_double_guids(&self.opts.new_mods_dir, &mut registry)
            .map_err(|error| format!("FIXDOUBLEGUIDS failed: {error}"))?;
        self.warnings.extend(report.warnings.iter().cloned());
        let fixed = report.scan.duplicate_guids.len();
        self.last_fix = Some(report.clone());
        self.refresh_guid_listview();
        if fixed > 0 {
            let message = format!("{fixed} {}", translate(self.lang, "double GUIDs fixed"));
            self.last_notice = Some(message);
        }
        Ok(report)
    }

    fn apply_guid_input(&mut self, value: &str) {
        match self.change_selected_guid(value) {
            ChangeGuidOutcome::Changed(_)
            | ChangeGuidOutcome::Cancelled
            | ChangeGuidOutcome::Unchanged => {}
            ChangeGuidOutcome::Invalid(message) | ChangeGuidOutcome::Failed(message) => {
                self.notice(&message);
            }
            ChangeGuidOutcome::NoSelection => {}
        }
    }

    /// `$BTCHANGEGUID` (67947–67967): GETUSERGUID prompt + rewrite.
    fn begin_change_guid(&mut self) {
        if self.selected_guid().is_none() {
            return;
        }
        if self.opts.suppress_dialogs {
            let Some(value) = self.queued_guid_input.take() else {
                self.last_notice = Some("GUID prompt requested: New GUID:".to_owned());
                return;
            };
            self.apply_guid_input(&value);
            return;
        }
        let options = GetUserGuidOptions {
            text: "New GUID:",
            default: "",
        };
        if let Some(value) = get_user_guid(self.form.hwnd, self.lang, &self.resources, &options) {
            self.apply_guid_input(&value);
        }
    }

    fn confirm(&self, question: &str) -> bool {
        if self.opts.suppress_dialogs {
            return self.queued_confirm.unwrap_or(true);
        }
        yes_no(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &YesNoOptions {
                text: question,
                mode: 1,
                ..YesNoOptions::default()
            },
        ) == YesNoResult::Yes
    }

    /// `$BTFIXMODS` (67933–67946): YESNO confirmation + FIXDOUBLEGUIDS.
    fn begin_fix(&mut self) {
        let question = translate(
            self.lang,
            "Correct all double GUIDs? This will change files in new_mods!",
        );
        let queued = self.queued_confirm.take();
        let confirmed = if self.opts.suppress_dialogs {
            queued.unwrap_or(true)
        } else {
            self.confirm(&question)
        };
        if !confirmed {
            return;
        }
        match self.fix_double_guids() {
            Ok(report) => {
                let fixed = report.scan.duplicate_guids.len();
                if fixed > 0 && !self.opts.suppress_dialogs {
                    let message = format!("{fixed} {}", translate(self.lang, "double GUIDs fixed"));
                    self.notice(&message);
                }
            }
            Err(error) => self.notice(&error),
        }
    }

    /// `$BTHELPMODMAN` / `$BTHELPMODMAN2` (67931–67932): `INFOBOX("#guidmanager")`
    /// opens the native F49 `HtmlPanel` at `#guidmanager`; a missing help file
    /// records an honest notice naming the anchor (no browser fallback).
    fn show_help(&mut self) {
        if let Err(error) = crate::html_ui::show_info_box(
            &mut self.help_panel,
            &self.resources,
            self.lang,
            "#guidmanager",
            self.form.hwnd,
        ) {
            self.notice(&format!(
                "Help {} is not available: {error}",
                HelpAnchor::GuidManager
            ));
        }
    }

    /// Active native `INFOBOX` help panel (F49), when open.
    pub fn help_panel(&self) -> Option<&crate::html_ui::HtmlPanel> {
        self.help_panel.as_ref()
    }

    fn notice(&mut self, message: &str) {
        self.last_notice = Some(message.to_owned());
        if self.opts.suppress_dialogs {
            eprintln!("{message}");
        } else {
            message_box(self.form.hwnd, message, APP_TITLE, 0x40);
        }
    }

    /// Rebuild the form in `lang`, keeping the selected mod/GUID and the
    /// scanned rows.
    pub fn switch_language(&mut self, lang: Lang, resources: &Resources) -> Result<(), String> {
        if self.done {
            return Ok(());
        }
        let selected_mod = self.selected_mod();
        let selected_guid = self.selected_guid();
        let spec = form_data_extra::form(FORM_ID)
            .ok_or_else(|| format!("{FORM_ID} missing from form_data_extra"))?;
        let new_form = NativeForm::create(
            &spec.window,
            spec.controls,
            spec.menus,
            resources,
            lang,
            CreateOptions {
                position: None,
                owner: if self.opts.parent.is_null() {
                    None
                } else {
                    Some(self.opts.parent)
                },
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: Some(OWNER_OFFSET),
            },
        )?;
        crate::html_ui::close_info_box(&mut self.help_panel);
        let old = std::mem::replace(&mut self.form, new_form);
        drop(old);
        self.lang = lang;
        self.resources = resources.clone();
        self.install_listviews();
        // Keep the scanned rows and selection; repopulate the lists (the
        // ListView cells and headers are recreated in the new language).
        for row in &self.mods {
            self.form
                .listview_add_row("$LVMODS", &[row.folder.clone(), row.content_type.clone()]);
        }
        self.paint_mod_icons();
        let mod_row = selected_mod
            .as_deref()
            .and_then(|name| self.mods.iter().position(|row| row.folder == name))
            .or(if self.mods.is_empty() { None } else { Some(0) });
        if let Some(row) = mod_row {
            self.form.listview_select("$LVMODS", row);
        }
        self.refresh_guid_listview();
        if let Some(guid) = selected_guid {
            let count = self.form.listview_count("$LVGUIDS");
            if let Some(row) =
                (0..count).find(|row| self.form.listview_cell("$LVGUIDS", *row, 0) == guid)
            {
                self.form.listview_select("$LVGUIDS", row);
            }
        } else if self.form.listview_count("$LVGUIDS") > 0 {
            self.form.listview_select("$LVGUIDS", 0);
        }
        self.form.show();
        Ok(())
    }

    /// Process a UI event; returns `true` once the dialog is closed.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.done {
            return true;
        }
        if crate::html_ui::dispatch_info_box(&mut self.help_panel, event) {
            return false;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                crate::html_ui::close_info_box(&mut self.help_panel);
                self.done = true;
                true
            }
            UiEvent::Key { vk, .. } => {
                if vk == 0x1B {
                    crate::html_ui::close_info_box(&mut self.help_panel);
                    self.done = true;
                }
                self.done
            }
            UiEvent::Command { window, id, .. } if window == hwnd => {
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                match var {
                    "$BTHELPMODMAN" | "$BTHELPMODMAN2" => self.show_help(),
                    "$BTFIXMODS" => self.begin_fix(),
                    "$BTCHANGEGUID" => self.begin_change_guid(),
                    "$BTCLOSEMODMAN" => {
                        crate::html_ui::close_info_box(&mut self.help_panel);
                        self.done = true;
                    }
                    _ => {}
                }
                self.done
            }
            UiEvent::Notify { window, id, code } if window == hwnd => {
                // `$IDDBLCLK = 1/2` (67911–67927): NM_DBLCLK (-3) on
                // $LVGUIDS acts as $BTCHANGEGUID, on $LVMODS as
                // REFRESHGUIDLISTVIEW.
                if code as i32 == -3 {
                    match self.form.var_by_control_id(id) {
                        Some("$LVGUIDS") => self.begin_change_guid(),
                        Some("$LVMODS") => self.refresh_guid_listview(),
                        _ => {}
                    }
                }
                false
            }
            _ => false,
        }
    }

    /// Blocking modal loop: create the `DESATURATEGUI_ON` guard (67858),
    /// disable the parent, pump messages until the dialog closes, drop the
    /// form and guard, re-enable and foreground the parent.
    pub fn run(mut self) {
        let parent = self.opts.parent;
        let parent_alive = !parent.is_null() && unsafe { IsWindow(parent) != 0 };
        // DESATURATEGUI_ON($PARENT, $G_DESATURATE_VALUE) (67858), gated by the
        // INI desaturate_value setting (0 = no-op like 74560).
        let desaturation = if parent_alive {
            Some(ModalDesaturation::on(parent, &self.resources))
        } else {
            None
        };
        if parent_alive {
            unsafe {
                EnableWindow(parent, 0);
            }
        }
        let _ = drain_events();
        self.form.show();
        self.form.foreground();
        let mut parent_close = false;
        while !self.done {
            if !pump_messages(15) {
                break;
            }
            for event in drain_events() {
                if parent_alive
                    && matches!(event, UiEvent::Close { window } if window == parent as isize)
                {
                    parent_close = true;
                    self.done = true;
                    break;
                }
                if self.handle_event(event) {
                    break;
                }
            }
            if !self.done && !self.form.is_alive() {
                break;
            }
        }
        drop(self);
        // DESATURATEGUI_OFF($ISDESAT, 1, $GUIDMGR_GUI) (67970) on every exit.
        drop(desaturation);
        if parent_alive {
            unsafe {
                EnableWindow(parent, 1);
                SetForegroundWindow(parent);
                if parent_close {
                    PostMessageW(parent, WM_CLOSE, 0, 0);
                }
            }
        }
    }
}

/// Blocking `CREATEGUIDMGR()` (67854–67975): opens the dialog and runs its
/// modal loop until Close/Esc.
pub fn create_guid_manager(options: GuidManagerOptions, resources: &Resources) {
    let suppress = options.suppress_dialogs;
    match GuidManagerDialog::open(resources, options) {
        Ok(dialog) => dialog.run(),
        Err(error) => {
            let message = format!("Could not open the GUID Manager dialog: {error}");
            eprintln!("warning: {message}");
            if !suppress {
                message_box(std::ptr::null_mut(), &message, APP_TITLE, 0x30);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_guid_range_matches_source_limits() {
        assert_eq!(strict_mod_guid("1400000000"), Some(1_400_000_000));
        assert_eq!(strict_mod_guid("2100000000"), Some(2_100_000_000));
        assert_eq!(strict_mod_guid(" 1400000001 "), Some(1_400_000_001));
        assert_eq!(strict_mod_guid("1399999999"), None);
        assert_eq!(strict_mod_guid("2100000001"), None);
        assert_eq!(strict_mod_guid("1400000000abc"), None);
        assert_eq!(strict_mod_guid("1.4e9"), None);
        assert_eq!(strict_mod_guid(""), None);
    }

    #[test]
    fn used_guid_rows_follow_xml_order_and_ignore_out_of_range() {
        let doc = Document::parse(
            "<Assets><Asset><Values><Standard><GUID>1500000001</GUID><InfoDescription>24921</InfoDescription></Standard></Values></Asset>\
             <Asset><Values><Standard><GUID>1500000002</GUID><InfoDescription>1500000003</InfoDescription></Standard></Values></Asset></Assets>",
        )
        .unwrap();
        let rows = used_guids_in_document(&doc);
        assert_eq!(
            rows,
            vec![
                UsedGuidRow {
                    guid: "1500000001".to_owned(),
                    field: "GUID"
                },
                UsedGuidRow {
                    guid: "1500000002".to_owned(),
                    field: "GUID"
                },
                UsedGuidRow {
                    guid: "1500000003".to_owned(),
                    field: "Desc"
                },
            ]
        );
    }
}
