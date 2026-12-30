//! Native MOD packaging dialog (`CREATEMOD`, form `F14`, AutoIt
//! `_research/autoit/AssetEditor.decoded.au3` 53064–53283) and its packaging
//! workflow.
//!
//! The module is the interactive front end for the existing, already tested
//! backends: [`modtool_features::export`] (`plan_export`,
//! `render_export_outputs`, `derive_export_names`, `fix_model`,
//! `vehicle_skin_language_entries`) and [`crate::packaging`] (`package_mod`,
//! `ModPackageRequest`, `sanitize_mod_folder_name`, 11 `texts_<lang>.xml`),
//! plus [`modtool_mods::ModInfo`] for the validated Anno 1800 `modinfo.json`.
//! Editors build a [`CreateModRequest`] (wrapping their [`ExportRequest`] and
//! optional metadata / install hook) and either:
//!
//! * use the non-blocking core [`CreateModDialog`] (`open`, `handle_event`,
//!   `switch_language`, `test_*` helpers) — used by tests and embedders that
//!   drive their own message loop, or
//! * call the blocking modal helper [`open_create_mod`] which pumps messages,
//!   shows native `MessageBoxW` notices and returns `Option<CreateModResult>`.
//!
//! # AutoIt mapping (`AssetEditor.decoded.au3`)
//!
//! | AutoIt | Lines | Rust |
//! |---|---|---|
//! | `CREATEMOD` (whole function) | 53064–53283 | [`CreateModDialog`], [`open_create_mod`], [`CreateModRequest`] |
//! | `$GUIW`/`$GUIH`, `+240` double-GUID column | 53066–53100 | [`WINDOW_WIDTH`], [`WINDOW_HEIGHT`], [`DOUBLE_GUID_EXTRA_WIDTH`] |
//! | duplicate-GUID scan (`$DBLARR`) | 53068–53098 | `modtool_features::export::plan_export` → `ExportPlan::duplicate_guids` |
//! | F14 form `$SAVEGUI` + `CREATEWINDOW` | 53103–53114, 67710–67720 | [`build_f14_specs`] from `form_data_extra::form("F14")` |
//! | `$BTHELPSAVE` help (`INFOBOX("#savemod")`) | 53105–53106, 53216–53217 | `open_help` → native F49 `HtmlPanel` (`html_ui::show_info_box`); toolbar/Close/Esc/Website via `html_ui::dispatch_info_box` in `handle_event` |
//! | warning label / double GUID label / `$G_DBLLIST` / `$BTDELETEDBL` | 53115–53132 | only created when duplicates exist (`width = 600`) |
//! | `$IOBJNAME_SAVE`, `$IMODNAME_SAVE`, GUIDs label + `$IGUIDS_SAVE` | 53133–53141, 53164–53177 | bound in `create_form`; count/collector from `plan_export` |
//! | `$BTCANCEL_SAVE`, `$CBSAVE_SAVEINSTALL`, `$CBSAVE_SAVEINSTALLMODELS`, `$BTSAVE_SAVE` | 53142–53160 | [`build_f14_specs`], initial states from `CreateModInstall` |
//! | model checkbox enable/disable rules | 53179–53183, 53223–53228 | `refresh_model_enabled` |
//! | `$BTDELETEDBL` handler | 53187–53208 | `delete_checked_duplicates` |
//! | Esc / Enter / `$BTSAVE_SAVE` / `$BTCANCEL_SAVE` / loop | 53210–53246 | `handle_event` / `try_save` / `cancel` |
//! | `ASKOVERWRITE` (YES/NO) | 53254–53257, 61276–61289 | `plan_export` + `overwrite_confirm` callback (`MessageBoxW(MB_YESNO)` in `open_create_mod`) |
//! | `MODGETGUID` / `MODDELETE` on overwrite | 61283–61286, 44687–44723 | `modmanager::mod_get_guid` + `mod_delete` (sandbox `<app_dir>/EditorFiles` `_MOD].xml` wrappers only); [`CreateModResult::overwritten_guid`] / `removed_wrappers` |
//! | folder write, icon copy + app mirror, `FIXMODEL` skip for Product/Item | 53253–53282, 53284–53355 | `perform_export` (`render_export_outputs` → staging → `package_mod` → icon/`fix_model`/extras → publish) |
//! | `CREATEMODTAG`, `SAVELANGUAGES`/`SAVELANGUAGE`, `SAVEMODTOOLDATA`, `MAKEJSON` | 69447–69461, 53899–53958, 48733–48851, 68444–68538 | `package_mod` (`modtool.tag`, 11 `texts_*.xml`), `render_export_outputs` (`<ModTool>`), [`CreateModInfo`] (modern `modinfo.json`) |
//! | `SHOWINFOMSG` overlays (`Saving...`, `MOD installed.`, `Error installing MOD!`) | 53260, 54398–54404, 55416–55522 | `info_overlay` via `infomsg_ui::show_info_msg` (`InfoMsg`, [`InfoOverlayRecord`], `overlay_history`); blocking helper pumps auto-hide with `pump_info_overlay` |
//! | `AUTOINSTALL` / `MODBACKUP` | 54390–54407 | `InstallOptions` + `ModStore` ([`CreateModInstall`]) |
//! | `CLEANSTRING`, `SORTER`, `GETREGIONSTRING` suffix | 44131–44182, 67472–67476, 53164–53175 | `clean_mod_name`, `ExportLayout::sorter`, `derive_export_names` |
//!
//! # F14 inventory
//!
//! `form("F14")` has `inventory_total == 25`: 24 static controls (8 border
//! pictures, 7 labels, 4 push buttons, 2 checkboxes, 1 input, 1 multiline
//! edit, 1 ListView) and 1 skipped `ListViewItem` (`F14-I0015`, runtime rows
//! of `$G_DBLLIST`). The only secondary window is the `SHOWINFOMSG` overlay
//! (0×0, line 55457), built dynamically by `infomsg_ui` (F17) when shown. The stored window width is 0 because
//! `$GUIW` is unresolved in the generated table; the resolved width is 360,
//! or 600 when duplicate GUIDs were found (53066, 53096–53098). Right-aligned
//! controls are moved/resized accordingly: `$BTHELPSAVE` at `width-50`, title
//! width `width-108`, `top_clear.bmp` width `width-50`, `back_e` at
//! `width-4`, `back_s` width `width`, `back_se`/`back_ne` at `width-16`.
//!
//! The generated F14 spec stores `checked: true` on both checkboxes because
//! the simulator ran the creation body with the AutoIt globals
//! `$G_AUTOINSTALL = 1` (38377) and `$G_AUTOINSTALLMODELS = 1` (recomputed at
//! 53150–53158). The dialog applies the real rules from [`CreateModInstall`]:
//! Install is checked iff `auto_install`; Model is checked iff
//! `auto_install_models` (default: `!model_is_original || vehicle_with_skins`)
//! and enabled iff Install is checked and the editor is Farm/Factory/Vehicle/
//! Public (53179–53183, 53224–53228).
//!
//! # Packaging pipeline (never into the shipped tree)
//!
//! 1. `plan_export` preflight at dialog open (default name, duplicate GUIDs,
//!    collector list) and again at Save with the cleaned dialog name.
//! 2. Overwrite confirmation (`Mod exists. Overwrite?`) when the target folder
//!    exists; "No" closes the dialog with no result, like `ASKOVERWRITE`
//!    returning `$ANSYES` false → `CREATEMOD` returns `""`. On "Yes" the old
//!    mod folder's first `Standard/GUID` is read (`MODGETGUID`, 61283) and its
//!    `EditorFiles/**/<guid> *..._MOD].xml` wrappers are removed
//!    (`MODDELETE`, 61285 / 44687–44723) before rendering; original/other-mod
//!    wrappers stay untouched.
//! 3. `SHOWINFOMSG("", "Saving...", 0, $COL_BLUE, 1)` (53260) opens while the
//!    mod is written and `render_export_outputs` renders the complete final `assets.xml`
//!    (`OUTPUTPRODUCTIONCHAIN`, `OUTPUTPOOLLISTS`, `OUTPUTBUILDMENU`,
//!    `OUTPUTTRIGGERS`, trigger reset and the `<ModTool>` block).
//! 4. `packaging::package_mod` writes the mod into a hidden staging folder
//!    under `new_mods`: `data/config/export/main/asset/assets.xml`,
//!    `modtool.tag` (`CREATEMODTAG` layout), `modtool.desc` (effective
//!    description), validated `modinfo.json` (Anno 1800, `ModInfo::validate`)
//!    and all 11 `data/config/gui/texts_<lang>.xml` (SAVELANGUAGES entries).
//! 5. Icon copy + preview mirror, `FIXMODEL` (only for editors other than
//!    Product/Item, 53277–53280), and `extra_resources` are applied to the
//!    staged folder.
//! 6. The staged folder replaces `<new_mods>/<sorter><mod_name>` atomically
//!    (old folder moved aside first), then `AUTOINSTALL` copies it into the
//!    configured game `mods` directory with `ModStore` (`CollisionPolicy::
//!    Backup` when `backup_existing`). The `"Saving..."` toast is replaced by
//!    `SHOWINFOMSG("", "MOD installed.", 1000, $COL_BLUE)` (54400) or
//!    `SHOWINFOMSG("", "Error installing MOD!", 1600, $COL_RED)` (54404) when
//!    Install is checked, or hidden (`HIDEINFOMSG`) when Install is unchecked.
//!
//! Callers must use a writable app root. As a safety net `open` refuses a
//! layout whose `app_dir` or `new_mods_dir` lies inside
//! `<workspace_root>/ModTool_5.5` (the read-only distribution). The helper
//! never writes into the shipped tree; tests use `tempfile` directories.
//!
//! # Deliberate deviations (legacy defects fixed)
//!
//! 1. **Enter key saves** (53212–53213 mapped both Esc `1B` and Enter `0D` to
//!    `$BTCANCEL_SAVE`); here Esc cancels, Enter triggers Save, and the close
//!    box / `WM_CLOSE` cancels. Esc also cancels as before.
//! 2. **Empty/invalid names are rejected instead of silently returning `""`**
//!    (53230–53244). `CLEANSTRING` is applied on `EN_CHANGE`; the name is
//!    validated as a single safe folder component (including reserved Windows
//!    names such as `CON` when the sorter prefix does not protect it, and the
//!    255-character component limit). `$BTSAVE_SAVE` is disabled while the
//!    name or `CreateModInfo` is invalid; Save/Enter then show an honest
//!    notice and keep the dialog open instead of closing. A packaging failure
//!    also keeps the dialog open (legacy closed it and returned `""`).
//! 3. **`$BTDELETEDBL` is scoped safely** (53187–53208): only folders directly
//!    under the configured `new_mods` root are removed. The legacy also ran
//!    `DirRemove($GGANNOPATH\mods\<name>)` and deleted `EditorFiles` cache
//!    files; the port leaves the installed copy in the game `mods` directory
//!    untouched (the notice says so) and removes only matching
//!    `_MOD].xml` wrappers below the configured `EditorFiles` tree for
//!    mod-range GUIDs (`>= 1400000000`), like `MODDELETE` (44687+).
//! 4. **No global mutation of `$GGUIDCOLLECTOR`**: 53176 replaced every `;`
//!    with CRLF in the global string (corrupting a retry); the port keeps the
//!    collector vector intact and only formats CRLF for `$IGUIDS_SAVE`.
//! 5. **Legacy `modinfo.Json` superseded**: `SAVEPUBLIC`'s `MAKEJSON`
//!    (68444–68538) wrote `modinfo.Json` with `Version: "1"` (invalid for the
//!    updated loader's `MAJOR.Minor.patch` rule) and the wrong folder
//!    (`$GGTARGET` without the sorter prefix, fixed in `export.rs`). The
//!    dialog writes the validated modern `modinfo.json` via `package_mod`
//!    (`CreateModInfo`: ModID, ModName, Version, Category, Description,
//!    CreatorName, CreatorContact, ModDependencies, LoadAfterIds,
//!    DeprecateIds, IncompatibleIds, DLCDependencies, KnownIssues,
//!    ModioResourceId, GuidRanges). Default ModID is
//!    `modtool_<cleaned mod name>` (overridable); default Version `1.0.0`.
//! 6. **`modtool.desc` is written** (`package_mod`) from
//!    `CreateModRequest::description`, falling back to the export object
//!    description when non-empty. Legacy `CREATEMOD` itself never wrote
//!    `modtool.desc` (only the package composer copied it).
//! 7. **Atomic replacement**: the folder is packaged into a hidden
//!    `.createmod-stage-*` folder inside `new_mods` and renamed into place,
//!    so a failed icon/model/extra copy never destroys an existing mod
//!    (inherits the `export::build_mod` fix). `ASKOVERWRITE`'s `MODDELETE`
//!    wrapper cleanup runs before rendering through
//!    `modtool_features::modmanager::{mod_get_guid, mod_delete}` for the old
//!    folder's first `Standard/GUID` with `from_anno = false` (only the
//!    sandbox `/EditorFiles` tree is touched; `MODDELETE`'s `$FROMANNO = 1`
//!    BuildMenu-folder removal is not part of `ASKOVERWRITE`). When the old
//!    folder has no readable `Standard/GUID`, an honest note says the
//!    `_tAll` wrappers were not removed; a failed cleanup is a warning and
//!    the save continues. `EditorFiles` list caches are not rewritten here
//!    (neither does `MODDELETE`; the editors refresh them when picking up the
//!    new mod).
//! 8. **Modern `modinfo.json` validation gate**: invalid metadata (bad
//!    version, empty ModID, missing English category/name, empty list/DLC
//!    entries, duplicate DLC, empty/invalid GuidRanges, ...) blocks Save with
//!    the `ModInfo::validate` message.
//! 9. **Language switch (F7)**: not present in the legacy `CREATEMOD` loop,
//!    added for parity with the ported editors; the F14 form is rebuilt in
//!    the other language preserving the edited mod name, checkbox states and
//!    duplicate-list check states.
//! 10. **Duplicate-GUID scan** uses `export::plan_export` semantics: GUID
//!     text is normalized and the export's own target folder is not reported
//!     as its own duplicate (defects fixed in `export.rs`). The preflight at
//!     dialog open uses the default target name (legacy scanned all folders
//!     including the future target); the final scan runs again at Save.
//! 11. **Help**: `INFOBOX("#savemod")` (53216–53217) opens/reuses the
//!     in-process native F49 `HtmlPanel` (`html_ui::show_info_box`) showing
//!     the bundled `html/<lang>/modtool.htm` at `#savemod`;
//!     [`CreateModDialog::handle_event`] routes panel events through
//!     `html_ui::dispatch_info_box` first, so Home / Content / Back / Forward /
//!     topics / Hide/Close (`$IDBUTTON_EXIT`, window close) / Website and Esc
//!     while the panel is visible work (`CHECKHTML` 68279–68340, `SHOWVIDEO`
//!     68341–68344). The panel is closed on cancel/save/language rebuild and
//!     when the dialog is dropped (its `NativeForm` destroys the panel window);
//!     a missing help file shows an honest notice and no external
//!     browser is launched for help (`Website` remains the panel's own
//!     documented external URL). Non-blocking callers pump panel events via
//!     [`CreateModDialog::handle_event`].
//! 12. **Status / info overlays**: the `SHOWINFOMSG` calls of the CREATEMOD
//!     flow are drawn with the native F17 overlay (`infomsg_ui`):
//!     `"Saving..."` (53260; headerless, `$COL_BLUE`, `$CLOSE = 0`,
//!     `$FORGET = 1`) while saving, `"MOD installed."` (AUTOINSTALL 54400;
//!     `$COL_BLUE`, 1000 ms auto-hide) on install success and
//!     `"Error installing MOD!"` (AUTOINSTALL 54404; `$COL_RED`, 1600 ms) on
//!     install failure/not configured. The dialog exposes
//!     [`CreateModDialog::info_overlay`] / `info_overlay_mut` /
//!     `take_info_overlay` / `overlay_history` and closes the overlay on
//!     replacement, cancel, language rebuild and when the dialog is dropped
//!     (the `NativeForm` destroys the F17 window); the blocking helper
//!     pumps the auto-hide toast (`pump_info_overlay`). The host editors'
//!     `STATUS(...)` status-bar texts ("scanning all GUIDs...", "Preparing...",
//!     "Saving...", "Error!", "Success.", "MOD installed.", "MOD NOT
//!     installed.") are not F14 controls and stay with the editor chrome;
//!     results/notices remain in [`CreateModResult`] /
//!     [`CreateModDialog::notices`] and native `MessageBoxW`s.
//! 13. **Not invoked**: external `WatchDog.exe` cache tools, `7zg.exe`
//!     (7-Zip packager) and installers are not part of `CREATEMOD` and are
//!     never started by this dialog. `FIXMODEL` does not use `_tAll`; it
//!     reads the model from the layout's `modgraphics` directory and copies
//!     `./cfg`/`.ifo` (plus the graphics folder when `$GINSTALLFLAG = 2`),
//!     reporting missing files as warnings instead of writing empty models.
//! 14. **`$G_DBLLIST` row shading**: `GUICtrlSetBkColor($NEWITEM, $COL_SHADE)`
//!     (53129) is painted with the native ListView per-row colour custom draw
//!     (`NativeForm::listview_set_row_color`, RGB `0x00E0DAB4`); every
//!     duplicate row is shaded and the colours are refreshed whenever the
//!     duplicate list is rebuilt (delete/repaint and language switch).
//! 15. **`DESATURATEGUI_ON/OFF`** (53065, 53219/53241, 53255/53263/53281):
//!     adopted in the blocking [`open_create_mod`] helper through
//!     `dialogs::ModalDesaturation::on(parent, resources)` —
//!     `DESATURATEGUI_ON($PARENT, $G_DESATURATE_VALUE)` with the default step
//!     `-20`, gated by the `AssetEditor.ini` `desaturate_value` setting (0 =
//!     no-op like 74560). The guard spans the modal loop and is released
//!     before the result message box, matching the source turning the effect
//!     off before `ASKOVERWRITE`/the final status (53241, 53255, 53263,
//!     53281). `$SAVEGUI` is this F14 form (there is no separate nested save
//!     dialog), so 53219/53241 map to the same single guard. Capture failure
//!     or a blank capture (off-screen parent) keeps the guard in guard-only
//!     mode (parent disabled/restored, `painted() == false`). The non-blocking
//!     [`CreateModDialog::open`] core does not create a guard.
//!
//! # Remaining gaps (honest)
//!
//! * `AUTOINSTALL` requires a configured `mods_dir`; otherwise the mod folder
//!   is created, an honest warning/error is reported and the
//!   `"Error installing MOD!"` overlay is shown when Install was checked.
//! * Legacy `modinfo.Json` is not written alongside `modinfo.json`
//!   (case-insensitive Windows path collision).
//! * Host-editor `STATUS(...)` status-bar messages are not F14 controls and
//!   are not painted; the F17 `SHOWINFOMSG` overlays are ported.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Controls::LVM_DELETEITEM;
use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindow, SendMessageW};

