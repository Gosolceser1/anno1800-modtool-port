//! Product editor population/demand editing logic (`$PRODPOP*`, `$DEFPOPULATION`).
//!
//! Source of truth: `_research/autoit/AssetEditor.decoded.au3` (ModTool 5.5,
//! SHA-256 `0D2723C6…EF22F716`). All line numbers below refer to that file.
//! This module is the reusable, GUI-independent state machine behind the
//! Product editor's population/demand panel (`PRODPOPCREATE`,
//! `$PRODPOP_LRESIDENTSLIST`, `$PRODPOPVALUES[0..9]`, `$PRODPOPLABELS[0..9]`,
//! `$PRODPOP_BTRATE*`, `$PRODPOP_BTADDCONSUMER`/`BTDELCONSUMER`/
//! `BTRESETCONSUMER`/`BTHELP`). The Product form controls themselves are
//! already generated 1:1 in `form_data.rs` (I0173–I0201); `app.rs` wires the
//! returned state to the real controls (see "How the Product editor should
//! call it" below). Pure Rust, no external processes, no writes outside the
//! caller's [`DemandLayout`] temp tree (`Temp/Population`).
//!
//! It builds on the public API of [`crate::demand_ui`] (F57 preview panel,
//! [`DemandsDatabase`], [`DemandSummary`], `residents_max`,
//! `set_residents_max`, `population_building_path`, `ensure_population_copy`,
//! ...) and [`modtool_features::buildmenu::apply_menu_modops`] (in-process
//! replacement for `xmltest.exe` used by `XMLPATCH`).
//!
//! | AutoIt function / global | Lines | Rust entry point |
//! |---|---|---|
//! | `REFRESHDEMAND($TYPE)` | 50327–50369 | [`PopulationDemandEditor::refresh_demand`] |
//! | `REFRESHDEMANDVALUES()` | 50199–50270 | [`PopulationDemandEditor::refresh_demand_values`] |
//! | `SAVEDEMANDVALUES($TYPE)` | 50093–50155 | [`PopulationDemandEditor::save_demand_values`] |
//! | `DEMANDSUPPLYSUM($POPGUID)` | 50298–50326 | `DemandsDatabase::demand_supply_sum` / [`PopulationDemandEditor::demand_supply_sum`] |
//! | `RESIDENTSMAX($POPGUID, $SET)` | 50272–50297 | [`PopulationDemandEditor::residents_max`], [`PopulationDemandEditor::set_residents_max`], [`PopulationDemandEditor::set_selected_residents_max`] (71615–71625) |
//! | `GETLUXURYNEEDS` / `GETBASICNEEDS` / `GETBOTHNEEDS` | 72582–72669 | [`needs_for_index`], [`needs_for_guid`], [`parse_need_file`], [`GroupNeeds`], [`PopulationDemandEditor::needs_for_index`] |
//! | `ADDCONSUMER()` | 50156–50174 | [`PopulationDemandEditor::add_consumer`] |
//! | `DELCONSUMER()` | 50175–50194 | [`PopulationDemandEditor::delete_consumer`] |
//! | `RESETPOPULATION($ID)` | 50195–50198 (+ `XMLPATCH` 60209–60218) | [`PopulationDemandEditor::reset_population`] |
//! | `SAVEDEMANDDATA($FNAME1, $TYPE)` | 56238–56309 | [`build_demand_data_plan`] / [`PopulationDemandEditor::demand_data_plan`] / [`DemandDataPlan`] |
//! | `PRODPOPCREATE()` | 62981–63105 | form controls in `form_data.rs`; initial state in [`DemandControlsState`] |
//! | `PRODUCT_EDITOR` rate buttons / wheel | 71543–71603 | [`rate_button_delta`], [`wheel_delta`], [`PopulationDemandEditor::apply_rate_button`], [`PopulationDemandEditor::apply_wheel`], [`PopulationDemandEditor::adjust_amount`], [`PopulationDemandEditor::amount_colour`] |
//! | `PRODUCT_EDITOR` list click `$IDDBLCLK = 81811` | 71643–71654 | [`PopulationDemandEditor::select_population`] + [`PopulationDemandEditor::refresh_demand_values`] |
//! | `PRODUCT_EDITOR` resident max double-click | 71615–71625 | [`PopulationDemandEditor::set_selected_residents_max`] |
//! | `PRODUCT_EDITOR` amount colour double-click | 71626–71637 | [`PopulationDemandEditor::amount_colour`] |
//! | `$DEFPOPULATION` (`CREATE` → `UPDATE` → `SHOW`) | 71704–71710 | [`PopulationDemandEditor::open_preview`], [`PopulationDemandEditor::update_preview`], [`PopulationDemandEditor::preview_state`] |
//! | `UPDATEDEMANDPREVIEW` / `CHECKDEMANDPREVIEW` / `CREATEDEMANDPREVIEW` | 74938–75057 | `demand_ui::DemandPreviewPanel` (preview refresh after `SAVEDEMANDVALUES`, 50149, via [`PopulationDemandEditor::update_preview`]) |
//! | `_STARTUP` population copy | 42964–42968 | [`PopulationDemandEditor::ensure_population_copy`] (called by `refresh_demand`) |
//! | `SAVEPRODUCT` demand block | 56176 (`SAVEDEMANDDATA`) | [`PopulationDemandEditor::demand_data_plan`] → [`DemandDataPlan::to_fragment_xml`] |
//!
//! Shared globals / tables from the same source: `$POPPOPULATIONGUIDS`,
//! `$POPPOPULATIONFILENAMES`, `$POPBUILDINGSFILENAME` (38141–38144),
//! `$POP_XMLTAGS[32]` (38160), `$POPVAL_*` enum (38161), `$ARRNEEDFILES[20]`
//! (39100), `$FRESIDENTS[32]` (39102), `$DEFPOPULATION` (39141, 57691,
//! 71704), `$COL_BACKCOLOR` (38611), `$COL_YELLOW` (38609), `$COL_RED`
//! (38603), `$COL_GREEN` (38605), `$COL_SHADE` (38610), `$CISABSTRACT`
//! (`_ISCHECKED($CISABSTRACT)` 50111 / 50117 / 50238).
//!
//! # How the Product editor should call it
//!
//! ```no_run
//! use modtool_gui::demand_ui::DemandLayout;
//! use modtool_gui::form::Lang;
//! use modtool_gui::product_demand::PopulationDemandEditor;
//! use modtool_gui::resources::Resources;
//!
//! # fn demo(app_dir: &std::path::Path, resources: &Resources, product_guid: &str,
//! #         list_selection: Option<&str>, is_abstract: bool, preview: &mut Option<modtool_gui::demand_ui::DemandPreviewPanel>) {
//! let mut demand = PopulationDemandEditor::new(DemandLayout::new(app_dir));
//! demand.reload_texts(resources, Lang::English);
//! demand.set_product_guid(product_guid);
//! demand.set_abstract(is_abstract);
//!
//! // LOADPRODUCTXML_INTERNAL → REFRESHDEMAND(0) (50421):
//! if let Ok(report) = demand.refresh_demand() {
//!     // rebuild $PRODPOP_LRESIDENTSLIST from report.rows (Name | GUID |
//!     // Curr./Max., colours report.rows[i].colour, column widths
//!     // report.column_widths = [80, 0, 80], select report.selected_population)
//!     let _ = report.rows.len();
//! }
//!
//! // List click ($IDDBLCLK = 81811, 71643–71654):
//! if let Some(guid) = list_selection {
//!     demand.select_population(guid);
//!     if let Ok(view) = demand.refresh_demand_values() {
//!         // $PRODPOPLABELS[0] = view.category.label(lang);
//!         // $PRODPOPVALUES[1..9] = view.values.get(1..9);
//!         // enable labels/values 1..9 from view.controls.inputs_enabled,
//!         // $PRODPOPVALUES[1] from view.controls.amount_enabled,
//!         // images from view.controls.rate_*_image / delete_image.
//!         let _ = view.category.label_key();
//!     }
//! }
//!
//! // $DEFPOPULATION (71704–71709): CREATE + UPDATE(selected) + SHOW.
//! if preview.is_none() {
//!     if let Ok(panel) = demand.open_preview(std::ptr::null_mut(), Lang::English, resources) {
//!         *preview = Some(panel);
//!     }
//! } else {
//!     let _ = demand.update_preview(preview.as_mut().unwrap());
//! }
//!
//! // Rate buttons / wheel (71543–71603): adjust + SAVEDEMANDVALUES(0).
//! if let Some(_amount) = demand.apply_rate_button("$PRODPOP_BTRATEDOWN1", false) {
//!     if let Ok(saved) = demand.save_demand_values() {
//!         let _ = saved.preview_population; // call update_preview afterwards (50149)
//!     }
//! }
//!
//! // Export ($DEFEXPORT 71753 → SAVEPRODUCT 56176 SAVEDEMANDDATA):
//! if let Ok(plan) = demand.demand_data_plan() {
//!     let _demand_modops = plan.to_fragment_xml();
//! }
//! # }
//! ```
//!
//! Event order reproduced from `PRODUCT_EDITOR`:
//!
//! * `$PRODPOP_BTADDCONSUMER`: QuickLoad result → [`add_consumer`]
//!   (includes `SAVEDEMANDVALUES`), then [`refresh_demand`] (71673–71675).
//! * `$PRODPOP_BTDELCONSUMER`: [`delete_consumer`], then
//!   [`refresh_demand_values`] (71676–71678).
//! * `$PRODPOP_BTRESETCONSUMER`: [`reset_population`], then
//!   [`refresh_demand`] + [`refresh_demand_values`] (71679–71688); the
//!   intermediate `UPDATEBUILDMENUS("", "", 1)` belongs to the build-menu
//!   backend.
//! * `$PRODPOP_BTHELP`: opens the help anchor `#demands` (not part of this
//!   module).
//! * List double-click `$IDDBLCLK = 952`: [`set_selected_residents_max`]
//!   (71619–71622); `$IDDBLCLK = 951`: `save_demand_values` then
//!   [`amount_colour`] on `$PRODPOPVALUES[$POPVAL_AMOUNT]` (71626–71637).
//! * `SAVEDEMANDVALUES` refreshes the open preview panel with the selected
//!   population (`UPDATEDEMANDPREVIEW($ID)`, 50149) and sets
//!   `$PRODPOPLABELS[0]` from the `Basics`/`Luxury` rule (50150–50154): call
//!   [`update_preview`] and `form.set_text("$PRODPOPLABELS[0]", category.label(lang))`.
//!
//! # Fixed legacy defects / deliberate deviations
//!
//! 1. **Division by zero / non-numeric `Amount`** — `REFRESHDEMANDVALUES`
//!    (`Round(1 / $VAL[1])`, 50256–50258) and `SAVEDEMANDVALUES`
//!    (`StringFormat("%1.8f", 1 / GUICtrlRead(...))`, 50113–50115) divide by
//!    the Amount field. An empty, zero or non-numeric value aborts AutoIt or
//!    yields garbage. The port returns `None` from
//!    [`amount_display_value`]/[`amount_save_value`]: the display field is
//!    left empty with a note, and saving removes `<Amount>` (with a note)
//!    instead of crashing.
//! 2. **`SAVEDEMANDVALUES` / `REFRESHDEMANDVALUES` / `DELCONSUMER` with no
//!    selected population (or an unknown population / empty product GUID)** —
//!    the original builds XPath strings such as `GUID=` / `Product=` from the
//!    empty selection and silently creates/deletes nothing (or errors inside
//!    MSXML). The port returns a descriptive `Err` and stores it in
//!    [`PopulationDemandEditor::last_error`].
//! 3. **`ADDCONSUMER` cleared only `$PRODPOPVALUES[0..8]`** (50166–50168) —
//!    the hidden `$PRODPOPVALUES[9]` (`RequiredToBeBuilding`, created at
//!    −300,−300) kept the previously loaded value and leaked it into the
//!    newly added population item. The port clears all nine inputs
//!    ([`DemandInputValues::clear`]) before applying the `HappinessValue=5`
//!    (and non-abstract `Amount=3600`) defaults (see [`add_consumer`]'s
//!    notes).
//! 4. **`ADDCONSUMER` partial adds** — the original loop inserts rows and
//!    returns on the first GUID already present, leaving earlier GUIDs of the
//!    same QuickLoad result half-added. The port pre-checks all GUIDs: any
//!    duplicate aborts the add with `added = []` and `duplicates` filled,
//!    nothing mutated.
//! 5. **`REFRESHDEMAND` amount side effect without the Tourists rule
//!    (50347–50349)** — while scanning fields it writes
//!    `Round(1 / Amount)` into `$PRODPOPVALUES[$POPVAL_AMOUNT]` for every
//!    matching population, without the `601379` ×20 display factor used by
//!    `REFRESHDEMANDVALUES`, and the value left behind comes from the last
//!    matching population in `$POPPOPULATIONGUIDS` order. That behaviour is
//!    preserved 1:1 and surfaced as `amount_override` in
//!    [`DemandRefreshReport`]; callers run [`refresh_demand_values`] after
//!    the refresh exactly like the source does at 71686–71687.
//! 6. **`REFRESHDEMAND` / `SAVEDEMANDVALUES` still rewrite moved fields** —
//!    `_XMLREPLACE` (54366–54369) is delete + append, so every non-empty
//!    `$POP_XMLTAGS[1..9]` field is re-appended in tag order at the end of
//!    its `<Item>`. The port performs the same remove + append so the field
//!    order matches the original output; untouched populations, other items,
//!    comments and unknown children are preserved byte-for-byte (tolerant DOM)
//!    instead of the original full-file `BEAUTIFYXML` rewrite.
//! 7. **No external `BeautifyXML.exe` / `xmltest.exe`** — writes are atomic
//!    via a temp sibling + rename (symlink/reparse points refused) and keep
//!    the original formatting; `RESETPOPULATION` uses the in-process
//!    [`modtool_features::buildmenu::apply_menu_modops`] patcher instead of
//!    `xmltest.exe` and reports `ops_applied = 0` instead of failing silently.
//! 8. **`RESETPOPULATION` source lookup** — the auto-generated `_tAll`
//!    fallback of `FILENAMEWILD` cannot match the literal `" *"` pattern in
//!    `EditorFiles/PopulationLevel7/org/<GUID> *.xml`; only the real folder is
//!    searched, matching the shipped layout (the `org` directory is empty in
//!    the recovered 5.5 distribution, so `reset_population` returns an
//!    explicit "no reset file" error unless the caller's layout provides one).
//!    The plain-file-first rule of `FILENAMEWILD` (skip `_MOD].xml`) is kept;
//!    the optional `$G_PREFER_MODS` override (48439–48442) is not applied.
//! 9. **`GETLUXURYNEEDS` / `GETBASICNEEDS` / `GETBOTHNEEDS` source files** —
//!    the original reads line files `EditorFiles/PopulationLevel7/<file>`
//!    that are absent from the shipped distribution (empty `org` only). When
//!    such a file exists the port parses it with the exact original line
//!    scanner ([`parse_need_file`]); otherwise it evaluates the same rules on
//!    `Temp/Population/000000 [Demands].xml` via [`DemandsDatabase`]
//!    (documented fallback, identical to `demand_ui` deviation 14).
//! 10. **`Amount`/field text is trimmed** on save (`" 7 "` → `"7"`), and empty
//!     fields delete the child element instead of writing an empty tag.
//! 11. **`SAVEDEMANDDATA` with an unreadable working demands file** returns
//!     an `Err`; the original skipped the per-population ModOps silently and
//!     still emitted the `add`/`remove` ops for unlisted populations, which
//!     would wipe the product from every population in-game.
//! 12. **XML output** — [`DemandDataPlan::to_fragment_xml`] generates
//!     well-formed UTF-8 XML with escaped attribute/text values and
//!     XML-1.0-sanitised comments (the original built raw concatenated strings
//!     through MSXML DOM calls; the ModOp types/GUIDs/paths/field order are
//!     identical).
//! 13. **No message boxes / sleeps** — errors are returned as
//!     `Result`/`last_error`; the 40 ms rate-button repeat sleeps
//!     (71573–71595) are not part of the pure state changes (`adjust_amount`
//!     returns the new value immediately).

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::buildmenu::apply_menu_modops;
use windows_sys::Win32::Foundation::HWND;

