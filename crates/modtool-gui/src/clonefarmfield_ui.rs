//! Native clone-farm-field dialog (`CLONEFARMFIELD`, form `F25`).
//!
//! Source of truth: `_research/autoit/AssetEditor.decoded.au3` (ModTool 5.5,
//! `CLONEFARMFIELD` 57950–58022). The data logic is delegated to
//! [`modtool_features::editors::clone_farm_field_wrapper`] (the `MODCLONE`
//! asset transform + the `AssociatedRegions` / `RequiresIrrigation` field
//! patches, 57907–57949 and 58002–58009); this module owns the F25 window,
//! the farm-field list, the name prompt and the mod-folder files.
//!
//! | AutoIt | Lines | Rust |
//! |---|---|---|
//! | `CLONEFARMFIELD` dialog | 57950–58022 | [`CloneFarmFieldDialog`], [`open_clone_farm_field`] |
//! | `$LFARMFIELDLIST` fill from `_tFarmfieldsAll/xml.List` | 57971–57977 | [`build_farm_field_entries`], [`load_farm_field_entries`] |
//! | `$BTCLONE` → `GETUSERVALUE("Enter Farm Field name", …)` | 57994–57996 | `request_clone` + name-prompt hook (`build_prompt` in the blocking helper) |
//! | `CLEANSTRING($NAME)` + `"field_" & $MODNAME` | 57997–58001 | `editors::farm_field_clone_folder` via `clone_farm_field_wrapper` |
//! | `MODCLONE($ID, …)` | 57907–57949 | `clone_farm_field_wrapper` + local folder/files writer |
//! | `_XMLREPLACE("//Values/Building", "AssociatedRegions", …)` and `RequiresIrrigation = 0` unless Africa | 58002–58009 | `clone_farm_field_wrapper` (`RegionSet`) |
//! | `PICKUPMODS("field_" & $MODNAME)` | 58010 → 47788–47870 | [`pickup_layout`] + `modtool_features::modmanager::pickup_mods`; report in [`CloneFarmFieldResult::pickup`] / `pickup_error`, warnings in `notes` |
//! | `SHOWINFOMSG("", GUI_TRANSLATE("Success."), 800, $COL_GREEN)` | 58012 → 55416–55522 | `infomsg_ui::show_info_msg` (F17 overlay, `close_ms: 800`, `COL_GREEN`, non-blocking via [`CloneFarmFieldDialog::info_overlay`]; blocking helper pumps it until auto-hide) |
//! | `GUICtrlSetData($BTMODULE / $IMODULEGUID)` | 58013–58014 | caller applies [`CloneFarmFieldResult::new_guid`] / `display_name` (done by `building_app`) |
//! | `SHOWINFOMSG` error/status overlays | 58005, 47767, 47845 | error notices / `message_box` (clone/write errors); `PickupReport.warnings` → `notes` (backend deviation) |
//! | `DESATURATEGUI_ON/OFF($FARMGUI, -50)` | 57955, 57991, 58016 | `overlay_ui::Desaturation::on(parent, -50)` / `off()` (captures the parent client area, applies the cumulative HSL desaturation overlay and disables/restores the parent; off-screen/blank parents yield an unpainted guard) |
//! | loop: `$BTCLOSE`, `$IDDBLCLK = 69001` → `$BTCLONE` | 57983–58021 | `handle_event` (Close/Esc, Clone/double-click/Enter) |
//! | `CREATEMODROOT` | 69417–69427 | folder reset + `data/config/export/main/asset`, `data/config/gui`, `data/modgraphics/icons`, `data/modgraphics/models` |
//! | `CREATEMODTAG` | 69447–69461 | `modtool.tag` (`Farm Field` + GUID list) |
//! | `SAVELANGUAGES` | 53899–53958 | 11 `data/config/gui/texts_<lang>.xml` with `<new GUID> -> <display name>` |
//!
//! # Form `F25`
//!
//! 300×400 layered popup centred on the 1600×692 editor origin (`(650, 146)`
//! offset) and owned by `$PARENT`: 8 `CREATEWINDOW` chrome pictures, the
//! yellow 20 pt bold Bookman title "Clone" (16, 4, 192, 36), the
//! `$LFARMFIELDLIST` ListView ("Farm Field|GUID", 8, 52, 284, 300,
//! `LVS_REPORT|LVS_SHOWSELALWAYS`, background `$C_BACKCOLOR`, column 0 width
//! 284), and the two bottom buttons `$BTCLONE` "Clone" (60, 360, 80, 24) /
//! `$BTCLOSE` "Close" (160, 360, 80, 24), both 10 pt bold Bookman on
//! `$C_BACKCOLOR`.
//!
//! Deliberate deviations / fixed defects:
//!
//! 1. **`$BTCLOSE` style from the F25 inventory table**: the generated
//!    `F25-I0012` spec carries the simulator's `GUICtrlSetFont(+ -1, 10, 600)`
//!    / `GUICtrlSetColor(+ -1, 16384)` calls from 57978–57980 on `$BTCLOSE`
//!    (they run after the row-creation loop and only hit `$BTCLOSE` when the
//!    list file is missing). The source created `$BTCLOSE` exactly like
//!    `$BTCLONE` (10 pt weight 800 Bookman, `$C_BACKCOLOR`, default colour);
//!    the port restores that. The source has no per-row ListView colour: the
//!    `GUICtrlSetColor(..., 16384)` call at 57980 targets `$BTCLOSE` (handled
//!    above), not the list rows.
//! 2. **Modal parent**: `DESATURATEGUI_ON($FARMGUI, -50)` / `_OFF` (57955,
//!    57991, 58016) use `overlay_ui::Desaturation::on(parent, -50)` / `off()`:
//!    the parent is disabled while the dialog is open, its client area is
//!    captured and painted desaturated in a non-focusable child overlay
//!    (`overlay_ui::Desaturation`: saturation `-50`, default step `-20`),
//!    and the overlay is destroyed and the parent re-enabled and foregrounded
//!    on close. A blank/off-screen capture leaves the guard unpainted
//!    (`painted() == false`) while still disabling/restoring the parent.
//! 3. **`GETUSERVALUE` name prompt**: the non-blocking core uses a
//!    `set_name_prompt` callback (the blocking helper runs the native F53
//!    prompt with `build_prompt`). An empty name cancels the clone without
//!    closing the dialog (57996); a whitespace-only name is rejected by the
//!    backend instead of creating `field____` (fix).
//! 4. **`CREATEMODTAG` wrong folder**: 57932 passes `$MODNAME` without
//!    `SORTER()` to `CREATEMODTAG`, which always writes
//!    `@ScriptDir\new_mods\<package>\modtool.tag`; with the default sorter
//!    `_` the tag landed in a stray `new_mods/field_x` folder (or failed)
//!    and read GUIDs from the wrong assets path. The port writes
//!    `modtool.tag` into the actual `<sorter>field_<clean>` folder with the
//!    real `GUIDs used` line.
//! 5. **`PICKUPMODS` sandbox + report**: after writing the mod folder the
//!    dialog runs `pickup_mods` (47788–47791 / 47792–47870) with a
//!    [`PickupLayout`] built by [`pickup_layout`] from the same
//!    [`ExportLayout`] (`app_dir` + `new_mods_dir`, i.e. the writable sandbox
//!    already guarded by `ensure_writable_target`; never `ModTool_5.5/`).
//!    `pickup_mods` receives a [`GameTextDictionary`] carrying only the new
//!    GUID → display name, so the `Farm Field` wrapper is written as
//!    `<new GUID> [<CLEANSTRING(name)>_MOD].xml` into the sandbox
//!    `EditorFiles/_tFarmfieldsMODs/` and `EditorFiles/_tAll/`. The full
//!    [`PickupReport`] is kept in [`CloneFarmFieldResult::pickup`]; pickup
//!    warnings/skips are appended to `notes`, and a pickup `Err` is recorded
//!    in `pickup_error` + `notes` without discarding the cloned folder.
//!    Merging `PickupReport::production_chains` into the Farm editor's live
//!    in-memory dictionaries remains the caller's job (the editor reloads its
//!    sandbox `/EditorFiles` or merges the report).
//!
//! **Success overlay**: `SHOWINFOMSG("", GUI_TRANSLATE("Success."), 800,
//!    $COL_GREEN)` (58012) creates the native F17 overlay through
//!    `infomsg_ui::show_info_msg` (`close_ms: 800`, `COL_GREEN`, headerless,
//!    translated text). The non-blocking core keeps it in
//!    [`CloneFarmFieldDialog::info_overlay`] (caller ticks it or it is closed
//!    on drop); the blocking helper pumps it until its 800 ms auto-hide, like
//!    the source `Sleep($CLOSE)` (55496–55497). The source resolves
//!    `SHOWINFOMSG`'s default parent via `GETPARENTGUI()` = active window
//!    (the F25 dialog at that point); the port parents the overlay to the
//!    restored Farm editor (or the F25 dialog when no parent is live) so it
//!    stays visible after `finish_window()` hides F25. The source also keeps
//!    F25 open while the overlay is shown; the port hides F25 first.
//! 6. **GUID allocation**: `GETFREEGUID()` starts at `$G_BASEGUID`
//!    (`1400000000`) and increments past `$G_USEDGUIDS`; the port scans all
//!    existing `new_mods/*/…/assets.xml` `Standard/GUID` values plus an
//!    optional caller list ([`next_free_guid`], [`collect_used_guids`]),
//!    and allows a fixed `new_guid` override.
//! 7. **Esc / Enter / window close**: the legacy `While` loop has no Esc
//!    handling; Esc and `WM_CLOSE` close (cancel), Enter and ListView
//!    double-click trigger Clone like `$BTCLONE`.
//! 8. **Existing target folder**: like `CREATEMODROOT` (69418) the target
//!    `<new_mods>/<sorter>field_<clean>` folder is removed and recreated.
//! 9. **Hidden input commit**: no `$IDDBLCLK`/`GUIListViewEx` dependency;
//!    the native `NM_DBLCLK` notification is handled directly.
//! 10. **Language**: the dialog has no language switch in the source; pass
//!     the desired `Lang` to `open` (the F25 table carries EN/DE captions).
//!
//! # Remaining gaps / honest notes
//!
//! * Updating the Farm editor's `$BTMODULE`/`$IMODULEGUID` controls
//!   (58013–58014) — the dialog returns [`CloneFarmFieldResult::new_guid`]
//!   and [`CloneFarmFieldResult::display_name`]; `building_app` applies them
//!   after `open_clone_farm_field` returns (the blocking helper no longer
//!   shows a modal success message box).
//! * `PICKUPMODS` in-memory cache merge: `pickup_mods` writes the wrapper into
//!   the sandbox `EditorFiles`, copies icons for content types that need them
//!   (`Farm Field` does not), and returns `PickupReport` (including
//!   `production_chains`); merging that report into the Farm editor's live
//!   dictionaries is left to the caller/editor reload. `$STATUS` / `$ISTATUS`
//!   progress texts (47792 / 47812–47816) are not painted because the pickup
//!   runs synchronously for the one cloned folder (`verbose` = false, 58010).
//! * Error/status overlays: `SHOWINFOMSG("", "error: " & assets path)` (58005)
//!   and `PICKUPMODS` internal error overlays (47677, 47753, 47845, 47867) are
//!   replaced by error notices / `message_box` (write errors) and
//!   `PickupReport.warnings` / `notes` (pickup problems).
//! * `DESATURATEGUI` uses the real `overlay_ui::Desaturation` capture/HSL
//!   overlay; a blank or off-screen parent capture paints no overlay
//!   (`painted() == false`), while the guard still disables/restores the
//!   parent.
//! * `PICKUPMODS` runs against `ExportLayout::app_dir()`/`new_mods_dir`
//!   (the sandbox layout supplied by the caller); the dialog itself never
//!   redirects a shipped-tree layout (open refuses it via
//!   `ensure_writable_target`).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, IsWindow};