use modtool_core::path::SafeRelativePath;
use modtool_features::buildmenu::clean_string;
use modtool_features::export::{
    ExportLayout, ExportPlan, ExportRequest, ExtraResource, InstallOptions, ModelCopyReport,
    OverwritePolicy, derive_export_names, editor_tag_type, fix_model, plan_export,
    render_export_outputs, vehicle_skin_language_entries,
};
use modtool_features::modmanager::{mod_delete, mod_get_guid};
use modtool_features::translation::SaveLanguageInput;
use modtool_mods::{
    CollisionPolicy, DlcDependant, DlcDependency, GuidRangeDeclaration, InstallOutcome,
    InstallRequest, LegacyEditor, ModInfo, ModOpsDocument, ModStore,
};

use crate::app::APP_TITLE;
use crate::dialogs::ModalDesaturation;
use crate::form::{ControlSpec, Lang, WindowSpec, translate};
use crate::form_data_extra::form as extra_form;
use crate::infomsg_ui::{InfoMsg, InfoMsgOptions};
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages};
use crate::packaging::{
    ASSETS_XML_RELATIVE_PATH, LANGUAGE_TEXT_FILES, MOD_GUID_BASE, ModPackageRequest, TextEntry,
    package_mod, sanitize_mod_folder_name,
};
use crate::resources::Resources;

/// Form id in `form_data_extra`.
pub const FORM_ID: &str = "F14";
/// AutoIt entry point of the dialog.
pub const FORM_FUNCTION: &str = "CREATEMOD";
/// Base window width (`$GUIW = 360`, 53066).
pub const WINDOW_WIDTH: i32 = 360;
/// Window height (`$GUIH = 280`, 53067).
pub const WINDOW_HEIGHT: i32 = 280;
/// Extra width when duplicate GUIDs were found (`$GUIW += 240`, 53097).
pub const DOUBLE_GUID_EXTRA_WIDTH: i32 = 240;
/// `$G_BASEGUIDLOWEST` (38958) / [`MOD_GUID_BASE`].
pub const BASE_GUID_LOWEST: u32 = MOD_GUID_BASE;
/// `$GGTARGET` folder default name (`new_mods`).
pub const DEFAULT_NEW_MODS_DIR: &str = "new_mods";
/// Legacy `MAKEJSON` file name (superseded by `modinfo.json`).
pub const LEGACY_MODINFO_FILE: &str = "modinfo.Json";
/// `$COL_SHADE` (38610 = `0xE0DAB4`, RGB warm beige/tan), ListView background
/// in F14 and the per-row shade of duplicate rows in `$G_DBLLIST`.
pub const COL_SHADE: u32 = 14_735_028;
/// `$COL_RED` (38603), `$BTDELETEDBL` background and `SHOWINFOMSG("Error
/// installing MOD!")` (54404).
pub const COL_RED: u32 = 15_769_760;
/// `$COL_BLUE` (38606), `SHOWINFOMSG("Saving...")` (53260) and
/// `SHOWINFOMSG("MOD installed.")` (54400) overlay colour.
pub const COL_BLUE: u32 = 12_632_319;
/// `$COL_BACKCOLOR` (38945), `$IGUIDS_SAVE` background / `$C_BACKCOLOR`.
pub const COL_BACK: u32 = 14_340_007;
/// `$BTSAVE_SAVE` background (10551200, 53160).
pub const COL_SAVE: u32 = 10_551_200;
/// `$BTCANCEL_SAVE` background (16752800, 53143).
pub const COL_CANCEL: u32 = 16_752_800;
/// `$IMODNAME_SAVE` background (`$C_BACKCOLOR + 2105376`, 53139).
pub const COL_MODNAME: u32 = 16_445_383;

/// `IDYES` result of `MessageBoxW(MB_YESNO)`.
const IDYES: i32 = 6;
/// `MB_YESNO | MB_ICONQUESTION`.
const MB_YES_NO_QUESTION: u32 = 0x24;
/// `MB_ICONERROR`.
const MB_ICONERROR: u32 = 0x10;
/// `MB_ICONWARNING`.
const MB_ICONWARNING: u32 = 0x30;
/// `MB_ICONINFORMATION`.
const MB_ICONINFORMATION: u32 = 0x40;
/// `VK_RETURN`.
const VK_RETURN: u32 = 0x0D;
/// `VK_ESCAPE`.
const VK_ESCAPE: u32 = 0x1B;
/// `VK_F7` (language switch, port addition).
const VK_F7: u32 = 0x76;
/// `EN_CHANGE`.
const EN_CHANGE: u16 = 0x0300;
/// `BN_CLICKED`.
const BN_CLICKED: u16 = 0;
/// `EM_SETSEL`.
const EM_SETSEL: u32 = 0x00B1;

/// Steps of the legacy workflow that are intentionally not executed or drawn
/// (reported honestly by [`CreateModResult::report`] and in notices).
pub const UNPORTED_STEPS: &[&str] = &[
    "external WatchDog cache tool, 7-Zip packager (7zg.exe) and installers are never started by CREATEMOD",
    "legacy MAKEJSON modinfo.Json (Version \"1\", modtool_<guid> ModID) is superseded by the validated modinfo.json",
];

/// Paint every duplicate row of `$G_DBLLIST` with `$COL_SHADE` (53129) via
/// the native ListView per-row colour custom draw, clearing stale colours
/// first so a rebuilt/deleted list never keeps colours on out-of-range rows.
fn paint_duplicate_list_rows(form: &NativeForm) {
    form.listview_clear_row_colors("$G_DBLLIST");
    for row in 0..form.listview_count("$G_DBLLIST") {
        form.listview_set_row_color("$G_DBLLIST", row, COL_SHADE);
    }
}

// ---------------------------------------------------------------------------
// Mod name and metadata helpers
// ---------------------------------------------------------------------------