use crate::demand_ui::{
    self, DemandLayout, DemandPreviewPanel, DemandPreviewUpdate, DemandsDatabase, POP_XML_TAGS,
    POPULATION_GUIDS, POPVAL_AMOUNT, POPVAL_FULLWEIGHTPOPULATIONCOUNT, POPVAL_HAPPINESSVALUE,
    POPVAL_HEATVALUE, POPVAL_MONEYVALUE, POPVAL_NOWEIGHTPOPULATIONCOUNT, POPVAL_REQUIREDFLOORLEVEL,
    POPVAL_SUPPLYWEIGHT, PopulationCopyReport, PopulationInput, SupplyBalance,
};
use crate::form::{Lang, translate};
use crate::resources::Resources;
use crate::texts::GameTexts;

// ---------------------------------------------------------------------------
// Constants (AutoIt globals / Product form variables)
// ---------------------------------------------------------------------------

/// `$PRODPOP_LRESIDENTSLIST` (63073 / form I0197).
pub const PRODPOP_LIST_VAR: &str = "$PRODPOP_LRESIDENTSLIST";
/// `$PRODPOPVALUES[0..9]` variables (62996, 63009, 63022 … 63065).
pub const PRODPOP_VALUE_VARS: [&str; 10] = [
    "$PRODPOPVALUES[0]",
    "$PRODPOPVALUES[1]",
    "$PRODPOPVALUES[2]",
    "$PRODPOPVALUES[3]",
    "$PRODPOPVALUES[4]",
    "$PRODPOPVALUES[5]",
    "$PRODPOPVALUES[6]",
    "$PRODPOPVALUES[7]",
    "$PRODPOPVALUES[8]",
    "$PRODPOPVALUES[9]",
];
/// `$PRODPOPLABELS[0..9]` variables (62993, 63000, 63020 … 63064; label 0 is
/// the `Basics`/`Luxury`/`Select a population` caption).
pub const PRODPOP_LABEL_VARS: [&str; 10] = [
    "$PRODPOPLABELS[0]",
    "$PRODPOPLABELS[1]",
    "$PRODPOPLABELS[2]",
    "$PRODPOPLABELS[3]",
    "$PRODPOPLABELS[4]",
    "$PRODPOPLABELS[5]",
    "$PRODPOPLABELS[6]",
    "$PRODPOPLABELS[7]",
    "$PRODPOPLABELS[8]",
    "$PRODPOPLABELS[9]",
];
/// Rate button + image names (63005–63016, 63099–63102, 71564–71597).
pub const PRODPOP_RATE_DOWN1_VAR: &str = "$PRODPOP_BTRATEDOWN1";
pub const PRODPOP_RATE_DOWN2_VAR: &str = "$PRODPOP_BTRATEDOWN2";
pub const PRODPOP_RATE_UP1_VAR: &str = "$PRODPOP_BTRATEUP1";
pub const PRODPOP_RATE_UP2_VAR: &str = "$PRODPOP_BTRATEUP2";
/// Other `$PRODPOP_*` buttons (63080–63091).
pub const PRODPOP_ADD_VAR: &str = "$PRODPOP_BTADDCONSUMER";
pub const PRODPOP_DELETE_VAR: &str = "$PRODPOP_BTDELCONSUMER";
pub const PRODPOP_RESET_VAR: &str = "$PRODPOP_BTRESETCONSUMER";
pub const PRODPOP_HELP_VAR: &str = "$PRODPOP_BTHELP";

/// `$COL_BACKCOLOR` (38611).
pub const COL_BACKCOLOR: i32 = 14_340_007;
/// `$COL_YELLOW` (38609) — `SUM > MAX` rows.
pub const COL_YELLOW: i32 = 15_843_084;
/// `$COL_RED` (38603) — `SUM < MAX` rows.
pub const COL_RED: i32 = 15_769_760;
/// `$COL_GREEN` (38605) — amount colour for `Int(amount) >= 8000`.
pub const COL_GREEN: i32 = 10_547_360;
/// `$COL_SHADE` (38610) — `$PRODPOP_LRESIDENTSLIST` background (63075).
pub const COL_SHADE: i32 = 14_735_028;

/// Resident list columns (`GUI_TRANSLATE("Name|GUID|Curr./Max.")`, 63073)
/// and widths 80 / 0 / 80 (63076–63078, 50364–50366).
pub const RESIDENT_LIST_COLUMNS: [&str; 3] = ["Name", "GUID", "Curr./Max."];
pub const RESIDENT_LIST_COLUMN_WIDTHS: [i32; 3] = [80, 0, 80];

/// `$ARRNEEDFILES[20]` (39100) — `GETLUXURYNEEDS`/`GETBASICNEEDS` index
/// order (0-based `$POPULATION` index).
pub const NEED_FILES: [&str; 13] = [
    "15000000 [Bauern].xml",
    "15000001 [Arbeiter].xml",
    "15000002 [Handwerker].xml",
    "15000003 [Ingenieure].xml",
    "15000004 [Investoren].xml",
    "118745 [Gelehrte].xml",
    "15000005 [Jornaleros].xml",
    "15000006 [Obreros].xml",
    "112642 [Entdecker].xml",
    "112643 [Techniker].xml",
    "114329 [Hirten].xml",
    "114330 [Aelteste].xml",
    "601379 [Touristen].xml",
];
/// Population GUIDs in `$ARRNEEDFILES` order (note: `601379` Tourists is
/// index 12 here but index 6 in `$POPPOPULATIONGUIDS`).
pub const NEED_POPULATION_GUIDS: [&str; 13] = [
    "15000000", "15000001", "15000002", "15000003", "15000004", "118745", "15000005", "15000006",
    "112642", "112643", "114329", "114330", "601379",
];

/// Tourists population GUID (`$ID = 601379`, 50112 / 50255) with the ×20
/// consumption-rate display factor.
pub const TOURIST_POPULATION_GUID: &str = "601379";
/// `GUICtrlRead($PRODPOPVALUES[$Q]) / 20` (50113) / `Round(1 / $VAL) * 20`
/// (50256).
pub const TOURIST_AMOUNT_FACTOR: f64 = 20.0;

/// Active rate-button images (63005–63016).
pub const RATE_IMAGE_DOWN1: &str = "bt_down1.bmp";
pub const RATE_IMAGE_DOWN2: &str = "bt_down2.bmp";
pub const RATE_IMAGE_UP1: &str = "bt_up1.bmp";
pub const RATE_IMAGE_UP2: &str = "bt_up2.bmp";
/// Disabled rate-button images (63099–63102, 50213–50216).
pub const RATE_IMAGE_DOWN1_DISABLED: &str = "bt_down1_d.bmp";
pub const RATE_IMAGE_DOWN2_DISABLED: &str = "bt_down2_d.bmp";
pub const RATE_IMAGE_UP1_DISABLED: &str = "bt_up1_d.bmp";
pub const RATE_IMAGE_UP2_DISABLED: &str = "bt_up2_d.bmp";
/// Delete-consumer images (63083, 63104, 50218, 50227).
pub const IMAGE_DELETE: &str = "bt_delete.bmp";
pub const IMAGE_DELETE_DISABLED: &str = "bt_delete_d.bmp";

/// Rate button → amount delta (71564–71597): DOWN2 +10, DOWN1 +1, UP1 −1,
/// UP2 −10 (`$FLOAT` is the displayed consumption rate; higher = lower
/// consumption).
pub const RATE_BUTTON_DELTAS: [(&str, i64); 4] = [
    (PRODPOP_RATE_DOWN2_VAR, 10),
    (PRODPOP_RATE_DOWN1_VAR, 1),
    (PRODPOP_RATE_UP1_VAR, -1),
    (PRODPOP_RATE_UP2_VAR, -10),
];

// ---------------------------------------------------------------------------
// Small numeric / XML helpers
// ---------------------------------------------------------------------------

/// AutoIt numeric-prefix conversion (`"3600abc"` → `3600`, `".5"` → `0.5`,
/// `""` → `None`).
fn parse_autoit_number(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bytes = trimmed.as_bytes();
    let mut index = 0usize;
    if matches!(bytes[0], b'+' | b'-') {
        index = 1;
    }
    let mut digits = false;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
        digits = true;
    }
    if index < bytes.len() && bytes[index] == b'.' {
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
            digits = true;
        }
    }
    if !digits {
        return None;
    }
    if index < bytes.len() && matches!(bytes[index], b'e' | b'E') {
        let mut probe = index + 1;
        if probe < bytes.len() && matches!(bytes[probe], b'+' | b'-') {
            probe += 1;
        }
        let start = probe;
        while probe < bytes.len() && bytes[probe].is_ascii_digit() {
            probe += 1;
        }
        if probe > start {
            index = probe;
        }
    }
    trimmed[..index].parse::<f64>().ok()
}

fn autoit_int(text: &str) -> i64 {
    match parse_autoit_number(text) {
        Some(value) if value.is_finite() => value.trunc() as i64,
        _ => 0,
    }
}

/// AutoIt `Round()` for a finite `f64` (nearest integer, ties away from
/// zero).
pub fn autoit_round(value: f64) -> i64 {
    if !value.is_finite() {
        return 0;
    }
    if value >= 0.0 {
        (value + 0.5).floor() as i64
    } else {
        (value - 0.5).ceil() as i64
    }
}

fn format_autoit_number(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_owned();
    }
    if value.fract() == 0.0 && value.abs() < 9.0e15 {
        format!("{}", value as i64)
    } else {
        let mut text = format!("{value:.10}");
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
        text
    }
}

/// `REFRESHDEMANDVALUES` / `REFRESHDEMAND` display conversion of an
/// `<Amount>` value: `Round(1 / Amount)` — and for Tourists (`601379`)
/// `Round(1 / Amount) * 20` in `REFRESHDEMANDVALUES` (50254–50259).
///
/// Pass `population_guid = ""` for the `REFRESHDEMAND` quirk (50347–50349),
/// which never applies the ×20 factor. Returns `None` for empty, zero,
/// non-numeric or non-finite amounts (fixed defect: original divide-by-zero).
pub fn amount_display_value(amount: &str, population_guid: &str) -> Option<String> {
    let value = parse_autoit_number(amount)?;
    if !value.is_finite() || value == 0.0 {
        return None;
    }
    let base = autoit_round(1.0 / value);
    let result = if population_guid.trim() == TOURIST_POPULATION_GUID {
        base.saturating_mul(TOURIST_AMOUNT_FACTOR as i64)
    } else {
        base
    };
    Some(result.to_string())
}