use modtool_features::editors::{
    FarmFieldListEntry, RegionSet, clone_farm_field_wrapper, parse_list_ids,
};
use modtool_features::export::ExportLayout;
use modtool_features::modmanager::{PickupLayout, PickupReport, pickup_mods};
use modtool_features::translation::{GameTextDictionary, SaveLanguageInput};
use modtool_mods::{Guid, ModMetadata, ModOpsDocument};

use crate::app::{APP_TITLE, build_prompt};
use crate::form::{ControlSpec, FontSpec, Kind, Lang, WindowSpec, translate};
use crate::form_data_extra::form as extra_form;
use crate::infomsg_ui::{COL_GREEN, InfoMsg, InfoMsgOptions};
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages};
use crate::overlay_ui::Desaturation;
use crate::packaging::{
    ASSETS_XML_RELATIVE_PATH, LANGUAGE_TEXT_FILES, MODTOOL_TAG_FILE, sanitize_mod_folder_name,
};
use crate::resources::Resources;
use crate::texts::GameTexts;

/// Form id in `form_data_extra`.
pub const FORM_ID: &str = "F25";
/// AutoIt entry point.
pub const FORM_FUNCTION: &str = "CLONEFARMFIELD";
/// Window width (`$GUIW = 300`, 57951).
pub const WINDOW_WIDTH: i32 = 300;
/// Window height (`$GUIH = 400`, 57952).
pub const WINDOW_HEIGHT: i32 = 400;
/// `$G_BASEGUID` / `$G_BASEGUIDLOWEST` (38957–38958).
pub const BASE_GUID: u32 = 1_400_000_000;
/// `$COL_BACKCOLOR` / `$C_BACKCOLOR` (38611, 38945).
pub const COL_BACK: u32 = 14_340_007;
/// `$COL_YELLOW` (38609).
pub const COL_YELLOW: u32 = 15_843_084;
/// `modtool.tag` content type (`CREATEMODTAG(..., "Farm Field")`, 58001).
pub const MOD_TAG_TYPE: &str = "Farm Field";
/// Dialog title key ("Clone" / "Klonen").
pub const TITLE_KEY: &str = "Clone";
/// ListView header (`GUI_TRANSLATE("Farm Field|GUID")`).
pub const LIST_HEADER: &str = "Farm Field|GUID";