static STAGE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// `CLEANSTRING` (44131–44182) as used by `CREATEMOD` (53166, 53231):
/// lowercase ASCII `[a-z0-9_]`, umlauts transliterated, spaces, `.` and `/`
/// (after the legacy intermediate `-` passes the final ASCII filter) become
/// `_`, other punctuation is removed or replaced with `_`.
pub fn clean_mod_name(raw: &str) -> String {
    clean_string(raw)
}

/// Validate and clean the raw `$IMODNAME_SAVE` text.
///
/// Applies `CLEANSTRING`, rejects an empty cleaned name, and validates the
/// final folder name `sorter + cleaned` with
/// [`sanitize_mod_folder_name`] (single path component, no reserved Windows
/// names, no trailing dot/space, ...), plus the 255-character component limit
/// (added by the port). Returns the cleaned mod name (without the sorter
/// prefix).
pub fn validate_mod_name_input(raw: &str, sorter: &str) -> Result<String, String> {
    let cleaned = clean_mod_name(raw);
    if cleaned.is_empty() {
        return Err(format!("mod name {raw:?} is empty after CLEANSTRING"));
    }
    let folder_name = format!("{sorter}{cleaned}");
    if folder_name.len() > 255 {
        return Err(format!(
            "mod folder name is too long ({} characters; Windows allows 255)",
            folder_name.len()
        ));
    }
    sanitize_mod_folder_name(&folder_name)?;
    Ok(cleaned)
}

/// Target folder name of an export (`SORTER()` + cleaned mod name).
pub fn target_folder_name(layout: &ExportLayout, cleaned_mod_name: &str) -> String {
    format!("{}{}", layout.sorter(), cleaned_mod_name)
}

/// Target folder path of an export under `new_mods` (`$GGTARGET`).
pub fn target_mod_dir(layout: &ExportLayout, cleaned_mod_name: &str) -> PathBuf {
    layout
        .new_mods_dir
        .join(target_folder_name(layout, cleaned_mod_name))
}

/// Parse a comma/semicolon/newline separated list of mod IDs
/// (`ModDependencies`, `LoadAfterIds`, `IncompatibleIds`, `DeprecateIds`).
/// Tokens are trimmed; empty tokens are ignored; `"*"` is kept as the late
/// phase marker of `LoadAfterIds`.
pub fn parse_id_list(raw: &str) -> Result<Vec<String>, String> {
    let mut ids = Vec::new();
    for part in raw.split([',', ';', '\n', '\r']) {
        let token = part.trim();
        if token.is_empty() {
            continue;
        }
        if token.chars().any(char::is_control) {
            return Err(format!(
                "invalid mod ID {token:?}: IDs must not contain control characters"
            ));
        }
        ids.push(token.to_owned());
    }
    Ok(ids)
}

/// Parse `DLCDependencies` from `"ThePassage:required, Seatower:partly"`
/// (separators `,`, `;` or newlines; dependants `required`, `partly`,
/// `atLeastOneRequired`). Empty tokens are ignored; duplicates and unknown
/// dependants are rejected.
pub fn parse_dlc_dependencies(raw: &str) -> Result<Vec<DlcDependency>, String> {
    let mut out: Vec<DlcDependency> = Vec::new();
    for part in raw.split([',', ';', '\n', '\r']) {
        let token = part.trim();
        if token.is_empty() {
            continue;
        }
        let Some((dlc, dependant)) = token.split_once(':') else {
            return Err(format!(
                "invalid DLC dependency {token:?}; expected DLC:dependant (required, partly or atLeastOneRequired)"
            ));
        };
        let dlc = dlc.trim();
        if dlc.is_empty() {
            return Err(format!("DLC dependency {token:?} has an empty DLC name"));
        }
        let dependant: DlcDependant = dependant.trim().parse()?;
        if out.iter().any(|existing| existing.dlc == dlc) {
            return Err(format!("duplicate DLC dependency {dlc:?}"));
        }
        out.push(DlcDependency::new(dlc, dependant));
    }
    Ok(out)
}

/// Anno 1800 `modinfo.json` fields collected by the calling editor.
///
/// The dialog writes `modinfo.json` through
/// [`modtool_mods::ModInfo`]/`package_mod` after `ModInfo::validate`; the
/// default [`ModInfo::build`](CreateModInfo::build) ModID is
/// `modtool_<cleaned mod name>` unless [`CreateModInfo::mod_id`] is set, the
/// default version is `1.0.0` and the default description falls back to the
/// request/export description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateModInfo {
    /// `ModID`; `None` derives `modtool_<cleaned mod name>`. `Some("")` is
    /// rejected by `ModInfo::validate`.
    pub mod_id: Option<String>,
    /// `Version` (`MAJOR.Minor.patch`, default `1.0.0`).
    pub version: String,
    /// `Category` English text (e.g. `Buildings`, `Items`).
    pub category: String,
    /// `Description` English text; empty falls back to the request/export
    /// description.
    pub description: String,
    /// `CreatorName`; `None`/empty falls back to `layout.author`.
    pub creator: Option<String>,
    /// `CreatorContact`.
    pub creator_contact: Option<String>,
    /// `ModDependencies`.
    pub mod_dependencies: Vec<String>,
    /// `LoadAfterIds` (`"*"` = late loading phase).
    pub load_after_ids: Vec<String>,
    /// `DeprecateIds`.
    pub deprecate_ids: Vec<String>,
    /// `IncompatibleIds`.
    pub incompatible_ids: Vec<String>,
    /// `DLCDependencies`.
    pub dlc_dependencies: Vec<DlcDependency>,
    /// `KnownIssues` (English entries).
    pub known_issues: Vec<String>,
    /// `ModioResourceId`.
    pub modio_resource_id: Option<u64>,
    /// `GuidRanges` declarations.
    pub guid_ranges: Vec<GuidRangeDeclaration>,
}

impl CreateModInfo {
    /// Metadata with the mandatory `Category` and the modern default
    /// `Version = "1.0.0"`.
    pub fn new(category: impl Into<String>) -> Self {
        Self {
            mod_id: None,
            version: "1.0.0".to_owned(),
            category: category.into(),
            description: String::new(),
            creator: None,
            creator_contact: None,
            mod_dependencies: Vec::new(),
            load_after_ids: Vec::new(),
            deprecate_ids: Vec::new(),
            incompatible_ids: Vec::new(),
            dlc_dependencies: Vec::new(),
            known_issues: Vec::new(),
            modio_resource_id: None,
            guid_ranges: Vec::new(),
        }
    }

    pub fn with_mod_id(mut self, id: impl Into<String>) -> Self {
        self.mod_id = Some(id.into());
        self
    }

    pub fn with_version(mut self, version: impl Into<String>) -> Self {
        self.version = version.into();
        self
    }

    pub fn with_category(mut self, category: impl Into<String>) -> Self {
        self.category = category.into();
        self
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub fn with_creator(mut self, creator: impl Into<String>) -> Self {
        self.creator = Some(creator.into());
        self
    }

    pub fn with_creator_contact(mut self, contact: impl Into<String>) -> Self {
        self.creator_contact = Some(contact.into());
        self
    }

    pub fn with_mod_dependencies<I, S>(mut self, ids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.mod_dependencies = ids.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_load_after_ids<I, S>(mut self, ids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.load_after_ids = ids.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_deprecate_ids<I, S>(mut self, ids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.deprecate_ids = ids.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_incompatible_ids<I, S>(mut self, ids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.incompatible_ids = ids.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_dlc_dependencies(mut self, dependencies: Vec<DlcDependency>) -> Self {
        self.dlc_dependencies = dependencies;
        self
    }

    pub fn with_known_issue(mut self, issue: impl Into<String>) -> Self {
        self.known_issues.push(issue.into());
        self
    }

    pub fn with_modio_resource_id(mut self, id: u64) -> Self {
        self.modio_resource_id = Some(id);
        self
    }

    pub fn with_guid_ranges(mut self, declarations: Vec<GuidRangeDeclaration>) -> Self {
        self.guid_ranges = declarations;
        self
    }

    /// Build and validate the modern `modinfo.json` model for the cleaned mod
    /// name. `default_creator` is normally `ExportLayout::author`;
    /// `default_description` is the effective request/export description
    /// (empty = omit `Description`).
    pub fn build(
        &self,
        mod_name: &str,
        default_creator: &str,
        default_description: &str,
    ) -> Result<ModInfo, String> {
        let mod_id = match &self.mod_id {
            Some(id) => id.trim().to_owned(),
            None => format!("modtool_{mod_name}"),
        };
        let mut info = ModInfo::new(mod_id, self.version.trim(), self.category.trim(), mod_name);
        let description = if self.description.trim().is_empty() {
            default_description.trim()
        } else {
            self.description.trim()
        };
        if !description.is_empty() {
            info = info.with_description_english(description);
        }
        let creator = self
            .creator
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| default_creator.trim());
        if !creator.is_empty() {
            info = info.with_creator(creator);
        }
        if let Some(contact) = &self.creator_contact
            && !contact.trim().is_empty()
        {
            info = info.with_creator_contact(contact.trim());
        }
        if !self.mod_dependencies.is_empty() {
            info = info.with_mod_dependencies(self.mod_dependencies.iter().cloned());
        }
        if !self.load_after_ids.is_empty() {
            info = info.with_load_after_ids(self.load_after_ids.iter().cloned());
        }
        if !self.deprecate_ids.is_empty() {
            info = info.with_deprecate_ids(self.deprecate_ids.iter().cloned());
        }
        if !self.incompatible_ids.is_empty() {
            info = info.with_incompatible_ids(self.incompatible_ids.iter().cloned());
        }
        for dependency in &self.dlc_dependencies {
            info = info.with_dlc_dependency(dependency.dlc.trim(), dependency.dependant);
        }
        for issue in &self.known_issues {
            info = info.with_known_issue_english(issue.clone());
        }
        if let Some(id) = self.modio_resource_id {
            info = info.with_modio_resource_id(id);
        }
        if !self.guid_ranges.is_empty() {
            info = info.with_guid_ranges(self.guid_ranges.clone());
        }
        info.validate().map_err(|error| error.to_string())?;
        Ok(info)
    }
}

/// `AUTOINSTALL` / checkbox defaults (`$G_AUTOINSTALL = 1`,
/// `$G_AUTOINSTALLMODELS` recomputed at 53150–53158, `$G_BACKUPMODS = 0`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateModInstall {
    /// `$GGANNOPATH\mods`: install destination for `AUTOINSTALL`. `None`
    /// means the hook is not configured; checking Install then reports
    /// honestly that the mod was not installed.
    pub mods_dir: Option<PathBuf>,
    /// `$G_BACKUPMODS`: move an existing installed mod to `-<name>.NNNN`
    /// (`CollisionPolicy::Backup`) instead of replacing it.
    pub backup_existing: bool,
    /// `$G_AUTOINSTALL` (default `true` = 38377): initial Install state.
    pub auto_install: bool,
    /// Explicit `$G_AUTOINSTALLMODELS`; `None` uses the legacy rule
    /// `!model_is_original || vehicle_with_skins`.
    pub auto_install_models: Option<bool>,
    /// `$ODICTCFG` contains the model path (the model is an original game
    /// model, so its graphics folder is not copied by default → Model
    /// unchecked at 53150–53154).
    pub model_is_original: bool,
    /// Vehicle editor with skins (`$LSKINS` count > 0) forces Model checked
    /// (53155–53157).
    pub vehicle_with_skins: bool,
}

impl Default for CreateModInstall {
    fn default() -> Self {
        Self {
            mods_dir: None,
            backup_existing: false,
            auto_install: true,
            auto_install_models: None,
            model_is_original: false,
            vehicle_with_skins: false,
        }
    }
}

impl CreateModInstall {
    fn initial_model_checked(&self) -> bool {
        match self.auto_install_models {
            Some(value) => value || self.vehicle_with_skins,
            None => self.vehicle_with_skins || !self.model_is_original,
        }
    }
}

/// Complete input of one `CREATEMOD` dialog session.
///
/// `export` carries the caller's save XML, outputs, names, registry, icon,
/// model and extra resources; [`CreateModInfo`] supplies the modern
/// `modinfo.json` fields; `description` is the `modtool.desc` body.
#[derive(Debug, Clone)]
pub struct CreateModRequest {
    /// Caller export request (`$SAVENAME`, `$ONAME`, `$MODEL`, outputs, ...).
    pub export: ExportRequest,
    /// Modern Anno 1800 `modinfo.json` fields.
    pub info: CreateModInfo,
    /// `modtool.desc` body; `None` falls back to `export.description` when
    /// non-empty.
    pub description: Option<String>,
    /// `AUTOINSTALL` / checkbox defaults.
    pub install: CreateModInstall,
    /// Count shown in `GUIDs used (N total)` (`UBound($G_USEDGUIDS)`); `None`
    /// uses the preflight collector count.
    pub used_guids_total: Option<usize>,
}

impl CreateModRequest {
    /// Request with defaults: `info` category = tag type / editor tag type,
    /// version `1.0.0`, no description override, legacy install defaults.
    pub fn new(export: ExportRequest) -> Self {
        let category = export
            .tag_type
            .clone()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| editor_tag_type(export.editor).to_owned());
        Self {
            export,
            info: CreateModInfo::new(category),
            description: None,
            install: CreateModInstall::default(),
            used_guids_total: None,
        }
    }

    /// Effective description: explicit `description` when non-empty, else the
    /// non-empty `export.description`.
    pub fn effective_description(&self) -> Option<&str> {
        self.description
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .or_else(|| {
                let description = self.export.description.as_str();
                (!description.trim().is_empty()).then_some(description)
            })
    }
}

fn editor_supports_model_install(editor: LegacyEditor) -> bool {
    matches!(
        editor,
        LegacyEditor::Farm | LegacyEditor::Factory | LegacyEditor::Vehicle | LegacyEditor::Public
    )
}

fn numeric_at_least(raw: &str, minimum: u32) -> bool {
    raw.trim()
        .parse::<u64>()
        .is_ok_and(|value| value >= u64::from(minimum))
}

// ---------------------------------------------------------------------------
// Notices and results
// ---------------------------------------------------------------------------

/// Severity of a native notice produced by the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeLevel {
    Info,
    Warning,
    Error,
}

impl NoticeLevel {
    /// `MessageBoxW` icon flag for the level.
    pub const fn message_box_flags(self) -> u32 {
        match self {
            NoticeLevel::Info => MB_ICONINFORMATION,
            NoticeLevel::Warning => MB_ICONWARNING,
            NoticeLevel::Error => MB_ICONERROR,
        }
    }
}

/// One honest notice (validation error, unported help, scoped delete, ...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateModNotice {
    pub level: NoticeLevel,
    pub text: String,
}

