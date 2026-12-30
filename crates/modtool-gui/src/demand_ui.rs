//! Native demand preview panel (`CREATEDEMANDPREVIEW`, F57) + population
//! demand helpers (wave 5B).
//!
//! Source: `_research/autoit/AssetEditor.decoded.au3` (5.5; unchanged in
//! 5.55). Line ranges below refer to that file. The 480×428 layered panel is
//! created from the generated F57 inventory (`form_data_extra::form("F57")`,
//! 61 controls) on the generic [`NativeForm`] runtime; product icons and the
//! legend/uncommon highlight backgrounds are composited in Rust with the
//! `image` crate (same 40×40 source-over blend as `_GDIBLENDIMAGES` /
//! `GUICtrlPurePng`).
//!
//! | AutoIt function / global | Lines | Rust entry point |
//! |---|---|---|
//! | `CREATEDEMANDPREVIEW` | 74999–75057 | [`DemandPreviewPanel::open`], [`demand_preview_specs`], [`ensure_population_copy`] |
//! | `UPDATEDEMANDPREVIEW` | 74938–74998 | [`DemandPreviewPanel::update_population`], [`DemandPreviewPanel::refresh`], [`DemandsDatabase::preview_basics`], [`DemandsDatabase::preview_luxuries`] |
//! | `CHECKDEMANDPREVIEW` | 74926–74936 | [`DemandPreviewPanel::handle_event`], [`DemandPreviewPanel::done`], [`DemandPreviewPanel::close`] |
//! | `_GDIBLENDIMAGES` / `_GDIBLENDIMAGESGETBITMAP` | 43666–43699 | [`compose_button_image`] (used by [`DemandPreviewPanel::update_population`]) |
//! | `GUICTRLPUREPNG` (icon part) | 49256–49285 | [`DemandPreviewPanel::update_population`] via `IconLibrary::icon_path` + [`compose_button_image`] |
//! | `_GUICTRLCREATEBUTTONTIP` | 65910–65916 | [`demand_preview_specs`] placeholder tooltip + `GUICtrlSetTip` → [`NativeForm::update_tip`] |
//! | `RESIDENTSMAX` | 50272–50297 | [`residents_max`], [`set_residents_max`] |
//! | `DEMANDSUPPLYSUM` | 50298–50326 | [`DemandsDatabase::demand_supply_sum`] |
//! | `GETLUXURYNEEDS` / `GETBASICNEEDS` / `GETBOTHNEEDS` | 72582–72669 | [`DemandsDatabase::luxury_needs`], [`DemandsDatabase::basic_needs`], [`DemandsDatabase::both_needs`], [`DemandsDatabase::both_needs_string`] |
//! | `SAVEDEMANDVALUES` (preview refresh at 50149) | 50093–50155 | [`DemandPreviewPanel::update_population`] |
//! | `REFRESHDEMAND` (Product demand list rows) | 50327–50369 | [`DemandsDatabase`], [`DemandSummary`], [`demand_summary`], [`demand_summary_from_db`] |
//! | Product loop `CHECKDEMANDPREVIEW($NMSG, $PRODUCTGUI)` | 71662 | [`DemandPreviewPanel::handle_event`] |
//! | `RESIDENTSMAX` double-click caller | 71615–71625 | [`residents_max`], [`set_residents_max`] |
//! | `$DEFPOPULATION` caller (`CREATE` → `UPDATE` → `SHOW`) | 71704–71710 | [`DemandPreviewPanel::open`] (runs `update_population` when a population is given, then shows) |
//! | `_GUIDELETE` (deletes `$DEMANDGUI` with `$PRODUCTGUI`) | 51891–51901 | dropping the editor's `Option<DemandPreviewPanel>` |
//! | `$POPPOPULATIONGUIDS` / `$POPPOPULATIONFILENAMES` / `$POPBUILDINGSFILENAME` | 38141–38144 | [`POPULATION_GUIDS`], [`POPULATION_FILENAMES`], [`POPULATION_BUILDING_FILENAMES`], [`DemandLayout`] |
//! | `$POP_XMLTAGS` / `$POPVAL_*` | 38160–38161 | [`POP_XML_TAGS`], [`POPVAL_*`] |
//!
//! # 5.5 source vs. feature brief
//!
//! The 5.5 `CREATEDEMANDPREVIEW` is **not** a population/need/want list with
//! a factor: it is the 480×428 layered "Demand Preview" popup anchored to the
//! bottom-right of the Product editor (`$G_GUI_X + $G_GUI_W - 480 - 160`,
//! `$G_GUI_Y + $G_GUI_H - 428 - 10`, topmost) showing the selected
//! population's **Basics** and **Luxury** goods as 24 + 24 bitmap buttons
//! (tooltips: name, GUID, `+<SupplyWeight> Residents` for basics) with the
//! product currently edited highlighted (`back_legendary.bmp` for basics,
//! `back_uncommon.bmp` for luxury). `$POP_LNEEDSLIST`, `$POP_LWANTSLIST`,
//! `$POP_LRESIDENTSLIST` (the latter belongs to the Product editor, not the
//! preview), need/want toggles and population factors do not exist in the 5.5
//! decoded source; the real behaviour is ported 1:1. The Product-editor
//! demand computations (`DEMANDSUPPLYSUM`, `RESIDENTSMAX`, `GET*NEEDS`,
//! `DemandSummary`) are provided here as a backend and are wired into
//! `app.rs` through `product_demand::PopulationDemandEditor` and
//! [`DemandPreviewPanel`].
//!
//! # How the Product editor should call it
//!
//! ```no_run
//! use std::path::Path;
//! use modtool_gui::demand_ui::{DemandLayout, DemandPreviewPanel};
//! use modtool_gui::form::Lang;
//! use modtool_gui::native::UiEvent;
//! use modtool_gui::resources::Resources;
//! # fn demo(app: &mut Option<DemandPreviewPanel>, lang: Lang, resources: &Resources,
//! #         app_dir: &Path, selected_population: Option<&str>, product_guid: &str,
//! #         events: Vec<UiEvent>, population_saved: bool) {
//! // `$DEFPOPULATION` (71704–71709): CREATE + UPDATE(selected row) + SHOW.
//! if app.is_none() {
//!     let layout = DemandLayout::new(app_dir);
//!     let parent = std::ptr::null_mut(); // the Product editor HWND
//!     if let Ok(panel) = DemandPreviewPanel::open(
//!         parent, lang, resources, &layout, product_guid, selected_population,
//!     ) {
//!         *app = Some(panel);
//!     }
//! }
//! // Each loop iteration (71662 → CHECKDEMANDPREVIEW 74926–74936). Route
//! // events that target the panel (or its controls) here; `true` means the
//! // panel is finished — dropping it runs `_GUIDelete($DEMANDGUI)` (51893).
//! for event in events {
//!     if let Some(panel) = app.as_mut() {
//!         if panel.handle_event(event) {
//!             *app = None;
//!         }
//!     }
//! }
//! // After `SAVEDEMANDVALUES(0)` (50149) or when the selected population
//! // changes: UPDATEDEMANDPREVIEW($POPGUID) (74938–74998).
//! if population_saved {
//!     if let (Some(panel), Some(population)) = (app.as_mut(), selected_population) {
//!         let _ = panel.update_population(population);
//!     }
//! }
//! // Before the next update after `$IGUID` changed (74941–74942):
//! if let Some(panel) = app.as_mut() {
//!     panel.set_product_guid(product_guid);
//! }
//! // Closing the Product editor (51893–51897): `*app = None;` also destroys
//! // the preview window and its 48 bitmaps.
//! # let _ = app.take();
//! # }
//! ```
//!
//! The panel does not disable the Product window (the source Product loop keeps
//! running and calls `CHECKDEMANDPREVIEW` every iteration); it is owned by the
//! Product app as `Option<DemandPreviewPanel>` and dropped when `handle_event`
//! returns `true` or when the Product editor closes. Event routing: the only
//! events that finish the panel are a `BN_CLICKED` command from
//! `$BTCLOSEDEMANDPREVIEW`, a `WM_CLOSE` on the panel window, and Esc whose
//! `window` is the panel or one of its controls; all other events return
//! `false` and should be handled by the Product editor as before. Because
//! `handle_event` consumes the event, pass panel-targeted events to it and
//! handle everything else in the editor loop (or check
//! [`DemandPreviewPanel::is_panel_event`] before routing).
//! [`run_demand_preview`] is a blocking convenience helper
//! for standalone callers/tools only.
//!
//! # Deliberate deviations / fixed legacy defects
//!
//! 1. **Cross-window `GUICtrlSetBkColor($POP_LRESIDENTSLIST, …)`** (75030)
//!    touched a Product-editor control; the standalone panel has no such
//!    control (the Product editor keeps its own list colours).
//! 2. **Dead code dropped**: `$POS` (74950), `$POP_FBUILDING` lookup (74949)
//!    and the `$GOAL` switch (74988–74996) were computed and never used.
//! 3. **`Temp/Population` copy** (75028): implemented by
//!    [`ensure_population_copy`] with an explicit [`DemandLayout`]; it only
//!    writes under `<layout temp>/Population`, checks an existing
//!    `Temp/population` case-insensitively, refuses symlinks/reparse points,
//!    removes a partial destination when a copy fails and reports a missing
//!    `EditorFiles/Population` source instead of relying on silent `DirCopy`
//!    failure.
//! 4. **Tooltip registration**: the F57 inventory rows for the 48 demand
//!    buttons have empty tooltips, and `NativeForm` only creates native
//!    tooltips for controls with a non-empty initial tooltip. The ported spec
//!    copy ([`demand_preview_specs`]) uses a blank placeholder tooltip and
//!    sets the real tooltip (empty or `TEXTFORID`/GUID/SupplyWeight text) at
//!    runtime through [`NativeForm::update_tip`]; geometry, classes and styles
//!    are identical to the inventory.
//! 5. **Product icons** (`GUICTRLPUREPNG` 49256–49285): resolved through
//!    `modtool_features::icons::IconLibrary::icon_path` (`ICONFORID`) and
//!    composited over `back_legendary.bmp` / `back_uncommon.bmp` /
//!    `back_factory.bmp` resized to 40×40; when the product has no icon entry
//!    (or the icon file is missing) the button keeps `pop_empty_btn.bmp`,
//!    exactly like the source's `GUICtrlPurePng` returning `0`.
//!    `IconLibrary` is loaded from `<layout>/Temp/icons.cache` +
//!    `<layout>/modgraphics` at open and can be replaced with
//!    [`DemandPreviewPanel::set_icon_library`] by the editor.
//! 6. **Overflow**: `UPDATEDEMANDPREVIEW` indexed fixed 24-slot arrays
//!    (`$DEMANDSBASICS[0..23]`); more than 24 basics/luxuries would abort in
//!    AutoIt. The port fills 24 slots and reports the excess in
//!    [`DemandPreviewUpdate::overflow_basics`] / `overflow_luxuries`.
//! 7. **Classification**: `UPDATEDEMANDPREVIEW` puts an item in **Basics**
//!    when `SupplyWeight` exists and `HappinessValue` is absent, else in
//!    **Luxury** ([`PopulationInput::is_preview_basic`]); `GETBASICNEEDS` /
//!    `GETLUXURYNEEDS` use a different rule (`SupplyWeight > 0` vs `= 0`) and
//!    are exposed separately as [`DemandsDatabase::basic_needs`] /
//!    [`DemandsDatabase::luxury_needs`] instead of reading the absent
//!    `EditorFiles/PopulationLevel7` line files.
//! 8. **`RESIDENTSMAX($ID, $SET)`** replaced `<ResidentMax>` and returned the
//!    previous value as a string. The port exposes [`residents_max`] and
//!    [`set_residents_max`]: the setter returns the previous value parsed with
//!    AutoIt `Int()` rules, writes the new text atomically into
//!    `Temp/Population/<building>.xml`, performs no write for an empty value
//!    or a missing `<ResidentMax>` (returning `Ok(0)` like the source's
//!    `Return 0` path) and returns `Err` when the building file is unreadable
//!    (source: `SHOWINFOMSG("Error", $XFILE)` + `0`).
//! 9. **Window creation / single instance**: the source `GUICreate` shows the
//!    panel immediately and then calls `WinSetOnTop`; the port creates the
//!    [`NativeForm`] hidden, runs the initial reset/`UPDATEDEMANDPREVIEW` and
//!    shows it with `WinSetOnTop` re-applied afterwards (topmost only sticks
//!    reliably on a visible window). The source `If $DEMANDGUI <> 0 Then
//!    Return 0` guard (75000) is enforced by the Product editor holding
//!    `Option<DemandPreviewPanel>`; the panel type itself allows several
//!    instances.
//! 10. **Event loop**: `CHECKDEMANDPREVIEW` only handled the Close button
//!     (`$BTCLOSEDEMANDPREVIEW`) and busy-waited for the left mouse release.
//!     The port closes on the Close button, Esc pressed on the panel or one
//!     of its controls, `WM_CLOSE` on the panel, and offers
//!     [`DemandPreviewPanel::close`]; the mouse-release busy wait is not
//!     reproduced.
//! 11. **Language switch**: [`DemandPreviewPanel::set_language`] re-translates
//!     the title, Basics/Luxury labels and Close button in place, reloads
//!     `TEXTFORID` texts and refreshes tooltips (the original reloads the
//!     whole application).
//! 12. **Demands database duplicates**: the first `<Asset>` in file order
//!     wins for a population GUID (the XPath `_XMLGETVALUE` calls returned
//!     the first matching values). Item parsing stops at the first `<Item>`
//!     without `<Product>`, like the `Item[$Q]/Product` XPath loop in
//!     `UPDATEDEMANDPREVIEW`; `DEMANDSUPPLYSUM` used a different
//!     `Item/Product` node list and is computed from the same ordered list.
//! 13. **No message boxes**: errors are returned as `Result`/`last_error`;
//!     the original showed `SHOWINFOMSG("Error", …)` for a missing building
//!     file or demands file. A failed `UPDATEDEMANDPREVIEW` still resets the
//!     grid to `pop_empty_btn.bmp` and stores the error in
//!     [`DemandPreviewPanel::last_error`].
//! 14. **`GET*NEEDS` source files**: the original reads
//!     `EditorFiles/PopulationLevel7/<file>` line files that are absent from
//!     the shipped distribution; the port evaluates the same rules on
//!     `Temp/Population/000000 [Demands].xml` (see
//!     [`DemandsDatabase::basic_needs`] / [`DemandsDatabase::luxury_needs`]).
//! 15. **Empty buttons**: each of the 48 buttons gets its own DIB bitmap
//!     (the source's `GUICtrlSetImage` reused GDI handles); replacing or
//!     dropping the panel frees the panel's own handles with `DeleteObject`,
//!     while the native form keeps ownership of its initial cached bitmap.
//!     `UPDATEDEMANDPREVIEW` sets the tooltip and empty text even when the
//!     product has no icon (source lines 74973–74975 / 74981–74983).