/// `SAVEDEMANDVALUES` conversion of the consumption-rate input to
/// `<Amount>`: `StringFormat("%1.8f", 1 / value)` — and for Tourists
/// `StringFormat("%1.8f", 1 / (value / 20))` (50111–50116). Returns `None`
/// for empty, zero, non-numeric or non-finite input (fixed defect: the
/// caller removes `<Amount>` instead of dividing by zero).
pub fn amount_save_value(value: &str, population_guid: &str) -> Option<String> {
    let rate = parse_autoit_number(value)?;
    if !rate.is_finite() || rate == 0.0 {
        return None;
    }
    let divisor = if population_guid.trim() == TOURIST_POPULATION_GUID {
        rate / TOURIST_AMOUNT_FACTOR
    } else {
        rate
    };
    if divisor == 0.0 || !divisor.is_finite() {
        return None;
    }
    Some(format!("{:.8}", 1.0 / divisor))
}

fn balance_of(sum: i64, max: i64) -> SupplyBalance {
    if sum > max {
        SupplyBalance::Over
    } else if sum < max {
        SupplyBalance::Under
    } else {
        SupplyBalance::Equal
    }
}

fn row_colour_for_refresh(balance: SupplyBalance) -> Option<i32> {
    // REFRESHDEMAND 50357–50361: yellow when SUM > MAX, red when SUM < MAX;
    // equal rows keep the list background.
    match balance {
        SupplyBalance::Over => Some(COL_YELLOW),
        SupplyBalance::Under => Some(COL_RED),
        SupplyBalance::Equal => None,
    }
}

fn row_colour_after_save(balance: SupplyBalance) -> i32 {
    // SAVEDEMANDVALUES 50136–50145.
    match balance {
        SupplyBalance::Over => COL_YELLOW,
        SupplyBalance::Under => COL_RED,
        SupplyBalance::Equal => COL_BACKCOLOR,
    }
}

/// `//Asset` elements (including a root `<Asset>`), in document order.
fn assets(doc: &Document) -> Vec<NodeId> {
    match doc.root_element() {
        Some(root) => std::iter::once(root)
            .filter(|id| doc.name(*id) == Some("Asset"))
            .chain(doc.descendants_named(doc.root(), "Asset"))
            .collect(),
        None => Vec::new(),
    }
}

/// First `<Asset>` whose `Values/Standard/GUID` equals `guid` (the first
/// asset wins on duplicates, matching `_XMLGETVALUE` / `DemandsDatabase`).
fn find_asset_by_guid(doc: &Document, guid: &str) -> Option<NodeId> {
    let wanted = guid.trim();
    assets(doc).into_iter().find(|asset| {
        doc.path_text(*asset, &["Values", "Standard", "GUID"])
            .is_some_and(|text| text.trim() == wanted)
    })
}

/// First `<Item>` under `inputs` whose `<Product>` equals `product_guid`.
fn find_item(doc: &Document, inputs: NodeId, product_guid: &str) -> Option<NodeId> {
    let wanted = product_guid.trim();
    doc.children_named(inputs, "Item").find(|item| {
        doc.child_text(*item, "Product")
            .is_some_and(|text| text.trim() == wanted)
    })
}

fn ensure_child(doc: &mut Document, parent: NodeId, name: &str) -> Result<NodeId, String> {
    if let Some(existing) = doc.child(parent, name) {
        return Ok(existing);
    }
    let element = doc
        .new_element(name)
        .map_err(|error| format!("XML error creating <{name}>: {error}"))?;
    doc.append_child(parent, element)
        .map_err(|error| format!("XML error appending <{name}>: {error}"))?;
    Ok(element)
}

fn append_leaf(
    doc: &mut Document,
    parent: NodeId,
    name: &str,
    text: &str,
) -> Result<NodeId, String> {
    let element = doc
        .new_element(name)
        .map_err(|error| format!("XML error creating <{name}>: {error}"))?;
    if !text.is_empty() {
        let text_node = doc.new_text(text);
        doc.append_child(element, text_node)
            .map_err(|error| format!("XML error filling <{name}>: {error}"))?;
    }
    doc.append_child(parent, element)
        .map_err(|error| format!("XML error appending <{name}>: {error}"))?;
    Ok(element)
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

/// Atomic write (temp sibling + rename) that refuses symlinks / reparse
/// points, like `demand_ui`'s writer.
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
// Read-side field access (PopulationInput)
// ---------------------------------------------------------------------------

/// Raw text of the `$POP_XMLTAGS[index]` field of a parsed `PopulationInput`
/// (`None` when the element is absent; `Some("")` when present but empty).
pub fn input_field(input: &PopulationInput, index: usize) -> Option<&str> {
    match index {
        POPVAL_AMOUNT => input.amount.as_deref(),
        POPVAL_SUPPLYWEIGHT => input.supply_weight.as_deref(),
        POPVAL_MONEYVALUE => input.money_value.as_deref(),
        POPVAL_HAPPINESSVALUE => input.happiness_value.as_deref(),
        POPVAL_FULLWEIGHTPOPULATIONCOUNT => input.full_weight_population_count.as_deref(),
        POPVAL_NOWEIGHTPOPULATIONCOUNT => input.no_weight_population_count.as_deref(),
        POPVAL_HEATVALUE => input.heat_value.as_deref(),
        POPVAL_REQUIREDFLOORLEVEL => input.required_floor_level.as_deref(),
        9 => input.required_to_be_building.as_deref(),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Data types
// ---------------------------------------------------------------------------

/// `$PRODPOPLABELS[0]` caption (`Select a population`, `Basics`, `Luxury`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DemandCategory {
    /// No population row selected (50206, `PRODPOPCREATE` 63092).
    SelectPopulation,
    /// `HappinessValue` empty (50268–50269) / `HappinessValue = "" And
    /// SupplyWeight <> ""` after save (50150–50151).
    Basics,
    /// Otherwise (50152–50153, 50266–50267).
    Luxury,
}

impl DemandCategory {
    /// `GUI_TRANSLATE` key of the caption.
    pub const fn label_key(self) -> &'static str {
        match self {
            DemandCategory::SelectPopulation => "Select a population",
            DemandCategory::Basics => "Basics",
            DemandCategory::Luxury => "Luxury",
        }
    }

    /// Localized caption (`GUI_TRANSLATE`).
    pub fn label(self, lang: Lang) -> String {
        translate(lang, self.label_key())
    }
}

/// The nine editable `$PRODPOPVALUES[1..9]` inputs, in `$POP_XMLTAGS` order
/// (index 0 / `$PRODPOPVALUES[0]` is the hidden input at −500,414; the source
/// only loads the product GUID into it in `REFRESHDEMANDVALUES` and never
/// reads it in `SAVEDEMANDVALUES`, so it is not tracked).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DemandInputValues {
    /// Index 1 — `Amount` (the GUI shows the consumption rate `1 / Amount`,
    /// 50111–50116 / 50254–50259).
    pub amount: String,
    /// Index 2 — `SupplyWeight`.
    pub supply_weight: String,
    /// Index 3 — `MoneyValue`.
    pub money_value: String,
    /// Index 4 — `HappinessValue`.
    pub happiness_value: String,
    /// Index 5 — `FullWeightPopulationCount`.
    pub full_weight_population_count: String,
    /// Index 6 — `NoWeightPopulationCount`.
    pub no_weight_population_count: String,
    /// Index 7 — `HeatValue`.
    pub heat_value: String,
    /// Index 8 — `RequiredFloorLevel`.
    pub required_floor_level: String,
    /// Index 9 — `RequiredToBeBuilding` (hidden input at −300,−300).
    pub required_to_be_building: String,
}

impl DemandInputValues {
    /// Value by `$POPVAL_*` index (`0` / out of range → `""`).
    pub fn get(&self, index: usize) -> &str {
        match index {
            POPVAL_AMOUNT => &self.amount,
            POPVAL_SUPPLYWEIGHT => &self.supply_weight,
            POPVAL_MONEYVALUE => &self.money_value,
            POPVAL_HAPPINESSVALUE => &self.happiness_value,
            POPVAL_FULLWEIGHTPOPULATIONCOUNT => &self.full_weight_population_count,
            POPVAL_NOWEIGHTPOPULATIONCOUNT => &self.no_weight_population_count,
            POPVAL_HEATVALUE => &self.heat_value,
            POPVAL_REQUIREDFLOORLEVEL => &self.required_floor_level,
            9 => &self.required_to_be_building,
            _ => "",
        }
    }

    /// Set the value at `$POPVAL_*` index 1..=9 (`false` for index 0 /
    /// out-of-range).
    pub fn set(&mut self, index: usize, value: impl Into<String>) -> bool {
        let value = value.into();
        match index {
            POPVAL_AMOUNT => self.amount = value,
            POPVAL_SUPPLYWEIGHT => self.supply_weight = value,
            POPVAL_MONEYVALUE => self.money_value = value,
            POPVAL_HAPPINESSVALUE => self.happiness_value = value,
            POPVAL_FULLWEIGHTPOPULATIONCOUNT => self.full_weight_population_count = value,
            POPVAL_NOWEIGHTPOPULATIONCOUNT => self.no_weight_population_count = value,
            POPVAL_HEATVALUE => self.heat_value = value,
            POPVAL_REQUIREDFLOORLEVEL => self.required_floor_level = value,
            9 => self.required_to_be_building = value,
            _ => return false,
        }
        true
    }

    /// Clear `$PRODPOPVALUES[0..8]` plus the hidden `[9]`
    /// (`RequiredToBeBuilding`; fixed defect, see module header).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// All values are empty.
    pub fn is_empty(&self) -> bool {
        self.amount.is_empty()
            && self.supply_weight.is_empty()
            && self.money_value.is_empty()
            && self.happiness_value.is_empty()
            && self.full_weight_population_count.is_empty()
            && self.no_weight_population_count.is_empty()
            && self.heat_value.is_empty()
            && self.required_floor_level.is_empty()
            && self.required_to_be_building.is_empty()
    }
}

/// Enable/disable state and images of the `$PRODPOP_*` controls as computed
/// by `REFRESHDEMANDVALUES` (50199–50270) / `PRODPOPCREATE` (63099–63104).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandControlsState {
    /// `$PRODPOPLABELS[1..9]` and `$PRODPOPVALUES[1..9]` enabled.
    pub inputs_enabled: bool,
    /// `$PRODPOPVALUES[$POPVAL_AMOUNT]` enabled (i.e. `$CISABSTRACT` is not
    /// checked and a population is selected).
    pub amount_enabled: bool,
    /// Rate pictures active (`bt_*` instead of `bt_*_d`).
    pub rate_buttons_enabled: bool,
    /// `$PRODPOP_BTDELCONSUMER` active (`bt_delete.bmp` vs
    /// `bt_delete_d.bmp`).
    pub delete_enabled: bool,
    pub rate_down1_image: &'static str,
    pub rate_down2_image: &'static str,
    pub rate_up1_image: &'static str,
    pub rate_up2_image: &'static str,
    pub delete_image: &'static str,
}

impl Default for DemandControlsState {
    fn default() -> Self {
        Self {
            inputs_enabled: false,
            amount_enabled: false,
            rate_buttons_enabled: false,
            delete_enabled: false,
            rate_down1_image: RATE_IMAGE_DOWN1_DISABLED,
            rate_down2_image: RATE_IMAGE_DOWN2_DISABLED,
            rate_up1_image: RATE_IMAGE_UP1_DISABLED,
            rate_up2_image: RATE_IMAGE_UP2_DISABLED,
            delete_image: IMAGE_DELETE_DISABLED,
        }
    }
}

/// One row of `$PRODPOP_LRESIDENTSLIST` (`Name | GUID | Curr./Max.`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandRow {
    /// Population GUID (column 1, written with column width 0 — hidden but
    /// readable through `_LVGETSELTEXT(..., 1)`).
    pub population_guid: String,
    /// `TEXTFORID(population_guid)` (column 0).
    pub name: String,
    /// `DEMANDSUPPLYSUM(population_guid)`.
    pub sum: i64,
    /// `RESIDENTSMAX(population_guid)`.
    pub max: i64,
    /// `sum` vs `max`.
    pub balance: SupplyBalance,
    /// Column 2 text: `"sum/max"` after `REFRESHDEMAND`, `"sum/max(!)"` when
    /// unbalanced after `SAVEDEMANDVALUES`.
    pub text: String,
    /// `GUICtrlSetBkColor($NEWITEM, …)` as data: `Some(COL_YELLOW)` /
    /// `Some(COL_RED)` after `REFRESHDEMAND`; `Some(COL_BACKCOLOR)` for equal
    /// rows and the row colours above after `SAVEDEMANDVALUES`; `None` =
    /// leave the list background (`$COL_SHADE`).
    pub colour: Option<i32>,
}

impl DemandRow {
    /// Three column cells for a ListView row.
    pub fn cells(&self) -> [&str; 3] {
        [&self.name, &self.population_guid, &self.text]
    }

    /// True when `sum == max`.
    pub fn is_balanced(&self) -> bool {
        self.balance == SupplyBalance::Equal
    }
}