/// Record of one `SHOWINFOMSG` overlay call attempted by the dialog
/// (test/evidence seam; the live window is exposed through
/// [`CreateModDialog::info_overlay`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoOverlayRecord {
    /// Translated `$TEXT` (`"Saving..."`, `"MOD installed."`,
    /// `"Error installing MOD!"`).
    pub text: String,
    /// `$CLOSE` in milliseconds (`0` = caller-managed / `$FORGET`).
    pub close_ms: u32,
    /// `$COLOR` (`COL_BLUE` / `COL_RED`).
    pub color: u32,
    /// `$FORGET` (closed by a later `HIDEINFOMSG`) vs auto-hide toast.
    pub forget: bool,
    /// Whether the native F17 window was created.
    pub shown: bool,
    /// HWND of the created F17 window (`None` when `shown` is false); tests
    /// can use this to verify the window is destroyed after hide/tick/drop.
    pub hwnd: Option<HWND>,
}

/// Successful result of one `CREATEMOD` save.
#[derive(Debug, Clone)]
pub struct CreateModResult {
    /// Final cleaned mod name without sorter prefix.
    pub mod_name: String,
    /// Final folder name (`SORTER()` + `mod_name`).
    pub folder_name: String,
    /// Final mod folder under `new_mods`.
    pub mod_dir: PathBuf,
    /// All mod-relative files in the published folder (sorted, `/`).
    pub files: Vec<String>,
    /// `modtool.tag` content type (`Product`, `Factory`, ...).
    pub tag_type: String,
    /// Icon base name (`CLEANSTRING($ONAME)` without region suffix).
    pub icon_name: String,
    /// Icon was copied into the mod folder.
    pub icon_copied: bool,
    /// Icon was mirrored into the app `modgraphics` preview cache.
    pub icon_mirrored: bool,
    /// The validated modern `modinfo.json` model.
    pub modinfo: ModInfo,
    /// `<Text>` entries per language file (`SAVELANGUAGES`).
    pub texts_entries: usize,
    /// Number of `texts_<lang>.xml` files written (always 11).
    pub texts_files: usize,
    /// `$GINSTALLFLAG` committed by Save: 0 = no install, 1 = install,
    /// 2 = install + model graphics folder.
    pub install_flag: u8,
    /// `$G_AUTOINSTALLMODELS` after Save.
    pub auto_install_models: bool,
    /// `AUTOINSTALL` outcome when an install target was configured and
    /// Install was checked.
    pub installed: Option<InstallOutcome>,
    /// Install failure / not-configured message (mod folder still created).
    pub install_error: Option<String>,
    /// An existing mod folder was replaced.
    pub replaced_existing: bool,
    /// First `Standard/GUID` of the replaced mod folder whose `EditorFiles`
    /// `_MOD].xml` wrappers were cleaned (`MODGETGUID`/`MODDELETE`,
    /// 61283–61286; `None` when no previous folder existed or its
    /// `assets.xml` had no readable GUID).
    pub overwritten_guid: Option<String>,
    /// Number of `EditorFiles` `_MOD].xml` wrapper files removed for
    /// [`Self::overwritten_guid`] (`MODDELETE`, 44687–44723).
    pub removed_wrappers: usize,
    /// Folders that could not be removed after publishing (normally empty).
    pub leftover_paths: Vec<PathBuf>,
    /// GUIDs allocated by the output builders (chain/trigger/reset).
    pub allocated_guids: Vec<String>,
    /// Other `new_mods` folders that contain a used GUID (final scan).
    pub duplicate_guids: Vec<String>,
    /// `FIXMODEL` copy report (never present for Product/Item, 53277).
    pub model: Option<ModelCopyReport>,
    /// Non-fatal notes (compat lint, fallback language files, replaced-folder
    /// cache gap, ...).
    pub notes: Vec<String>,
    /// Non-fatal warnings (duplicate GUIDs, icon/model/install, ...).
    pub warnings: Vec<String>,
}

impl CreateModResult {
    /// All `texts_<lang>.xml` paths in `files` (normally 11).
    pub fn language_files(&self) -> Vec<String> {
        self.files
            .iter()
            .filter(|file| file.starts_with("data/config/gui/texts_"))
            .cloned()
            .collect()
    }

    /// `--dump-report`-style key/value report of the export, including the
    /// honest `not_ported:` lines.
    pub fn report(&self) -> String {
        let mut out = String::new();
        out.push_str("createmod_ok: true\n");
        out.push_str(&format!("createmod_mod_name: {}\n", self.mod_name));
        out.push_str(&format!("createmod_folder_name: {}\n", self.folder_name));
        out.push_str(&format!("createmod_folder: {}\n", self.mod_dir.display()));
        out.push_str(&format!("createmod_tag_type: {}\n", self.tag_type));
        out.push_str(&format!("createmod_icon_name: {}\n", self.icon_name));
        out.push_str(&format!("createmod_icon_copied: {}\n", self.icon_copied));
        out.push_str(&format!(
            "createmod_icon_mirrored: {}\n",
            self.icon_mirrored
        ));
        out.push_str(&format!("createmod_files: {:?}\n", self.files));
        out.push_str(&format!(
            "createmod_language_files: {:?}\n",
            self.language_files()
        ));
        out.push_str(&format!("createmod_texts_files: {}\n", self.texts_files));
        out.push_str(&format!(
            "createmod_texts_entries: {}\n",
            self.texts_entries
        ));
        out.push_str("createmod_modinfo_json: modinfo.json\n");
        out.push_str(&format!("createmod_mod_id: {}\n", self.modinfo.mod_id));
        out.push_str(&format!(
            "createmod_modinfo_version: {}\n",
            self.modinfo.version
        ));
        out.push_str(&format!("createmod_install_flag: {}\n", self.install_flag));
        out.push_str(&format!(
            "createmod_auto_install_models: {}\n",
            self.auto_install_models
        ));
        out.push_str(&format!(
            "createmod_installed: {}\n",
            self.installed.is_some()
        ));
        out.push_str(&format!(
            "createmod_install_dir: {}\n",
            self.installed
                .as_ref()
                .map(|outcome| outcome.target.display().to_string())
                .unwrap_or_else(|| "none".to_owned())
        ));
        if let Some(outcome) = &self.installed {
            out.push_str(&format!("createmod_install_action: {:?}\n", outcome.action));
            out.push_str(&format!(
                "createmod_install_files: {}\n",
                outcome.files.len()
            ));
            if let Some(backup) = &outcome.backup_path {
                out.push_str(&format!("createmod_install_backup: {}\n", backup.display()));
            }
        }
        out.push_str(&format!(
            "createmod_install_error: {}\n",
            self.install_error.as_deref().unwrap_or("none")
        ));
        out.push_str(&format!(
            "createmod_replaced_existing: {}\n",
            self.replaced_existing
        ));
        out.push_str(&format!(
            "createmod_overwritten_guid: {}\n",
            self.overwritten_guid.as_deref().unwrap_or("none")
        ));
        out.push_str(&format!(
            "createmod_removed_wrappers: {}\n",
            self.removed_wrappers
        ));
        out.push_str(&format!(
            "createmod_leftover_paths: {:?}\n",
            self.leftover_paths
        ));
        out.push_str(&format!(
            "createmod_duplicate_guids: {:?}\n",
            self.duplicate_guids
        ));
        out.push_str(&format!(
            "createmod_allocated_guids: {:?}\n",
            self.allocated_guids
        ));
        out.push_str(&format!("createmod_notes: {:?}\n", self.notes));
        out.push_str(&format!("createmod_warnings: {:?}\n", self.warnings));
        if let Some(model) = &self.model {
            out.push_str(&format!(
                "createmod_model_cfg: {}\n",
                model
                    .cfg_destination
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "none".to_owned())
            ));
            out.push_str(&format!(
                "createmod_model_copied_cfg: {}\n",
                model.copied_cfg
            ));
            out.push_str(&format!(
                "createmod_model_copied_ifo: {}\n",
                model.copied_ifo
            ));
            out.push_str(&format!(
                "createmod_model_copied_graphics_folder: {}\n",
                model.copied_graphics_folder
            ));
            out.push_str(&format!(
                "createmod_model_graphics_files: {}\n",
                model.graphics_files_copied
            ));
            out.push_str(&format!(
                "createmod_model_build_blocker_added: {}\n",
                model.build_blocker_added
            ));
        } else {
            out.push_str("createmod_model: none\n");
        }
        out.push_str("createmod_legacy_modinfo_json: superseded by validated modinfo.json (same Windows file name)\n");
        for step in UNPORTED_STEPS {
            out.push_str(&format!("not_ported: {step}\n"));
        }
        out
    }

    /// Human-readable success text shown by [`open_create_mod`].
    pub fn summary(&self) -> String {
        let mut message = format!(
            "MOD exported:\n{}\n\nFiles: {} ({} language files)\n",
            self.mod_dir.display(),
            self.files.len(),
            self.language_files().len()
        );
        if let Some(outcome) = &self.installed {
            message.push_str(&format!("Installed to: {}\n", outcome.target.display()));
        }
        if let Some(error) = &self.install_error {
            message.push_str(&format!("Install: {error}\n"));
        }
        if !self.notes.is_empty() {
            message.push_str("\nNotes:\n");
            for note in &self.notes {
                message.push_str(&format!("- {note}\n"));
            }
        }
        if !self.warnings.is_empty() {
            message.push_str("\nWarnings:\n");
            for warning in &self.warnings {
                message.push_str(&format!("- {warning}\n"));
            }
        }
        message.push_str(
            "\nNot invoked by CREATEMOD: external WatchDog cache tool, 7-Zip packager, installer.\n",
        );
        message
    }
}

// ---------------------------------------------------------------------------
// F14 form construction
// ---------------------------------------------------------------------------