use std::collections::HashMap;
use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};

use image::{Rgba, RgbaImage};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, GetDC,
    HBITMAP, ReleaseDC,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_SETIMAGE, GetWindowRect, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SendMessageW,
    SetWindowPos, WM_SETTEXT,
};

use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::icons::IconLibrary;
use modtool_features::modmanager::CompatibilityList;

use crate::form::{ControlSpec, Lang, translate};
use crate::form_data_extra;
use crate::icon_ui::decode_image;
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, pump_messages};
use crate::resources::Resources;
use crate::texts::GameTexts;

// ---------------------------------------------------------------------------
// Constants (AutoIt globals)
// ---------------------------------------------------------------------------

/// `$GUIW = 480` (75016).
pub const PREVIEW_WIDTH: i32 = 480;
/// `$GUIH = 428` (75017).
pub const PREVIEW_HEIGHT: i32 = 428;
/// `_WINAPI_SETLAYEREDWINDOWATTRIBUTES($DEMANDGUI, 16711935)` – magenta key.
pub const PREVIEW_COLOR_KEY: u32 = 0x00FF_00FF;
/// `$G_GUI_W` / `$G_GUI_H` of the 1600×692 main shell used by the source
/// position formula `$G_GUI_X + $G_GUI_W - $GUIW - 160`,
/// `$G_GUI_Y + $G_GUI_H - $GUIH - 10` (75019).
pub const MAIN_WIDTH: i32 = 1600;
pub const MAIN_HEIGHT: i32 = 692;
/// Horizontal offset from the Product window origin (`1600 - 480 - 160`).
pub const PREVIEW_OFFSET_X: i32 = MAIN_WIDTH - PREVIEW_WIDTH - 160;
/// Vertical offset from the Product window origin (`692 - 428 - 10`).
pub const PREVIEW_OFFSET_Y: i32 = MAIN_HEIGHT - PREVIEW_HEIGHT - 10;
/// 6 rows × 4 columns of 40×40 buttons per side (75040–75046).
pub const PREVIEW_GRID_SLOTS: usize = 24;
/// Button edge in pixels (`GUICtrlCreateButton(..., 40, 40)`).
pub const PREVIEW_BUTTON_SIZE: i32 = 40;
/// `$DEMANDSBASICS[0..23]` control variables (Basics grid, 4 columns × 6
/// rows).
pub const ICON_BUTTON_VARS_BASIC: [&str; PREVIEW_GRID_SLOTS] = [
    "$DEMANDSBASICS[0]",
    "$DEMANDSBASICS[1]",
    "$DEMANDSBASICS[2]",
    "$DEMANDSBASICS[3]",
    "$DEMANDSBASICS[4]",
    "$DEMANDSBASICS[5]",
    "$DEMANDSBASICS[6]",
    "$DEMANDSBASICS[7]",
    "$DEMANDSBASICS[8]",
    "$DEMANDSBASICS[9]",
    "$DEMANDSBASICS[10]",
    "$DEMANDSBASICS[11]",
    "$DEMANDSBASICS[12]",
    "$DEMANDSBASICS[13]",
    "$DEMANDSBASICS[14]",
    "$DEMANDSBASICS[15]",
    "$DEMANDSBASICS[16]",
    "$DEMANDSBASICS[17]",
    "$DEMANDSBASICS[18]",
    "$DEMANDSBASICS[19]",
    "$DEMANDSBASICS[20]",
    "$DEMANDSBASICS[21]",
    "$DEMANDSBASICS[22]",
    "$DEMANDSBASICS[23]",
];
/// `$DEMANDSLUXURY[0..23]` control variables (Luxury grid, 4 columns × 6
/// rows).
pub const ICON_BUTTON_VARS_LUXURY: [&str; PREVIEW_GRID_SLOTS] = [
    "$DEMANDSLUXURY[0]",
    "$DEMANDSLUXURY[1]",
    "$DEMANDSLUXURY[2]",
    "$DEMANDSLUXURY[3]",
    "$DEMANDSLUXURY[4]",
    "$DEMANDSLUXURY[5]",
    "$DEMANDSLUXURY[6]",
    "$DEMANDSLUXURY[7]",
    "$DEMANDSLUXURY[8]",
    "$DEMANDSLUXURY[9]",
    "$DEMANDSLUXURY[10]",
    "$DEMANDSLUXURY[11]",
    "$DEMANDSLUXURY[12]",
    "$DEMANDSLUXURY[13]",
    "$DEMANDSLUXURY[14]",
    "$DEMANDSLUXURY[15]",
    "$DEMANDSLUXURY[16]",
    "$DEMANDSLUXURY[17]",
    "$DEMANDSLUXURY[18]",
    "$DEMANDSLUXURY[19]",
    "$DEMANDSLUXURY[20]",
    "$DEMANDSLUXURY[21]",
    "$DEMANDSLUXURY[22]",
    "$DEMANDSLUXURY[23]",
];