/// Report of [`PopulationDemandEditor::refresh_demand`] (`REFRESHDEMAND`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandRefreshReport {
    /// Rows in `$POPPOPULATIONGUIDS` order (only populations whose
    /// `PopulationInputs` contain an item for the current product).
    pub rows: Vec<DemandRow>,
    /// Row selected after the refresh (`_GUICtrlListView_SetItemSelected(0)`,
    /// 50367); `None` when the list is empty.
    pub selected_population: Option<String>,
    /// Last `Round(1 / Amount)` written into `$PRODPOPVALUES[$POPVAL_AMOUNT]`
    /// while scanning (50347–50349, without the Tourists ×20 rule).
    pub amount_override: Option<String>,
    /// Column widths applied after the refresh (50364–50366): `[80, 0, 80]`.
    pub column_widths: [i32; 3],
    /// Non-fatal notes (e.g. missing building file for `RESIDENTSMAX`).
    pub warnings: Vec<String>,
}

/// Result of [`PopulationDemandEditor::refresh_demand_values`]
/// (`REFRESHDEMANDVALUES`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandValuesView {
    /// Selected population (`None` → `Select a population` state).
    pub population_guid: Option<String>,
    /// `$PRODPOPLABELS[0]` caption.
    pub category: DemandCategory,
    /// `$PRODPOPVALUES[1..9]` values.
    pub values: DemandInputValues,
    /// Enable/disable flags and button images.
    pub controls: DemandControlsState,
    /// Non-fatal notes (e.g. unconvertible `Amount`).
    pub notes: Vec<String>,
}

/// Report of [`PopulationDemandEditor::save_demand_values`]
/// (`SAVEDEMANDVALUES`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandSaveReport {
    /// Selected population GUID.
    pub population_guid: String,
    /// Product GUID (`$IGUID`).
    pub product_guid: String,
    /// A new `<Item>` was appended because no item for the product existed.
    pub item_created: bool,
    /// `$POP_XMLTAGS[1..9]` fields written (in tag order).
    pub fields_written: Vec<&'static str>,
    /// Fields removed because their input was empty (only tags that existed).
    pub fields_removed: Vec<&'static str>,
    /// Formatted `<Amount>` text written (`None` when abstract / cleared).
    pub amount_written: Option<String>,
    /// Rows after the `SUM/MAX(!)` recomputation (50130–50146).
    pub rows: Vec<DemandRow>,
    /// `$PRODPOPLABELS[0]` after the save (50147–50154).
    pub category: DemandCategory,
    /// Population passed to `UPDATEDEMANDPREVIEW($ID)` (50149).
    pub preview_population: Option<String>,
    /// The working demands file changed (bytes before != after).
    pub modified: bool,
    /// Size of the written working demands file.
    pub bytes_written: usize,
    /// Working demands file path.
    pub path: PathBuf,
    /// Non-fatal notes (e.g. Amount removed instead of dividing by zero).
    pub notes: Vec<String>,
}

/// Report of [`PopulationDemandEditor::add_consumer`] (`ADDCONSUMER`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandAddReport {
    /// GUIDs appended to the list (empty when aborted by a duplicate).
    pub added: Vec<String>,
    /// GUIDs already present in the list (non-empty → nothing added).
    pub duplicates: Vec<String>,
    /// Selected row after the add (last added GUID).
    pub selected_population: Option<String>,
    /// Result of the embedded `SAVEDEMANDVALUES(0)` (50173).
    pub save: Option<DemandSaveReport>,
    /// List rows.
    pub rows: Vec<DemandRow>,
    /// `$PRODPOPVALUES[1..9]` after the defaults (`HappinessValue = "5"`,
    /// non-abstract `Amount = "3600"`).
    pub values: DemandInputValues,
    /// `$PRODPOPLABELS[0]` after the save.
    pub category: DemandCategory,
    pub notes: Vec<String>,
}

/// Report of [`PopulationDemandEditor::delete_consumer`] (`DELCONSUMER`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandDeleteReport {
    /// Population removed from the list.
    pub population_guid: String,
    /// The `<Item>` was found and removed from the working demands XML.
    pub removed_from_xml: bool,
    /// New selected row index (`None` when the list became empty).
    pub selected_index: Option<usize>,
    /// New selected population GUID.
    pub selected_population: Option<String>,
    /// List rows after the removal.
    pub rows: Vec<DemandRow>,
    /// Control state for the new selection (apply after
    /// `refresh_demand_values` like 71678).
    pub controls: DemandControlsState,
    pub notes: Vec<String>,
}

/// Report of [`PopulationDemandEditor::reset_population`]
/// (`RESETPOPULATION` + `XMLPATCH`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandResetReport {
    pub population_guid: String,
    /// `EditorFiles/PopulationLevel7/org/<GUID> *.xml` used as patch.
    pub source_file: Option<PathBuf>,
    pub ops_seen: usize,
    pub ops_applied: usize,
    pub ops_skipped_no_match: usize,
    pub ops_skipped_unsupported: usize,
    /// Working demands file changed.
    pub changed: bool,
    pub warnings: Vec<String>,
}

/// `GETBASICNEEDS` / `GETLUXURYNEEDS` / `GETBOTHNEEDS` result.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupNeeds {
    /// `GETBASICNEEDS`: products with `SupplyWeight > 0` and numeric
    /// product GUID > 0.
    pub basic: Vec<String>,
    /// `GETLUXURYNEEDS`: products with `SupplyWeight = 0` (or absent) and
    /// numeric product GUID > 0.
    pub luxury: Vec<String>,
}

impl GroupNeeds {
    /// `GETBASICNEEDS` joined with `|`.
    pub fn basic_string(&self) -> String {
        self.basic.join("|")
    }

    /// `GETLUXURYNEEDS` joined with `|`.
    pub fn luxury_string(&self) -> String {
        self.luxury.join("|")
    }

    /// `GETBOTHNEEDS`: basic needs then luxury needs.
    pub fn both(&self) -> Vec<String> {
        let mut both = self.basic.clone();
        both.extend(self.luxury.iter().cloned());
        both
    }

    /// Exact `GETBOTHNEEDS` string: `$BASICARR & "|" & $LUXURYARR` (72667).
    pub fn both_string(&self) -> String {
        format!("{}|{}", self.basic_string(), self.luxury_string())
    }
}

/// State snapshot for the `$DEFPOPULATION` / `UPDATEDEMANDPREVIEW` glue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandPreviewState {
    pub product_guid: String,
    pub population_guid: Option<String>,
}

// ---------------------------------------------------------------------------
// NEEDS (GETLUXURYNEEDS / GETBASICNEEDS / GETBOTHNEEDS, 72582–72669)
// ---------------------------------------------------------------------------

/// `GETXMLVAL($LINE)` (47416–47424): text between the first `>` and the next
/// `<` after a leading-whitespace strip.
fn get_xml_val(line: &str) -> String {
    let stripped = line.trim_start();
    let Some(gt) = stripped.find('>') else {
        return String::new();
    };
    let rest = &stripped[gt + 1..];
    match rest.find('<') {
        Some(lt) => rest[..lt].to_owned(),
        None => String::new(),
    }
}

/// `XMLISTAGOPEN($LINE, $TAG)` (47425–47430).
fn is_tag_open(line: &str, tag: &str) -> bool {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    line.contains(&open) && !line.contains(&close)
}

/// `XMLISTAGCLOSE($LINE, $TAG)` (47431–47436).
fn is_tag_close(line: &str, tag: &str) -> bool {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    line.contains(&close) && !line.contains(&open)
}

/// Exact line-scanner of `GETBASICNEEDS`/`GETLUXURYNEEDS` over a
/// `EditorFiles/PopulationLevel7/<file>` line array: returns both lists in
/// file order. (The original runs two identical scanners; the port computes
/// both in one pass.)
pub fn parse_need_file(content: &str) -> GroupNeeds {
    let lines: Vec<&str> = content.lines().collect();
    let mut needs = GroupNeeds::default();
    let mut index = 0usize;
    while index < lines.len() {
        if is_tag_open(lines[index], "PopulationInputs") {
            loop {
                index += 1;
                if index >= lines.len() {
                    break;
                }
                if is_tag_close(lines[index], "PopulationInputs") {
                    break;
                }
                if is_tag_open(lines[index], "Item") {
                    let mut supply: f64 = 0.0;
                    let mut product: f64 = 0.0;
                    let mut product_raw = String::new();
                    loop {
                        index += 1;
                        if index >= lines.len() {
                            break;
                        }
                        let line = lines[index];
                        if is_tag_close(line, "Item") {
                            break;
                        }
                        if line.contains("<SupplyWeight>") {
                            supply = parse_autoit_number(&get_xml_val(line)).unwrap_or(0.0);
                        } else if line.contains("<Product>") {
                            let value = get_xml_val(line);
                            product = parse_autoit_number(&value).unwrap_or(0.0);
                            product_raw = value;
                        }
                    }
                    if supply > 0.0 && product > 0.0 {
                        needs.basic.push(product_raw.clone());
                    }
                    if supply == 0.0 && product > 0.0 {
                        needs.luxury.push(product_raw);
                    }
                }
            }
        }
        index += 1;
    }
    needs
}

/// Population GUID for a `GET*NEEDS` `$POPULATION` index (0..12, in
/// `$ARRNEEDFILES` order).
pub fn population_guid_for_need_index(index: usize) -> Option<&'static str> {
    NEED_POPULATION_GUIDS.get(index).copied()
}

/// `GET*NEEDS` index of a population GUID in `$ARRNEEDFILES` order.
pub fn population_need_index(population_guid: &str) -> Option<usize> {
    let wanted = population_guid.trim();
    NEED_POPULATION_GUIDS
        .iter()
        .position(|guid| *guid == wanted)
}

/// `GETBASICNEEDS`/`GETLUXURYNEEDS`/`GETBOTHNEEDS($POPULATION)` where
/// `$POPULATION` is the 0-based `$ARRNEEDFILES` index (72582–72669).
///
/// If `EditorFiles/PopulationLevel7/<file>` exists in `layout`, it is parsed
/// with the exact line scanner ([`parse_need_file`]); otherwise the rules are
/// evaluated on the working `Temp/Population/000000 [Demands].xml` database
/// (the shipped distribution has no PopulationLevel7 line files). Out-of-range
/// indices return empty lists like the original `FileReadToArray` error path.
pub fn needs_for_index(
    layout: &DemandLayout,
    population_index: usize,
) -> Result<GroupNeeds, String> {
    let (Some(file), Some(guid)) = (
        NEED_FILES.get(population_index),
        NEED_POPULATION_GUIDS.get(population_index),
    ) else {
        return Ok(GroupNeeds::default());
    };
    let legacy = layout.editor_files().join("PopulationLevel7").join(file);
    if legacy.is_file() {
        let content = fs::read_to_string(&legacy)
            .map_err(|error| format!("cannot read {}: {error}", legacy.display()))?;
        return Ok(parse_need_file(&content));
    }
    let path = layout.working_demands_path();
    let db = DemandsDatabase::load(&path)?;
    Ok(GroupNeeds {
        basic: db.basic_needs(guid),
        luxury: db.luxury_needs(guid),
    })
}

/// GUID variant of [`needs_for_index`] (used by the Item editor callers
/// 73125/73189/73234–73267 after resolving their index/file).
pub fn needs_for_guid(layout: &DemandLayout, population_guid: &str) -> Result<GroupNeeds, String> {
    let guid = population_guid.trim();
    if let Some(index) = population_need_index(guid) {
        return needs_for_index(layout, index);
    }
    let path = layout.working_demands_path();
    let db = DemandsDatabase::load(&path)?;
    Ok(GroupNeeds {
        basic: db.basic_needs(guid),
        luxury: db.luxury_needs(guid),
    })
}

// ---------------------------------------------------------------------------
// SAVEDEMANDDATA plan (56238–56309)
// ---------------------------------------------------------------------------

/// One ModOp of [`DemandDataPlan`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandDataModOp {
    /// `Type` attribute (`addnextsibling`, `add`, `remove`, `replace`).
    pub op_type: &'static str,
    /// `GUID` attribute (population GUID).
    pub guid: String,
    /// `Path` attribute.
    pub path: String,
    /// `<Item>` child (absent for `remove` ops).
    pub item: Option<DemandDataItem>,
}

/// `<Item>` payload of a [`DemandDataModOp`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandDataItem {
    /// `<Product>` text (product GUID, or `999999999` for the placeholder).
    pub product: String,
    /// XML comment after `<Item>` (`TEXTFORID($PRODGUID)`, 56287).
    pub comment: Option<String>,
    /// Fields `$POP_XMLTAGS[1..9]` (non-empty, in tag order).
    pub fields: Vec<(&'static str, String)>,
}

impl DemandDataItem {
    /// Fields in `$POP_XMLTAGS` order including `<Product>` at index 0.
    pub fn all_fields(&self) -> Vec<(&'static str, String)> {
        let mut all = Vec::with_capacity(self.fields.len() + 1);
        all.push(("Product", self.product.clone()));
        all.extend(self.fields.iter().cloned());
        all
    }
}

/// ModOps plan produced by `SAVEDEMANDDATA($FNAME1, $TYPE)` (56238–56309)
/// for the listed populations (`$PRODPOP_LRESIDENTSLIST`) and the product
/// currently edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandDataPlan {
    /// Product GUID.
    pub product_guid: String,
    /// Population GUIDs in list order.
    pub populations: Vec<String>,
    /// ModOps in source creation order.
    pub ops: Vec<DemandDataModOp>,
}