const COLOR_KEY: u32 = 0x00FF_00FF;
const DIALOG_BG: u32 = 0x00DA_CF_A7;
const BOOKMAN: &str = "Bookman Old Style";
const G_GUI_W: i32 = 1600;
const G_GUI_H: i32 = 692;
const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const BN_CLICKED: u16 = 0;
const NM_DBLCLK: i32 = -3;

fn centered_editor_origin() -> (i32, i32) {
    if let Some(origin) = crate::native::editor_origin() {
        return origin;
    }
    let screen_w = unsafe { GetSystemMetrics(0) };
    let screen_h = unsafe { GetSystemMetrics(1) };
    ((screen_w - G_GUI_W) / 2, (screen_h - G_GUI_H) / 2)
}

fn live_parent(parent: Option<HWND>) -> Option<HWND> {
    parent.filter(|parent| !parent.is_null() && unsafe { IsWindow(*parent) } != 0)
}

// ---------------------------------------------------------------------------
// Data helpers
// ---------------------------------------------------------------------------

/// `GETFREEGUID()` candidate rule (57909–57913): first unused GUID starting
/// at `start`.
pub fn next_free_guid(start: u32, used: &[u32]) -> u32 {
    let used: BTreeSet<u32> = used.iter().copied().collect();
    let mut candidate = start;
    while used.contains(&candidate) {
        match candidate.checked_add(1) {
            Some(next) => candidate = next,
            None => return start,
        }
    }
    candidate
}

/// All `Standard/GUID` values of the existing `new_mods/*/…/assets.xml`
/// mods (used for [`next_free_guid`]).
pub fn collect_used_guids(new_mods_dir: &Path) -> BTreeSet<u32> {
    let mut used = BTreeSet::new();
    let Ok(entries) = fs::read_dir(new_mods_dir) else {
        return used;
    };
    for entry in entries.flatten() {
        let assets = entry
            .path()
            .join(ASSETS_XML_RELATIVE_PATH.replace('/', std::path::MAIN_SEPARATOR_STR));
        let Ok(text) = fs::read_to_string(&assets) else {
            continue;
        };
        let Ok(document) = ModOpsDocument::parse(&text) else {
            continue;
        };
        for guid in document.standard_guids() {
            used.insert(guid.value());
        }
    }
    used
}

/// [`PickupLayout`] for `PICKUPMODS` derived from an [`ExportLayout`]:
/// `app_dir` (`EditorFiles`, `modgraphics`) and `$GGTARGET` (`new_mods_dir`)
/// stay exactly the dialog's writable sandbox paths, and `modtool_first`
/// mirrors `SORTER() == "_"`.
pub fn pickup_layout(layout: &ExportLayout) -> PickupLayout {
    PickupLayout {
        app_dir: layout.app_dir().to_path_buf(),
        new_mods_dir: layout.new_mods_dir.clone(),
        modtool_first: layout.sorter() == "_",
    }
}

/// Parse `_tFarmfieldsAll/xml.List` into the F25 ListView rows
/// (`TEXTFORID(id)|id`, 57971–57977).
pub fn build_farm_field_entries(list_text: &str, texts: &GameTexts) -> Vec<FarmFieldListEntry> {
    parse_list_ids(list_text)
        .into_iter()
        .map(|id| {
            let name = texts.text_for_id(&id);
            FarmFieldListEntry {
                list_view_text: format!("{name}|{id}"),
                name,
                id,
            }
        })
        .collect()
}

/// Locate and read `EditorFiles/_tFarmfieldsAll/xml.list` (the legacy
/// hard-coded `xml.List` is matched case-insensitively), unless `override_text`
/// is supplied.
pub fn load_farm_field_entries(
    editor_files: &Path,
    texts: &GameTexts,
    override_text: Option<&str>,
) -> Vec<FarmFieldListEntry> {
    if let Some(text) = override_text {
        return build_farm_field_entries(text, texts);
    }
    let dir = editor_files.join("_tFarmfieldsAll");
    let mut list_path = dir.join("xml.list");
    if !list_path.is_file() {
        list_path = fs::read_dir(&dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .find(|path| {
                path.is_file()
                    && path
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("xml.list"))
            })
            .unwrap_or(list_path);
    }
    let bytes = fs::read(&list_path).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    build_farm_field_entries(&text, texts)
}