/// `$POPPOPULATIONGUIDS[32]` (38144): the 13 population asset GUIDs in index
/// order.
pub const POPULATION_GUIDS: [&str; 13] = [
    "15000000", "15000001", "15000002", "15000003", "15000004", "118745", "601379", "15000005",
    "15000006", "112642", "112643", "114329", "114330",
];
/// `$POPPOPULATIONFILENAMES[32]` (38142).
pub const POPULATION_FILENAMES: [&str; 13] = [
    "15000000 [Bauern].xml",
    "15000001 [Arbeiter].xml",
    "15000002 [Handwerker].xml",
    "15000003 [Ingenieure].xml",
    "15000004 [Investoren].xml",
    "118745 [Gelehrte].xml",
    "601379 [Touristen].xml",
    "15000005 [Jornaleros].xml",
    "15000006 [Obreros].xml",
    "112642 [Entdecker].xml",
    "112643 [Techniker].xml",
    "114329 [Hirten].xml",
    "114330 [Aelteste].xml",
];
/// `$POPBUILDINGSFILENAME[32]` (38143).
pub const POPULATION_BUILDING_FILENAMES: [&str; 13] = [
    "1010343 [Bauernhaus].xml",
    "1010344 [Arbeiterhaus].xml",
    "1010345 [Handwerkerhaus].xml",
    "1010346 [Ingenieurshaus].xml",
    "1010347 [Investorenhaus].xml",
    "114445 [Gelehrtenhaus].xml",
    "601445 [Grand Hotel].xml",
    "101254 [Jornalero-Haus].xml",
    "101255 [Obrero-Haus].xml",
    "112091 [Entdecker-Behausung].xml",
    "112652 [Techniker-Behausung].xml",
    "114436 [Hirtenhaus].xml",
    "114437 [Aeltestenhaus].xml",
];
/// `$POP_XMLTAGS[32]` (38160): tag order of the `PopulationInputs/Item`
/// fields.
pub const POP_XML_TAGS: [&str; 10] = [
    "Product",
    "Amount",
    "SupplyWeight",
    "MoneyValue",
    "HappinessValue",
    "FullWeightPopulationCount",
    "NoWeightPopulationCount",
    "HeatValue",
    "RequiredFloorLevel",
    "RequiredToBeBuilding",
];
/// `$POPVAL_PRODUCT` (38161).
pub const POPVAL_PRODUCT: usize = 0;
/// `$POPVAL_AMOUNT`.
pub const POPVAL_AMOUNT: usize = 1;
/// `$POPVAL_SUPPLYWEIGHT`.
pub const POPVAL_SUPPLYWEIGHT: usize = 2;
/// `$POPVAL_MONEYVALUE`.
pub const POPVAL_MONEYVALUE: usize = 3;
/// `$POPVAL_HAPPINESSVALUE`.
pub const POPVAL_HAPPINESSVALUE: usize = 4;
/// `$POPVAL_FULLWEIGHTPOPULATIONCOUNT`.
pub const POPVAL_FULLWEIGHTPOPULATIONCOUNT: usize = 5;
/// `$POPVAL_NOWEIGHTPOPULATIONCOUNT`.
pub const POPVAL_NOWEIGHTPOPULATIONCOUNT: usize = 6;
/// `$POPVAL_HEATVALUE`.
pub const POPVAL_HEATVALUE: usize = 7;
/// `$POPVAL_REQUIREDFLOORLEVEL`.
pub const POPVAL_REQUIREDFLOORLEVEL: usize = 8;

const VK_ESCAPE: u32 = 0x1B;
const BN_CLICKED: u16 = 0;
const RES_FILE_EMPTY_BUTTON: &str = "pop_empty_btn.bmp";
const RES_FILE_BACK_DEFAULT: &str = "back_factory.bmp";
const RES_FILE_BACK_LEGENDARY: &str = "back_legendary.bmp";
const RES_FILE_BACK_UNCOMMON: &str = "back_uncommon.bmp";

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

/// AutoIt `Int()`-style integer conversion (leading whitespace, optional sign,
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

fn trimmed_text(doc: &Document, id: NodeId) -> Option<String> {
    doc.text_content(id).map(|text| text.trim().to_owned())
}

fn elements_including_root<'a>(
    doc: &'a Document,
    name: &'a str,
) -> impl Iterator<Item = NodeId> + 'a {
    let root = doc.root();
    let first = doc
        .root_element()
        .filter(|&element| doc.name(element) == Some(name));
    first.into_iter().chain(doc.descendants_named(root, name))
}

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

/// Case-insensitive lookup of a direct child of `parent`.
fn find_child_ci(parent: &Path, name: &str) -> Option<PathBuf> {
    let direct = parent.join(name);
    if direct.exists() {
        return Some(direct);
    }
    let entries = fs::read_dir(parent).ok()?;
    let mut matches: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|candidate| candidate.eq_ignore_ascii_case(name))
        })
        .map(|entry| entry.path())
        .collect();
    matches.sort();
    matches.into_iter().next()
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Ok(metadata) = fs::symlink_metadata(path)
        && is_link_or_reparse(&metadata)
    {
        return Err(format!("refusing to write through link {}", path.display()));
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

// ---------------------------------------------------------------------------
// Paths + Population folder copy (75028)
// ---------------------------------------------------------------------------

/// Paths of the working demand database (`$APPTEMP`, `$G_APPDIR`).
///
/// `app_dir` is the ModTool root (`@ScriptDir`, the folder containing
/// `EditorFiles`, `Temp` and `res`). Use a temporary directory for tests; the
/// shipped `ModTool_5.5` tree must stay read-only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandLayout {
    /// `@ScriptDir`.
    pub app_dir: PathBuf,
}

impl DemandLayout {
    /// Layout rooted at the ModTool directory (`@ScriptDir`).
    pub fn new(app_dir: impl Into<PathBuf>) -> Self {
        Self {
            app_dir: app_dir.into(),
        }
    }

    /// `@ScriptDir`.
    pub fn app_dir(&self) -> &Path {
        &self.app_dir
    }

    /// `<app>/EditorFiles` (`$APPSOURCE`).
    pub fn editor_files(&self) -> PathBuf {
        self.app_dir.join("EditorFiles")
    }

    /// `<app>/EditorFiles/Population` (`$G_APPDIR & "\Population"`).
    pub fn population_source_dir(&self) -> PathBuf {
        self.editor_files().join("Population")
    }

    /// `<app>/Temp` (`$APPTEMP`).
    pub fn temp_dir(&self) -> PathBuf {
        self.app_dir.join("Temp")
    }

    /// `<app>/Temp/Population` (`$POPROOT`).
    pub fn population_temp_dir(&self) -> PathBuf {
        self.temp_dir().join("Population")
    }

    /// `<app>/Temp/Population/000000 [Demands].xml` (working demands DB).
    pub fn working_demands_path(&self) -> PathBuf {
        self.population_temp_dir().join("000000 [Demands].xml")
    }

    /// `<app>/EditorFiles/Population/000000 [Demands].xml` (pristine DB).
    pub fn original_demands_path(&self) -> PathBuf {
        self.population_source_dir().join("000000 [Demands].xml")
    }

    /// `<app>/Temp/Population/<building file>`.
    pub fn working_building_path(&self, file_name: &str) -> PathBuf {
        self.population_temp_dir().join(file_name)
    }
}

/// Result of [`ensure_population_copy`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PopulationCopyReport {
    /// The source folder was copied into `Temp/Population`.
    pub copied: bool,
    /// Files copied.
    pub files: usize,
    /// Bytes copied.
    pub bytes: u64,
    /// `Temp/Population` path (existing or created).
    pub destination: PathBuf,
    /// `EditorFiles/Population` does not exist (nothing copied).
    pub source_missing: bool,
}