struct F14Bindings {
    width: i32,
    has_duplicates: bool,
    object_name: &'static str,
    mod_name: &'static str,
    guids_text: &'static str,
    guids_label_en: &'static str,
    guids_label_de: &'static str,
    install_checked: bool,
    model_checked: bool,
    model_enabled: bool,
    save_enabled: bool,
}

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// Build the F14 control table from the generated `F14` specification with
/// the resolved `$GUIW` coordinates, the dynamic texts and the initial
/// checkbox/Save states.
fn build_f14_specs(bindings: &F14Bindings) -> Vec<ControlSpec> {
    let spec = extra_form(FORM_ID).expect("F14 is registered in form_data_extra");
    let mut controls = Vec::with_capacity(spec.controls.len());
    for base in spec.controls {
        let mut control = *base;
        match control.instance {
            // CREATEWINDOW($GUIW, $GUIH, 1) 53104, 67710–67720.
            "F14-I0001" => control.rect.w = bindings.width - 50,
            "F14-I0003" => control.rect.x = bindings.width - 4,
            "F14-I0004" => control.rect.w = bindings.width,
            "F14-I0006" | "F14-I0008" => control.rect.x = bindings.width - 16,
            "F14-I0009" => control.rect.x = bindings.width - 50,
            "F14-I0010" => control.rect.w = bindings.width - 108,
            // Warning labels, ListView and Delete button exist only inside
            // `If $DBLARR[0] > 0 Then` (53116–53132).
            "F14-I0011" | "F14-I0012" | "F14-I0013" | "F14-I0014" => {
                if !bindings.has_duplicates {
                    continue;
                }
            }
            "F14-I0017" => {
                control.text_en = bindings.object_name;
                control.text_de = bindings.object_name;
            }
            "F14-I0019" => {
                control.text_en = bindings.mod_name;
                control.text_de = bindings.mod_name;
            }
            "F14-I0020" => {
                control.text_en = bindings.guids_label_en;
                control.text_de = bindings.guids_label_de;
            }
            "F14-I0021" => {
                control.text_en = bindings.guids_text;
                control.text_de = bindings.guids_text;
            }
            "F14-I0023" => control.checked = bindings.install_checked,
            "F14-I0024" => {
                control.checked = bindings.model_checked;
                control.enabled = bindings.model_enabled;
            }
            "F14-I0025" => control.enabled = bindings.save_enabled,
            _ => {}
        }
        controls.push(control);
    }
    controls
}

/// Canonicalize the deepest existing ancestor of `path` and append the
/// remaining components (the target folder may not exist yet).
fn canonical_with_missing(path: &Path) -> Option<PathBuf> {
    let mut current = path;
    let mut suffix: Vec<&std::ffi::OsStr> = Vec::new();
    loop {
        if let Ok(canonical) = fs::canonicalize(current) {
            let mut out = canonical;
            for part in suffix.iter().rev() {
                out.push(part);
            }
            return Some(out);
        }
        let name = current.file_name()?;
        suffix.push(name);
        current = current.parent()?;
    }
}

/// A live (non-null) window handle, used as the F17 overlay owner.
fn live_window(hwnd: HWND) -> Option<HWND> {
    (!hwnd.is_null() && unsafe { IsWindow(hwnd) } != 0).then_some(hwnd)
}

fn path_is_inside(path: &Path, base: &Path) -> bool {
    if let (Some(path), Some(base)) = (canonical_with_missing(path), canonical_with_missing(base))
        && path.starts_with(&base)
    {
        return true;
    }
    path.starts_with(base)
}

/// Ensure the dialog never writes into `<workspace>/ModTool_5.5`.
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

fn current_state_valid(request: &CreateModRequest, raw_name: &str) -> bool {
    let Ok(cleaned) = validate_mod_name_input(raw_name, request.export.layout.sorter()) else {
        return false;
    };
    request
        .info
        .build(
            &cleaned,
            &request.export.layout.author,
            request.effective_description().unwrap_or(""),
        )
        .is_ok()
}

// ---------------------------------------------------------------------------
// Dialog core
// ---------------------------------------------------------------------------

/// Overwrite confirmation callback (`$MODNAME`, current language) -> yes/no.
type OverwriteConfirm = Box<dyn FnMut(&str, Lang) -> bool>;

/// Non-blocking core of the native `CREATEMOD` (`F14`) dialog.
///
/// `handle_event` implements the legacy loop plus the fixed Enter=Save rule,
/// F7 language switch and the OK/Save enable rules. Save runs the complete
/// packaging pipeline into the configured layout's `new_mods` directory.
pub struct CreateModDialog {
    /// The live native F14 form.
    pub form: NativeForm,
    /// Current UI language.
    pub lang: Lang,
    parent: HWND,
    resources: Resources,
    request: CreateModRequest,
    plan: ExportPlan,
    duplicate_mods: Vec<String>,
    removed_duplicates: Vec<String>,
    notices: Vec<CreateModNotice>,
    overwrite_confirm: Option<OverwriteConfirm>,
    /// The dialog finished (saved or cancelled).
    pub done: bool,
    /// The dialog was cancelled (Cancel/Esc/Close/overwrite declined).
    pub cancelled: bool,
    /// Result of a successful Save.
    pub result: Option<CreateModResult>,
    last_error: Option<String>,
    /// In-process `INFOBOX` help panel (`#savemod`), F49 `html_ui`.
    help_panel: Option<crate::html_ui::HtmlPanel>,
    /// Live native F17 `SHOWINFOMSG` overlay (`"Saving..."`, `"MOD
    /// installed."`, `"Error installing MOD!"`); non-blocking: tick/handle
    /// events or drop it.
    info_overlay: Option<InfoMsg>,
    /// History of `SHOWINFOMSG` calls attempted by this dialog (test seam).
    overlay_history: Vec<InfoOverlayRecord>,
}