/// Find `EditorFiles/_tAll/<id> *.xml` (`FILENAMEFROMID`, 48385–48413).
/// `prefer_mods` mirrors `$G_PREFER_MODS` (default 0: first non-`_MOD` wrapper,
/// otherwise the first match; `true`: `_MOD].xml` first).
pub fn find_field_wrapper(editor_files: &Path, id: &str, prefer_mods: bool) -> Option<PathBuf> {
    let dir = editor_files.join("_tAll");
    let prefix = format!("{id} ");
    let mut candidates: Vec<PathBuf> = fs::read_dir(&dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.file_name().is_some_and(|name| {
                let name = name.to_string_lossy();
                name.starts_with(&prefix) && name.to_ascii_lowercase().ends_with(".xml")
            })
        })
        .collect();
    candidates.sort();
    let is_mod = |path: &Path| {
        path.file_name()
            .is_some_and(|name| name.to_string_lossy().contains("_MOD].xml"))
    };
    if prefer_mods {
        if let Some(path) = candidates.iter().find(|path| is_mod(path)) {
            return Some(path.clone());
        }
    } else if let Some(path) = candidates.iter().find(|path| !is_mod(path)) {
        return Some(path.clone());
    }
    candidates.into_iter().next()
}

fn allocate_guid(options: &CloneFarmFieldOptions) -> Result<String, String> {
    if let Some(guid) = &options.new_guid {
        let parsed = Guid::parse(guid.trim()).map_err(|_| format!("invalid GUID {guid:?}"))?;
        return Ok(parsed.to_string());
    }
    let mut used: BTreeSet<u32> = collect_used_guids(&options.layout.new_mods_dir);
    for raw in &options.used_guids {
        if let Ok(value) = raw.trim().parse::<u32>() {
            used.insert(value);
        }
    }
    let used_vec: Vec<u32> = used.into_iter().collect();
    Ok(next_free_guid(BASE_GUID, &used_vec).to_string())
}

fn path_is_inside(path: &Path, base: &Path) -> bool {
    if let (Ok(path), Ok(base)) = (fs::canonicalize(path), fs::canonicalize(base))
        && path.starts_with(&base)
    {
        return true;
    }
    path.starts_with(base)
}