impl DemandDataPlan {
    /// `<ModOp>…</ModOp>` fragment (no `<ModOps>` wrapper, no XML
    /// declaration). Well-formed XML; comments sanitised for XML 1.0.
    pub fn to_fragment_xml(&self) -> String {
        let mut out = String::new();
        for op in &self.ops {
            let attrs = format!(
                "Type=\"{}\" GUID=\"{}\" Path=\"{}\"",
                op.op_type,
                xml_escape_attr(&op.guid),
                xml_escape_attr(&op.path)
            );
            match &op.item {
                Some(item) => {
                    out.push_str(&format!("<ModOp {attrs}>\n<Item>\n"));
                    if let Some(comment) = &item.comment {
                        out.push_str(&format!("<!-- {} -->\n", sanitize_comment(comment)));
                    }
                    out.push_str(&format!(
                        "<Product>{}</Product>\n",
                        xml_escape_text(&item.product)
                    ));
                    for (tag, value) in &item.fields {
                        out.push_str(&format!("<{tag}>{}</{tag}>\n", xml_escape_text(value)));
                    }
                    out.push_str("</Item>\n</ModOp>\n");
                }
                None => out.push_str(&format!("<ModOp {attrs}/>\n")),
            }
        }
        out
    }

    /// Complete `<ModOps>` document (`<?xml version="1.0"?>` + fragment).
    pub fn to_modops_xml(&self) -> String {
        format!(
            "<?xml version=\"1.0\"?>\n<ModOps>\n{}</ModOps>\n",
            self.to_fragment_xml()
        )
    }
}

fn xml_escape_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn xml_escape_attr(text: &str) -> String {
    xml_escape_text(text).replace('"', "&quot;")
}

fn sanitize_comment(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .filter(|ch| *ch == '\t' || *ch == '\n' || *ch == '\r' || (*ch >= ' ' && *ch != '\u{7f}'))
        .collect();
    let mut out = cleaned.replace("--", "- -");
    if out.ends_with('-') {
        out.push(' ');
    }
    out
}