impl CreateModDialog {
    /// Create the real F14 window for `request`.
    ///
    /// Runs the non-writing preflight (`plan_export`, default mod name and
    /// duplicate-GUID scan) and rejects layouts targeting the shipped tree.
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        request: &CreateModRequest,
    ) -> Result<Self, String> {
        ensure_writable_target(resources, &request.export.layout)?;
        let mut preflight = request.export.clone();
        preflight.mod_name = None;
        preflight.overwrite = OverwritePolicy::Fail;
        preflight.install = InstallOptions::default();
        let plan = plan_export(&preflight)
            .map_err(|error| format!("CREATEMOD preflight failed: {error}"))?;
        let duplicate_mods = plan.duplicate_guids.clone();
        let form = Self::create_form(parent, lang, resources, request, &plan, &duplicate_mods)?;
        let mut dialog = Self {
            form,
            lang,
            parent,
            resources: resources.clone(),
            request: request.clone(),
            plan,
            duplicate_mods,
            removed_duplicates: Vec::new(),
            notices: Vec::new(),
            overwrite_confirm: None,
            done: false,
            cancelled: false,
            result: None,
            last_error: None,
            help_panel: None,
            info_overlay: None,
            overlay_history: Vec::new(),
        };
        dialog.refresh_save_enabled();
        dialog.form.show();
        dialog.form.foreground();
        if let Some(hwnd) = dialog.form.hwnd_by_var("$IMODNAME_SAVE") {
            dialog.form.set_focus_var("$IMODNAME_SAVE");
            unsafe {
                SendMessageW(hwnd, EM_SETSEL, 0, -1);
            }
        }
        if let Some(error) = &dialog.last_error {
            dialog.push_notice(NoticeLevel::Error, error.clone());
        }
        Ok(dialog)
    }

    fn create_form(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        request: &CreateModRequest,
        plan: &ExportPlan,
        duplicate_mods: &[String],
    ) -> Result<NativeForm, String> {
        let width = if duplicate_mods.is_empty() {
            WINDOW_WIDTH
        } else {
            WINDOW_WIDTH + DOUBLE_GUID_EXTRA_WIDTH
        };
        let used_total = request
            .used_guids_total
            .unwrap_or(plan.collector_guids.len());
        let bindings = F14Bindings {
            width,
            has_duplicates: !duplicate_mods.is_empty(),
            object_name: leak(request.export.object_name.clone()),
            mod_name: leak(plan.default_mod_name.clone()),
            guids_text: leak(plan.collector_guids.join("\r\n")),
            guids_label_en: leak(format!(
                "{} ({} total)",
                translate(Lang::English, "GUIDs used"),
                used_total
            )),
            guids_label_de: leak(format!(
                "{} ({} total)",
                translate(Lang::German, "GUIDs used"),
                used_total
            )),
            install_checked: request.install.auto_install,
            model_checked: request.install.initial_model_checked(),
            model_enabled: request.install.auto_install
                && editor_supports_model_install(request.export.editor),
            save_enabled: current_state_valid(request, &plan.default_mod_name),
        };
        let specs: &'static [ControlSpec] =
            Box::leak(build_f14_specs(&bindings).into_boxed_slice());
        let window = WindowSpec {
            title: "",
            width,
            height: WINDOW_HEIGHT,
            style: 0x8000_0000,       // $WS_POPUP (53103)
            exstyle: 0x0008_0000,     // $WS_EX_LAYERED (53103)
            color_key: 0x00FF_00FF,   // 16711935 (53113)
            background: 0x00DA_CF_A7, // $C_BACKCOLOR (53111)
            function: FORM_FUNCTION,
            source_line: 53103,
        };
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            CreateOptions {
                position: None,
                owner: Some(parent),
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: Some(((1600 - width) / 2, (692 - WINDOW_HEIGHT) / 2)),
            },
        )?;
        // Bind runtime states (checkboxes are also in the specs; set them
        // explicitly so the native form is authoritative).
        form.set_checked("$CBSAVE_SAVEINSTALL", bindings.install_checked);
        form.set_checked("$CBSAVE_SAVEINSTALLMODELS", bindings.model_checked);
        form.set_enabled_var("$CBSAVE_SAVEINSTALLMODELS", bindings.model_enabled);
        form.set_enabled_var("$BTSAVE_SAVE", bindings.save_enabled);
        if !duplicate_mods.is_empty() {
            form.listview_enable_checkboxes("$G_DBLLIST");
            form.listview_set_column_width("$G_DBLLIST", 0, 188); // 53126
            for folder in duplicate_mods {
                let row = form.listview_count("$G_DBLLIST");
                form.listview_add_row("$G_DBLLIST", std::slice::from_ref(folder));
                // `GUICtrlSetBkColor($NEWITEM, $COL_SHADE)` (53129).
                form.listview_set_row_color("$G_DBLLIST", row, COL_SHADE);
                form.listview_set_checked("$G_DBLLIST", row, true); // 53130
            }
        }
        Ok(form)
    }

    /// Preflight plan computed at dialog open.
    pub fn plan(&self) -> &ExportPlan {
        &self.plan
    }

    /// Duplicate folders currently listed in `$G_DBLLIST`.
    pub fn duplicate_mods(&self) -> &[String] {
        &self.duplicate_mods
    }

    /// Folders deleted through `$BTDELETEDBL` in this session.
    pub fn removed_duplicates(&self) -> &[String] {
        &self.removed_duplicates
    }

    /// Current validation error of the mod name / `modinfo.json`, if any.
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Notices produced by the dialog (drain with [`Self::take_notices`]).
    pub fn notices(&self) -> &[CreateModNotice] {
        &self.notices
    }

    /// Remove and return all pending notices.
    pub fn take_notices(&mut self) -> Vec<CreateModNotice> {
        std::mem::take(&mut self.notices)
    }

    fn push_notice(&mut self, level: NoticeLevel, text: impl Into<String>) {
        self.notices.push(CreateModNotice {
            level,
            text: text.into(),
        });
    }

    /// Overwrite confirmation callback (`ASKOVERWRITE`, 61276–61289). Without
    /// a callback an existing folder is never overwritten (safe default: the
    /// dialog closes with no result, like answering "No").
    pub fn set_overwrite_confirm<F>(&mut self, confirm: F)
    where
        F: FnMut(&str, Lang) -> bool + 'static,
    {
        self.overwrite_confirm = Some(Box::new(confirm));
    }

    /// Validate the current `$IMODNAME_SAVE` text and build the modern
    /// `modinfo.json` model for it.
    pub fn validate_current(&self) -> Result<(String, ModInfo), String> {
        let raw = self.form.text("$IMODNAME_SAVE");
        let cleaned = validate_mod_name_input(&raw, self.request.export.layout.sorter())
            .map_err(|error| format!("{}: {error}", translate(self.lang, "Illegal name")))?;
        let info = self
            .request
            .info
            .build(
                &cleaned,
                &self.request.export.layout.author,
                self.request.effective_description().unwrap_or(""),
            )
            .map_err(|error| format!("modinfo.json: {error}"))?;
        Ok((cleaned, info))
    }

    /// Recompute the `$BTSAVE_SAVE` enabled state ("OK enable rules": valid
    /// cleaned name and valid `modinfo.json`). Returns whether Save is enabled.
    pub fn refresh_save_enabled(&mut self) -> bool {
        let result = self.validate_current();
        let valid = result.is_ok();
        self.last_error = result.err();
        self.form.set_enabled_var("$BTSAVE_SAVE", valid);
        valid
    }

    /// Model checkbox rule (53224–53228): enabled iff Install is checked and
    /// the editor is Farm/Factory/Vehicle/Public.
    fn refresh_model_enabled(&self) {
        let checked = self.form.is_checked("$CBSAVE_SAVEINSTALL");
        let enabled = checked && editor_supports_model_install(self.request.export.editor);
        self.form
            .set_enabled_var("$CBSAVE_SAVEINSTALLMODELS", enabled);
    }

    fn cancel(&mut self) {
        crate::html_ui::close_info_box(&mut self.help_panel);
        self.hide_info_overlay();
        self.cancelled = true;
        self.done = true;
        self.result = None;
    }

    /// Active native `INFOBOX` help panel (F49), when open.
    pub fn help_panel(&self) -> Option<&crate::html_ui::HtmlPanel> {
        self.help_panel.as_ref()
    }

    /// HWND of the active native F49 help panel, when open.
    pub fn help_panel_hwnd(&self) -> Option<HWND> {
        self.help_panel.as_ref().map(|panel| panel.hwnd())
    }

    /// Live native F17 `SHOWINFOMSG` overlay, when open.
    pub fn info_overlay(&self) -> Option<&InfoMsg> {
        self.info_overlay.as_ref()
    }

    /// Mutable access to the live overlay (e.g. [`InfoMsg::tick_at`] /
    /// [`InfoMsg::handle_event`] from a non-blocking message loop).
    pub fn info_overlay_mut(&mut self) -> Option<&mut InfoMsg> {
        self.info_overlay.as_mut()
    }

    /// Take ownership of the live overlay (dropping it destroys the window).
    pub fn take_info_overlay(&mut self) -> Option<InfoMsg> {
        self.info_overlay.take()
    }

    /// `HIDEINFOMSG` (55398–55404): close and destroy the current overlay.
    pub fn hide_info_overlay(&mut self) {
        if let Some(mut overlay) = self.info_overlay.take() {
            overlay.close();
        }
    }

    /// `SHOWINFOMSG` calls attempted by this dialog, in order (test/evidence
    /// seam; includes the `"Saving..."` toast that is replaced/hidden before
    /// a save finishes).
    pub fn overlay_history(&self) -> &[InfoOverlayRecord] {
        &self.overlay_history
    }

    /// `SHOWINFOMSG($HEADER = "", $TEXT, $CLOSE, $COLOR, $FORGET)` (55416–55522)
    /// through [`crate::infomsg_ui::show_info_msg`]: replaces the previous
    /// overlay (`55417`), translates `text_key` for the current language and
    /// stores the live F17 window.
    fn show_info_overlay(&mut self, text_key: &str, close_ms: u32, color: u32, forget: bool) {
        self.hide_info_overlay();
        let text = translate(self.lang, text_key);
        let parent = live_window(self.parent).or_else(|| live_window(self.form.hwnd));
        let options = InfoMsgOptions {
            text: text.clone(),
            close_ms,
            color,
            forget,
            parent,
            ..InfoMsgOptions::default()
        };
        let result = crate::infomsg_ui::show_info_msg(&options, &self.resources);
        let mut record = InfoOverlayRecord {
            text,
            close_ms,
            color,
            forget,
            shown: false,
            hwnd: None,
        };
        match result {
            Ok(overlay) => {
                record.shown = overlay.is_some();
                record.hwnd = overlay.as_ref().map(InfoMsg::hwnd);
                self.info_overlay = overlay;
            }
            Err(error) => {
                self.push_notice(
                    NoticeLevel::Warning,
                    format!("SHOWINFOMSG {text_key:?} overlay failed: {error}"),
                );
            }
        }
        self.overlay_history.push(record);
    }

    fn handle_key(&mut self, vk: u32) -> bool {
        match vk {
            VK_ESCAPE => {
                self.cancel();
                true
            }
            // Fixed legacy defect (53212–53213): Enter saves, Esc cancels.
            VK_RETURN => self.try_save(),
            VK_F7 => {
                let next = match self.lang {
                    Lang::English => Lang::German,
                    Lang::German => Lang::English,
                };
                if let Err(error) = self.set_language(next) {
                    self.push_notice(NoticeLevel::Error, error);
                }
                false
            }
            _ => false,
        }
    }

    fn handle_command(&mut self, id: u32, code: u16) -> bool {
        let Some(var) = self.form.var_by_control_id(id) else {
            return false;
        };
        match var {
            "$BTSAVE_SAVE" if code == BN_CLICKED => self.try_save(),
            "$BTCANCEL_SAVE" if code == BN_CLICKED => {
                self.cancel();
                true
            }
            "$BTHELPSAVE" if code == BN_CLICKED => {
                self.open_help();
                false
            }
            "$BTDELETEDBL" if code == BN_CLICKED => {
                self.delete_checked_duplicates();
                false
            }
            "$CBSAVE_SAVEINSTALL" if code == BN_CLICKED => {
                self.refresh_model_enabled();
                false
            }
            "$IMODNAME_SAVE" if code == EN_CHANGE || code == BN_CLICKED => {
                self.refresh_save_enabled();
                false
            }
            _ => false,
        }
    }

    /// Feed one native event to the dialog. Returns `true` when the dialog is
    /// finished (`done`; inspect `result` and `cancelled`).
    ///
    /// Events belonging to the native F49 help panel (`#savemod`) are routed
    /// through [`crate::html_ui::dispatch_info_box`] first, so Home / Content /
    /// Back / Forward / topics / Hide/Close (`$IDBUTTON_EXIT`, window close),
    /// Website and Esc-while-visible work; an open F17 `SHOWINFOMSG` overlay
    /// receives its own close/OK/Esc/right-click events next.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if crate::html_ui::dispatch_info_box(&mut self.help_panel, event) {
            return false;
        }
        if let Some(overlay) = self.info_overlay.as_mut() {
            let closed = overlay.handle_event(event);
            if closed {
                self.info_overlay = None;
            }
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } | UiEvent::Destroyed { window } if window == hwnd => {
                if !self.done {
                    self.cancel();
                }
                true
            }
            UiEvent::Key { vk, .. } => self.handle_key(vk),
            UiEvent::Command { window, id, code } if window == hwnd => {
                self.handle_command(id, code)
            }
            UiEvent::Notify { window, id, code } if window == hwnd => {
                // $G_DBLLIST item changes do not change any state in F14;
                // `$BTDELETEDBL` stays enabled like the source.
                let _ = (id, code);
                false
            }
            _ => false,
        }
    }

    /// Save handler (`$BTSAVE_SAVE`, 53229–53244 + 53247–53282).
    fn try_save(&mut self) -> bool {
        let (cleaned, info) = match self.validate_current() {
            Ok(values) => values,
            Err(error) => {
                self.last_error = Some(error.clone());
                self.refresh_save_enabled();
                self.push_notice(NoticeLevel::Error, error);
                return false;
            }
        };
        let install_checked = self.form.is_checked("$CBSAVE_SAVEINSTALL");
        let model_checked = self.form.is_checked("$CBSAVE_SAVEINSTALLMODELS");
        let install_flag = if install_checked {
            if model_checked { 2 } else { 1 }
        } else {
            0
        };
        let mut export = self.request.export.clone();
        export.mod_name = Some(cleaned.clone());
        if matches!(export.editor, LegacyEditor::Product | LegacyEditor::Item) {
            // 53277: FIXMODEL is skipped for Product and Item.
            export.model = None;
        } else if let Some(model) = export.model.as_mut() {
            // $GINSTALLFLAG = 2 copies the model graphics folder (53300).
            model.copy_graphics_folder = install_flag == 2;
        }
        let install_target = if install_checked {
            self.request.install.mods_dir.clone()
        } else {
            None
        };
        export.install = InstallOptions {
            target: install_target,
            backup_existing: self.request.install.backup_existing,
            dry_run: false,
        };
        export.overwrite = OverwritePolicy::Fail;
        let plan = match plan_export(&export) {
            Ok(plan) => plan,
            Err(error) => {
                let message = format!("Export MOD failed: {error}");
                self.last_error = Some(message.clone());
                self.refresh_save_enabled();
                self.push_notice(NoticeLevel::Error, message);
                return false;
            }
        };
        let overwrite = if plan.exists {
            let accepted = match self.overwrite_confirm.as_mut() {
                Some(confirm) => confirm(&plan.folder_name, self.lang),
                None => false,
            };
            if !accepted {
                // ASKOVERWRITE "No": CREATEMOD returns "" (53254–53257).
                self.cancel();
                return true;
            }
            true
        } else {
            false
        };
        export.overwrite = if overwrite {
            OverwritePolicy::Replace
        } else {
            OverwritePolicy::Fail
        };
        // 53258–53260: "Saving..." (headerless, COL_BLUE, $FORGET = 1) stays up
        // while the mod is written and through AUTOINSTALL; the result overlay
        // replaces it (54400/54404) or HIDEINFOMSG closes it (no install).
        self.show_info_overlay("Saving...", 0, COL_BLUE, true);
        match perform_export(
            &self.request,
            &export,
            info,
            &cleaned,
            install_checked,
            model_checked,
            install_flag,
        ) {
            Ok(result) => {
                crate::html_ui::close_info_box(&mut self.help_panel);
                if install_checked {
                    if result.install_error.is_none() && result.installed.is_some() {
                        // AUTOINSTALL 54398–54401.
                        self.show_info_overlay("MOD installed.", 1000, COL_BLUE, false);
                    } else {
                        // AUTOINSTALL 54402–54404.
                        self.show_info_overlay("Error installing MOD!", 1600, COL_RED, false);
                    }
                } else {
                    // GINSTALLFLAG = 0: AUTOINSTALL does nothing, caller calls
                    // HIDEINFOMSG (53727 / 54361 / ...).
                    self.hide_info_overlay();
                }
                self.result = Some(result);
                self.cancelled = false;
                self.done = true;
                self.last_error = None;
                true
            }
            Err(error) => {
                // CREATEMOD returns "" and the caller hides the overlay
                // (53702 / 54338 / ...); the port keeps the dialog open.
                self.hide_info_overlay();
                let message = format!("Export MOD failed: {error}");
                self.last_error = Some(message.clone());
                self.refresh_save_enabled();
                self.push_notice(NoticeLevel::Error, message);
                false
            }
        }
    }

    /// `$BTHELPSAVE` (53216–53217): `INFOBOX("#savemod")` opens the bundled
    /// HTML help in the in-process native F49 `HtmlPanel`; missing help
    /// produces an honest notice (no external browser is launched).
    fn open_help(&mut self) {
        if let Err(error) = crate::html_ui::show_info_box(
            &mut self.help_panel,
            &self.resources,
            self.lang,
            "#savemod",
            self.form.hwnd,
        ) {
            self.push_notice(
                NoticeLevel::Info,
                format!(
                    "Help viewer (INFOBOX #savemod) is not available: {error}; no external help opened."
                ),
            );
        }
    }

    /// `$BTDELETEDBL` (53187–53208). Only folders directly below the
    /// configured `new_mods` root are removed; the installed copy in the game
    /// `mods` directory is left untouched and named in the notice.
    fn delete_checked_duplicates(&mut self) {
        let Some(list_hwnd) = self.form.hwnd_by_var("$G_DBLLIST") else {
            return;
        };
        let count = self.form.listview_count("$G_DBLLIST");
        let mut checked: Vec<(usize, String)> = Vec::new();
        for row in 0..count {
            if self.form.listview_is_checked("$G_DBLLIST", row) {
                let name = self.form.listview_cell("$G_DBLLIST", row, 0);
                if !name.is_empty() {
                    checked.push((row, name));
                }
            }
        }
        if checked.is_empty() {
            return;
        }
        for (row, _) in checked.iter().rev() {
            unsafe {
                SendMessageW(list_hwnd, LVM_DELETEITEM, *row, 0);
            }
        }
        let target_root = self.request.export.layout.new_mods_dir.clone();
        let editor_files = self.request.export.layout.editor_files();
        let mut deleted_folders = Vec::new();
        let mut wrappers_removed = 0usize;
        for (_, name) in &checked {
            let Ok(safe_name) = sanitize_mod_folder_name(name) else {
                self.push_notice(
                    NoticeLevel::Warning,
                    format!("Skipped unsafe affected mod name {name:?}"),
                );
                continue;
            };
            let folder = target_root.join(&safe_name);
            let assets = folder.join(ASSETS_XML_RELATIVE_PATH);
            if let Ok(text) = fs::read_to_string(&assets)
                && let Ok(document) = ModOpsDocument::parse(&text)
            {
                for guid in document.standard_guids() {
                    if guid.is_mod_guid() {
                        wrappers_removed +=
                            remove_mod_wrappers(&editor_files, &guid.value().to_string());
                    }
                }
            }
            if folder.exists() {
                let removed = if folder.is_dir() {
                    fs::remove_dir_all(&folder)
                } else {
                    fs::remove_file(&folder)
                };
                match removed {
                    Ok(()) => deleted_folders.push(safe_name.clone()),
                    Err(error) => self.push_notice(
                        NoticeLevel::Error,
                        format!(
                            "Could not delete affected mod folder {}: {error}",
                            folder.display()
                        ),
                    ),
                }
            }
            self.duplicate_mods.retain(|existing| existing != name);
            self.removed_duplicates.push(safe_name);
        }
        // Raw LVM_DELETEITEM bypasses `listview_delete_selected`'s re-index;
        // rebuild the duplicate row colours so remaining rows stay shaded and
        // stale/out-of-range colour entries are dropped.
        paint_duplicate_list_rows(&self.form);
        self.push_notice(
            NoticeLevel::Info,
            format!(
                "Deleted affected mod folder(s) from new_mods: {}; removed {wrappers_removed} EditorFiles _MOD wrapper(s). Installed copies under the game mods directory were left untouched (legacy deleted them without confirmation).",
                if deleted_folders.is_empty() {
                    "(none)".to_owned()
                } else {
                    deleted_folders.join(", ")
                }
            ),
        );
    }

    /// Rebuild the F14 form in `lang`, preserving the edited mod name,
    /// checkbox states, duplicate list rows with their check states and
    /// pending validation state.
    pub fn set_language(&mut self, lang: Lang) -> Result<(), String> {
        if lang == self.lang {
            return Ok(());
        }
        let mod_name = self.form.text("$IMODNAME_SAVE");
        let install_checked = self.form.is_checked("$CBSAVE_SAVEINSTALL");
        let model_checked = self.form.is_checked("$CBSAVE_SAVEINSTALLMODELS");
        let checked_rows: Vec<bool> = if self.duplicate_mods.is_empty() {
            Vec::new()
        } else {
            (0..self.duplicate_mods.len())
                .map(|row| self.form.listview_is_checked("$G_DBLLIST", row))
                .collect()
        };
        let new_form = Self::create_form(
            self.parent,
            lang,
            &self.resources,
            &self.request,
            &self.plan,
            &self.duplicate_mods,
        )
        .map_err(|error| format!("Language switch failed: {error}"))?;
        new_form.set_text("$IMODNAME_SAVE", &mod_name);
        new_form.set_checked("$CBSAVE_SAVEINSTALL", install_checked);
        new_form.set_checked("$CBSAVE_SAVEINSTALLMODELS", model_checked);
        if !self.duplicate_mods.is_empty() {
            for (row, checked) in checked_rows.iter().enumerate() {
                if row < self.duplicate_mods.len() {
                    new_form.listview_set_checked("$G_DBLLIST", row, *checked);
                }
            }
            paint_duplicate_list_rows(&new_form);
        }
        crate::html_ui::close_info_box(&mut self.help_panel);
        self.hide_info_overlay();
        let old = std::mem::replace(&mut self.form, new_form);
        self.lang = lang;
        drop(old);
        self.refresh_model_enabled();
        self.refresh_save_enabled();
        self.form.show();
        self.form.foreground();
        Ok(())
    }

    /// Toggle the UI language (F7).
    pub fn switch_language(&mut self) -> Result<(), String> {
        let next = match self.lang {
            Lang::English => Lang::German,
            Lang::German => Lang::English,
        };
        self.set_language(next)
    }

    // ---- test / evidence helpers -------------------------------------

    /// Test helper: write `text` into `$IMODNAME_SAVE` and run the same
    /// `EN_CHANGE` commit path as a real edit.
    pub fn test_edit_mod_name(&mut self, text: &str) {
        self.form.set_text("$IMODNAME_SAVE", text);
        if let Some(id) = self.form.control_id_for_var("$IMODNAME_SAVE") {
            let hwnd = self.form.hwnd as isize;
            self.handle_event(UiEvent::Command {
                window: hwnd,
                id,
                code: EN_CHANGE,
            });
        }
    }

    /// Test helper: run the `BN_CLICKED` handler of `var` without changing a
    /// checkbox state (click checkboxes with [`Self::test_toggle`]).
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

    /// Test helper: flip a checkbox/radio and run its `BN_CLICKED` handler.
    pub fn test_toggle(&mut self, var: &str) -> bool {
        let checked = !self.form.is_checked(var);
        self.form.set_checked(var, checked);
        self.test_click(var)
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

    /// Test helper: invoke `$BTDELETEDBL` without a click.
    pub fn test_delete_selected(&mut self) {
        self.delete_checked_duplicates();
    }
}