fn ensure_writable_target(resources: &Resources, layout: &ExportLayout) -> Result<(), String> {
    let Some(root) = &resources.workspace_root else {
        return Ok(());
    };
    let shipped = root.join("ModTool_5.5");
    for path in [layout.app_dir(), layout.new_mods_dir.as_path()] {
        if path_is_inside(path, &shipped) {
            return Err(format!(
                "refusing to write into the read-only shipped ModTool tree: {}",
                path.display()
            ));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Options, notices, result
// ---------------------------------------------------------------------------

/// Parameters of one `CLONEFARMFIELD` open.
#[derive(Debug, Clone)]
pub struct CloneFarmFieldOptions {
    /// Export layout: `new_mods_dir` (`$GGTARGET`), `editor_files()`
    /// (`$APPSOURCE`) and `sorter()` (`SORTER()`).
    pub layout: ExportLayout,
    /// `GETREGIONSTRING()` of the Farm editor (drives the irrigation patch).
    pub regions: RegionSet,
    /// Fixed new GUID (tests/reproducibility); `None` = next free GUID.
    pub new_guid: Option<String>,
    /// Extra used GUIDs (`$G_USEDGUIDS` additions).
    pub used_guids: Vec<String>,
    /// `$G_PREFER_MODS` for wrapper lookup.
    pub prefer_mods: bool,
    /// Test/embedder override for `_tFarmfieldsAll/xml.List` content.
    pub list_text: Option<String>,
    /// `$G_GUI_X/$G_GUI_Y` origin; `None` = centred 1600×692 origin.
    pub editor_origin: Option<(i32, i32)>,
}

impl CloneFarmFieldOptions {
    /// Options with empty region set, next-free GUID and the layout's
    /// `EditorFiles`/`new_mods`.
    pub fn new(layout: ExportLayout) -> Self {
        Self {
            layout,
            regions: RegionSet::new(),
            new_guid: None,
            used_guids: Vec::new(),
            prefer_mods: false,
            list_text: None,
            editor_origin: None,
        }
    }
}

/// Honest notice emitted by the dialog (validation errors, info notices).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloneFarmFieldNotice {
    /// `true` for error notices (`message_box` error icon), `false` for info.
    pub error: bool,
    pub text: String,
}

/// Result of one successful clone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloneFarmFieldResult {
    /// Selected source farm-field GUID (`$ID`).
    pub source_guid: String,
    /// Newly allocated GUID (`$NEWID`).
    pub new_guid: String,
    /// User-entered display name (`$NAME`).
    pub display_name: String,
    /// Backend mod folder (`field_<CLEANSTRING($NAME)>`, without sorter).
    pub mod_folder: String,
    /// Final folder name (`SORTER()` + `mod_folder`).
    pub folder_name: String,
    /// Final mod folder under `new_mods`.
    pub mod_dir: PathBuf,
    /// Mod-relative files written (sorted).
    pub files: Vec<String>,
    /// Non-fatal notes (PICKUPMODS warnings/skips, caller update hint, ...).
    pub notes: Vec<String>,
    /// `PICKUPMODS("field_" & $MODNAME)` report from `pickup_mods`
    /// (47788–47870); `None` when the pickup failed (see `pickup_error`).
    pub pickup: Option<PickupReport>,
    /// Error text when `PICKUPMODS` failed; the cloned mod folder is still
    /// written and returned.
    pub pickup_error: Option<String>,
}

impl CloneFarmFieldResult {
    /// Number of assets imported into the sandbox `EditorFiles` by
    /// `PICKUPMODS` (`0` when pickup failed or nothing was picked).
    pub fn pickup_imported(&self) -> usize {
        self.pickup.as_ref().map_or(0, |pickup| pickup.picked.len())
    }

    /// Warnings reported by `PICKUPMODS` (empty when pickup failed; see
    /// [`Self::pickup_error`] and `notes`).
    pub fn pickup_warnings(&self) -> &[String] {
        self.pickup
            .as_ref()
            .map_or(&[], |pickup| pickup.warnings.as_slice())
    }

    /// `--dump-report`-style report with the pickup report and notes.
    pub fn report(&self) -> String {
        let mut out = String::new();
        out.push_str("clonefarmfield_ok: true\n");
        out.push_str(&format!(
            "clonefarmfield_source_guid: {}\n",
            self.source_guid
        ));
        out.push_str(&format!("clonefarmfield_new_guid: {}\n", self.new_guid));
        out.push_str(&format!(
            "clonefarmfield_display_name: {}\n",
            self.display_name
        ));
        out.push_str(&format!("clonefarmfield_mod_folder: {}\n", self.mod_folder));
        out.push_str(&format!(
            "clonefarmfield_folder_name: {}\n",
            self.folder_name
        ));
        out.push_str(&format!(
            "clonefarmfield_folder: {}\n",
            self.mod_dir.display()
        ));
        out.push_str(&format!("clonefarmfield_files: {:?}\n", self.files));
        out.push_str(&format!("clonefarmfield_notes: {:?}\n", self.notes));
        match &self.pickup {
            Some(pickup) => {
                out.push_str("clonefarmfield_pickup: ok\n");
                out.push_str(&format!(
                    "clonefarmfield_pickup_mods_seen: {}\n",
                    pickup.mods_seen
                ));
                out.push_str(&format!(
                    "clonefarmfield_pickup_mods_skipped: {:?}\n",
                    pickup.mods_skipped
                ));
                out.push_str(&format!(
                    "clonefarmfield_pickup_production_chains: {}\n",
                    pickup.production_chains.len()
                ));
                out.push_str(&format!(
                    "clonefarmfield_pickup_picked: {}\n",
                    pickup.picked.len()
                ));
                let picked_guid = pickup
                    .picked
                    .first()
                    .map(|picked| picked.guid.as_str())
                    .unwrap_or("");
                out.push_str(&format!("clonefarmfield_pickup_guid: {picked_guid}\n"));
                let files: Vec<&Path> = pickup
                    .picked
                    .iter()
                    .flat_map(|picked| picked.editor_files.iter().map(PathBuf::as_path))
                    .collect();
                out.push_str(&format!("clonefarmfield_pickup_editor_files: {files:?}\n"));
                out.push_str(&format!(
                    "clonefarmfield_pickup_warnings: {:?}\n",
                    pickup.warnings
                ));
            }
            None => out.push_str("clonefarmfield_pickup: failed\n"),
        }
        if let Some(error) = &self.pickup_error {
            out.push_str(&format!("clonefarmfield_pickup_error: {error}\n"));
        } else {
            out.push_str("clonefarmfield_pickup_error: none\n");
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Form F25
// ---------------------------------------------------------------------------

fn clonefarm_specs() -> Vec<ControlSpec> {
    let table = extra_form(FORM_ID).expect("F25 registered");
    let mut specs = Vec::with_capacity(table.controls.len());
    for base in table.controls {
        let mut spec = *base;
        if spec.instance == "F25-I0012" {
            // Source 57968–57970: $BTCLOSE uses 10 pt weight 800 Bookman and
            // the default text colour; the generated row carries runtime
            // calls 57978–57980 meant for the last ListView row.
            spec.font = FontSpec::new(10.0, 800, BOOKMAN);
            spec.fg = -1;
        }
        specs.push(spec);
    }
    specs
}

type NamePrompt = Box<dyn FnMut() -> Option<String>>;

/// Non-blocking core of the native `CLONEFARMFIELD` (F25) dialog.
pub struct CloneFarmFieldDialog {
    /// Live native window.
    pub form: NativeForm,
    /// UI language (list names / captions).
    pub lang: Lang,
    options: CloneFarmFieldOptions,
    resources: Resources,
    entries: Vec<FarmFieldListEntry>,
    notices: Vec<CloneFarmFieldNotice>,
    name_prompt: Option<NamePrompt>,
    parent: HWND,
    /// `DESATURATEGUI_ON/OFF` guard (`overlay_ui::Desaturation`, 57955/57991/58016).
    desaturation: Option<Desaturation>,
    /// `SHOWINFOMSG("Success.", 800, $COL_GREEN)` overlay (58012),
    /// non-blocking: tick it through [`Self::info_overlay_mut`] or drop it.
    info_overlay: Option<InfoMsg>,
    /// The dialog finished (cloned or closed).
    pub done: bool,
    /// The dialog was closed without cloning.
    pub cancelled: bool,
    /// Successful clone result.
    pub result: Option<CloneFarmFieldResult>,
    last_error: Option<String>,
}

impl CloneFarmFieldDialog {
    /// Create the real F25 window, fill `$LFARMFIELDLIST` and show it.
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        options: &CloneFarmFieldOptions,
    ) -> Result<Self, String> {
        ensure_writable_target(resources, &options.layout)?;
        let texts = resources.load_texts(lang).unwrap_or_default();
        let entries = load_farm_field_entries(
            &options.layout.editor_files(),
            &texts,
            options.list_text.as_deref(),
        );
        let specs: &'static [ControlSpec] = Box::leak(clonefarm_specs().into_boxed_slice());
        let table = extra_form(FORM_ID).expect("F25 registered");
        let window = WindowSpec {
            title: "",
            width: WINDOW_WIDTH,
            height: WINDOW_HEIGHT,
            style: table.window.style,
            exstyle: table.window.exstyle,
            color_key: COLOR_KEY,
            background: DIALOG_BG,
            function: FORM_FUNCTION,
            source_line: 57956,
        };
        let origin = options.editor_origin.unwrap_or_else(centered_editor_origin);
        let position = (
            origin.0 + (G_GUI_W - WINDOW_WIDTH) / 2,
            origin.1 + (G_GUI_H - WINDOW_HEIGHT) / 2,
        );
        let live = live_parent(Some(parent));
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            CreateOptions {
                position: Some(position),
                owner: live,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        form.listview_set_column_width("$LFARMFIELDLIST", 0, WINDOW_WIDTH - 16); // 57964
        for entry in &entries {
            form.listview_add_row("$LFARMFIELDLIST", &[entry.name.clone(), entry.id.clone()]);
        }
        form.show();
        // DESATURATEGUI_ON($FARMGUI, -50) (57955): parent disabled while the
        // dialog is open; the GDI saturation blend is not painted.
        let desaturation = live.and_then(|parent| Desaturation::on(parent, -50));
        form.set_focus_var("$LFARMFIELDLIST");
        Ok(Self {
            form,
            lang,
            options: options.clone(),
            resources: resources.clone(),
            entries,
            notices: Vec::new(),
            name_prompt: None,
            parent: live.unwrap_or(std::ptr::null_mut()),
            desaturation,
            info_overlay: None,
            done: false,
            cancelled: false,
            result: None,
            last_error: None,
        })
    }

    /// ListView entries currently shown.
    pub fn entries(&self) -> &[FarmFieldListEntry] {
        &self.entries
    }

    /// Pending notices.
    pub fn notices(&self) -> &[CloneFarmFieldNotice] {
        &self.notices
    }

    /// Drain pending notices (blocking helper shows them with `message_box`).
    pub fn take_notices(&mut self) -> Vec<CloneFarmFieldNotice> {
        std::mem::take(&mut self.notices)
    }

    /// Last validation/clone error.
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Live `SHOWINFOMSG("Success.")` F17 overlay (58012) created after a
    /// successful clone, if it could be created. Non-blocking: auto-hide
    /// after 800 ms through [`InfoMsg::tick`] / [`InfoMsg::tick_at`], or
    /// close it with [`InfoMsg::close`] / [`Self::take_info_overlay`].
    pub fn info_overlay(&self) -> Option<&InfoMsg> {
        self.info_overlay.as_ref()
    }

    /// Mutable access to the success overlay (e.g. to call [`InfoMsg::tick`]
    /// or [`InfoMsg::handle_event`] from a non-blocking caller's loop).
    pub fn info_overlay_mut(&mut self) -> Option<&mut InfoMsg> {
        self.info_overlay.as_mut()
    }

    /// Take ownership of the success overlay (closing/dropping the returned
    /// value destroys the overlay window; a new clone creates a new one).
    pub fn take_info_overlay(&mut self) -> Option<InfoMsg> {
        self.info_overlay.take()
    }

    /// Name prompt callback used when `$BTCLONE`/Enter/double-click arrives.
    /// `None`/empty return cancels the clone without closing the dialog.
    pub fn set_name_prompt<F>(&mut self, prompt: F)
    where
        F: FnMut() -> Option<String> + 'static,
    {
        self.name_prompt = Some(Box::new(prompt));
    }

    fn push_error(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.last_error = Some(text.clone());
        self.notices
            .push(CloneFarmFieldNotice { error: true, text });
    }

    fn push_info(&mut self, text: impl Into<String>) {
        self.notices.push(CloneFarmFieldNotice {
            error: false,
            text: text.into(),
        });
    }

    /// `$BTCLONE` / ListView double-click / Enter: ask for the name, then
    /// clone (`57994–58018`). Returns `true` when the dialog finished.
    pub fn request_clone(&mut self) -> bool {
        if self.done {
            return true;
        }
        let name = {
            let Some(prompt) = self.name_prompt.as_mut() else {
                return false;
            };
            match prompt() {
                Some(name) => name,
                None => return false,
            }
        };
        if name.is_empty() {
            return false;
        }
        match self.clone_field(&name) {
            Ok(Some(result)) => {
                self.result = Some(result);
                self.done = true;
                self.cancelled = false;
                self.last_error = None;
                self.finish_window();
                // `SHOWINFOMSG("", GUI_TRANSLATE("Success."), 800, $COL_GREEN)`
                // (58012): source-like success text (info notice + F17 overlay).
                let success_text = translate(self.lang, "Success.");
                self.push_info(success_text);
                self.show_success_overlay();
                true
            }
            Ok(None) => false,
            Err(error) => {
                self.push_error(error);
                false
            }
        }
    }

    /// Create the non-blocking `SHOWINFOMSG("", GUI_TRANSLATE("Success."),
    /// 800, $COL_GREEN)` F17 overlay (58012, 55416–55522) owned by the
    /// restored parent (or the F25 dialog when no parent is live). Failure to
    /// create the overlay is recorded as a result note; the clone itself is
    /// never lost.
    fn show_success_overlay(&mut self) {
        let parent = live_parent(Some(self.parent)).or_else(|| live_parent(Some(self.form.hwnd)));
        let options = InfoMsgOptions {
            text: translate(self.lang, "Success."),
            close_ms: 800,
            color: COL_GREEN,
            editor_origin: self.options.editor_origin,
            parent,
            ..InfoMsgOptions::default()
        };
        match crate::infomsg_ui::show_info_msg(&options, &self.resources) {
            Ok(overlay) => self.info_overlay = overlay,
            Err(error) => {
                if let Some(result) = self.result.as_mut() {
                    result
                        .notes
                        .push(format!("SHOWINFOMSG success overlay failed: {error}"));
                }
            }
        }
    }

    /// Core clone action (`57996–58018`) for an explicit display name.
    /// Returns `Ok(None)` for an empty name (legacy silently skips), `Err` for
    /// validation/clone failures; the dialog stays open in both cases.
    pub fn clone_field(&mut self, raw_name: &str) -> Result<Option<CloneFarmFieldResult>, String> {
        if raw_name.is_empty() {
            return Ok(None);
        }
        let Some(row) = self.form.listview_selected("$LFARMFIELDLIST") else {
            return Err("select a farm field from the list".to_owned());
        };
        let id = self.form.listview_cell("$LFARMFIELDLIST", row, 1);
        if id.trim().is_empty() {
            return Err("select a farm field from the list".to_owned());
        }
        let id = id.trim().to_owned();
        let editor_files = self.options.layout.editor_files();
        let Some(wrapper_path) = find_field_wrapper(&editor_files, &id, self.options.prefer_mods)
        else {
            return Err(format!(
                "farm field wrapper for GUID {id} was not found in EditorFiles/_tAll"
            ));
        };
        let wrapper = fs::read(&wrapper_path).map_err(|error| {
            format!(
                "cannot read farm field wrapper {}: {error}",
                wrapper_path.display()
            )
        })?;
        let new_guid = allocate_guid(&self.options)?;
        let clone = clone_farm_field_wrapper(&wrapper, &new_guid, raw_name, self.options.regions)
            .map_err(|error| error.to_string())?;
        let folder_name = format!("{}{}", self.options.layout.sorter(), clone.mod_folder);
        sanitize_mod_folder_name(&folder_name)?;
        let mod_dir = self.options.layout.new_mods_dir.join(&folder_name);
        let files = write_clone_mod(&mod_dir, &clone, &folder_name)?;
        let mut notes = Vec::new();
        notes.push(
            "caller updates the Farm editor from CloneFarmFieldResult ($BTMODULE/$IMODULEGUID, 58013–58014)"
                .to_owned(),
        );
        // PICKUPMODS("field_" & $MODNAME) (58010 → 47788–47791 / 47792–47870):
        // import the freshly written mod into the sandbox EditorFiles caches
        // and report the $ODICTPRODCHAINS entries. The new GUID's display name
        // is not in the game text dictionary yet, so supply it from the clone
        // (SAVELANGUAGES wrote the same name into the mod's texts files).
        let mut pickup_texts = GameTextDictionary::new();
        pickup_texts.add_text(&clone.new_guid, &clone.display_name);
        let pickup_layout = pickup_layout(&self.options.layout);
        let (pickup, pickup_error) = match pickup_mods(&pickup_layout, &pickup_texts, &folder_name)
        {
            Ok(report) => {
                for warning in &report.warnings {
                    notes.push(format!("PICKUPMODS warning: {warning}"));
                }
                for skipped in &report.mods_skipped {
                    notes.push(format!("PICKUPMODS skipped: {skipped}"));
                }
                if report.picked.is_empty()
                    && report.warnings.is_empty()
                    && report.mods_skipped.is_empty()
                {
                    notes.push("PICKUPMODS: no asset imported".to_owned());
                }
                (Some(report), None)
            }
            Err(error) => {
                let message = error.to_string();
                notes.push(format!("PICKUPMODS failed: {message}"));
                (None, Some(message))
            }
        };
        Ok(Some(CloneFarmFieldResult {
            source_guid: clone.old_guid,
            new_guid: clone.new_guid,
            display_name: clone.display_name,
            mod_folder: clone.mod_folder,
            folder_name,
            mod_dir,
            files,
            notes,
            pickup,
            pickup_error,
        }))
    }

    fn restore_parent(&mut self) {
        // DESATURATEGUI_OFF($FARMGUI, 1, $CLONEFARMFIELDGUI) (57991/58016).
        if let Some(desaturation) = self.desaturation.take() {
            desaturation.off();
        }
    }

    fn finish_window(&mut self) {
        self.form.hide();
        self.restore_parent();
    }

    /// Close the dialog without cloning (`$BTCLOSE`).
    pub fn cancel(&mut self) {
        if self.done {
            return;
        }
        self.cancelled = true;
        self.done = true;
        self.result = None;
        self.finish_window();
    }

    /// Feed one native event to the dialog; returns `true` when done.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.done {
            return true;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } | UiEvent::Destroyed { window } if window == hwnd => {
                self.cancel();
                true
            }
            UiEvent::Key { vk, .. } => match vk {
                VK_ESCAPE => {
                    self.cancel();
                    true
                }
                VK_RETURN => self.request_clone(),
                _ => false,
            },
            UiEvent::Command { window, id, code } if window == hwnd => {
                if code != BN_CLICKED {
                    return false;
                }
                match self.form.var_by_control_id(id) {
                    Some("$BTCLONE") => self.request_clone(),
                    Some("$BTCLOSE") => {
                        self.cancel();
                        true
                    }
                    _ => false,
                }
            }
            UiEvent::Notify { window, id, code }
                if window == hwnd
                    && self.form.kind_by_control_id(id) == Some(Kind::ListView)
                    && code as i32 == NM_DBLCLK =>
            {
                self.request_clone()
            }
            _ => false,
        }
    }

    // ---- test helpers ------------------------------------------------

    /// Test helper: select a ListView row (same as a click).
    pub fn test_select_row(&mut self, row: usize) {
        self.form.listview_select("$LFARMFIELDLIST", row);
    }

    /// Test helper: run the `BN_CLICKED` handler of `var`.
    pub fn test_click(&mut self, var: &str) -> bool {
        let Some(id) = self.form.control_id_for_var(var) else {
            return false;
        };
        let hwnd = self.form.hwnd as isize;
        self.handle_event(UiEvent::Command {
            window: hwnd,
            id,
            code: BN_CLICKED,
        })
    }

    /// Test helper: run the keyboard handler for `vk`.
    pub fn test_key(&mut self, vk: u32) -> bool {
        let hwnd = self.form.hwnd as isize;
        self.handle_event(UiEvent::Key {
            vk,
            ctrl: false,
            window: hwnd,
        })
    }

    /// Test helper: send a ListView `NM_DBLCLK` notification.
    pub fn test_double_click_list(&mut self) -> bool {
        let Some(id) = self.form.control_id_for_var("$LFARMFIELDLIST") else {
            return false;
        };
        let hwnd = self.form.hwnd as isize;
        self.handle_event(UiEvent::Notify {
            window: hwnd,
            id,
            code: NM_DBLCLK as u32,
        })
    }
}

impl Drop for CloneFarmFieldDialog {
    fn drop(&mut self) {
        if let Some(mut overlay) = self.info_overlay.take() {
            overlay.close();
        }
        self.restore_parent();
    }
}

// ---------------------------------------------------------------------------
// Mod folder writer
// ---------------------------------------------------------------------------

fn write_clone_mod(
    mod_dir: &Path,
    clone: &modtool_features::editors::FarmFieldClone,
    folder_name: &str,
) -> Result<Vec<String>, String> {
    // CREATEMODROOT (69417–69427): remove + recreate folder and subfolders.
    if mod_dir.exists() {
        if mod_dir.is_dir() {
            fs::remove_dir_all(mod_dir)
                .map_err(|error| format!("cannot replace {}: {error}", mod_dir.display()))?;
        } else {
            fs::remove_file(mod_dir)
                .map_err(|error| format!("cannot replace {}: {error}", mod_dir.display()))?;
        }
    }
    for relative in [
        "data/config/export/main/asset",
        "data/config/gui",
        "data/modgraphics/icons",
        "data/modgraphics/models",
    ] {
        let dir = mod_dir.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR));
        fs::create_dir_all(&dir)
            .map_err(|error| format!("cannot create {}: {error}", dir.display()))?;
    }
    let mut files = Vec::new();
    // Cloned ModOps document (MODCLONE + field patches).
    let assets_path =
        mod_dir.join(ASSETS_XML_RELATIVE_PATH.replace('/', std::path::MAIN_SEPARATOR_STR));
    fs::write(&assets_path, &clone.xml)
        .map_err(|error| format!("cannot write {}: {error}", assets_path.display()))?;
    files.push(ASSETS_XML_RELATIVE_PATH.to_owned());
    // modtool.tag (CREATEMODTAG 69447–69461, fixed folder + real GUIDs).
    let guid = Guid::parse(&clone.new_guid)
        .map_err(|_| format!("invalid cloned GUID {:?}", clone.new_guid))?;
    let tag = ModMetadata::new(MOD_TAG_TYPE).tag_contents(&[guid]);
    let tag_path = mod_dir.join(MODTOOL_TAG_FILE);
    fs::write(&tag_path, tag.as_bytes())
        .map_err(|error| format!("cannot write {}: {error}", tag_path.display()))?;
    files.push(MODTOOL_TAG_FILE.to_owned());
    // SAVELANGUAGES(dir, "", NEWNAME, 0, NEWGUID, 0) — 53899–53958.
    let gui_dir = mod_dir.join("data/config/gui".replace('/', std::path::MAIN_SEPARATOR_STR));
    let mut dictionary = GameTextDictionary::new();
    let input = SaveLanguageInput {
        desc: "",
        object_name: &clone.display_name,
        chain_guid: "0",
        output_guid: "0",
        guid: &clone.new_guid,
        desc_guid: "0",
        extra_entries: &[],
    };
    dictionary
        .save_languages_in_dir(&gui_dir, &input)
        .map_err(|error| format!("SAVELANGUAGES failed for {folder_name}: {error}"))?;
    for file in LANGUAGE_TEXT_FILES {
        files.push(format!("data/config/gui/{file}"));
    }
    files.sort();
    Ok(files)
}