/// Build the `SAVEDEMANDDATA` ModOps plan for `product_guid` and the listed
/// `populations` (`$PRODPOP_LRESIDENTSLIST` column 1).
///
/// For every listed population: reads the item fields for the product from
/// the working demands database and emits the four ModOps of 56274–56291
/// (placeholder `addnextsibling` → `add` → `remove` → `replace` with the
/// `TEXTFORID` comment and `Product` + non-empty fields). For every
/// population of `$POPPOPULATIONGUIDS` not listed: emits `add` + `remove`
/// (56297–56308) so the product is removed from it.
pub fn build_demand_data_plan(
    layout: &DemandLayout,
    product_guid: &str,
    populations: &[String],
    texts: &GameTexts,
) -> Result<DemandDataPlan, String> {
    let product = product_guid.trim();
    if product.is_empty() {
        return Err("err: SaveDemandData(): empty product GUID".to_owned());
    }
    let path = layout.working_demands_path();
    let db = DemandsDatabase::load(&path)
        .map_err(|error| format!("err: SaveDemandData() {}: {error}", path.display()))?;
    let mut flagged = [false; 13];
    let mut ops = Vec::new();
    let mut listed: Vec<String> = Vec::new();
    for population in populations {
        let population = population.trim();
        if population.is_empty() {
            continue;
        }
        listed.push(population.to_owned());
        if let Some(index) = demand_ui::population_index(population) {
            flagged[index] = true;
        }
        let item = db
            .inputs(population)
            .iter()
            .find(|input| input.product.trim() == product);
        let mut fields: Vec<(&'static str, String)> = Vec::new();
        for q in 1..=9usize {
            if let Some(value) = item.and_then(|input| input_field(input, q)) {
                let value = value.trim();
                if !value.is_empty() {
                    fields.push((POP_XML_TAGS[q], value.to_owned()));
                }
            }
        }
        ops.push(DemandDataModOp {
            op_type: "addnextsibling",
            guid: population.to_owned(),
            path: format!(
                "/Values/PopulationLevel7/PopulationInputs/Item[Product={product} or (not(../Item/Product={product}))][last()]"
            ),
            item: Some(DemandDataItem {
                product: "999999999".to_owned(),
                comment: None,
                fields: Vec::new(),
            }),
        });
        ops.push(DemandDataModOp {
            op_type: "add",
            guid: population.to_owned(),
            path: "/Values/PopulationLevel7/PopulationInputs".to_owned(),
            item: Some(DemandDataItem {
                product: product.to_owned(),
                comment: None,
                fields: Vec::new(),
            }),
        });
        ops.push(DemandDataModOp {
            op_type: "remove",
            guid: population.to_owned(),
            path: format!("/Values/PopulationLevel7/PopulationInputs/Item[Product={product}]"),
            item: None,
        });
        ops.push(DemandDataModOp {
            op_type: "replace",
            guid: population.to_owned(),
            path: "/Values/PopulationLevel7/PopulationInputs/Item[Product=999999999]".to_owned(),
            item: Some(DemandDataItem {
                product: product.to_owned(),
                comment: Some(texts.text_for_id(product)),
                fields,
            }),
        });
    }
    for (index, population) in POPULATION_GUIDS.iter().enumerate() {
        if flagged[index] {
            continue;
        }
        ops.push(DemandDataModOp {
            op_type: "add",
            guid: (*population).to_owned(),
            path: "/Values/PopulationLevel7/PopulationInputs".to_owned(),
            item: Some(DemandDataItem {
                product: product.to_owned(),
                comment: None,
                fields: Vec::new(),
            }),
        });
        ops.push(DemandDataModOp {
            op_type: "remove",
            guid: (*population).to_owned(),
            path: format!("/Values/PopulationLevel7/PopulationInputs/Item[Product={product}]"),
            item: None,
        });
    }
    Ok(DemandDataPlan {
        product_guid: product.to_owned(),
        populations: listed,
        ops,
    })
}

// ---------------------------------------------------------------------------
// PopulationDemandEditor
// ---------------------------------------------------------------------------

/// Product editor population/demand state machine (`$PRODPOP*`).
pub struct PopulationDemandEditor {
    layout: DemandLayout,
    texts: GameTexts,
    product_guid: String,
    is_abstract: bool,
    selected_population: Option<String>,
    rows: Vec<DemandRow>,
    values: DemandInputValues,
    category: DemandCategory,
    last_error: Option<String>,
}

impl PopulationDemandEditor {
    /// New editor state for `layout` (empty `TEXTFORID` dictionary: names
    /// fall back to GUIDs until [`set_texts`](Self::set_texts) /
    /// [`reload_texts`](Self::reload_texts) is called).
    pub fn new(layout: DemandLayout) -> Self {
        Self {
            layout,
            texts: GameTexts::default(),
            product_guid: String::new(),
            is_abstract: false,
            selected_population: None,
            rows: Vec::new(),
            values: DemandInputValues::default(),
            category: DemandCategory::SelectPopulation,
            last_error: None,
        }
    }

    /// New editor state with a loaded `TEXTFORID` dictionary.
    pub fn with_texts(layout: DemandLayout, texts: GameTexts) -> Self {
        let mut editor = Self::new(layout);
        editor.texts = texts;
        editor
    }

    /// Working paths (`Temp/Population`, `EditorFiles/Population`).
    pub fn layout(&self) -> &DemandLayout {
        &self.layout
    }

    /// Load `TEXTFORID` texts for `lang` from `resources` (falls back to an
    /// empty dictionary when the texts file is unavailable).
    pub fn reload_texts(&mut self, resources: &Resources, lang: Lang) {
        self.texts = resources.load_texts(lang).unwrap_or_default();
    }

    /// Replace the `TEXTFORID` dictionary (names are applied on the next
    /// [`refresh_demand`](Self::refresh_demand)).
    pub fn texts(&self) -> &GameTexts {
        &self.texts
    }

    pub fn set_texts(&mut self, texts: GameTexts) {
        self.texts = texts;
    }

    /// `$IGUID` of the product being edited.
    pub fn product_guid(&self) -> &str {
        &self.product_guid
    }

    /// Set `$IGUID` (call [`refresh_demand`](Self::refresh_demand) afterwards,
    /// like `LOADPRODUCTXML` → `REFRESHDEMAND(0)` at 50421).
    pub fn set_product_guid(&mut self, product_guid: &str) {
        self.product_guid = product_guid.trim().to_owned();
    }

    /// `_ISCHECKED($CISABSTRACT)`.
    pub fn is_abstract(&self) -> bool {
        self.is_abstract
    }

    /// Set `$CISABSTRACT` (call [`refresh_demand_values`](Self::refresh_demand_values)
    /// to update the enable/disable state and button images).
    pub fn set_abstract(&mut self, is_abstract: bool) {
        self.is_abstract = is_abstract;
    }

    pub fn selected_population(&self) -> Option<&str> {
        self.selected_population.as_deref()
    }

    /// Rows of `$PRODPOP_LRESIDENTSLIST` (labels, GUIDs, sums, colours;
    /// cloned — see [`rows_slice`](Self::rows_slice) for a borrow).
    pub fn rows(&self) -> Vec<DemandRow> {
        self.rows.clone()
    }

    /// Borrowed view of [`rows`](Self::rows).
    pub fn rows_slice(&self) -> &[DemandRow] {
        &self.rows
    }

    pub fn row(&self, population_guid: &str) -> Option<&DemandRow> {
        let wanted = population_guid.trim();
        self.rows.iter().find(|row| row.population_guid == wanted)
    }

    pub fn values(&self) -> &DemandInputValues {
        &self.values
    }

    /// `$PRODPOPVALUES[index]` (0 → `""`).
    pub fn value(&self, index: usize) -> &str {
        self.values.get(index)
    }

    /// `GUICtrlSetData($PRODPOPVALUES[index], value)` — returns `false` for
    /// index 0 / out-of-range.
    pub fn set_value(&mut self, index: usize, value: impl Into<String>) -> bool {
        self.values.set(index, value)
    }

    /// `$PRODPOPLABELS[0]` caption as currently known.
    pub fn category(&self) -> DemandCategory {
        self.category
    }

    /// Control enable flags and button images for the current selection /
    /// `$CISABSTRACT` (identical to the `REFRESHDEMANDVALUES` rules).
    pub fn controls_state(&self) -> DemandControlsState {
        let selected = self.selected_population.is_some();
        let editable = selected && !self.is_abstract;
        DemandControlsState {
            inputs_enabled: selected,
            amount_enabled: editable,
            rate_buttons_enabled: editable,
            delete_enabled: selected,
            rate_down1_image: if editable {
                RATE_IMAGE_DOWN1
            } else {
                RATE_IMAGE_DOWN1_DISABLED
            },
            rate_down2_image: if editable {
                RATE_IMAGE_DOWN2
            } else {
                RATE_IMAGE_DOWN2_DISABLED
            },
            rate_up1_image: if editable {
                RATE_IMAGE_UP1
            } else {
                RATE_IMAGE_UP1_DISABLED
            },
            rate_up2_image: if editable {
                RATE_IMAGE_UP2
            } else {
                RATE_IMAGE_UP2_DISABLED
            },
            delete_image: if selected {
                IMAGE_DELETE
            } else {
                IMAGE_DELETE_DISABLED
            },
        }
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn take_error(&mut self) -> Option<String> {
        self.last_error.take()
    }

    fn fail(&mut self, message: String) -> String {
        self.last_error = Some(message.clone());
        message
    }

    /// `_STARTUP` 42964–42968 / `CREATEDEMANDPREVIEW` 75028: copy
    /// `EditorFiles/Population` to `Temp/Population` when the working copy
    /// does not exist yet.
    pub fn ensure_population_copy(&self) -> Result<PopulationCopyReport, String> {
        demand_ui::ensure_population_copy(&self.layout)
    }

    /// Select a population row by GUID (`$IDDBLCLK = 81811` list selection,
    /// 71643–71654). Returns `false` when the GUID is not in the current
    /// list; call [`refresh_demand_values`](Self::refresh_demand_values)
    /// afterwards like the source (71647).
    pub fn select_population(&mut self, population_guid: &str) -> bool {
        let wanted = population_guid.trim();
        match self
            .rows
            .iter()
            .find(|row| row.population_guid == wanted)
            .map(|row| row.population_guid.clone())
        {
            Some(guid) => {
                self.selected_population = Some(guid);
                true
            }
            None => false,
        }
    }

    /// Select a population row by list index.
    pub fn select_index(&mut self, index: usize) -> bool {
        match self.rows.get(index).map(|row| row.population_guid.clone()) {
            Some(guid) => {
                self.selected_population = Some(guid);
                true
            }
            None => false,
        }
    }

    /// Select a row and load its input values (`81811` → `REFRESHDEMANDVALUES`).
    pub fn select_population_and_load(
        &mut self,
        population_guid: &str,
    ) -> Result<Option<DemandValuesView>, String> {
        if !self.select_population(population_guid) {
            return Ok(None);
        }
        self.refresh_demand_values().map(Some)
    }

    /// Alias of [`refresh_demand`](Self::refresh_demand): rebuild the
    /// population level rows (`$PRODPOP_LRESIDENTSLIST`).
    pub fn refresh_population_levels(&mut self) -> Result<DemandRefreshReport, String> {
        self.refresh_demand()
    }

    /// Alias of [`refresh_demand`](Self::refresh_demand): populate the
    /// resident list for the current product.
    pub fn populate(&mut self) -> Result<DemandRefreshReport, String> {
        self.refresh_demand()
    }

    /// `REFRESHDEMAND($TYPE)` (50327–50369).
    ///
    /// Rebuilds the population rows for the current product: for each GUID in
    /// `$POPPOPULATIONGUIDS` order that has a `PopulationInputs/Item` for the
    /// product, adds `TEXTFORID(guid) | guid | SUM/MAX` with yellow (`SUM >
    /// MAX`) / red (`SUM < MAX`) row colour, selects row 0 and applies column
    /// widths 80/0/80. Also reproduces the `$PRODPOPVALUES[$POPVAL_AMOUNT]`
    /// side effect (`Round(1 / Amount)`, 50347–50349).
    pub fn refresh_demand(&mut self) -> Result<DemandRefreshReport, String> {
        if let Err(error) = self.ensure_population_copy() {
            self.rows.clear();
            self.selected_population = None;
            let message = self.fail(format!("err: refreshDemand(): {error}"));
            return Err(message);
        }
        let path = self.layout.working_demands_path();
        let db = match DemandsDatabase::load(&path) {
            Ok(db) => db,
            Err(error) => {
                self.rows.clear();
                self.selected_population = None;
                let message =
                    self.fail(format!("err: refreshDemand() {}: {error}", path.display()));
                return Err(message);
            }
        };
        let product = self.product_guid.clone();
        let mut rows = Vec::new();
        let mut warnings = Vec::new();
        let mut amount_override: Option<String> = None;
        for &population in &POPULATION_GUIDS {
            let item = db
                .inputs(population)
                .iter()
                .find(|input| input.product.trim() == product);
            let Some(item) = item else {
                continue;
            };
            let sum = db.demand_supply_sum(population);
            if let Some(building) = demand_ui::population_building_path(&self.layout, population)
                && !building.is_file()
            {
                warnings.push(format!(
                    "RESIDENTSMAX({population}): missing building file {}",
                    building.display()
                ));
            }
            let max = demand_ui::residents_max(&self.layout, population);
            let balance = balance_of(sum, max);
            rows.push(DemandRow {
                population_guid: population.to_owned(),
                name: self.texts.text_for_id(population),
                sum,
                max,
                balance,
                text: format!("{sum}/{max}"),
                colour: row_colour_for_refresh(balance),
            });
            if let Some(amount) = item.amount.as_deref() {
                // 50347–50349: Round(1 / Amount) — the source does not apply
                // the Tourists ×20 rule here (documented quirk).
                if let Some(display) = amount_display_value(amount, "") {
                    amount_override = Some(display);
                }
            }
        }
        if let Some(value) = amount_override.clone() {
            self.values.amount = value;
        }
        self.selected_population = rows.first().map(|row| row.population_guid.clone());
        self.rows = rows;
        self.last_error = None;
        Ok(DemandRefreshReport {
            rows: self.rows.clone(),
            selected_population: self.selected_population.clone(),
            amount_override,
            column_widths: RESIDENT_LIST_COLUMN_WIDTHS,
            warnings,
        })
    }

    /// `REFRESHDEMANDVALUES()` (50199–50270).
    ///
    /// * No selection: caption `Select a population`, inputs 1..9 and the
    ///   amount disabled, rate/delete images `*_d`.
    /// * Selection: caption `Basics` when `HappinessValue` is empty, else
    ///   `Luxury` (50266–50270); inputs enabled; `$CISABSTRACT` disables the
    ///   amount field and the four rate pictures; delete picture active.
    ///   Each `$POP_XMLTAGS[1..9]` value of the selected population's product
    ///   item is loaded, with `Amount` displayed as `Round(1 / Amount)` (×20
    ///   for Tourists, 50254–50259).
    pub fn refresh_demand_values(&mut self) -> Result<DemandValuesView, String> {
        let Some(population) = self.selected_population.clone() else {
            self.category = DemandCategory::SelectPopulation;
            self.last_error = None;
            return Ok(DemandValuesView {
                population_guid: None,
                category: self.category,
                values: self.values.clone(),
                controls: self.controls_state(),
                notes: Vec::new(),
            });
        };
        let path = self.layout.working_demands_path();
        let db = match DemandsDatabase::load(&path) {
            Ok(db) => db,
            Err(error) => {
                // 50229–50230: return before clearing/loading the values.
                let message = self.fail(format!(
                    "err: refreshDemandValues() {}: {error}",
                    path.display()
                ));
                return Err(message);
            }
        };
        let mut notes = Vec::new();
        self.values.clear();
        let product = self.product_guid.clone();
        if let Some(item) = db
            .inputs(&population)
            .iter()
            .find(|input| input.product.trim() == product)
        {
            for q in 1..=9usize {
                let Some(raw) = input_field(item, q) else {
                    continue;
                };
                let display = if q == POPVAL_AMOUNT {
                    match amount_display_value(raw, &population) {
                        Some(text) => text,
                        None => {
                            notes.push(format!(
                                "Amount {raw:?} of population {population} is zero/non-numeric; $PRODPOPVALUES[1] left empty"
                            ));
                            String::new()
                        }
                    }
                } else {
                    raw.to_owned()
                };
                self.values.set(q, display);
            }
        }
        self.category = if self.values.happiness_value.is_empty() {
            DemandCategory::Basics
        } else {
            DemandCategory::Luxury
        };
        self.last_error = None;
        Ok(DemandValuesView {
            population_guid: Some(population),
            category: self.category,
            values: self.values.clone(),
            controls: self.controls_state(),
            notes,
        })
    }

    /// `SAVEDEMANDVALUES($TYPE)` (50093–50155).
    ///
    /// Writes the `$PRODPOPVALUES[1..9]` inputs into the selected
    /// population's `PopulationInputs/Item[Product=$IGUID]` in
    /// `Temp/Population/000000 [Demands].xml` (creating the item if needed),
    /// recomputes `SUM/MAX(!)` and row colours for every listed row, updates
    /// the `Basics`/`Luxury` caption rule and returns the population to pass
    /// to `UPDATEDEMANDPREVIEW` ([`update_preview`](Self::update_preview)).
    ///
    /// `Amount` is stored as `StringFormat("%1.8f", 1 / value)` (Tourists:
    /// `1 / (value / 20)`) unless `$CISABSTRACT` is checked, in which case
    /// `<Amount>` is removed.
    pub fn save_demand_values(&mut self) -> Result<DemandSaveReport, String> {
        let path = self.layout.working_demands_path();
        let Some(population) = self.selected_population.clone() else {
            let message = self.fail("err: saveDemandValues(): no population selected".to_owned());
            return Err(message);
        };
        if self.product_guid.trim().is_empty() {
            let message = self.fail("err: saveDemandValues(): empty product GUID".to_owned());
            return Err(message);
        }
        let product = self.product_guid.trim().to_owned();
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                let message = self.fail(format!(
                    "err: saveDemandValues() {}: {error}",
                    path.display()
                ));
                return Err(message);
            }
        };
        let mut doc = match Document::parse_bytes(&bytes) {
            Ok(doc) => doc,
            Err(error) => {
                let message = self.fail(format!(
                    "err: saveDemandValues() {}: {error}",
                    path.display()
                ));
                return Err(message);
            }
        };
        let Some(asset) = find_asset_by_guid(&doc, &population) else {
            let message = self.fail(format!(
                "err: saveDemandValues(): population {population} not found in {}",
                path.display()
            ));
            return Err(message);
        };
        let Some(values_node) = doc.child(asset, "Values") else {
            let message = self.fail(format!(
                "err: saveDemandValues(): population {population} has no <Values> in {}",
                path.display()
            ));
            return Err(message);
        };
        let level = match ensure_child(&mut doc, values_node, "PopulationLevel7") {
            Ok(node) => node,
            Err(error) => return Err(self.fail(format!("err: saveDemandValues(): {error}"))),
        };
        let inputs = match ensure_child(&mut doc, level, "PopulationInputs") {
            Ok(node) => node,
            Err(error) => return Err(self.fail(format!("err: saveDemandValues(): {error}"))),
        };
        let (item, item_created) = match find_item(&doc, inputs, &product) {
            Some(item) => (item, false),
            None => {
                // 50104–50107: create Item + Product under PopulationInputs.
                let item = match doc.new_element("Item") {
                    Ok(node) => node,
                    Err(error) => {
                        return Err(self.fail(format!("err: saveDemandValues(): {error}")));
                    }
                };
                let product_node = match doc.new_element("Product") {
                    Ok(node) => node,
                    Err(error) => {
                        return Err(self.fail(format!("err: saveDemandValues(): {error}")));
                    }
                };
                let text = doc.new_text(&product);
                if let Err(error) = doc.append_child(product_node, text) {
                    return Err(self.fail(format!("err: saveDemandValues(): {error}")));
                }
                if let Err(error) = doc.append_child(item, product_node) {
                    return Err(self.fail(format!("err: saveDemandValues(): {error}")));
                }
                if let Err(error) = doc.append_child(inputs, item) {
                    return Err(self.fail(format!("err: saveDemandValues(): {error}")));
                }
                (item, true)
            }
        };
        let mut fields_written: Vec<&'static str> = Vec::new();
        let mut fields_removed: Vec<&'static str> = Vec::new();
        let mut amount_written: Option<String> = None;
        let mut notes: Vec<String> = Vec::new();
        for q in 1..=9usize {
            let tag = POP_XML_TAGS[q];
            let new_value: Option<String> = if q == POPVAL_AMOUNT {
                if self.is_abstract {
                    None
                } else {
                    let raw = self.values.amount.trim();
                    match amount_save_value(raw, &population) {
                        Some(text) => Some(text),
                        None => {
                            notes.push(format!(
                                "consumption rate {raw:?} is empty/zero/non-numeric; <Amount> removed instead of dividing by zero"
                            ));
                            None
                        }
                    }
                }
            } else {
                let raw = self.values.get(q).trim();
                if raw.is_empty() {
                    None
                } else {
                    Some(raw.to_owned())
                }
            };
            // `_XMLREPLACE` (54366–54369): delete the existing child node(s),
            // then append the new node with its value at the end of <Item>.
            let existing: Vec<NodeId> = doc
                .children(item)
                .filter(|child| doc.name(*child) == Some(tag))
                .collect();
            let had_existing = !existing.is_empty();
            for child in existing {
                if let Err(error) = doc.remove(child) {
                    return Err(self.fail(format!("err: saveDemandValues(): {error}")));
                }
            }
            match &new_value {
                Some(text) => {
                    if let Err(error) = append_leaf(&mut doc, item, tag, text) {
                        return Err(self.fail(format!("err: saveDemandValues(): {error}")));
                    }
                    fields_written.push(tag);
                    if q == POPVAL_AMOUNT {
                        amount_written = Some(text.clone());
                    }
                }
                None => {
                    if had_existing {
                        fields_removed.push(tag);
                    }
                }
            }
        }
        let after = doc.to_bytes();
        let modified = after != bytes;
        if modified {
            if let Err(error) = write_atomic(&path, &after) {
                let message = self.fail(format!(
                    "err: saveDemandValues() {}: {error}",
                    path.display()
                ));
                return Err(message);
            }
        }
        let db = match DemandsDatabase::parse_bytes(&after) {
            Ok(db) => db,
            Err(error) => {
                let message = self.fail(format!(
                    "err: saveDemandValues(): written XML is invalid ({}): {error}",
                    path.display()
                ));
                return Err(message);
            }
        };
        // 50130–50146: recompute every listed row.
        let mut rows = std::mem::take(&mut self.rows);
        for row in &mut rows {
            let sum = db.demand_supply_sum(&row.population_guid);
            let max = demand_ui::residents_max(&self.layout, &row.population_guid);
            let balance = balance_of(sum, max);
            let suffix = if balance == SupplyBalance::Equal {
                ""
            } else {
                "(!)"
            };
            row.sum = sum;
            row.max = max;
            row.balance = balance;
            row.text = format!("{sum}/{max}{suffix}");
            row.colour = Some(row_colour_after_save(balance));
        }
        self.rows = rows;
        // 50147–50154: Basics when HappinessValue empty and SupplyWeight set,
        // otherwise Luxury.
        let supply = self.values.supply_weight.trim();
        let happiness = self.values.happiness_value.trim();
        self.category = if happiness.is_empty() && !supply.is_empty() {
            DemandCategory::Basics
        } else {
            DemandCategory::Luxury
        };
        self.last_error = None;
        Ok(DemandSaveReport {
            population_guid: population.clone(),
            product_guid: product,
            item_created,
            fields_written,
            fields_removed,
            amount_written,
            rows: self.rows.clone(),
            category: self.category,
            preview_population: Some(population),
            modified,
            bytes_written: after.len(),
            path,
            notes,
        })
    }

    /// `ADDCONSUMER()` with the raw `QUICKLOAD` result (`StringSplit($RES,
    /// ";")`, 50159): splits `selection` on `;` and ignores empty parts, then
    /// calls [`add_consumer`](Self::add_consumer).
    pub fn add_consumer_selection(&mut self, selection: &str) -> Result<DemandAddReport, String> {
        let guids: Vec<String> = selection
            .split(';')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect();
        self.add_consumer(&guids)
    }

    /// `ADDCONSUMER()` (50156–50174) after the QuickLoad selection.
    ///
    /// Aborts without changes when any GUID is already listed (duplicate
    /// check 50161; the port pre-checks all GUIDs instead of leaving a
    /// partial add). Otherwise appends a row per GUID, clears the inputs, sets
    /// `HappinessValue = "5"` (and `Amount = "3600"` when not abstract) and
    /// runs `SAVEDEMANDVALUES(0)` for each of them. The caller then
    /// runs `REFRESHDEMAND(0)` (71675), i.e.
    /// [`refresh_demand`](Self::refresh_demand).
    pub fn add_consumer(&mut self, guids: &[String]) -> Result<DemandAddReport, String> {
        let guids: Vec<String> = guids
            .iter()
            .map(|guid| guid.trim().to_owned())
            .filter(|guid| !guid.is_empty())
            .collect();
        if guids.is_empty() {
            return Ok(DemandAddReport {
                added: Vec::new(),
                duplicates: Vec::new(),
                selected_population: self.selected_population.clone(),
                save: None,
                rows: self.rows.clone(),
                values: self.values.clone(),
                category: self.category,
                notes: vec!["no GUID selected".to_owned()],
            });
        }
        let duplicates: Vec<String> = guids
            .iter()
            .filter(|guid| self.rows.iter().any(|row| row.population_guid == **guid))
            .cloned()
            .collect();
        if !duplicates.is_empty() {
            return Ok(DemandAddReport {
                added: Vec::new(),
                duplicates: duplicates.clone(),
                selected_population: self.selected_population.clone(),
                save: None,
                rows: self.rows.clone(),
                values: self.values.clone(),
                category: self.category,
                notes: vec![format!(
                    "population(s) {} already listed; add aborted (50161)",
                    duplicates.join(", ")
                )],
            });
        }
        let db = DemandsDatabase::load(&self.layout.working_demands_path()).ok();
        for guid in &guids {
            let sum = db
                .as_ref()
                .map(|db| db.demand_supply_sum(guid))
                .unwrap_or(0);
            let max = demand_ui::residents_max(&self.layout, guid);
            let balance = balance_of(sum, max);
            self.rows.push(DemandRow {
                population_guid: guid.clone(),
                name: self.texts.text_for_id(guid),
                sum,
                max,
                balance,
                text: String::new(),
                colour: None,
            });
        }
        // 50164-50173. The original saves only the last population, and the
        // others are gone after the REFRESHDEMAND that follows.
        self.values.clear();
        self.values.happiness_value = "5".to_owned();
        if !self.is_abstract {
            self.values.amount = "3600".to_owned();
        }
        let mut save = None;
        for guid in &guids {
            self.selected_population = Some(guid.clone());
            save = Some(self.save_demand_values()?);
        }
        Ok(DemandAddReport {
            added: guids,
            duplicates: Vec::new(),
            selected_population: self.selected_population.clone(),
            save,
            rows: self.rows.clone(),
            values: self.values.clone(),
            category: self.category,
            notes: vec![
                "ADDCONSUMER cleared only $PRODPOPVALUES[0..8]; the hidden $PRODPOPVALUES[9] (RequiredToBeBuilding) is cleared too (fixed defect)".to_owned(),
            ],
        })
    }

    /// `DELCONSUMER()` (50175–50194).
    ///
    /// Deletes `Item[Product=$IGUID]` of the selected population from the
    /// working demands XML, removes the selected row from the list and clamps
    /// the selection (`While $SEL >= $COUNT: $SEL -= 1`, 50190–50192). The
    /// caller then runs `REFRESHDEMANDVALUES()` (71678), i.e.
    /// [`refresh_demand_values`](Self::refresh_demand_values).
    pub fn delete_consumer(&mut self) -> Result<DemandDeleteReport, String> {
        let Some(population) = self.selected_population.clone() else {
            let message = self.fail("err: delConsumer(): no population selected".to_owned());
            return Err(message);
        };
        if self.product_guid.trim().is_empty() {
            let message = self.fail("err: delConsumer(): empty product GUID".to_owned());
            return Err(message);
        }
        let product = self.product_guid.trim().to_owned();
        let path = self.layout.working_demands_path();
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                let message = self.fail(format!("err: delConsumer() {}: {error}", path.display()));
                return Err(message);
            }
        };
        let mut doc = match Document::parse_bytes(&bytes) {
            Ok(doc) => doc,
            Err(error) => {
                let message = self.fail(format!("err: delConsumer() {}: {error}", path.display()));
                return Err(message);
            }
        };
        let mut removed = false;
        if let Some(asset) = find_asset_by_guid(&doc, &population)
            && let Some(inputs) =
                doc.find_path(asset, &["Values", "PopulationLevel7", "PopulationInputs"])
            && let Some(item) = find_item(&doc, inputs, &product)
        {
            if let Err(error) = doc.remove(item) {
                let message = self.fail(format!("err: delConsumer(): {error}"));
                return Err(message);
            }
            removed = true;
        }
        let mut notes = Vec::new();
        if removed {
            let after = doc.to_bytes();
            if after != bytes
                && let Err(error) = write_atomic(&path, &after)
            {
                let message = self.fail(format!("err: delConsumer() {}: {error}", path.display()));
                return Err(message);
            }
        } else {
            notes.push(format!(
                "population {population} has no item for product {product}; working file left unchanged"
            ));
        }
        let old_index = self
            .rows
            .iter()
            .position(|row| row.population_guid == population)
            .unwrap_or(0);
        if let Some(index) = self
            .rows
            .iter()
            .position(|row| row.population_guid == population)
        {
            self.rows.remove(index);
        }
        let selected_index = if self.rows.is_empty() {
            self.selected_population = None;
            None
        } else {
            let index = old_index.min(self.rows.len() - 1);
            self.selected_population = Some(self.rows[index].population_guid.clone());
            Some(index)
        };
        self.last_error = None;
        Ok(DemandDeleteReport {
            population_guid: population,
            removed_from_xml: removed,
            selected_index,
            selected_population: self.selected_population.clone(),
            rows: self.rows.clone(),
            controls: self.controls_state(),
            notes,
        })
    }

    /// Give `to` the demands of `from`, for a new object made from a product.
    /// Populations that already want `to` keep their values.
    pub fn copy_product(&self, from: &str, to: &str) -> Result<(), String> {
        let path = self.layout.working_demands_path();
        let describe = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
        let bytes = fs::read(&path).map_err(|error| describe(&error))?;
        let mut doc = Document::parse_bytes(&bytes).map_err(|error| describe(&error))?;
        let mut changed = false;
        for population in POPULATION_GUIDS {
            let Some(inputs) = find_asset_by_guid(&doc, population).and_then(|asset| {
                doc.find_path(asset, &["Values", "PopulationLevel7", "PopulationInputs"])
            }) else {
                continue;
            };
            let Some(item) = find_item(&doc, inputs, from) else {
                continue;
            };
            if find_item(&doc, inputs, to).is_some() {
                continue;
            }
            let copy = doc.clone_subtree(item).map_err(|error| describe(&error))?;
            if let Some(product) = doc.child(copy, "Product") {
                doc.set_text_content(product, to)
                    .map_err(|error| describe(&error))?;
            }
            doc.append_child(inputs, copy)
                .map_err(|error| describe(&error))?;
            changed = true;
        }
        if changed {
            write_atomic(&path, &doc.to_bytes())?;
        }
        Ok(())
    }

    /// `RESETPOPULATION($ID)` (50195–50198): find
    /// `EditorFiles/PopulationLevel7/org/<GUID> *.xml` and patch the working
    /// `Temp/Population/000000 [Demands].xml` with it (in-process
    /// `apply_menu_modops` instead of `xmltest.exe`).
    ///
    /// The Product editor's `$PRODPOP_BTRESETCONSUMER` handler then calls
    /// `UPDATEBUILDMENUS("", "", 1)`, `REFRESHDEMAND(0)` and
    /// `REFRESHDEMANDVALUES()` (71683–71687).
    pub fn reset_population(&mut self, population_guid: &str) -> Result<DemandResetReport, String> {
        let guid = population_guid.trim();
        if guid.is_empty() {
            let message = self.fail("err: RESETPOPULATION(): empty population GUID".to_owned());
            return Err(message);
        }
        let org_dir = self
            .layout
            .editor_files()
            .join("PopulationLevel7")
            .join("org");
        let Some(source_file) = find_reset_file(&org_dir, guid) else {
            let message = self.fail(format!(
                "err: RESETPOPULATION({guid}): no reset file in {}",
                org_dir.display()
            ));
            return Err(message);
        };
        let patch_bytes = match fs::read(&source_file) {
            Ok(bytes) => bytes,
            Err(error) => {
                let message = self.fail(format!(
                    "err: RESETPOPULATION({guid}): cannot read {}: {error}",
                    source_file.display()
                ));
                return Err(message);
            }
        };
        let patch = match Document::parse_bytes(&patch_bytes) {
            Ok(doc) => doc,
            Err(error) => {
                let message = self.fail(format!(
                    "err: RESETPOPULATION({guid}): cannot parse {}: {error}",
                    source_file.display()
                ));
                return Err(message);
            }
        };
        let path = self.layout.working_demands_path();
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                let message = self.fail(format!(
                    "err: RESETPOPULATION({guid}): cannot read {}: {error}",
                    path.display()
                ));
                return Err(message);
            }
        };
        let mut doc = match Document::parse_bytes(&bytes) {
            Ok(doc) => doc,
            Err(error) => {
                let message = self.fail(format!(
                    "err: RESETPOPULATION({guid}): cannot parse {}: {error}",
                    path.display()
                ));
                return Err(message);
            }
        };
        let patch_report = apply_menu_modops(&mut doc, &patch);
        let after = doc.to_bytes();
        let changed = after != bytes;
        if changed {
            if let Err(error) = write_atomic(&path, &after) {
                let message = self.fail(format!(
                    "err: RESETPOPULATION({guid}): cannot write {}: {error}",
                    path.display()
                ));
                return Err(message);
            }
        }
        self.last_error = None;
        Ok(DemandResetReport {
            population_guid: guid.to_owned(),
            source_file: Some(source_file),
            ops_seen: patch_report.ops_seen,
            ops_applied: patch_report.ops_applied,
            ops_skipped_no_match: patch_report.ops_skipped_no_match,
            ops_skipped_unsupported: patch_report.ops_skipped_unsupported,
            changed,
            warnings: patch_report.warnings,
        })
    }

    /// `RESIDENTSMAX($POPGUID)` read part (50272–50297).
    pub fn residents_max(&self, population_guid: &str) -> i64 {
        demand_ui::residents_max(&self.layout, population_guid)
    }

    /// Alias of [`residents_max`](Self::residents_max).
    pub fn resident_max(&self, population_guid: &str) -> i64 {
        self.residents_max(population_guid)
    }

    /// `RESIDENTSMAX($POPGUID, $SET)` write part: returns the previous value
    /// (see `demand_ui::set_residents_max`). An empty `value` performs no
    /// write and returns the current value.
    pub fn set_residents_max(&mut self, population_guid: &str, value: &str) -> Result<i64, String> {
        demand_ui::set_residents_max(&self.layout, population_guid, value)
    }

    /// Alias of [`set_residents_max`](Self::set_residents_max).
    pub fn set_resident_max(&mut self, population_guid: &str, value: &str) -> Result<i64, String> {
        self.set_residents_max(population_guid, value)
    }

    /// `$IDDBLCLK = 952` (71615–71625): set the selected population's
    /// `ResidentMax` to `value` and run `REFRESHDEMAND(0)` (50327).
    pub fn set_selected_residents_max(
        &mut self,
        value: &str,
    ) -> Result<DemandRefreshReport, String> {
        let Some(population) = self.selected_population.clone() else {
            let message = self.fail("err: RESIDENTSMAX(): no population selected".to_owned());
            return Err(message);
        };
        if let Err(error) = self.set_residents_max(&population, value) {
            let message = self.fail(format!("err: RESIDENTSMAX({population}): {error}"));
            return Err(message);
        }
        self.refresh_demand()
    }

    /// `DEMANDSUPPLYSUM($POPGUID)` (50298–50326) on the current working
    /// demands database.
    pub fn demand_supply_sum(&self, population_guid: &str) -> Result<i64, String> {
        let path = self.layout.working_demands_path();
        let db = DemandsDatabase::load(&path)?;
        Ok(db.demand_supply_sum(population_guid))
    }

    /// `GETBASICNEEDS`/`GETLUXURYNEEDS`/`GETBOTHNEEDS($POPULATION)` by
    /// `$ARRNEEDFILES` index (72582–72669).
    pub fn needs_for_index(&self, population_index: usize) -> Result<GroupNeeds, String> {
        needs_for_index(&self.layout, population_index)
    }

    /// GUID variant of [`needs_for_index`](Self::needs_for_index).
    pub fn needs_for_guid(&self, population_guid: &str) -> Result<GroupNeeds, String> {
        needs_for_guid(&self.layout, population_guid)
    }

    /// Apply a rate-button click (71564–71597): DOWN1 +1, DOWN2 +10, UP1 −1,
    /// UP2 −10 on the consumption-rate input, clamped at 0. Returns `None`
    /// when `var` is not a rate button, `$CISABSTRACT` is checked or no
    /// population is selected. `shift` is accepted for signature parity and
    /// ignored (the source only uses Shift for the mouse wheel, 71544–71545).
    pub fn apply_rate_button(&mut self, var: &str, shift: bool) -> Option<String> {
        let _ = shift;
        let delta = rate_button_delta(var, shift)?;
        if self.is_abstract || self.selected_population.is_none() {
            return None;
        }
        Some(self.adjust_amount(delta))
    }

    /// Apply a mouse-wheel step on `$PRODPOPVALUES[1]` (71543–71562):
    /// wheel up (`1`) subtracts `10` (`100` with Shift), wheel down (`-1`)
    /// adds it, clamped at 0. Returns `None` when not editable / not ±1.
    pub fn apply_wheel(&mut self, wheel: i32, shift: bool) -> Option<String> {
        let delta = wheel_delta(wheel, shift)?;
        if self.is_abstract || self.selected_population.is_none() {
            return None;
        }
        Some(self.adjust_amount(delta))
    }

    /// `$FLOAT = GUICtrlRead($PRODPOPVALUES[$POPVAL_AMOUNT]); $FLOAT +=/-= delta;
    /// If $FLOAT < 0 Then $FLOAT = 0; GUICtrlSetData(...)` (71549–71595).
    pub fn adjust_amount(&mut self, delta: i64) -> String {
        let current = parse_autoit_number(&self.values.amount).unwrap_or(0.0);
        let mut next = current + delta as f64;
        if next < 0.0 {
            next = 0.0;
        }
        let text = format_autoit_number(next);
        self.values.amount = text.clone();
        text
    }

    /// `$IDDBLCLK = 951` (71629–71636): background colour of
    /// `$PRODPOPVALUES[$POPVAL_AMOUNT]` after saving — `Int(amount) < 1000`
    /// red, `< 2000` yellow, `< 8000` back colour, else green.
    pub fn amount_colour(&self) -> i32 {
        amount_colour_rgb(&self.values.amount)
    }

    /// Name of the amount colour (`"red"`, `"yellow"`, `"backcolor"`,
    /// `"green"`).
    pub fn amount_colour_name(&self) -> &'static str {
        amount_colour_name_rgb(self.amount_colour())
    }

    /// `SAVEDEMANDDATA` plan for the current product and listed rows
    /// (56238–56309).
    pub fn demand_data_plan(&self) -> Result<DemandDataPlan, String> {
        let populations: Vec<String> = self
            .rows
            .iter()
            .map(|row| row.population_guid.clone())
            .collect();
        build_demand_data_plan(&self.layout, &self.product_guid, &populations, &self.texts)
    }

    /// [`demand_ui::demand_summary`] for a population using the working
    /// demands database and the editor's `TEXTFORID` dictionary (summary row
    /// with preview Basics/Luxury items, needs and supply sums).
    pub fn summary(&self, population_guid: &str) -> Result<demand_ui::DemandSummary, String> {
        demand_ui::demand_summary(&self.layout, &self.texts, population_guid)
    }

    /// [`summary`](Self::summary) for every row currently in the resident
    /// list, in list order.
    pub fn summaries(&self) -> Result<Vec<demand_ui::DemandSummary>, String> {
        let db = DemandsDatabase::load(&self.layout.working_demands_path())?;
        Ok(self
            .rows
            .iter()
            .map(|row| {
                demand_ui::demand_summary_from_db(
                    &db,
                    &self.layout,
                    &self.texts,
                    &row.population_guid,
                )
            })
            .collect())
    }

    /// State to pass to `UPDATEDEMANDPREVIEW` / `CHECKDEMANDPREVIEW`.
    pub fn preview_state(&self) -> DemandPreviewState {
        DemandPreviewState {
            product_guid: self.product_guid.clone(),
            population_guid: self.selected_population.clone(),
        }
    }

    /// `$DEFPOPULATION` (71704–71709): `CREATEDEMANDPREVIEW()` → if a
    /// population is selected `UPDATEDEMANDPREVIEW($SELID)` → `@SW_SHOW`.
    /// `DemandPreviewPanel::open` already performs CREATE + conditional
    /// UPDATE + SHOW.
    pub fn open_preview(
        &self,
        parent: HWND,
        lang: Lang,
        resources: &Resources,
    ) -> Result<DemandPreviewPanel, String> {
        DemandPreviewPanel::open(
            parent,
            lang,
            resources,
            &self.layout,
            &self.product_guid,
            self.selected_population.as_deref(),
        )
    }

    /// `UPDATEDEMANDPREVIEW($POPGUID)` (74938–74998): re-target the panel at
    /// the current `$IGUID` and, when a population is selected, refresh its
    /// Basics/Luxury grid (`None` when no population is selected — the
    /// original only calls `UPDATEDEMANDPREVIEW` for a non-empty selection,
    /// 71707).
    pub fn update_preview(
        &self,
        panel: &mut DemandPreviewPanel,
    ) -> Result<Option<DemandPreviewUpdate>, String> {
        panel.set_product_guid(&self.product_guid);
        match self.selected_population.as_deref() {
            Some(population) if !population.is_empty() => {
                panel.update_population(population).map(Some)
            }
            _ => Ok(None),
        }
    }
}