/// `If Not FileExists($APPTEMP & "population") Then DirCopy($G_APPDIR &
/// "\Population", $APPTEMP & "Population", 1)` (75028).
///
/// * An existing `Temp/Population` (matched ASCII case-insensitively) is left
///   untouched.
/// * Only children of `<layout temp>/Population` are written; symlinks and
///   Windows reparse points are refused.
/// * A missing `EditorFiles/Population` returns `Ok` with
///   `source_missing = true` (the original ignored the failed `DirCopy`).
pub fn ensure_population_copy(layout: &DemandLayout) -> Result<PopulationCopyReport, String> {
    let temp_dir = layout.temp_dir();
    if let Some(existing) = find_child_ci(&temp_dir, "Population") {
        let metadata = fs::symlink_metadata(&existing)
            .map_err(|error| format!("cannot read {}: {error}", existing.display()))?;
        if !metadata.is_dir() || is_link_or_reparse(&metadata) {
            return Err(format!(
                "{} exists but is not a regular directory",
                existing.display()
            ));
        }
        return Ok(PopulationCopyReport {
            copied: false,
            destination: existing,
            ..PopulationCopyReport::default()
        });
    }
    let destination = layout.population_temp_dir();
    let source = layout.population_source_dir();
    let metadata = match fs::symlink_metadata(&source) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(PopulationCopyReport {
                copied: false,
                destination,
                source_missing: true,
                ..PopulationCopyReport::default()
            });
        }
        Err(error) => return Err(format!("cannot read {}: {error}", source.display())),
    };
    if is_link_or_reparse(&metadata) {
        return Err(format!("refusing to copy link {}", source.display()));
    }
    if !metadata.is_dir() {
        return Err(format!("{} is not a directory", source.display()));
    }
    let mut files = 0usize;
    let mut bytes = 0u64;
    if let Err(error) = copy_dir_report(&source, &destination, &mut files, &mut bytes) {
        // Do not leave a partial `Temp/Population` behind: a later call would
        // otherwise treat it as the existing working copy.
        let _ = fs::remove_dir_all(&destination);
        return Err(error);
    }
    Ok(PopulationCopyReport {
        copied: true,
        files,
        bytes,
        destination,
        source_missing: false,
    })
}

fn copy_dir_report(
    source: &Path,
    destination: &Path,
    files: &mut usize,
    bytes: &mut u64,
) -> Result<(), String> {
    let metadata = fs::symlink_metadata(source)
        .map_err(|error| format!("cannot read {}: {error}", source.display()))?;
    if is_link_or_reparse(&metadata) {
        return Err(format!("refusing to copy link {}", source.display()));
    }
    fs::create_dir_all(destination)
        .map_err(|error| format!("cannot create {}: {error}", destination.display()))?;
    let mut entries: Vec<_> = fs::read_dir(source)
        .map_err(|error| format!("cannot list {}: {error}", source.display()))?
        .filter_map(Result::ok)
        .collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        if is_link_or_reparse(&metadata) {
            return Err(format!("refusing to copy link {}", path.display()));
        }
        let target = destination.join(entry.file_name());
        if metadata.is_dir() {
            copy_dir_report(&path, &target, files, bytes)?;
        } else if metadata.is_file() {
            fs::copy(&path, &target)
                .map_err(|error| format!("cannot copy {}: {error}", target.display()))?;
            *files += 1;
            *bytes += metadata.len();
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Demands database (000000 [Demands].xml)
// ---------------------------------------------------------------------------

/// One `PopulationInputs/Item` of a `PopulationLevel7` asset.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PopulationInput {
    /// `<Product>` GUID.
    pub product: String,
    /// `<Amount>` (raw text, when the element exists).
    pub amount: Option<String>,
    /// `<SupplyWeight>` (raw text, when the element exists).
    pub supply_weight: Option<String>,
    /// `<MoneyValue>`.
    pub money_value: Option<String>,
    /// `<HappinessValue>`.
    pub happiness_value: Option<String>,
    /// `<FullWeightPopulationCount>`.
    pub full_weight_population_count: Option<String>,
    /// `<NoWeightPopulationCount>`.
    pub no_weight_population_count: Option<String>,
    /// `<HeatValue>`.
    pub heat_value: Option<String>,
    /// `<RequiredFloorLevel>`.
    pub required_floor_level: Option<String>,
    /// `<RequiredToBeBuilding>`.
    pub required_to_be_building: Option<String>,
    /// `<ExcludePopulationFromMoneyAndConsumptionCalculation>`.
    pub exclude_population_from_money_and_consumption_calculation: Option<String>,
}

impl PopulationInput {
    /// `UPDATEDEMANDPREVIEW` classification (74967–74985): **Basics** when
    /// `SupplyWeight` exists and `HappinessValue` is absent, otherwise
    /// **Luxury**.
    pub fn is_preview_basic(&self) -> bool {
        self.supply_weight.is_some() && self.happiness_value.is_none()
    }

    /// `Int(SupplyWeight)` or `0` when absent.
    pub fn supply_weight_value(&self) -> i64 {
        self.supply_weight.as_deref().map(autoit_int).unwrap_or(0)
    }

    /// `DEMANDSUPPLYSUM` exclusion (50312–50322): excluded when
    /// `ExcludePopulationFromMoneyAndConsumptionCalculation = 1` or
    /// `RequiredToBeBuilding` is `24792` or `24793`.
    pub fn excluded_from_supply_sum(&self) -> bool {
        let exclude = self
            .exclude_population_from_money_and_consumption_calculation
            .as_deref()
            .map(autoit_int)
            .unwrap_or(0)
            == 1;
        if exclude {
            return true;
        }
        matches!(
            self.required_to_be_building.as_deref().map(str::trim),
            Some("24792") | Some("24793")
        )
    }
}

/// Parsed `000000 [Demands].xml`: population GUID → ordered inputs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DemandsDatabase {
    entries: Vec<(String, Vec<PopulationInput>)>,
}

impl DemandsDatabase {
    /// Parse the working demands document (`<ModOps><ModOp><Asset>` with
    /// `Template=PopulationLevel7`). Only `<Asset>` elements with a
    /// `<Values><Standard><GUID>` are read; the first asset wins on duplicate
    /// GUIDs (deviation 12). Item parsing stops at an `<Item>` without
    /// `<Product>` (the source XPath loop exits when `Product` is missing).
    pub fn parse_bytes(bytes: &[u8]) -> Result<Self, String> {
        let doc = Document::parse_bytes(bytes).map_err(|error| error.to_string())?;
        if doc.root_element().is_none() {
            return Err("demands XML has no root element".to_owned());
        }
        let mut database = Self::default();
        for asset in elements_including_root(&doc, "Asset") {
            let Some(guid_node) = doc.find_path(asset, &["Values", "Standard", "GUID"]) else {
                continue;
            };
            let Some(guid) = trimmed_text(&doc, guid_node) else {
                continue;
            };
            if guid.is_empty() || database.entries.iter().any(|(known, _)| *known == guid) {
                continue;
            }
            let Some(values) = doc.child(asset, "Values") else {
                continue;
            };
            let mut inputs = Vec::new();
            if let Some(level) = doc.child(values, "PopulationLevel7")
                && let Some(inputs_node) = doc.child(level, "PopulationInputs")
            {
                for item in doc.children_named(inputs_node, "Item") {
                    let Some(product) = doc
                        .child(item, "Product")
                        .and_then(|node| trimmed_text(&doc, node))
                    else {
                        break;
                    };
                    let field = |name: &str| -> Option<String> {
                        doc.child(item, name)
                            .and_then(|node| trimmed_text(&doc, node))
                    };
                    inputs.push(PopulationInput {
                        product,
                        amount: field("Amount"),
                        supply_weight: field("SupplyWeight"),
                        money_value: field("MoneyValue"),
                        happiness_value: field("HappinessValue"),
                        full_weight_population_count: field("FullWeightPopulationCount"),
                        no_weight_population_count: field("NoWeightPopulationCount"),
                        heat_value: field("HeatValue"),
                        required_floor_level: field("RequiredFloorLevel"),
                        required_to_be_building: field("RequiredToBeBuilding"),
                        exclude_population_from_money_and_consumption_calculation: field(
                            "ExcludePopulationFromMoneyAndConsumptionCalculation",
                        ),
                    });
                }
            }
            database.entries.push((guid, inputs));
        }
        Ok(database)
    }