// ---------------------------------------------------------------------------
// Packaging pipeline
// ---------------------------------------------------------------------------

struct StageRoot {
    path: PathBuf,
}

impl StageRoot {
    fn create(parent: &Path) -> Result<Self, String> {
        for _ in 0..64 {
            let counter = STAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!(".createmod-stage-{}-{counter}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(format!(
                        "cannot create staging folder {}: {error}",
                        path.display()
                    ));
                }
            }
        }
        Err("cannot create a unique CREATEMOD staging folder".to_owned())
    }
}

impl Drop for StageRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn remove_any(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

fn walk_files(dir: &Path, base: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            walk_files(&path, base, out);
        } else if file_type.is_file() {
            let relative = path
                .strip_prefix(base)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push(relative);
        }
    }
}

fn list_mod_files(mod_dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    walk_files(mod_dir, mod_dir, &mut files);
    files.sort();
    files
}

/// Remove `EditorFiles/**/<guid> *..._MOD].xml` wrappers (`MODDELETE`,
/// 44687+, and `FILENAMEFROMID`, 48385+). Returns the number of files removed.
fn remove_mod_wrappers(editor_files: &Path, guid: &str) -> usize {
    let prefix = format!("{guid} ");
    let mut candidates = Vec::new();
    collect_wrappers(editor_files, &prefix, &mut candidates);
    let mut removed = 0usize;
    for path in candidates {
        if fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

fn collect_wrappers(dir: &Path, prefix: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            collect_wrappers(&path, prefix, out);
        } else if file_type.is_file() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(prefix) && name.contains("_MOD].xml") {
                out.push(path);
            }
        }
    }
}

fn copy_extra_resource(
    mod_dir: &Path,
    resource: &ExtraResource,
    written: &mut Vec<String>,
) -> Result<(), String> {
    match resource {
        ExtraResource::File {
            source,
            relative_path,
        } => {
            let safe = SafeRelativePath::parse(relative_path).map_err(|error| {
                format!("unsafe extra resource path {relative_path:?}: {error}")
            })?;
            if !source.is_file() {
                return Err(format!("missing extra resource file: {}", source.display()));
            }
            let destination = mod_dir.join(safe.as_path());
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
            }
            fs::copy(source, &destination).map_err(|error| {
                format!(
                    "cannot copy extra resource {} to {}: {error}",
                    source.display(),
                    destination.display()
                )
            })?;
            written.push(relative_path.replace('\\', "/"));
        }
        ExtraResource::Directory {
            source,
            relative_path,
        } => {
            if relative_path.trim().is_empty() {
                return Err("extra resource directory needs a non-empty relative path".to_owned());
            }
            let safe = SafeRelativePath::parse(relative_path).map_err(|error| {
                format!("unsafe extra resource path {relative_path:?}: {error}")
            })?;
            if !source.is_dir() {
                return Err(format!(
                    "missing extra resource directory: {}",
                    source.display()
                ));
            }
            let base = relative_path
                .trim()
                .trim_end_matches(['/', '\\'])
                .replace('\\', "/");
            let destination = mod_dir.join(safe.as_path());
            copy_directory_contents(source, &destination, &base, written)?;
        }
    }
    Ok(())
}

fn copy_directory_contents(
    source: &Path,
    destination: &Path,
    relative_base: &str,
    written: &mut Vec<String>,
) -> Result<(), String> {
    fs::create_dir_all(destination)
        .map_err(|error| format!("cannot create {}: {error}", destination.display()))?;
    let entries = fs::read_dir(source)
        .map_err(|error| format!("cannot list {}: {error}", source.display()))?;
    for entry in entries {
        let entry = entry
            .map_err(|error| format!("cannot read an entry of {}: {error}", source.display()))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let target = destination.join(&name);
        let relative = format!("{relative_base}/{name}");
        let file_type = entry
            .file_type()
            .map_err(|error| format!("cannot stat {}: {error}", path.display()))?;
        if file_type.is_dir() {
            copy_directory_contents(&path, &target, &relative, written)?;
        } else if file_type.is_file() {
            fs::copy(&path, &target).map_err(|error| {
                format!(
                    "cannot copy extra resource {} to {}: {error}",
                    path.display(),
                    target.display()
                )
            })?;
            written.push(relative);
        }
    }
    Ok(())
}

/// Resolve the SAVELANGUAGES inputs of `export` (same defaults as
/// `export::build_mod`) and return the mod-range `<Text>` entries.
fn resolve_language_request(
    export: &ExportRequest,
    chain_guid: Option<&str>,
) -> Result<(modtool_features::export::LanguagesRequest, Vec<TextEntry>), String> {
    let mut languages = export.languages.clone().unwrap_or_default();
    if languages.object_name.is_empty() {
        languages.object_name = export.object_name.clone();
    }
    if languages.desc.is_empty() {
        languages.desc = export.description.clone();
    }
    if languages.guid.is_empty() {
        languages.guid = export.object_guid.clone();
    }
    if languages.desc_guid.is_empty() {
        languages.desc_guid = export.description_guid.clone();
    }
    if languages.chain_guid.is_empty()
        && let Some(chain) = chain_guid
    {
        languages.chain_guid = chain.to_owned();
    }
    if languages.output_guid.is_empty() {
        languages.output_guid = export.object_guid.clone();
    }
    let dictionary = languages.dictionary.clone();
    let mut raw_entries: Vec<(String, String)> = Vec::new();
    if numeric_at_least(&languages.chain_guid, BASE_GUID_LOWEST) {
        raw_entries.push((
            languages.chain_guid.clone(),
            dictionary.text_for_id(&languages.output_guid),
        ));
    }
    if numeric_at_least(&languages.guid, BASE_GUID_LOWEST) {
        raw_entries.push((languages.guid.clone(), languages.object_name.clone()));
    }
    if !languages.desc.is_empty() && numeric_at_least(&languages.desc_guid, BASE_GUID_LOWEST) {
        raw_entries.push((languages.desc_guid.clone(), languages.desc.clone()));
    }
    for (guid, text) in &languages.extra_entries {
        raw_entries.push((guid.clone(), text.clone()));
    }
    if !languages.skin_guids.is_empty() {
        let skin_entries =
            vehicle_skin_language_entries(&export.layout, &languages.skin_guids, &dictionary)
                .map_err(|error| format!("vehicle skin language entries: {error}"))?;
        raw_entries.extend(skin_entries);
    }
    let entries = raw_entries
        .into_iter()
        .filter(|(guid, text)| !text.is_empty() && numeric_at_least(guid, BASE_GUID_LOWEST))
        .map(|(guid, text)| TextEntry::new(guid, text))
        .collect();
    Ok((languages, entries))
}