// ---------------------------------------------------------------------------
// Rate buttons / wheel / amount colour helpers
// ---------------------------------------------------------------------------

/// Amount delta of a rate-button variable (`71564–71597`). Shift does not
/// change rate-button steps in the source (it only scales the mouse wheel).
pub fn rate_button_delta(var: &str, _shift: bool) -> Option<i64> {
    RATE_BUTTON_DELTAS
        .iter()
        .find(|(name, _)| *name == var)
        .map(|(_, delta)| *delta)
}

/// Amount delta of a mouse-wheel step (`71543–71562`): wheel up (`1`)
/// decreases by `DELTA`, wheel down (`-1`) increases by `DELTA`; `DELTA = 10`
/// or `100` while Shift is held.
pub fn wheel_delta(wheel: i32, shift: bool) -> Option<i64> {
    let delta = if shift { 100 } else { 10 };
    match wheel {
        1 => Some(-delta),
        -1 => Some(delta),
        _ => None,
    }
}

/// `Int(GUICtrlRead($PRODPOPVALUES[$POPVAL_AMOUNT]))` thresholds
/// (71629–71636).
pub fn amount_colour_rgb(amount_text: &str) -> i32 {
    let value = autoit_int(amount_text);
    if value < 1000 {
        COL_RED
    } else if value < 2000 {
        COL_YELLOW
    } else if value < 8000 {
        COL_BACKCOLOR
    } else {
        COL_GREEN
    }
}