    /// Load and parse a demands XML file.
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes =
            fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        Self::parse_bytes(&bytes)
            .map_err(|error| format!("cannot parse {}: {error}", path.display()))
    }

    /// Number of population assets in the database.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when no population asset was parsed.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Population GUIDs in document order.
    pub fn population_guids(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|(guid, _)| guid.as_str())
    }

    /// `PopulationInputs/Item` list for a population GUID (empty when
    /// unknown).
    pub fn inputs(&self, population_guid: &str) -> &[PopulationInput] {
        self.entries
            .iter()
            .find(|(guid, _)| guid == population_guid.trim())
            .map(|(_, inputs)| inputs.as_slice())
            .unwrap_or(&[])
    }

    /// Items shown in the **Basics** grid by `UPDATEDEMANDPREVIEW`
    /// (74967–74976).
    pub fn preview_basics(&self, population_guid: &str) -> Vec<&PopulationInput> {
        self.inputs(population_guid)
            .iter()
            .filter(|input| input.is_preview_basic())
            .collect()
    }

    /// Items shown in the **Luxury** grid by `UPDATEDEMANDPREVIEW`
    /// (74977–74985).
    pub fn preview_luxuries(&self, population_guid: &str) -> Vec<&PopulationInput> {
        self.inputs(population_guid)
            .iter()
            .filter(|input| !input.is_preview_basic())
            .collect()
    }

    /// `GETBASICNEEDS` (72623–72663): products with `SupplyWeight > 0` and
    /// numeric product GUID (`> 0`), in item order.
    pub fn basic_needs(&self, population_guid: &str) -> Vec<String> {
        self.inputs(population_guid)
            .iter()
            .filter(|input| autoit_int(&input.product) > 0 && input.supply_weight_value() > 0)
            .map(|input| input.product.clone())
            .collect()
    }

    /// `GETLUXURYNEEDS` (72582–72622): products with `SupplyWeight = 0`
    /// (absent counts as `0`) and numeric product GUID (`> 0`).
    pub fn luxury_needs(&self, population_guid: &str) -> Vec<String> {
        self.inputs(population_guid)
            .iter()
            .filter(|input| autoit_int(&input.product) > 0 && input.supply_weight_value() == 0)
            .map(|input| input.product.clone())
            .collect()
    }

    /// `GETBOTHNEEDS` (72664–72669): basic needs then luxury needs.
    pub fn both_needs(&self, population_guid: &str) -> Vec<String> {
        let mut both = self.basic_needs(population_guid);
        both.extend(self.luxury_needs(population_guid));
        both
    }

    /// Exact `GETBOTHNEEDS` string: `GETBASICNEEDS & "|" & GETLUXURYNEEDS`
    /// (72667).
    pub fn both_needs_string(&self, population_guid: &str) -> String {
        format!(
            "{}|{}",
            self.basic_needs(population_guid).join("|"),
            self.luxury_needs(population_guid).join("|")
        )
    }

    /// `DEMANDSUPPLYSUM($POPGUID)` (50298–50326): sum of
    /// `Int(SupplyWeight)` over items that have `SupplyWeight` and are not
    /// excluded (see [`PopulationInput::excluded_from_supply_sum`]).
    pub fn demand_supply_sum(&self, population_guid: &str) -> i64 {
        self.inputs(population_guid)
            .iter()
            .filter(|input| input.supply_weight.is_some() && !input.excluded_from_supply_sum())
            .map(|input| input.supply_weight_value())
            .sum()
    }
}

// ---------------------------------------------------------------------------
// RESIDENTSMAX / set_residents_max (50272–50297)
// ---------------------------------------------------------------------------

/// Index of a population GUID in `$POPPOPULATIONGUIDS` (0..13).
pub fn population_index(population_guid: &str) -> Option<usize> {
    let wanted = population_guid.trim();
    POPULATION_GUIDS.iter().position(|guid| *guid == wanted)
}

/// Working building XML path for a population GUID
/// (`Temp/Population/<building file>`).
pub fn population_building_path(layout: &DemandLayout, population_guid: &str) -> Option<PathBuf> {
    let index = population_index(population_guid)?;
    Some(layout.working_building_path(POPULATION_BUILDING_FILENAMES[index]))
}

fn find_resident_max(doc: &Document) -> Option<NodeId> {
    let modop = elements_including_root(doc, "ModOp").next();
    match modop {
        Some(modop) => doc.child(modop, "ResidentMax"),
        None => doc
            .root_element()
            .and_then(|root| doc.child(root, "ResidentMax")),
    }
}

/// `RESIDENTSMAX($POPGUID)` read part (50272–50297): reads
/// `//ModOp/ResidentMax` from `Temp/Population/<building file>` and returns
/// `Int(value)`; `0` when the population is unknown, the building file is
/// missing/unreadable or has no `ResidentMax`.
pub fn residents_max(layout: &DemandLayout, population_guid: &str) -> i64 {
    let Some(index) = population_index(population_guid) else {
        return 0;
    };
    let path = layout.working_building_path(POPULATION_BUILDING_FILENAMES[index]);
    let Ok(bytes) = fs::read(&path) else {
        return 0;
    };
    let Ok(doc) = Document::parse_bytes(&bytes) else {
        return 0;
    };
    let Some(node) = find_resident_max(&doc) else {
        return 0;
    };
    trimmed_text(&doc, node)
        .map(|value| autoit_int(&value))
        .unwrap_or(0)
}

/// `RESIDENTSMAX($POPGUID, $SET)` write part (50290–50294): replaces the
/// text of `//ModOp/ResidentMax` in `Temp/Population/<building file>`
/// atomically and returns the **previous** value (the original returned the
/// value it had read before the replacement). An empty `value` performs no
/// write and just returns the old value.
pub fn set_residents_max(
    layout: &DemandLayout,
    population_guid: &str,
    value: &str,
) -> Result<i64, String> {
    let index = population_index(population_guid)
        .ok_or_else(|| format!("unknown population GUID {population_guid:?}"))?;
    let path = layout.working_building_path(POPULATION_BUILDING_FILENAMES[index]);
    let bytes =
        fs::read(&path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let mut doc = Document::parse_bytes(&bytes)
        .map_err(|error| format!("cannot parse {}: {error}", path.display()))?;
    // Source 50289–50296: without a `//ModOp/ResidentMax` value the function
    // returns 0 and does not replace anything.
    let Some(node) = find_resident_max(&doc) else {
        return Ok(0);
    };
    let old = trimmed_text(&doc, node)
        .map(|text| autoit_int(&text))
        .unwrap_or(0);
    let new_value = value.trim();
    if new_value.is_empty() {
        return Ok(old);
    }
    doc.set_text_content(node, new_value)
        .map_err(|error| format!("cannot set ResidentMax in {}: {error}", path.display()))?;
    write_atomic(&path, &doc.to_bytes())?;
    Ok(old)
}

// ---------------------------------------------------------------------------
// DemandSummary (DB + building ResidentsMax)
// ---------------------------------------------------------------------------

/// `DEMANDSUPPLYSUM` vs `RESIDENTSMAX` balance (the Product list compares
/// `$SUM` with `$MAX`: over → yellow `(!)`, under → red `(!)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupplyBalance {
    /// `sum == max`.
    Equal,
    /// `sum > max` (`COL_YELLOW`).
    Over,
    /// `sum < max` (`COL_RED`).
    Under,
}

/// Combined demand view of one population from the demands database and the
/// working building file (for the Product editor demand panel /
/// `REFRESHDEMAND` 50327–50369).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandSummary {
    /// Population GUID.
    pub population_guid: String,
    /// `TEXTFORID(population_guid)`.
    pub name: String,
    /// Preview Basics items (`UPDATEDEMANDPREVIEW` classification).
    pub basics: Vec<PopulationInput>,
    /// Preview Luxury items.
    pub luxuries: Vec<PopulationInput>,
    /// `GETBASICNEEDS` list.
    pub basic_needs: Vec<String>,
    /// `GETLUXURYNEEDS` list.
    pub luxury_needs: Vec<String>,
    /// `GETBOTHNEEDS` string (`basic|basic|luxury`).
    pub both_needs: String,
    /// `DEMANDSUPPLYSUM`.
    pub supply_sum: i64,
    /// `RESIDENTSMAX` (`0` when the building file is missing).
    pub residents_max: i64,
}

impl DemandSummary {
    /// `SUM > MAX` → Over, `SUM < MAX` → Under, otherwise Equal.
    pub fn supply_balance(&self) -> SupplyBalance {
        if self.supply_sum > self.residents_max {
            SupplyBalance::Over
        } else if self.supply_sum < self.residents_max {
            SupplyBalance::Under
        } else {
            SupplyBalance::Equal
        }
    }
}

/// Build a [`DemandSummary`] from an already loaded [`DemandsDatabase`] and
/// the working building file under `layout`.
pub fn demand_summary_from_db(
    db: &DemandsDatabase,
    layout: &DemandLayout,
    texts: &GameTexts,
    population_guid: &str,
) -> DemandSummary {
    let guid = population_guid.trim();
    DemandSummary {
        population_guid: guid.to_owned(),
        name: texts.text_for_id(guid),
        basics: db.preview_basics(guid).into_iter().cloned().collect(),
        luxuries: db.preview_luxuries(guid).into_iter().cloned().collect(),
        basic_needs: db.basic_needs(guid),
        luxury_needs: db.luxury_needs(guid),
        both_needs: db.both_needs_string(guid),
        supply_sum: db.demand_supply_sum(guid),
        residents_max: residents_max(layout, guid),
    }
}

/// Load `Temp/Population/000000 [Demands].xml` and build a
/// [`DemandSummary`] for `population_guid`.
pub fn demand_summary(
    layout: &DemandLayout,
    texts: &GameTexts,
    population_guid: &str,
) -> Result<DemandSummary, String> {
    let db = DemandsDatabase::load(&layout.working_demands_path())?;
    Ok(demand_summary_from_db(&db, layout, texts, population_guid))
}

// ---------------------------------------------------------------------------
// Panel data types
// ---------------------------------------------------------------------------

/// Highlight background of a product button when it is the product currently
/// open in the Product editor (`$PGUID = $PRODUCT`, 74971 / 74979).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PreviewHighlight {
    /// `back_legendary.bmp` (Basics / `HappinessValue` absent).
    Legendary,
    /// `back_uncommon.bmp` (Luxury).
    Uncommon,
}

impl PreviewHighlight {
    /// `res/` bitmap used as the blend background.
    pub const fn background_file(self) -> &'static str {
        match self {
            PreviewHighlight::Legendary => RES_FILE_BACK_LEGENDARY,
            PreviewHighlight::Uncommon => RES_FILE_BACK_UNCOMMON,
        }
    }
}