#[allow(clippy::too_many_arguments)]
fn perform_export(
    request: &CreateModRequest,
    export: &ExportRequest,
    info: ModInfo,
    cleaned: &str,
    install_checked: bool,
    model_checked: bool,
    install_flag: u8,
) -> Result<CreateModResult, String> {
    let names = derive_export_names(
        &export.layout,
        export.editor,
        &export.object_name,
        Some(cleaned),
        &export.region,
    )
    .map_err(|error| error.to_string())?;
    sanitize_mod_folder_name(&names.folder_name)?;
    let target_root = export.layout.new_mods_dir.clone();
    let final_dir = target_root.join(&names.folder_name);
    let mut notes: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut overwritten_guid: Option<String> = None;
    let mut removed_wrappers = 0usize;

    // ASKOVERWRITE 61283–61286: when overwriting an existing folder, read its
    // first `Standard/GUID` (`MODGETGUID`) and remove that GUID's
    // `EditorFiles/**/<guid> *..._MOD].xml` wrappers (`MODDELETE`, 44687–44723)
    // before the new mod is written. `MODDELETE` runs with `$FROMANNO = 0`
    // (its default), so only wrappers below the sandbox `<app_dir>/EditorFiles`
    // are deleted; original/other-mod wrappers and the installed game copy are
    // untouched. The layout was already checked against the shipped tree in
    // `CreateModDialog::open`.
    if export.overwrite == OverwritePolicy::Replace && final_dir.exists() {
        match mod_get_guid(&final_dir) {
            Ok(guids) => match guids.into_iter().next() {
                Some(guid) => {
                    overwritten_guid = Some(guid.clone());
                    match mod_delete(&export.layout.editor_files(), None, &guid, false) {
                        Ok(report) => {
                            removed_wrappers = report.deleted_editor_files.len();
                            notes.push(format!(
                                "replaced previous mod GUID {guid}: removed {removed_wrappers} EditorFiles _MOD wrapper(s) (MODDELETE 61283–61286 / 44687–44723)"
                            ));
                        }
                        Err(error) => warnings.push(format!(
                            "MODDELETE cleanup for previous mod GUID {guid} failed: {error}"
                        )),
                    }
                }
                None => notes.push(
                    "replaced an existing mod folder; its assets.xml has no Standard/GUID, so EditorFiles/_tAll wrappers were not removed"
                        .to_owned(),
                ),
            },
            Err(_) => notes.push(
                "replaced an existing mod folder; its assets.xml has no readable Standard/GUID, so EditorFiles/_tAll wrappers were not removed"
                    .to_owned(),
            ),
        }
    }

    let rendered = render_export_outputs(export).map_err(|error| error.to_string())?;
    warnings.extend(rendered.warnings.clone());
    let chain_guid = rendered
        .chain
        .as_ref()
        .map(|chain| chain.chain_guid.clone());
    let (languages, text_entries) = resolve_language_request(export, chain_guid.as_deref())?;

    let description = request.effective_description().map(str::to_owned);
    let tag_type = export
        .tag_type
        .clone()
        .unwrap_or_else(|| editor_tag_type(export.editor).to_owned());

    fs::create_dir_all(&target_root)
        .map_err(|error| format!("cannot create {}: {error}", target_root.display()))?;
    let stage = StageRoot::create(&target_root)?;

    // 1. package_mod writes the complete staged mod folder.
    let packaged = package_mod(&ModPackageRequest {
        target_root: &stage.path,
        folder_name: &names.folder_name,
        content_type: &tag_type,
        description: description.as_deref(),
        assets_xml: &rendered.assets_xml,
        texts: &text_entries,
        modinfo: Some(&info),
        overwrite: false,
    })?;
    notes.extend(packaged.notes.iter().cloned());
    let staged_dir = packaged.folder;

    // SAVELANGUAGES always wrote all eleven files, even without mod-range
    // entries; package_mod skips empty text sets, so finish that case with
    // the translation backend.
    let mut texts_entries = text_entries.len();
    if text_entries.is_empty() {
        let gui_dir = staged_dir.join(crate::packaging::TEXTS_RELATIVE_DIR);
        let extra_entries: Vec<(&str, &str)> = languages
            .extra_entries
            .iter()
            .map(|(guid, text)| (guid.as_str(), text.as_str()))
            .collect();
        let input = SaveLanguageInput {
            desc: &languages.desc,
            object_name: &languages.object_name,
            chain_guid: &languages.chain_guid,
            output_guid: &languages.output_guid,
            guid: &languages.guid,
            desc_guid: &languages.desc_guid,
            extra_entries: &extra_entries,
        };
        let mut dictionary = languages.dictionary.clone();
        let report = dictionary
            .save_languages_in_dir(&gui_dir, &input)
            .map_err(|error| format!("SAVELANGUAGES failed: {error}"))?;
        texts_entries = report.entries_per_file;
        notes.push(
            "SAVELANGUAGES wrote all 11 texts_<lang>.xml files without mod-range text entries (legacy parity; package_mod skips an empty text set)".to_owned(),
        );
    }

    // 2. Icon (`$CURRENTICON`, 53267–53276).
    let icon_relative = format!("data/modgraphics/icons/icon_{}.png", names.icon_name);
    let mut icon_bytes: Option<Vec<u8>> = None;
    if let Some(source) = &export.icon_source {
        match fs::read(source) {
            Ok(bytes) => {
                let destination = staged_dir.join(&icon_relative);
                if let Some(parent) = destination.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
                }
                fs::write(&destination, &bytes).map_err(|error| {
                    format!("cannot write icon {}: {error}", destination.display())
                })?;
                icon_bytes = Some(bytes);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => warnings.push(format!(
                "icon source is missing: {}; icon not copied",
                source.display()
            )),
            Err(error) => {
                return Err(format!("cannot read icon {}: {error}", source.display()));
            }
        }
    }

    // 3. Model (`FIXMODEL`, 53277–53280, skipped for Product/Item).
    let mut model_report: Option<ModelCopyReport> = None;
    if !matches!(export.editor, LegacyEditor::Product | LegacyEditor::Item)
        && let Some(model) = &export.model
    {
        let report = fix_model(&export.layout, &staged_dir, model, export.editor)
            .map_err(|error| error.to_string())?;
        warnings.extend(report.warnings.iter().cloned());
        model_report = Some(report);
    }

    // 4. Extra resources (SAVESKINS etc.) are copied last into the staged
    //    folder, so they participate in the atomic publish.
    let mut extra_written: Vec<String> = Vec::new();
    for resource in &export.extra_resources {
        copy_extra_resource(&staged_dir, resource, &mut extra_written)?;
    }
    extra_written.sort();
    extra_written.dedup();

    // 5. Publish the staged folder atomically below new_mods.
    let mut replaced_existing = false;
    let mut leftover_paths: Vec<PathBuf> = Vec::new();
    if final_dir.exists() {
        let backup = stage.path.join("previous");
        fs::rename(&final_dir, &backup).map_err(|error| {
            format!(
                "cannot move existing mod folder {} aside: {error}",
                final_dir.display()
            )
        })?;
        if let Err(error) = fs::rename(&staged_dir, &final_dir) {
            let _ = fs::rename(&backup, &final_dir);
            return Err(format!(
                "cannot publish mod folder {}: {error}",
                final_dir.display()
            ));
        }
        replaced_existing = true;
        if let Err(error) = remove_any(&backup) {
            leftover_paths.push(backup);
            warnings.push(format!(
                "could not remove the previous mod folder after replacing it: {error}"
            ));
        }
    } else {
        fs::rename(&staged_dir, &final_dir).map_err(|error| {
            format!("cannot publish mod folder {}: {error}", final_dir.display())
        })?;
    }

    // 6. Mirror the icon into the app preview cache (53272–53275).
    let mut icon_mirrored = false;
    if let (Some(bytes), true) = (&icon_bytes, export.mirror_icon_to_app) {
        let mirror_dir = export
            .layout
            .modgraphics_dir()
            .join("data/modgraphics/icons");
        let mirror_path = mirror_dir.join(format!("icon_{}.png", names.icon_name));
        let result = fs::create_dir_all(&mirror_dir).and_then(|()| fs::write(&mirror_path, bytes));
        match result {
            Ok(()) => icon_mirrored = true,
            Err(error) => warnings.push(format!(
                "could not mirror icon to {}: {error}",
                mirror_path.display()
            )),
        }
    }

    // 7. AUTOINSTALL (54390–54407).
    let mut installed: Option<InstallOutcome> = None;
    let mut install_error: Option<String> = None;
    if let Some(target) = &export.install.target {
        let store = ModStore::new(target);
        let collision = if export.install.backup_existing {
            CollisionPolicy::Backup
        } else {
            CollisionPolicy::Replace
        };
        let install_request = InstallRequest::new(&final_dir)
            .with_name(&names.folder_name)
            .with_collision(collision);
        match store.install(&install_request) {
            Ok(outcome) => installed = Some(outcome),
            Err(error) => {
                let message = format!("MOD NOT installed: {error}");
                warnings.push(message.clone());
                install_error = Some(message);
            }
        }
    } else if install_checked {
        let message =
            "AUTOINSTALL target (game mods directory) is not configured; mod was not installed"
                .to_owned();
        warnings.push(message.clone());
        install_error = Some(message);
    }

    let files = list_mod_files(&final_dir);
    let auto_install_models = if install_checked {
        model_checked
    } else {
        request.install.initial_model_checked()
    };
    Ok(CreateModResult {
        mod_name: cleaned.to_owned(),
        folder_name: names.folder_name,
        mod_dir: final_dir,
        files,
        tag_type,
        icon_name: names.icon_name,
        icon_copied: icon_bytes.is_some(),
        icon_mirrored,
        modinfo: info,
        texts_entries,
        texts_files: LANGUAGE_TEXT_FILES.len(),
        install_flag,
        auto_install_models,
        installed,
        install_error,
        replaced_existing,
        overwritten_guid,
        removed_wrappers,
        leftover_paths,
        allocated_guids: rendered
            .allocated_guids
            .iter()
            .map(|guid| guid.to_string())
            .collect(),
        duplicate_guids: rendered.duplicate_guids.clone(),
        model: model_report,
        notes,
        warnings,
    })
}

/// Pump the non-blocking `SHOWINFOMSG` overlay (`"MOD installed."`,
/// 1000 ms / `"Error installing MOD!"`, 1600 ms; AUTOINSTALL 54398–54404)
/// until its `$CLOSE` auto-hide or an explicit close event — the source
/// `Sleep($CLOSE)` inside `SHOWINFOMSG` (55496–55497). A `$FORGET` toast
/// without `$CLOSE` (`"Saving..."`) is never awaited; it is dropped like the
/// caller's `HIDEINFOMSG`. The live overlay is destroyed at the end.
fn pump_info_overlay(dialog: &mut CreateModDialog) {
    while let Some(overlay) = dialog.info_overlay_mut() {
        if overlay.close_ms.is_none() {
            // $FORGET toast (55498–55500): HIDEINFOMSG closes it, not a timer.
            break;
        }
        if overlay.tick() || overlay.is_closed() {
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
    dialog.hide_info_overlay();
}

// ---------------------------------------------------------------------------
// Blocking modal helper
// ---------------------------------------------------------------------------

/// Blocking modal `CREATEMOD` helper for editors.
///
/// Creates and shows the native F14 dialog owned by `parent`, pumps messages
/// until the dialog closes, shows every [`CreateModNotice`] with a native
/// `MessageBoxW`, asks `Mod exists. Overwrite?` with `MB_YESNO` when needed,
/// pumps the `SHOWINFOMSG` result overlay until its auto-hide
/// ([`pump_info_overlay`]) and shows a success box with notes/warnings.
/// Returns `None` on Cancel/Esc/Close/overwrite declined.
pub fn open_create_mod(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    request: &CreateModRequest,
) -> Option<CreateModResult> {
    let mut dialog = match CreateModDialog::open(parent, lang, resources, request) {
        Ok(dialog) => dialog,
        Err(error) => {
            message_box(
                parent,
                &format!("Could not open the Create MOD dialog: {error}"),
                APP_TITLE,
                MB_ICONERROR,
            );
            return None;
        }
    };
    dialog.set_overwrite_confirm(move |_folder, dialog_lang| {
        let text = translate(dialog_lang, "Mod exists. Overwrite?");
        message_box(parent, &text, APP_TITLE, MB_YES_NO_QUESTION) == IDYES
    });
    // DESATURATEGUI_ON($PARENT, $G_DESATURATE_VALUE) (53065); gated by the
    // INI `desaturate_value` setting (74560).
    let desaturation = ModalDesaturation::on(parent, resources);
    let parent_disabled = !parent.is_null();
    if parent_disabled {
        unsafe {
            windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(parent, 0);
        }
    }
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
        for notice in dialog.take_notices() {
            message_box(
                parent,
                &notice.text,
                APP_TITLE,
                notice.level.message_box_flags(),
            );
        }
        if dialog.done {
            break;
        }
    }
    for notice in dialog.take_notices() {
        message_box(
            parent,
            &notice.text,
            APP_TITLE,
            notice.level.message_box_flags(),
        );
    }
    pump_info_overlay(&mut dialog);
    // DESATURATEGUI_OFF (53219/53241/53255/53263/53281) before the result
    // message box; the explicit EnableWindow below remains the fallback when
    // the guard is inactive (setting 0 / nested slot / dead parent).
    drop(desaturation);
    if parent_disabled {
        unsafe {
            windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(parent, 1);
        }
    }
    if let Some(result) = &dialog.result {
        let flags = if result.install_error.is_some() || !result.warnings.is_empty() {
            MB_ICONWARNING
        } else {
            MB_ICONINFORMATION
        };
        message_box(parent, &result.summary(), APP_TITLE, flags);
    }
    let result = dialog.result.take();
    drop(dialog);
    result
}