/// Human-readable name of an [`amount_colour_rgb`] value.
pub fn amount_colour_name_rgb(colour: i32) -> &'static str {
    if colour == COL_RED {
        "red"
    } else if colour == COL_YELLOW {
        "yellow"
    } else if colour == COL_GREEN {
        "green"
    } else {
        "backcolor"
    }
}

/// File matching `FILENAMEWILD(org\<GUID> *)` (50196, 48414–48444): the first
/// entry whose name does not contain `_MOD].xml`, otherwise the last entry.
fn find_reset_file(dir: &Path, guid: &str) -> Option<PathBuf> {
    let prefix = format!("{guid} ");
    let entries = fs::read_dir(dir).ok()?;
    let mut candidates: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| {
                        name.starts_with(&prefix) && name.to_ascii_lowercase().ends_with(".xml")
                    })
        })
        .collect();
    candidates.sort();
    if let Some(non_mod) = candidates.iter().find(|path| {
        !path
            .file_name()
            .map(|name| name.to_string_lossy().contains("_MOD].xml"))
            .unwrap_or(false)
    }) {
        return Some(non_mod.clone());
    }
    candidates.pop()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amount_conversion_matches_source_formatting_and_tourist_factor() {
        // Farmer 1010200: 0.0004166667 ↔ 2400.
        assert_eq!(
            amount_display_value("0.0004166667", "15000000").as_deref(),
            Some("2400")
        );
        assert_eq!(
            amount_save_value("2400", "15000000").as_deref(),
            Some("0.00041667")
        );
        assert_eq!(
            amount_save_value("3600", "15000000").as_deref(),
            Some("0.00027778")
        );
        // Tourists (601379): 0.008333333 → 2400 via Round(1/x)*20.
        assert_eq!(
            amount_display_value("0.008333333", TOURIST_POPULATION_GUID).as_deref(),
            Some("2400")
        );
        assert_eq!(
            amount_save_value("2400", TOURIST_POPULATION_GUID).as_deref(),
            Some("0.00833333")
        );
        // The REFRESHDEMAND side effect passes "" and never applies ×20.
        assert_eq!(
            amount_display_value("0.008333333", "").as_deref(),
            Some("120")
        );
        // Zero / empty / garbage never divide by zero.
        assert_eq!(amount_display_value("0", "15000000"), None);
        assert_eq!(amount_display_value("", "15000000"), None);
        assert_eq!(amount_display_value("abc", "15000000"), None);
        assert_eq!(amount_save_value("0", "15000000"), None);
        assert_eq!(amount_save_value("", "15000000"), None);
        assert_eq!(amount_save_value("oops", "15000000"), None);
    }

    #[test]
    fn rounding_and_number_helpers_follow_autoit() {
        assert_eq!(autoit_round(0.5), 1);
        assert_eq!(autoit_round(1.5), 2);
        assert_eq!(autoit_round(2.5), 3);
        assert_eq!(autoit_round(-0.5), -1);
        assert_eq!(autoit_round(6666.666), 6667);
        assert_eq!(parse_autoit_number(" 12.5abc"), Some(12.5));
        assert_eq!(parse_autoit_number("-.5"), Some(-0.5));
        assert_eq!(parse_autoit_number(""), None);
        assert_eq!(autoit_int("3600.9"), 3600);
        assert_eq!(autoit_int(""), 0);
    }

    #[test]
    fn need_file_line_scanner_matches_getbasic_and_getluxury_needs() {
        let content = "\
<ModOps>
  <Asset>
    <PopulationLevel7>
      <PopulationInputs>
        <Item>
          <Product>101</Product>
          <SupplyWeight>3</SupplyWeight>
        </Item>
        <Item>
          <Product>102</Product>
          <SupplyWeight>0</SupplyWeight>
          <HappinessValue>5</HappinessValue>
        </Item>
        <Item>
          <SupplyWeight>9</SupplyWeight>
          <Product>103</Product>
        </Item>
        <Item>
          <Product>104</Product>
          <HappinessValue>7</HappinessValue>
        </Item>
        <Item>
          <Product>105</Product>
        </Item>
      </PopulationInputs>
    </PopulationLevel7>
  </Asset>
</ModOps>";
        let needs = parse_need_file(content);
        assert_eq!(needs.basic, ["101", "103"]);
        assert_eq!(needs.luxury, ["102", "104", "105"]);
        assert_eq!(needs.both_string(), "101|103|102|104|105");
        assert_eq!(needs.both(), ["101", "103", "102", "104", "105"]);
        // Empty item list / no PopulationInputs.
        assert_eq!(parse_need_file("<ModOps/>"), GroupNeeds::default());
    }

    #[test]
    fn rate_button_wheel_and_colour_thresholds_match_product_editor() {
        assert_eq!(rate_button_delta("$PRODPOP_BTRATEDOWN2", false), Some(10));
        assert_eq!(rate_button_delta("$PRODPOP_BTRATEDOWN1", false), Some(1));
        assert_eq!(rate_button_delta("$PRODPOP_BTRATEUP1", false), Some(-1));
        assert_eq!(rate_button_delta("$PRODPOP_BTRATEUP2", false), Some(-10));
        assert_eq!(rate_button_delta("$PRODPOP_BTDELCONSUMER", false), None);
        assert_eq!(wheel_delta(1, false), Some(-10));
        assert_eq!(wheel_delta(-1, false), Some(10));
        assert_eq!(wheel_delta(1, true), Some(-100));
        assert_eq!(wheel_delta(-1, true), Some(100));
        assert_eq!(wheel_delta(0, false), None);
        assert_eq!(amount_colour_rgb(""), COL_RED);
        assert_eq!(amount_colour_rgb("999"), COL_RED);
        assert_eq!(amount_colour_rgb("1000"), COL_YELLOW);
        assert_eq!(amount_colour_rgb("1999"), COL_YELLOW);
        assert_eq!(amount_colour_rgb("2000"), COL_BACKCOLOR);
        assert_eq!(amount_colour_rgb("7999"), COL_BACKCOLOR);
        assert_eq!(amount_colour_rgb("8000"), COL_GREEN);
        assert_eq!(amount_colour_name_rgb(COL_GREEN), "green");
        assert_eq!(amount_colour_name_rgb(COL_BACKCOLOR), "backcolor");
    }

    #[test]
    fn need_index_maps_follow_arrneedfiles_order() {
        assert_eq!(NEED_FILES.len(), NEED_POPULATION_GUIDS.len());
        assert_eq!(population_guid_for_need_index(0), Some("15000000"));
        assert_eq!(population_guid_for_need_index(5), Some("118745"));
        assert_eq!(population_guid_for_need_index(8), Some("112642"));
        assert_eq!(population_guid_for_need_index(12), Some("601379"));
        assert_eq!(population_guid_for_need_index(13), None);
        assert_eq!(population_need_index("601379"), Some(12));
        assert_eq!(population_need_index("nope"), None);
        // Tourists index differs between $ARRNEEDFILES and $POPPOPULATIONGUIDS.
        assert_eq!(demand_ui::population_index("601379"), Some(6));
        for guid in NEED_POPULATION_GUIDS {
            assert!(POPULATION_GUIDS.contains(&guid));
        }
    }
}