/// State of one of the 48 demand buttons.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ButtonVisual {
    /// Product GUID shown in the button (`None` = empty
    /// `pop_empty_btn.bmp`).
    pub product: Option<String>,
    /// Resolved product icon file (`ICONFORID`, when present on disk).
    pub icon: Option<PathBuf>,
    /// Highlight background selected for the current product.
    pub highlight: Option<PreviewHighlight>,
    /// Tooltip text (`TEXTFORID`, GUID, `+<SupplyWeight> Residents` for
    /// basics).
    pub tooltip: String,
}

impl ButtonVisual {
    /// Empty button (`pop_empty_btn.bmp`, empty tooltip).
    pub fn empty() -> Self {
        Self::default()
    }

    /// True when no product is displayed in this slot.
    pub fn is_empty(&self) -> bool {
        self.product.is_none()
    }
}

/// Report of one [`DemandPreviewPanel::update_population`] call
/// (`UPDATEDEMANDPREVIEW`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DemandPreviewUpdate {
    /// Population GUID passed to the update.
    pub population_guid: String,
    /// Total basic items read from the database.
    pub basics: usize,
    /// Total luxury items read from the database.
    pub luxuries: usize,
    /// Basic items beyond the 24 available buttons (deviation 6).
    pub overflow_basics: usize,
    /// Luxury items beyond the 24 available buttons.
    pub overflow_luxuries: usize,
}

// ---------------------------------------------------------------------------
// Button icon composition (GUICTRLPNG / GUICTRLPUREPNG)
// ---------------------------------------------------------------------------

fn resize_to_button(image: &RgbaImage) -> RgbaImage {
    let size = PREVIEW_BUTTON_SIZE as u32;
    if image.width() == size && image.height() == size {
        return image.clone();
    }
    image::imageops::resize(image, size, size, image::imageops::FilterType::CatmullRom)
}

fn alpha_blend_over(dst: &mut RgbaImage, src: &RgbaImage) {
    let (width, height) = dst.dimensions();
    for y in 0..height.min(src.height()) {
        for x in 0..width.min(src.width()) {
            let top = src.get_pixel(x, y).0;
            let sa = top[3] as u32;
            if sa == 0 {
                continue;
            }
            if sa == 255 {
                dst.put_pixel(x, y, Rgba([top[0], top[1], top[2], 255]));
                continue;
            }
            let bottom = dst.get_pixel(x, y).0;
            let da = bottom[3] as u32;
            let out_a = sa + (da * (255 - sa) + 127) / 255;
            let blend = |s: u32, d: u32| -> u8 {
                let value = (s * sa + d * da * (255 - sa) / 255 + out_a / 2) / out_a.max(1);
                value.min(255) as u8
            };
            dst.put_pixel(
                x,
                y,
                Rgba([
                    blend(top[0] as u32, bottom[0] as u32),
                    blend(top[1] as u32, bottom[1] as u32),
                    blend(top[2] as u32, bottom[2] as u32),
                    out_a.min(255) as u8,
                ]),
            );
        }
    }
}

/// Compose `background` (resized to 40×40) with `front` (resized to 40×40)
/// alpha-blended over it, like `_GDIBLENDIMAGES` / `GUICtrlPurePng`.
pub fn compose_button_image(background: &RgbaImage, front: &RgbaImage) -> RgbaImage {
    let mut composed = resize_to_button(background);
    let resized_front = resize_to_button(front);
    alpha_blend_over(&mut composed, &resized_front);
    composed
}

fn create_hbitmap(image: &RgbaImage) -> Option<HBITMAP> {
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return None;
    }
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(
            screen,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        if bitmap.is_null() || bits.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen);
            return None;
        }
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (width * height * 4) as usize);
        for (index, pixel) in image.pixels().enumerate() {
            let [r, g, b, a] = pixel.0;
            dst[index * 4] = b;
            dst[index * 4 + 1] = g;
            dst[index * 4 + 2] = r;
            dst[index * 4 + 3] = a;
        }
        ReleaseDC(std::ptr::null_mut(), screen);
        Some(bitmap)
    }
}

// ---------------------------------------------------------------------------
// F57 control table
// ---------------------------------------------------------------------------

/// Control table of `CREATEDEMANDPREVIEW` (F57): the 61 inventory rows of
/// `form_data_extra::form("F57")` (8 `CREATEWINDOW` frame pictures, the
/// duplicate 430×40 `top_clear.bmp`, `$TITLE`, labels Basics/Luxury,
/// `$BTCLOSEDEMANDPREVIEW` and the 24 + 24 `$DEMANDSBASICS[n]` /
/// `$DEMANDSLUXURY[n]` bitmap buttons) with a single-space placeholder
/// tooltip on the 48 demand buttons so the native runtime registers them for
/// `GUICtrlSetTip` (deviation 4).
pub fn demand_preview_specs() -> Vec<ControlSpec> {
    let Some(form) = form_data_extra::form("F57") else {
        return Vec::new();
    };
    let mut specs = form.controls.to_vec();
    for spec in &mut specs {
        if spec.var.starts_with("$DEMANDSBASICS[") || spec.var.starts_with("$DEMANDSLUXURY[") {
            spec.tooltip_en = " ";
            spec.tooltip_de = " ";
        }
    }
    specs
}

/// `&'static` copy of [`demand_preview_specs`] for `NativeForm::create`
/// (leaked once per process, like the other F-table modules).
fn static_preview_specs() -> Result<&'static [ControlSpec], String> {
    static SPECS: std::sync::OnceLock<&'static [ControlSpec]> = std::sync::OnceLock::new();
    if let Some(specs) = SPECS.get() {
        return Ok(specs);
    }
    let Some(extra) = form_data_extra::form("F57") else {
        return Err("F57 CREATEDEMANDPREVIEW inventory spec not available".to_owned());
    };
    let specs = demand_preview_specs();
    if specs.len() != extra.controls.len() || specs.is_empty() {
        return Err("F57 spec table is incomplete".to_owned());
    }
    let leaked: &'static [ControlSpec] = Box::leak(specs.into_boxed_slice());
    Ok(*SPECS.get_or_init(|| leaked))
}

fn set_window_text(hwnd: HWND, text: &str) {
    let buffer: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        SendMessageW(hwnd, WM_SETTEXT, 0, buffer.as_ptr() as isize);
    }
}

fn load_icon_library(layout: &DemandLayout, resources: &Resources) -> IconLibrary {
    let compatibility = resources
        .res_file("unsupported.guid")
        .and_then(|path| CompatibilityList::load(&path).ok())
        .unwrap_or_default();
    IconLibrary::load_modtool_caches(layout.app_dir(), &compatibility)
}

// ---------------------------------------------------------------------------
// DemandPreviewPanel
// ---------------------------------------------------------------------------

/// Native "Demand Preview" panel (`CREATEDEMANDPREVIEW`, F57, 74999–75057)
/// with the `UPDATEDEMANDPREVIEW` goods grid.
pub struct DemandPreviewPanel {
    /// Native window (480×428 layered popup, topmost) + 61 real controls.
    pub form: NativeForm,
    /// UI language used for labels, translations and game texts.
    pub lang: Lang,
    resources: Resources,
    layout: DemandLayout,
    texts: GameTexts,
    icons: IconLibrary,
    product_guid: String,
    population_guid: Option<String>,
    basics: Vec<ButtonVisual>,
    luxuries: Vec<ButtonVisual>,
    basic_bitmaps: [isize; PREVIEW_GRID_SLOTS],
    luxury_bitmaps: [isize; PREVIEW_GRID_SLOTS],
    empty_rgba: Option<RgbaImage>,
    backgrounds: HashMap<&'static str, Option<RgbaImage>>,
    icon_cache: HashMap<PathBuf, Option<RgbaImage>>,
    copy_report: PopulationCopyReport,
    last_error: Option<String>,
    /// `CHECKDEMANDPREVIEW` returned 1 (`$BTCLOSEDEMANDPREVIEW`), Esc or
    /// window close.
    pub done: bool,
}