// ---------------------------------------------------------------------------
// Blocking helper
// ---------------------------------------------------------------------------

fn ask_field_name(parent: HWND, lang: Lang, resources: &Resources) -> Option<String> {
    let message = translate(lang, "Enter Farm Field name");
    let mut prompt = match build_prompt(resources, lang, parent, &message, "") {
        Ok(prompt) => prompt,
        Err(error) => {
            message_box(
                parent,
                &format!("Could not open the farm field name prompt: {error}"),
                APP_TITLE,
                0x10,
            );
            return None;
        }
    };
    loop {
        if !pump_messages(15) {
            return None;
        }
        for event in drain_events() {
            prompt.handle_event(event);
            if prompt.done {
                break;
            }
        }
        if prompt.done {
            return prompt.accepted.then_some(prompt.value);
        }
    }
}

/// Pump the non-blocking `SHOWINFOMSG("Success.", 800)` overlay until its
/// 800 ms auto-hide (or an explicit close event) — the source `Sleep($CLOSE)`
/// at 55496–55497 while F25 is still up.
fn pump_success_overlay(dialog: &mut CloneFarmFieldDialog) {
    while let Some(closed) = dialog.info_overlay_mut().map(|overlay| overlay.tick()) {
        if closed {
            break;
        }
        if !pump_messages(10) {
            break;
        }
        let events = drain_events();
        let mut closed_by_event = false;
        if let Some(overlay) = dialog.info_overlay_mut() {
            for event in events {
                if overlay.handle_event(event) {
                    closed_by_event = true;
                    break;
                }
            }
            closed_by_event = closed_by_event || overlay.is_closed();
        }
        if closed_by_event {
            break;
        }
    }
    dialog.take_info_overlay();
}