impl DemandPreviewPanel {
    /// `CREATEDEMANDPREVIEW()` (74999–75057) followed by
    /// `UPDATEDEMANDPREVIEW($POPGUID)` when `population_guid` is non-empty
    /// (the Product editor's `$DEFPOPULATION` handler, 71705–71710).
    ///
    /// * Copies `EditorFiles/Population` to `Temp/Population` when the
    ///   working folder does not exist (75028, [`ensure_population_copy`]).
    /// * Builds the 480×428 layered popup from the F57 inventory, positioned
    ///   at `parent origin + (960, 254)` (with a null parent: `(960, 254)`),
    ///   topmost (`WinSetOnTop`).
    /// * Loads `TEXTFORID` texts from [`Resources`] and the icon dictionary
    ///   from `<layout>/Temp/icons.cache` (`IconLibrary::load_modtool_caches`).
    /// * Shows the panel after the initial reset/draw.
    ///
    /// Errors while reading the working demands database are stored in
    /// [`last_error`](Self::last_error) (and returned by
    /// [`update_population`](Self::update_population)) while the panel still
    /// opens with empty buttons, like the original.
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        layout: &DemandLayout,
        product_guid: &str,
        population_guid: Option<&str>,
    ) -> Result<Self, String> {
        let Some(extra) = form_data_extra::form("F57") else {
            return Err("F57 CREATEDEMANDPREVIEW inventory spec not available".to_owned());
        };
        let copy_report = ensure_population_copy(layout)?;
        let texts = resources.load_texts(lang).unwrap_or_default();
        let icons = load_icon_library(layout, resources);
        let position = if parent.is_null() {
            (PREVIEW_OFFSET_X, PREVIEW_OFFSET_Y)
        } else {
            let mut rect: RECT = unsafe { std::mem::zeroed() };
            unsafe {
                GetWindowRect(parent, &mut rect);
            }
            (rect.left + PREVIEW_OFFSET_X, rect.top + PREVIEW_OFFSET_Y)
        };
        let specs = static_preview_specs()?;
        let form = NativeForm::create(
            &extra.window,
            specs,
            &[],
            resources,
            lang,
            CreateOptions {
                position: Some(position),
                owner: None,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        let mut panel = Self {
            form,
            lang,
            resources: resources.clone(),
            layout: layout.clone(),
            texts,
            icons,
            product_guid: product_guid.to_owned(),
            population_guid: None,
            basics: vec![ButtonVisual::empty(); PREVIEW_GRID_SLOTS],
            luxuries: vec![ButtonVisual::empty(); PREVIEW_GRID_SLOTS],
            basic_bitmaps: [0; PREVIEW_GRID_SLOTS],
            luxury_bitmaps: [0; PREVIEW_GRID_SLOTS],
            empty_rgba: None,
            backgrounds: HashMap::new(),
            icon_cache: HashMap::new(),
            copy_report,
            last_error: None,
            done: false,
        };
        panel.reset_buttons();
        if let Some(population) = population_guid.filter(|guid| !guid.trim().is_empty()) {
            if let Err(error) = panel.update_population(population) {
                panel.last_error = Some(error);
            }
        }
        panel.show();
        Ok(panel)
    }

    /// Show/raise the panel (`GUISetState(@SW_SHOW)` after
    /// `CREATEDEMANDPREVIEW` in 71708) and re-apply
    /// `WinSetOnTop($DEMANDGUI, "", 1)` (75029).
    pub fn show(&self) {
        self.form.show();
        // WinSetOnTop only sticks reliably on a visible window, so it runs
        // after ShowWindow (the panel is created hidden, deviation 9).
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

    /// `$IGUID` currently edited in the Product editor (read at each
    /// `UPDATEDEMANDPREVIEW` for the highlight background).
    pub fn product_guid(&self) -> &str {
        &self.product_guid
    }

    /// Set `$IGUID`; call [`refresh`](Self::refresh) to re-apply highlights
    /// (the source reads `$IGUID` on each `UPDATEDEMANDPREVIEW`).
    pub fn set_product_guid(&mut self, product_guid: &str) {
        self.product_guid = product_guid.to_owned();
    }

    /// Last population GUID passed to [`update_population`](Self::update_population).
    pub fn population_guid(&self) -> Option<&str> {
        self.population_guid.as_deref()
    }

    /// [`DemandLayout`] used by this panel.
    pub fn layout(&self) -> &DemandLayout {
        &self.layout
    }

    /// `Temp/Population` copy report from panel creation (75028).
    pub fn copy_report(&self) -> &PopulationCopyReport {
        &self.copy_report
    }

    /// Basic goods grid state (24 slots, `$DEMANDSBASICS[0..23]`).
    pub fn basic_buttons(&self) -> &[ButtonVisual] {
        &self.basics
    }

    /// Luxury goods grid state (24 slots, `$DEMANDSLUXURY[0..23]`).
    pub fn luxury_buttons(&self) -> &[ButtonVisual] {
        &self.luxuries
    }

    /// Icon dictionary used for `ICONFORID`/`GUICtrlPurePng`.
    pub fn icon_library(&self) -> &IconLibrary {
        &self.icons
    }

    /// Replace the icon dictionary (e.g. the Product editor's shared
    /// `$ODICTICONS`); refreshes the visible grid when a population is set.
    pub fn set_icon_library(&mut self, library: IconLibrary) {
        self.icons = library;
        if let Some(population) = self.population_guid.clone() {
            if let Err(error) = self.update_population(&population) {
                self.last_error = Some(error);
            }
        } else {
            self.reset_buttons();
        }
    }

    /// Last demands/tooltip error (`SHOWINFOMSG("Error", …)` replacement).
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Take the last error.
    pub fn take_error(&mut self) -> Option<String> {
        self.last_error.take()
    }

    /// `CHECKDEMANDPREVIEW` state: `true` once the panel should be destroyed.
    pub fn done(&self) -> bool {
        self.done
    }

    /// Programmatic close (`_GUIDelete($DEMANDGUI)`).
    pub fn close(&mut self) {
        self.done = true;
    }

    // -- text / tooltip helpers -------------------------------------------

    fn basic_tooltip(&self, product: &str, supply_weight: &str) -> String {
        // 74974: TEXTFORID($PRODUCT) & @CRLF & "GUID: " & $PRODUCT & @CRLF &
        //        "+" & $VALSUPPLY[1] & " " & GUI_TRANSLATE("Residents")
        format!(
            "{}\r\nGUID: {}\r\n+{} {}",
            self.texts.text_for_id(product),
            product,
            supply_weight,
            translate(self.lang, "Residents")
        )
    }

    fn luxury_tooltip(&self, product: &str) -> String {
        // 74982: TEXTFORID($PRODUCT) & @CRLF & "GUID: " & $PRODUCT
        format!("{}\r\nGUID: {}", self.texts.text_for_id(product), product)
    }

    // -- image composition -----------------------------------------------

    fn background_image(&mut self, res_name: &'static str) -> Option<RgbaImage> {
        if let Some(cached) = self.backgrounds.get(res_name) {
            return cached.clone();
        }
        let decoded = self
            .resources
            .res_file(res_name)
            .and_then(|path| decode_image(&path).ok())
            .map(|image| resize_to_button(&image));
        self.backgrounds.insert(res_name, decoded.clone());
        decoded
    }

    fn empty_button_image(&mut self) -> Option<RgbaImage> {
        if self.empty_rgba.is_none() {
            self.empty_rgba = self
                .resources
                .res_file(RES_FILE_EMPTY_BUTTON)
                .and_then(|path| decode_image(&path).ok())
                .map(|image| resize_to_button(&image));
        }
        self.empty_rgba.clone()
    }

    fn product_button_image(
        &mut self,
        icon_path: &Path,
        highlight: Option<PreviewHighlight>,
    ) -> Option<RgbaImage> {
        let background_name = highlight
            .map(PreviewHighlight::background_file)
            .unwrap_or(RES_FILE_BACK_DEFAULT);
        let background = self.background_image(background_name)?;
        let key = icon_path.to_path_buf();
        let front = if let Some(cached) = self.icon_cache.get(&key) {
            cached.clone()
        } else {
            let decoded = decode_image(icon_path)
                .ok()
                .map(|image| resize_to_button(&image));
            self.icon_cache.insert(key, decoded.clone());
            decoded
        }?;
        Some(compose_button_image(&background, &front))
    }

    fn resolve_product_icon(&self, product: &str) -> Option<PathBuf> {
        let path = self.icons.icon_path(product)?;
        path.is_file().then(|| path.to_path_buf())
    }

    fn slot_bitmap_mut(&mut self, basic: bool, slot: usize) -> &mut isize {
        if basic {
            &mut self.basic_bitmaps[slot]
        } else {
            &mut self.luxury_bitmaps[slot]
        }
    }

    fn set_slot_visual(&mut self, basic: bool, slot: usize, visual: ButtonVisual) {
        let desired = match (&visual.product, &visual.icon) {
            (Some(_), Some(path)) => match self.product_button_image(path, visual.highlight) {
                Some(image) => Some(image),
                None => self.empty_button_image(),
            },
            _ => self.empty_button_image(),
        };
        let var = if basic {
            ICON_BUTTON_VARS_BASIC[slot]
        } else {
            ICON_BUTTON_VARS_LUXURY[slot]
        };
        if let Some(hwnd) = self.form.hwnd_by_var(var) {
            if let Some(image) = desired
                && let Some(bitmap) = create_hbitmap(&image)
            {
                let old = unsafe { SendMessageW(hwnd, BM_SETIMAGE, 0, bitmap as isize) };
                let previous = *self.slot_bitmap_mut(basic, slot);
                *self.slot_bitmap_mut(basic, slot) = bitmap as isize;
                // Only free a bitmap this panel created; the native form's
                // initial cached `pop_empty_btn.bmp` handle is shared by all
                // 48 buttons and must not be deleted here (deviation 15).
                if previous != 0 && previous != bitmap as isize {
                    unsafe {
                        DeleteObject(previous as *mut c_void);
                    }
                }
                let _ = old;
            }
            self.form.update_tip(var, &visual.tooltip);
            self.form.set_text(var, "");
        }
        if basic {
            self.basics[slot] = visual;
        } else {
            self.luxuries[slot] = visual;
        }
    }

    /// Reset every button to `pop_empty_btn.bmp` with an empty tooltip and
    /// text (74954–74959).
    fn reset_buttons(&mut self) {
        for slot in 0..PREVIEW_GRID_SLOTS {
            self.set_slot_visual(true, slot, ButtonVisual::empty());
            self.set_slot_visual(false, slot, ButtonVisual::empty());
        }
    }

    // -- UPDATEDEMANDPREVIEW (74938–74998) --------------------------------

    /// `UPDATEDEMANDPREVIEW($POPGUID)` (74938–74998).
    ///
    /// Resets all 48 buttons to `pop_empty_btn.bmp` (74954–74959), reads the
    /// working `Temp/Population/000000 [Demands].xml`, fills the **Basics**
    /// grid with items that have `SupplyWeight` but no `HappinessValue` and
    /// the **Luxury** grid with the rest, sets the tooltips from
    /// `TEXTFORID`/GUID/`SupplyWeight`, highlights the product equal to
    /// [`product_guid`](Self::product_guid) with `back_legendary.bmp` /
    /// `back_uncommon.bmp`, and blends product icons from the icon
    /// dictionary over the background (or leaves `pop_empty_btn.bmp` when no
    /// icon exists).
    ///
    /// Returns the slot counts and overflow beyond 24 per grid; an unreadable
    /// working database returns `Err` and leaves all buttons empty.
    pub fn update_population(
        &mut self,
        population_guid: &str,
    ) -> Result<DemandPreviewUpdate, String> {
        let guid = population_guid.trim();
        self.population_guid = Some(guid.to_owned());
        self.reset_buttons();
        let db = match DemandsDatabase::load(&self.layout.working_demands_path()) {
            Ok(db) => db,
            Err(error) => {
                self.last_error = Some(error.clone());
                return Err(error);
            }
        };
        let basics = db.preview_basics(guid);
        let luxuries = db.preview_luxuries(guid);
        let report = DemandPreviewUpdate {
            population_guid: guid.to_owned(),
            basics: basics.len(),
            luxuries: luxuries.len(),
            overflow_basics: basics.len().saturating_sub(PREVIEW_GRID_SLOTS),
            overflow_luxuries: luxuries.len().saturating_sub(PREVIEW_GRID_SLOTS),
        };
        let current_product = self.product_guid.trim().to_ascii_lowercase();
        let basics: Vec<(String, String)> = basics
            .into_iter()
            .take(PREVIEW_GRID_SLOTS)
            .map(|input| {
                (
                    input.product.clone(),
                    input.supply_weight.clone().unwrap_or_default(),
                )
            })
            .collect();
        for (slot, (product, supply_weight)) in basics.into_iter().enumerate() {
            let highlight = if !current_product.is_empty()
                && current_product == product.trim().to_ascii_lowercase()
            {
                Some(PreviewHighlight::Legendary)
            } else {
                None
            };
            let icon = self.resolve_product_icon(&product);
            let tooltip = self.basic_tooltip(&product, &supply_weight);
            self.set_slot_visual(
                true,
                slot,
                ButtonVisual {
                    product: Some(product),
                    icon,
                    highlight,
                    tooltip,
                },
            );
        }
        let luxuries: Vec<String> = luxuries
            .into_iter()
            .take(PREVIEW_GRID_SLOTS)
            .map(|input| input.product.clone())
            .collect();
        for (slot, product) in luxuries.into_iter().enumerate() {
            let highlight = if !current_product.is_empty()
                && current_product == product.trim().to_ascii_lowercase()
            {
                Some(PreviewHighlight::Uncommon)
            } else {
                None
            };
            let icon = self.resolve_product_icon(&product);
            let tooltip = self.luxury_tooltip(&product);
            self.set_slot_visual(
                false,
                slot,
                ButtonVisual {
                    product: Some(product),
                    icon,
                    highlight,
                    tooltip,
                },
            );
        }
        self.last_error = None;
        Ok(report)
    }

    /// Re-run [`update_population`](Self::update_population) for the last
    /// selected population (e.g. after [`set_product_guid`](Self::set_product_guid));
    /// resets the grid when no population was selected.
    pub fn refresh(&mut self) -> Result<DemandPreviewUpdate, String> {
        match self.population_guid.clone() {
            Some(population) => self.update_population(&population),
            None => {
                self.reset_buttons();
                Ok(DemandPreviewUpdate::default())
            }
        }
    }

    // -- CHECKDEMANDPREVIEW (74926–74936) ---------------------------------

    fn is_panel_window(&self, window: isize) -> bool {
        window == self.form.hwnd as isize
            || (window != 0 && self.form.var_by_hwnd(window as HWND).is_some())
    }

    /// True when `event` targets this panel: a command from one of its
    /// controls, `WM_CLOSE` of the panel window, or a key pressed on the panel
    /// or one of its controls. The Product editor can use this to decide
    /// whether an event should be passed to [`handle_event`](Self::handle_event)
    /// (which consumes it) or handled by the editor itself.
    pub fn is_panel_event(&self, event: &UiEvent) -> bool {
        match event {
            UiEvent::Close { window } => *window == self.form.hwnd as isize,
            UiEvent::Command { window, .. } => *window == self.form.hwnd as isize,
            UiEvent::Key { window, .. } => self.is_panel_window(*window),
            _ => false,
        }
    }

    /// Feed one UI event to the panel (`CHECKDEMANDPREVIEW`, 74926–74936).
    /// Returns `true` when the panel is done and must be dropped:
    ///
    /// * `$BTCLOSEDEMANDPREVIEW` click (`BN_CLICKED`);
    /// * `WM_CLOSE` on the panel window;
    /// * Esc (`VK_ESCAPE`) pressed on the panel or one of its controls.
    ///
    /// Clicks on the 48 demand buttons and events for other windows are
    /// ignored (they return `false`).
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.done = true;
                true
            }
            UiEvent::Key {
                vk: VK_ESCAPE,
                window,
                ..
            } if self.is_panel_window(window) => {
                self.done = true;
                true
            }
            UiEvent::Command { window, id, code }
                if window == hwnd
                    && code == BN_CLICKED
                    && self.form.var_by_control_id(id) == Some("$BTCLOSEDEMANDPREVIEW") =>
            {
                self.done = true;
                true
            }
            _ => false,
        }
    }

    /// Re-translate the title, Basics/Luxury labels and Close button in
    /// place, reload the game texts for `lang` and refresh the goods grid /
    /// tooltips (deviation 11).
    pub fn set_language(&mut self, lang: Lang, resources: &Resources) {
        self.lang = lang;
        self.resources = resources.clone();
        self.texts = resources.load_texts(lang).unwrap_or_default();
        self.form
            .set_text("$BTCLOSEDEMANDPREVIEW", &translate(lang, "Close"));
        self.form
            .update_tip("$BTCLOSEDEMANDPREVIEW", &translate(lang, "Close"));
        for (instance, key) in [
            ("F57-I0010", "Demand Preview"),
            ("F57-I0012", "Basics"),
            ("F57-I0013", "Luxury"),
        ] {
            if let Some(hwnd) = self.form.hwnd_by_instance(instance) {
                set_window_text(hwnd, &translate(lang, key));
            }
        }
        if let Some(population) = self.population_guid.clone() {
            if let Err(error) = self.update_population(&population) {
                self.last_error = Some(error);
            }
        } else {
            self.reset_buttons();
        }
    }
}

impl Drop for DemandPreviewPanel {
    fn drop(&mut self) {
        for handle in self
            .basic_bitmaps
            .iter_mut()
            .chain(self.luxury_bitmaps.iter_mut())
        {
            if *handle != 0 {
                unsafe {
                    DeleteObject(*handle as *mut c_void);
                }
                *handle = 0;
            }
        }
    }
}

/// Blocking convenience wrapper around [`DemandPreviewPanel`] for standalone
/// callers/tools: opens the panel (see [`DemandPreviewPanel::open`]), pumps
/// messages and feeds drained [`UiEvent`]s to
/// [`handle_event`](DemandPreviewPanel::handle_event) until the Close button,
/// Esc or window close ends it. The Product editor should instead keep the
/// panel in its own event loop (see the module header) and never disables its
/// window while the preview is open, exactly like the source.
pub fn run_demand_preview(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    layout: &DemandLayout,
    product_guid: &str,
    population_guid: Option<&str>,
) -> Result<(), String> {
    let mut panel = DemandPreviewPanel::open(
        parent,
        lang,
        resources,
        layout,
        product_guid,
        population_guid,
    )?;
    while !panel.done() {
        if !pump_messages(15) {
            break;
        }
        for event in drain_events() {
            if panel.handle_event(event) {
                break;
            }
        }
        if !panel.form.is_alive() {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autoit_int_matches_leading_number_parsing() {
        assert_eq!(autoit_int("123"), 123);
        assert_eq!(autoit_int("  -4x"), -4);
        assert_eq!(autoit_int("abc"), 0);
        assert_eq!(autoit_int(""), 0);
    }

    #[test]
    fn preview_classification_and_needs_rules_differ_like_the_source() {
        let input = PopulationInput {
            product: "1010200".to_owned(),
            supply_weight: Some("3".to_owned()),
            happiness_value: None,
            ..PopulationInput::default()
        };
        assert!(input.is_preview_basic());
        assert_eq!(input.supply_weight_value(), 3);
        let both = PopulationInput {
            product: "1010206".to_owned(),
            supply_weight: Some("2".to_owned()),
            happiness_value: Some("5".to_owned()),
            ..PopulationInput::default()
        };
        assert!(!both.is_preview_basic());
        let none = PopulationInput {
            product: "1010216".to_owned(),
            happiness_value: Some("8".to_owned()),
            ..PopulationInput::default()
        };
        assert!(!none.is_preview_basic());
        assert_eq!(none.supply_weight_value(), 0);
    }
}