/// Blocking modal `CLONEFARMFIELD` helper for the Farm editor.
///
/// Opens the F25 dialog owned by `parent`, pauses the parent, runs the native
/// `GETUSERVALUE` name prompt on `$BTCLONE`/double-click/Enter, shows error
/// notices with native `message_box`s, pumps the `SHOWINFOMSG("Success.",
/// 800)` overlay on success and returns the clone result (`None` on
/// Close/Esc). Non-error notices on success (the success notice itself) are
/// not turned into modal message boxes; pickup warnings are reported through
/// [`CloneFarmFieldResult::notes`] / [`CloneFarmFieldResult::pickup_warnings`].
pub fn open_clone_farm_field(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &CloneFarmFieldOptions,
) -> Option<CloneFarmFieldResult> {
    let mut dialog = match CloneFarmFieldDialog::open(parent, lang, resources, options) {
        Ok(dialog) => dialog,
        Err(error) => {
            message_box(
                parent,
                &format!("Could not open the Clone Farm Field dialog: {error}"),
                APP_TITLE,
                0x10,
            );
            return None;
        }
    };
    let prompt_resources = resources.clone();
    dialog.set_name_prompt(move || ask_field_name(parent, lang, &prompt_resources));
    let show_notice = |notice: &CloneFarmFieldNotice| {
        message_box(
            parent,
            &notice.text,
            APP_TITLE,
            if notice.error { 0x10 } else { 0x40 },
        );
    };
    let show_visible_notices = |dialog: &mut CloneFarmFieldDialog| {
        let succeeded = dialog.result.is_some();
        for notice in dialog.take_notices() {
            // The success overlay itself is the 58012 feedback; a modal
            // "Success." message box would not exist in the source.
            if notice.error || !succeeded {
                show_notice(&notice);
            }
        }
    };
    loop {
        if !pump_messages(15) {
            dialog.cancel();
            break;
        }
        for event in drain_events() {
            if dialog.handle_event(event) {
                break;
            }
        }
        show_visible_notices(&mut dialog);
        if dialog.done {
            break;
        }
    }
    show_visible_notices(&mut dialog);
    pump_success_overlay(&mut dialog);
    let result = dialog.result.take();
    drop(dialog);
    result
}
