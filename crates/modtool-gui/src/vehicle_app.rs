//! Native Vehicle (ship) editor application.
//!
//! Mirrors `CREATEVEHICLEGUI` (AutoIt 61510–61808), the `VEHICLE_EDITOR` loop
//! (73552–73861), `__LOADVEHICLEXML` (58960–59118), `XMLREADEXPEDITION`
//! (61446–61470), `UPDATEAUTOCARGO` (58913–58926), `RESETGLOBALSETTINGS`
//! (73540–73551), `CHECKINGREDIENTS` (66800–66901), `CHECKEXPEDITION`
//! (51902–51921), `HANDLETRIGGERRADIO`/`CHECKTRIGGERRADIO`, `CHECKKEYBOARD`
//! (52123–52187) and `CHECKDEFBUTTONS` (72185+).  The form table, combos,
//! catalog binding, live edits and the XML part of `SAVEVEHICLE`
//! (59389–59602) are native Win32; the typed model lives in
//! `modtool_features::editors_objects::VehicleEditor` and the GUI-facing
//! lookups in [`crate::vehicle`].
//!
//! # Deliberate deviations from the AutoIt original (old defects fixed)
//!
//! 1. **Trade reset buttons** (`$TRADEROUTEPROPERTIESRESET[0..4]`, 73766–73776):
//!    the original wrote *all five* defaults into
//!    `$TRADEROUTEPROPERTIES[$MAXGOODTRANSFERAMOUNTNORMAL]` (index 0), so the
//!    Oil/Charter/Action reset buttons corrupted the Normal transfer field.
//!    The port restores each button's own documented default (`50`, `8`,
//!    `400`, `1`, `40`).
//! 2. **`MultiSelectable`** (59500–59506): the original keyed both Selectable
//!    and MultiSelectable off `_ISCHECKED($CSHIPSELECTABLE)`, so unchecking
//!    MultiSelectable alone never took effect.  Each checkbox now writes its
//!    own `Selection` field; an absent field stays absent until toggled.
//! 3. **`ItemContainer/SlotCount`/`StackLimit`/`Maintenance`/`Influence`
//!    conditionals**: the legacy saver tested `Int($VAL) >= 0`, so clearing an
//!    input wrote `0`/empty nodes.  Empty inputs now clear the value (`None`)
//!    and non-empty text is written trimmed; `SocketCount` additionally
//!    requires `Int($VAL) > 0` like 59485–59489.
//! 4. **Costs/maintenances/skins/expedition**: the legacy saver deleted and
//!    recreated whole XML sections (`XMLSETCOSTS`, `SETVEHICLEWALKING`,
//!    `$LSKINS`).  The port patches the loaded DOM positionally through
//!    `VehicleEditor::save_node`, preserving unknown children such as
//!    `VectorElement`/`InheritanceMapV2`, `ShootingTracking` and absent
//!    `Selectable`/`InfluenceCostType` values.  Hidden `$IINGREDIENTGUID1..6`
//!    input edits extend `model.costs` only when a non-empty value is typed.
//! 5. **Influence cost type** is loaded and preserved (legacy `XMLSETCOSTS`
//!    deleted `Cost/InfluenceCostType` for ships; defect 28 in the backend).
//! 6. **Auto cargo** (`UPDATEAUTOCARGO`): the original omitted the
//!    "Adjusted to match global settings" tip for fixed-cargo ships; the port
//!    shows it whenever auto-adjust is active.  Trade field edits only update
//!    the ship's slot size while `$AUTOSHIPCARGO` is checked; the legacy
//!    handler overwrote `$ICARGOSTACK` from the transfer-amount inputs even
//!    with auto-adjust disabled.  Trade settings are UI-global: they survive
//!    `$BTRELOAD` and the language switch (legacy recreated the GUI and reset
//!    them to defaults via `RESETGLOBALSETTINGS`).
//! 7. **Description GUID** (`SAVEVEHICLE` 59404–59408): the legacy saver
//!    always stamped `InfoDescription` with `$IGUID_D`, allocating an empty
//!    text GUID for ships that had none.  The port writes a fresh GUID only
//!    when the description text was edited and leaves absent
//!    `InfoDescription` absent on an unchanged export; the text itself is not
//!    written (`SAVELANGUAGES` is not ported, reported as an export note).
//! 8. **Clone** (`$BTGETFRESHGUID`): the new object GUID (`free_guid`) and a
//!    distinct new description GUID are allocated; `editor.baseline` is reset
//!    to the empty model (exactly what `VehicleEditor::new` uses) so
//!    `render_new_asset` materialises the full ship asset instead of only the
//!    fields edited after cloning.  The clone keeps its source catalog record
//!    index, so `$BTRELOAD` restores the original ship.
//! 9. **Hidden fields**: `$IMAINTENANCEGUID1..2` edits extend
//!    `model.maintenances` only when non-empty text is typed; the regional
//!    fallback material of `XMLGETCOSTSFARMSFACTORIES` (51203–51236) is not
//!    materialised into `$IINGREDIENTGUID*` because the backend keeps the
//!    inherited `VectorElement` cost item intact.
//! 10. **Trigger panel**: the four radio buttons and target inputs work as in
//!     the original form (mode + display state, enable/disable/visibility via
//!     `HANDLETRIGGERRADIO`).  Target labels are read-only display values;
//!     mod-range exports (`$GUID >= $G_BASEGUIDLOWEST`) append the
//!     `OUTPUTTRIGGERS` trigger XML (59429) with the editor's trigger state.
//! 11. **Language switch**: the form is rebuilt (like `building_app`) and the
//!     in-memory model/edits are preserved; localized derived labels (model
//!     label, fixed-cargo `All`) are refreshed.  `$INAME`/`$IDESC` keep their
//!     current text.
//! 12. **Export notes instead of silent drops**: MOD folder creation,
//!     `modtool.tag`, `SAVELANGUAGES`, `SAVESKINS`, `PICKUPMODS`/`AUTOINSTALL`
//!     are not part of this XML-only export and are listed in the
//!     confirmation dialog / export status.  Shipyard selection
//!     (`$SHIPYARD[0..8]`) stays unported, so `editor.shipyard` is never set
//!     and no companion shipyard ModOps are emitted by the UI in this round.
//! 13. **`$CPROJECTILE` item insertion**: `$CPROJECTILE` is filled through
//!     `NativeForm::comboex_set_items`, which inserts real ComboBoxEx items
//!     with `CBEM_INSERTITEMW`/`CB_DELETESTRING` on the `ComboBoxEx32` window
//!     (an earlier `native.rs` revision sent `CB_ADDSTRING` to the inner
//!     ComboBox, which corrupted the heap on destroy; `native.rs` is fixed
//!     and covered by `vehicle_window::comboex_set_items_uses_comboex_messages_and_destroys_cleanly`).
//!     Reads/selection still use the inner combo, which shares the item list
//!     and control id, so `CBN_SELCHANGE` from the dropdown resolves to
//!     `$CPROJECTILE`.
//! 14. **Hidden controls kept hidden** like the source: `$CMESHPLACEMENT`,
//!     `$CPATHPLANNERLAYER`, `$CUNLOADALL`, the shipyard grid and
//!     `$BTSHIPYARDUP`/`$DOWN`/`$BTRESTOREYARD` are created hidden
//!     (61647–61655, 61688, 61539–61550, 61791–61798); the two combos are
//!     still initialised/synced/committed programmatically.
//! 15. **Registered GUID ranges** (`--creator` + `--guid-registry`):
//!     `app::guid_allocator_from_options` feeds `GuidAllocator`; the clone
//!     object GUID, its companion description GUID and the fresh description
//!     GUID of an edited existing ship are allocated inside the creator range
//!     (`free_guid_with_extra`, reserving the object GUID), falling back to
//!     the legacy `1400000000+` scan when unconfigured or exhausted.
//! 16. **Export self-check**: the generated `<ModOps>` document passes
//!     `packaging::validate_export_modops` before the file is written; fatal
//!     errors abort the export without touching the target path, lint notes
//!     are appended to the export notes.
//! 17. **Wave 7a pickers** (`PickerSeam` + shared helpers in `app.rs`):
//!     `$BTMODEL` (`_lModels` chooser via `model_viewer::choose_model`),
//!     `$BTMODELVIEW` (in-process `ModelViewer` toggle replacing the external
//!     `ModelView.exe`; Esc/close/language/run-loop cleanup, button images),
//!     `$BTFIXEDCARGO` (`#_pProducts`; Ctrl+click clears to `All`),
//!     `$BTINGREDIENT1..4` (`#_pProducts`, default amount `10`, model costs via
//!     `set_cost_field`, tooltip `label\nGUID: guid`), `$BTEXP1..6`
//!     (`#_lExpedition`, `$ODICTEXP` via `expedition_attribute_for_guid`,
//!     `Perk*` amount `1` else `15`, rebuilds the expedition rows), and the
//!     four trigger-target buttons (`apply_trigger_target_pick` +
//!     `sync_trigger_values`).  Product-icon PNG blitting is skipped (BMP
//!     fallbacks; tooltips are set).
//! 18. **Wave 7b**: `IMPORTOBJECT` (49386–49394) on F9 / Ctrl+O /
//!     `$DEFIMPORT` and XML-search results via
//!     `quickload::pick_import_object[_preview]_with` (`$APPMODE` 5 Vehicle →
//!     `#_sShips`; preview when `Settings::item_preview`) → `parse_import_guid`
//!     → `load_search_result_guid`; cross-editor handoff (`template_for_guid` /
//!     `template_editor_kind` with `_tAll` fallback) from Finder, related items
//!     and import; `DEFSAVE`/`DEFLOAD` quick files (`vehicles.quick` family +
//!     sidecars) in `<settings-app-root>/quicksave` (`$DEFCANCEL` and editor
//!     switches save, startup bind loads; **gap**: `DEFLOAD` restores form
//!     controls only, the typed vehicle state is not refreshed); first-run
//!     `#welcome` help; `$BTFINDER` opens the configured external editor on
//!     `Temp/export/current/assets.xml` via `ShellExecuteW` (honest notice
//!     when missing); `$BTFINDERCUR` opens `history_ui::open_history` over the
//!     persistent `History` stack (modal deviation); F44 `RELOADAPP` outcomes
//!     re-enter `app::run` in-process. `$DEFEXPORT` (SAVEVEHICLE 59566 →
//!     `CREATEMOD`) opens the native F14 dialog (`createmod_ui::open_create_mod`)
//!     with a `CreateModRequest` built by `build_create_mod_request` (name,
//!     GUIDs, raw XML, `<ModTool>`, icon; Vehicle names carry no region suffix);
//!     `--auto-save` keeps the raw XML output. The vehicle form has no
//!     `$BTPEEK` control (`MAX_ING = 4` in `CHECKINGREDIENTS`).
//!
//! # Not ported (honest native notices, never faked)
//!
//! Default model/sound-style reset via `$BTMODELDEF` is implemented as *current
//! GUID as model GUID* (the legacy `$G_LASTGUID` caching is the asset GUID
//! here), ingredient/maintenance button icon blitting (`GUICTRLSETPNG`; the
//! `_tAll`/icon cache is absent from the recovered distribution, tooltips are
//! set), skin WatchDog search / MOD clone pipeline
//! (`$BTADDSKIN`/`$BTCLONESKIN`), shipyard grid and shipyard/trade-route
//! load/save/restore, global session editors, history, ModTool configuration,
//! and the Tools context menu entries.  The F14 request leaves
//! `ExportRequest::model` as `None` (the `$MODEL` argument/FIXMODEL ship-model
//! copy and `SAVESKINS` extra resources are not wired); the raw `--auto-save`
//! output stays XML-only.  Manual GUID editing through the
//! `--manual-guid` input is not committed (the model GUID is set by
//! `$BTMODELDEF`/Clone).  `$BTOBJID` and `$BTSHOWMYITEMS` are no-ops in the
//! source vehicle dispatch and stay no-ops.  The vehicle form has no
//! `$BTMAINTENANCE1/2` / `$BTCHOOSEINFLUENCECOSTTYPE` controls; only
//! `$BTINGREDIENT1..4` are wired (`CHECKINGREDIENTS(..., 4)`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetClientRect, GetWindowLongPtrW, GetWindowRect,
};

use modtool_features::editors_objects::{
    CostItem, GlobalTradeSettings, MaintenanceItem, VEHICLE_TEMPLATES, VehicleModel,
    VehicleSaveOptions, asset_guid_value, autoit_int, find_asset,
};

use crate::app::{
    APP_TITLE, EditorKind, LaunchOptions, PickerSeam, Prompt, apply_export_modtool_block,
    apply_trigger_target_pick, base_modtool_data, build_prompt, modtool_author, pick_filter,
    pick_model, pick_trigger_target, sanitize_file_name, save_file_dialog,
    trigger_target_kind_for_var, trigger_target_var_names,
};
use crate::finder_ui::{FinderCatalog, FinderEntry, FinderOptions};
use crate::form::{Lang, translate};
use crate::form_data_vehicle::{VEHICLE_CONTROLS, VEHICLE_MENUS, VEHICLE_WINDOW};
use crate::html_ui::{HtmlCommand, HtmlPanel, HtmlPanelOptions};
use crate::loader::{CatalogLoader, LoadedCatalog, LoaderEvent};
use crate::model_viewer::{
    ModelViewer, ModelViewerOptions, model_viewer_button_image, open_model_viewer,
};
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages};
use crate::product::{GuidAllocator, TriggerMode, free_guid_with_extra};
use crate::resources::Resources;
use crate::texts::GameTexts;
use crate::vehicle::{
    DEFAULT_VEHICLE_GUID, MOD_GUID_BASE, ProjectileEntry, VehicleState, is_mod_guid,
    mesh_placement_index, mesh_placement_items, mesh_placement_value, modops_wrapper,
    path_planner_index, path_planner_items, path_planner_value, projectile_entries,
};
use crate::vehicle_skins::{self, NewSkin};

/// `$COL_BACKCOLOR` / `$C_BACKCOLOR` (beige input background).
const COL_BACK: u32 = 14_340_007;
/// `$COL_GREEN` (`$ICARGOSTACK` auto-adjusted, CanBeAttackedByPlayer = 1).
const COL_GREEN: u32 = 10_547_360;
/// `$COL_RED` (CanBeAttackedByPlayer = 0).
const COL_RED: u32 = 15_769_760;
/// `$COL_YELLOW` clone/Mod-GUID background (`UPDATEGUIDLABEL`).
const COL_MOD_YELLOW: u32 = 15_843_084;

/// Unported parts of `SAVEVEHICLE` that this XML-only export does not write.
const PACKAGING_NOTES: [&str; 4] = [
    "MOD folder creation (CREATEMOD), modtool.tag, PICKUPMODS and AUTOINSTALL are not ported",
    "description text/language files (SAVELANGUAGES) are not written by this XML export",
    "The ship is not added to a shipyard; edit or clone a shipyard with \"Import shipyards...\"",
    "DLC dependency warning and AnnoMods success announcement are not ported",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PromptAction {
    CloneObject,
}

/// Result of writing the asset part of one export.
struct ExportOutcome {
    output: String,
    notes: Vec<String>,
    changed: bool,
}

#[derive(Debug, Clone)]
struct VehicleExportBundle {
    guid: String,
    description_guid: String,
    name: String,
    description: String,
    is_new: bool,
    output: String,
    modtool_data: modtool_features::export::ModToolData,
    author: String,
    notes: Vec<String>,
    changed: bool,
}

pub struct VehicleApp {
    opts: LaunchOptions,
    resources: Resources,
    lang: Lang,
    form: NativeForm,
    loader: CatalogLoader,
    loaded: Option<LoadedCatalog>,
    texts: GameTexts,
    state: Option<VehicleState>,
    current_icon: Option<String>,
    /// Skins cloned in this session, written into the ship's mod.
    new_skins: Vec<NewSkin>,
    projectiles: Vec<ProjectileEntry>,
    /// `$G_AUTOSHIPCARGO` (default 1): UI-global auto cargo flag.
    auto_cargo: bool,
    /// UI-global trade/route settings shown in `$TRADEROUTEPROPERTIES*` etc.;
    /// mirrored into `state.trade` for `VehicleEditor::update_auto_cargo`.
    trade: GlobalTradeSettings,
    /// Registered creator GUID range (`--creator` + `--guid-registry`),
    /// `None` = legacy `1400000000+` allocation.
    allocator: Option<GuidAllocator>,
    prompt: Option<Prompt>,
    prompt_action: Option<PromptAction>,
    /// In-process native help panel (`INFOBOX` → `HtmlPanel`, F49).
    help_panel: Option<HtmlPanel>,
    /// In-process model viewer (`$BTMODELVIEW` toggle).
    model_viewer: Option<ModelViewer>,
    /// One-shot test seam for the modal picker helpers.
    picker_seam: PickerSeam,
    /// Test/evidence override for the writable quicksave workspace root.
    quick_root_override: Option<PathBuf>,
    /// Persistent `$G_HISTORY` stack (`HISTADDTHIS` on every load).
    history: modtool_features::history::History,
    /// Test seam: writable `@ScriptDir` for F14 exports.
    export_root_override: Option<PathBuf>,
    /// Last F14 `CREATEMOD` request built by an export (test seam).
    last_create_request: Option<crate::createmod_ui::CreateModRequest>,
    quit: bool,
    next_editor: Option<EditorKind>,
    started: Instant,
    bound_once: bool,
    report_written: bool,
    load_error_reported: bool,
    export_status: Option<String>,
}

/// Trimmed non-empty text -> `Some`, otherwise `None`.
fn opt_text(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn show_opt(value: &Option<String>) -> String {
    value.clone().unwrap_or_default()
}

/// Next unused Mod-range GUID, skipping catalog GUIDs and explicit `taken`
/// values (the legacy `GETFREEGUID($G_BASEGUID)` scan plus a collision guard
/// for a second, distinct description GUID).
fn next_free_guid(loaded: &LoadedCatalog, taken: &[&str]) -> String {
    let mut candidate = MOD_GUID_BASE;
    loop {
        let text = candidate.to_string();
        if !taken.contains(&text.as_str())
            && !loaded.catalog.assets.iter().any(|asset| asset.guid == text)
        {
            return text;
        }
        candidate += 1;
    }
}

/// Allocate a fresh GUID, preferring the registered creator range
/// (`free_guid_with_extra` with every numeric `taken` GUID reserved) and
/// guaranteeing the result is not one of `taken`.
///
/// The legacy fallback inside `free_guid_with_extra` (`free_guid`) ignores
/// `extra_used` and always starts at `1400000000`, so a collision with a
/// reserved GUID is resolved by the upward `next_free_guid` scan.
fn allocate_guid(
    loaded: &LoadedCatalog,
    allocator: Option<&GuidAllocator>,
    taken: &[&str],
) -> String {
    let extra_used: Vec<u32> = taken
        .iter()
        .filter_map(|guid| guid.trim().parse::<u32>().ok())
        .collect();
    let candidate = free_guid_with_extra(loaded, allocator, &extra_used);
    if !taken.contains(&candidate.as_str()) {
        return candidate;
    }
    next_free_guid(loaded, taken)
}

/// Mutable borrow of the trade setting behind one GUI control.
fn trade_field_mut<'a>(trade: &'a mut GlobalTradeSettings, var: &str) -> Option<&'a mut String> {
    match var {
        "$TRADEROUTEPROPERTIES[0]" => Some(&mut trade.max_good_transfer_amount_normal),
        "$TRADEROUTEPROPERTIES[1]" => Some(&mut trade.max_trade_actions_per_station_normal),
        "$TRADEROUTEPROPERTIES[2]" => Some(&mut trade.max_good_transfer_amount_oil),
        "$TRADEROUTEPROPERTIES[3]" => Some(&mut trade.max_trade_actions_per_station_oil),
        "$TRADEROUTEPROPERTIES[4]" => Some(&mut trade.max_good_transfer_amount_charter),
        "$IHARBOURRANGE" => Some(&mut trade.harbour_range),
        "$TRADERREROLLINTERVALL" => Some(&mut trade.trader_reroll_interval),
        "$TRADERREROLLCOSTBASE" => Some(&mut trade.trader_reroll_cost_base),
        "$TRADERREROLLCOSTINCREASE" => Some(&mut trade.trader_reroll_cost_increase),
        _ => None,
    }
}

fn walking_field_mut(model: &mut VehicleModel, index: usize) -> Option<&mut Option<String>> {
    let walking = &mut model.walking;
    match index {
        0 => Some(&mut walking.forward_speed),
        1 => Some(&mut walking.acceleration),
        2 => Some(&mut walking.deceleration),
        3 => Some(&mut walking.turn_radius),
        4 => Some(&mut walking.turn_speed),
        5 => Some(&mut walking.turn_speed_in_place),
        6 => Some(&mut walking.leaning_max_angle),
        7 => Some(&mut walking.wind_min_slowdown_factor),
        8 => Some(&mut walking.wind_max_speedup_factor),
        _ => None,
    }
}

fn walking_field(model: &VehicleModel, index: usize) -> Option<&Option<String>> {
    let walking = &model.walking;
    match index {
        0 => Some(&walking.forward_speed),
        1 => Some(&walking.acceleration),
        2 => Some(&walking.deceleration),
        3 => Some(&walking.turn_radius),
        4 => Some(&walking.turn_speed),
        5 => Some(&walking.turn_speed_in_place),
        6 => Some(&walking.leaning_max_angle),
        7 => Some(&walking.wind_min_slowdown_factor),
        8 => Some(&walking.wind_max_speedup_factor),
        _ => None,
    }
}

fn attacker_field_mut(model: &mut VehicleModel, index: usize) -> Option<&mut Option<String>> {
    let attacker = &mut model.attacker;
    match index {
        0 => Some(&mut attacker.attack_range),
        1 => Some(&mut attacker.line_of_sight_range),
        2 => Some(&mut attacker.reload_time),
        3 => Some(&mut attacker.base_damage),
        4 => Some(&mut attacker.accuracy_base),
        5 => Some(&mut attacker.accuracy_increase_over_distance),
        6 => Some(&mut attacker.accuracy_speed_decay),
        7 => Some(&mut attacker.projectile_count),
        _ => None,
    }
}

fn attacker_field(model: &VehicleModel, index: usize) -> Option<&Option<String>> {
    let attacker = &model.attacker;
    match index {
        0 => Some(&attacker.attack_range),
        1 => Some(&attacker.line_of_sight_range),
        2 => Some(&attacker.reload_time),
        3 => Some(&attacker.base_damage),
        4 => Some(&attacker.accuracy_base),
        5 => Some(&attacker.accuracy_increase_over_distance),
        6 => Some(&attacker.accuracy_speed_decay),
        7 => Some(&attacker.projectile_count),
        _ => None,
    }
}

fn attackable_field_mut(model: &mut VehicleModel, index: usize) -> Option<&mut Option<String>> {
    let attackable = &mut model.attackable;
    match index {
        0 => Some(&mut attackable.maximum_hit_points),
        1 => Some(&mut attackable.self_heal_per_heal_tick),
        2 => Some(&mut attackable.accuracy_width),
        3 => Some(&mut attackable.alert_range),
        4 => Some(&mut attackable.self_heal_paused_time_if_attacked),
        5 => Some(&mut attackable.can_be_attacked_by_player),
        _ => None,
    }
}

fn attackable_field(model: &VehicleModel, index: usize) -> Option<&Option<String>> {
    let attackable = &model.attackable;
    match index {
        0 => Some(&attackable.maximum_hit_points),
        1 => Some(&attackable.self_heal_per_heal_tick),
        2 => Some(&attackable.accuracy_width),
        3 => Some(&attackable.alert_range),
        4 => Some(&attackable.self_heal_paused_time_if_attacked),
        5 => Some(&attackable.can_be_attacked_by_player),
        _ => None,
    }
}

/// Write `model.costs[index]` field, extending with empty `CostItem`s only
/// when a non-empty value is typed (`None` clears an existing slot field).
fn set_cost_field(costs: &mut Vec<CostItem>, index: usize, value: &str, ingredient: bool) {
    let Some(text) = opt_text(value) else {
        if let Some(item) = costs.get_mut(index) {
            if ingredient {
                item.ingredient = None;
            } else {
                item.amount = None;
            }
        }
        return;
    };
    if costs.len() <= index {
        costs.resize(index + 1, CostItem::default());
    }
    let item = &mut costs[index];
    if ingredient {
        item.ingredient = Some(text);
    } else {
        item.amount = Some(text);
    }
}

/// Write `model.maintenances[index].product`, extending only for non-empty
/// typed text.
fn set_maintenance_field(maintenances: &mut Vec<MaintenanceItem>, index: usize, value: &str) {
    let Some(text) = opt_text(value) else {
        if let Some(item) = maintenances.get_mut(index) {
            item.product = None;
        }
        return;
    };
    if maintenances.len() <= index {
        maintenances.resize(index + 1, MaintenanceItem::default());
    }
    maintenances[index].product = Some(text);
}

/// Asset part of `SAVEVEHICLE` (59389–59602) without the file dialog / file
/// write: updates the model and working DOM, renders the new asset or saves
/// into the loaded catalog document and wraps everything in `<ModOps>`.
fn build_export(
    state: &mut VehicleState,
    loaded: &mut LoadedCatalog,
    editor_files: Option<&Path>,
    allocator: Option<&GuidAllocator>,
) -> Result<ExportOutcome, String> {
    let mut notes: Vec<String> = Vec::new();
    // SAVEVEHICLE 59404–59408: description text changed -> new text GUID.
    if !state.editor.is_new && state.description != state.baseline_description {
        let new_description = allocate_guid(
            loaded,
            allocator,
            &[state.guid(), state.description_guid.as_str()],
        );
        state.editor.model.standard.info_description = Some(new_description.clone());
        state.description_guid = new_description;
        state.baseline_description = state.description.clone();
    }
    // OUTPUTMODEL / XGETMODELSTRING 54613–54667: resolve a changed model GUID
    // to its variation filename when the model cache exists.
    let mut options = VehicleSaveOptions::default();
    let model_guid = state.editor.model.model_guid.clone().unwrap_or_default();
    let baseline_model_guid = state.editor.baseline.model_guid.clone().unwrap_or_default();
    if !model_guid.trim().is_empty() && model_guid != baseline_model_guid {
        if let Some(filename) =
            crate::app::model_path_for_guid(Some(loaded), editor_files, &model_guid)
        {
            options.model_filename_for_guid = Some(filename);
        }
    }
    let (asset_xml, companion, changed) = if state.editor.is_new {
        let doc = state
            .editor
            .render_new_asset(&options)
            .map_err(|error| format!("could not render the new vehicle asset: {error}"))?;
        let asset = doc
            .root_element()
            .ok_or_else(|| "the rendered vehicle document has no root element".to_owned())?;
        let xml = modtool_anno::splitter::serialize_asset_xml(&doc, asset)
            .map_err(|error| format!("could not serialize the new vehicle asset: {error}"))?;
        (xml, Vec::new(), true)
    } else {
        let record_index = state
            .record_index
            .ok_or_else(|| "the loaded vehicle has no catalog record".to_owned())?;
        let node = {
            let record = loaded
                .catalog
                .assets
                .get(record_index)
                .ok_or_else(|| format!("asset #{record_index} is outside the catalog"))?;
            loaded
                .index
                .node_for_record(record_index, record)
                .filter(|&candidate| {
                    asset_guid_value(&loaded.document, candidate).as_deref() == Some(state.guid())
                })
        };
        let node = node
            .or_else(|| find_asset(&loaded.document, state.guid()))
            .ok_or_else(|| format!("asset {} was not found in the loaded catalog", state.guid()))?;
        let report = state
            .editor
            .save_node(&mut loaded.document, node, &options)
            .map_err(|error| format!("could not update the vehicle asset: {error}"))?;
        let xml = modtool_anno::splitter::serialize_asset_xml(&loaded.document, node)
            .map_err(|error| format!("could not serialize the vehicle asset: {error}"))?;
        notes.extend(report.warnings.iter().cloned());
        (xml, report.companion_modops, report.changed)
    };
    let output = modops_wrapper(state.guid(), &asset_xml, &companion);
    for note in PACKAGING_NOTES {
        notes.push(note.to_owned());
    }
    Ok(ExportOutcome {
        output,
        notes,
        changed,
    })
}

impl VehicleApp {
    pub fn new(opts: LaunchOptions) -> Result<Self, String> {
        let resources = Resources::discover(
            opts.assets.as_deref(),
            opts.res.as_deref(),
            opts.editor_files.as_deref(),
            opts.texts.as_deref(),
            opts.modtool_dir.as_deref(),
        );
        let allocator = crate::app::guid_allocator_from_options(&opts)?;
        let lang = opts.lang;
        let texts = resources.load_texts(lang).unwrap_or_default();
        let mut window = VEHICLE_WINDOW;
        window.title = APP_TITLE;
        let form = NativeForm::create(
            &window,
            VEHICLE_CONTROLS,
            VEHICLE_MENUS,
            &resources,
            lang,
            CreateOptions {
                position: match (opts.x, opts.y) {
                    (Some(x), Some(y)) => Some((x, y)),
                    _ => None,
                },
                owner: None,
                manual_guid: opts.manual_guid,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        let mut app = Self {
            opts,
            resources,
            lang,
            form,
            loader: CatalogLoader::new(),
            loaded: None,
            texts,
            state: None,
            current_icon: None,
            new_skins: Vec::new(),
            projectiles: Vec::new(),
            auto_cargo: true,
            trade: GlobalTradeSettings::defaults(),
            allocator,
            prompt: None,
            prompt_action: None,
            help_panel: None,
            model_viewer: None,
            picker_seam: PickerSeam::default(),
            quick_root_override: None,
            history: modtool_features::history::History::new(),
            export_root_override: None,
            last_create_request: None,
            quit: false,
            next_editor: None,
            started: Instant::now(),
            bound_once: false,
            report_written: false,
            load_error_reported: false,
            export_status: None,
        };
        app.initialise_controls();
        app.form.show();
        if app.opts.welcome_help
            && let Some(anchor) = crate::app::welcome_anchor_if_due(&app.resources, app.lang)
        {
            app.open_help(&anchor);
        }
        app.start_loading();
        Ok(app)
    }

    /// Icon drawing with this editor's data.
    fn icons(&self) -> crate::object_icon::IconContext<'_> {
        crate::object_icon::IconContext {
            loaded: self.loaded.as_ref(),
            resources: &self.resources,
            texts: &self.texts,
            lang: self.lang,
        }
    }

    fn text_for(&self, guid: &str) -> String {
        if guid.is_empty() {
            String::new()
        } else {
            self.texts.text_for_id(guid)
        }
    }

    /// Initial control state from `VEHICLE_EDITOR` 73566–73598:
    /// combo items (`$CPATHPLANNERLAYER`, `$CMESHPLACEMENT`, `$CPROJECTILE`),
    /// trigger radio "Always", `$AUTOSHIPCARGO` and the
    /// `RESETGLOBALSETTINGS` defaults.
    fn initialise_controls(&mut self) {
        let path_items = path_planner_items(self.lang);
        self.form
            .combo_set_items("$CPATHPLANNERLAYER", &path_items, Some(0));
        let mesh_items = mesh_placement_items(self.lang);
        self.form
            .combo_set_items("$CMESHPLACEMENT", &mesh_items, Some(0));
        self.projectiles = projectile_entries(self.resources.editor_files.as_deref(), self.lang);
        let mut projectile_items = vec!["---".to_owned()];
        projectile_items.extend(self.projectiles.iter().map(|entry| entry.display.clone()));
        self.form
            .comboex_set_items("$CPROJECTILE", &projectile_items, None);
        self.form.set_text("$LBAPPTITLE", "");
        if let Some(state) = self.state.as_ref() {
            self.form.set_checked(
                "$CSPECIALMOVEMENTTYPE",
                state.editor.model.air_constant_height,
            );
        }
        self.form.set_checked("$AUTOSHIPCARGO", self.auto_cargo);
        self.form.set_checked("$CTRIGGERTRUE", true);
        self.apply_trigger_mode(TriggerMode::Always);
        self.show_trade_controls();
        if self.auto_cargo {
            self.form.set_bk_color_var("$ICARGOSTACK", Some(COL_GREEN));
        } else {
            self.form.set_bk_color_var("$ICARGOSTACK", Some(COL_BACK));
        }
    }

    /// Write the UI-global trade settings into their form controls
    /// (`RESETGLOBALSETTINGS` 73540–73551).
    fn show_trade_controls(&self) {
        let trade = &self.trade;
        self.form.set_text(
            "$TRADEROUTEPROPERTIES[0]",
            &trade.max_good_transfer_amount_normal,
        );
        self.form.set_text(
            "$TRADEROUTEPROPERTIES[1]",
            &trade.max_trade_actions_per_station_normal,
        );
        self.form.set_text(
            "$TRADEROUTEPROPERTIES[2]",
            &trade.max_good_transfer_amount_oil,
        );
        self.form.set_text(
            "$TRADEROUTEPROPERTIES[3]",
            &trade.max_trade_actions_per_station_oil,
        );
        self.form.set_text(
            "$TRADEROUTEPROPERTIES[4]",
            &trade.max_good_transfer_amount_charter,
        );
        self.form.set_text("$IHARBOURRANGE", &trade.harbour_range);
        // `$TRADERREROLLINTERVALL` is not part of the Vehicle form inventory;
        // set_text is a no-op when the control is absent.
        self.form
            .set_text("$TRADERREROLLINTERVALL", &trade.trader_reroll_interval);
        self.form
            .set_text("$TRADERREROLLCOSTBASE", &trade.trader_reroll_cost_base);
        self.form.set_text(
            "$TRADERREROLLCOSTINCREASE",
            &trade.trader_reroll_cost_increase,
        );
    }

    fn start_loading(&mut self) {
        if self.opts.no_load {
            return;
        }
        let Some(assets) = self.resources.assets.clone() else {
            return;
        };
        if let Err(error) = self.loader.start(assets) {
            eprintln!("warning: {error}");
        } else {
            self.form.set_text("$LBAPPTITLE", "Loading...");
        }
    }

    pub fn run_loop(&mut self) -> Option<EditorKind> {
        let deadline = self
            .opts
            .auto_close_ms
            .map(|ms| self.started + Duration::from_millis(ms));
        loop {
            self.poll_loader();
            if self.opts.exit_after_bind && self.bound_once && !self.report_written {
                self.write_report();
            }
            if self.opts.exit_after_bind && self.bound_once {
                self.quit = true;
            }
            if self.quit {
                break;
            }
            if let Some(deadline) = deadline {
                if Instant::now() >= deadline {
                    self.write_report();
                    self.quit = true;
                    break;
                }
            }
            if !pump_messages(15) {
                break;
            }
            for event in drain_events() {
                self.dispatch(event);
                if self.quit {
                    break;
                }
            }
        }
        if let Some(prompt) = self.prompt.take() {
            drop(prompt);
        }
        if let Some(panel) = self.help_panel.take() {
            panel.close();
        }
        if let Some(mut viewer) = self.model_viewer.take() {
            viewer.close();
        }
        self.write_report();
        crate::app::remember_editor_session(self.form.hwnd, self.lang);
        self.next_editor
    }

    fn poll_loader(&mut self) {
        for event in self.loader.poll() {
            match event {
                LoaderEvent::Progress(progress) => {
                    if !self.bound_once {
                        self.form.set_text("$LBAPPTITLE", progress.stage.label());
                    }
                }
                LoaderEvent::Finished(result) => match *result {
                    Ok(loaded) => {
                        self.loaded = Some(loaded);
                        self.texts = self.resources.load_texts(self.lang).unwrap_or_default();
                        self.bind_default();
                        self.form.set_text("$LBAPPTITLE", "");
                    }
                    Err(error) => {
                        self.form.set_text("$LBAPPTITLE", "");
                        if !self.load_error_reported {
                            self.load_error_reported = true;
                            message_box(
                                self.form.hwnd,
                                &format!("Could not load assets.xml:\n{error}"),
                                APP_TITLE,
                                0x30,
                            );
                        }
                    }
                },
            }
        }
    }

    fn requested_guid(&self) -> String {
        self.opts
            .guid
            .clone()
            .or_else(|| std::env::var("MODTOOL_GUID").ok())
            .unwrap_or_else(|| DEFAULT_VEHICLE_GUID.to_owned())
    }

    /// Bind the requested GUID, the default ship (`100438`) or the first
    /// vehicle-template asset, whichever exists first.
    fn bind_default(&mut self) {
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let requested = self.requested_guid();
        let mut record_index = loaded
            .catalog
            .assets
            .iter()
            .position(|asset| asset.guid == requested);
        if record_index.is_none() {
            record_index = loaded
                .catalog
                .assets
                .iter()
                .position(|asset| asset.guid == DEFAULT_VEHICLE_GUID);
        }
        if record_index.is_none() {
            record_index = loaded.catalog.assets.iter().position(|asset| {
                VEHICLE_TEMPLATES.contains(&asset.effective_template.as_str())
                    || VEHICLE_TEMPLATES.contains(&asset.template.as_str())
            });
        }
        match record_index {
            Some(index) => {
                self.load_record(index);
                if self.state.is_some() {
                    self.load_quick_state();
                }
            }
            None => {
                message_box(
                    self.form.hwnd,
                    &format!("No Vehicle asset found in the catalog for GUID {requested}."),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    fn load_record(&mut self, record_index: usize) {
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        match VehicleState::load(
            loaded,
            record_index,
            self.resources.editor_files.as_deref(),
            &self.texts,
            self.lang,
        ) {
            Ok(mut state) => {
                // Trade settings are UI-global (`$G_*`/`TRADEROUTEPROPERTIES`).
                state.trade = self.trade.clone();
                let _ = self.history.add(state.guid());
                self.current_icon = None;
                self.state = Some(state);
                self.sync_form_from_model();
                self.bound_once = true;
                self.form.set_text("$LBAPPTITLE", "");
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not bind Vehicle asset: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    // -----------------------------------------------------------------
    // Model -> form
    // -----------------------------------------------------------------

    /// `__LOADVEHICLEXML` 58960–59118 + `XMLREADEXPEDITION` +
    /// `XMLGETCOSTSFARMSFACTORIES` + `UPDATEAUTOCARGO`.
    fn sync_form_from_model(&mut self) {
        let Some(state) = self.state.clone() else {
            return;
        };
        {
            let model = &state.editor.model;
            let form = &self.form;
            form.set_text("$IGUID", state.guid());
            form.set_bk_color_var(
                "$IGUID",
                Some(if is_mod_guid(state.guid()) {
                    COL_MOD_YELLOW
                } else {
                    COL_BACK
                }),
            );
            form.set_text("$IGUID_D", &state.description_guid);
            form.set_text("$INAME", &state.name);
            form.set_text("$IDESC", &state.description);
            form.set_text("$BTTEMPLATE", &model.template);
            let icon = self.current_icon_path().unwrap_or_default();
            self.icons().update_icon(form, &icon, "back_factory.bmp");

            // `$CPROJECTILE`: match `Attacker/ProjectileAsset` numerically
            // against the ComboBoxEx item params (index 0 is "---").
            let projectile = model
                .projectile_asset
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty());
            let selected = projectile.and_then(|value| {
                self.projectiles.iter().position(|entry| {
                    entry.guid == value || autoit_int(&entry.guid) == autoit_int(value)
                })
            });
            match selected {
                Some(index) => form.comboex_select("$CPROJECTILE", index + 1),
                None => form.comboex_clear_selection("$CPROJECTILE"),
            }

            // Skins list (`Object/Skins/SkinList/Item/SkinAssetGuid`).
            form.listview_clear("$LSKINS");
            for skin in &model.skins {
                form.listview_add_row("$LSKINS", &[self.skin_name(skin), skin.clone()]);
            }

            // Model variation.
            form.set_text("$IMODELGUID", &state.model_guid);
            form.set_text("$BTMODEL", &state.model_label);
            form.update_tip("$BTMODEL", &state.model_guid);

            // Checkboxes.
            form.set_checked("$CSHIPSELECTABLE", model.selectable_checkbox());
            form.set_checked("$CSHIPMULTISELECTABLE", model.multi_selectable_checkbox());
            form.set_checked("$CSPECIALMOVEMENTTYPE", model.air_constant_height);

            // Combos.
            form.combo_select(
                "$CMESHPLACEMENT",
                mesh_placement_index(model.mesh_placement.as_deref()).unwrap_or(0),
            );
            form.combo_select(
                "$CPATHPLANNERLAYER",
                path_planner_index(model.path_planner_layer.as_deref()).unwrap_or(0),
            );

            // Item container / maintenance / influence / crafting time.
            form.set_text("$INUMITEMSLOTS", &show_opt(&model.socket_count));
            form.set_text("$INUMCARGOSLOTS", &show_opt(&model.slot_count));
            form.set_text("$ICARGOSTACK", &show_opt(&model.stack_limit));
            form.set_text("$IMAINTENANCE", &show_opt(&model.ship_maintenance));
            form.set_text("$IINFLUENCE", &show_opt(&model.influence_cost_points));
            form.set_text("$ICRAFTINGTIME", &show_opt(&model.crafting_time_seconds));
            form.set_text("$IFIXEDCARGOGUID", &show_opt(&model.fixed_slot_content));
            form.set_text("$BTFIXEDCARGO", &state.fixed_cargo_label);

            // Walking / Attacker / Attackable property inputs.
            for index in 0..9 {
                if let Some(field) = walking_field(model, index) {
                    form.set_text(&format!("$VEHICLEPROPERTIES[{index}]"), &show_opt(field));
                }
            }
            for index in 0..8 {
                if let Some(field) = attacker_field(model, index) {
                    form.set_text(&format!("$ATTACKERPROPERTIES[{index}]"), &show_opt(field));
                }
            }
            for index in 0..5 {
                if let Some(field) = attackable_field(model, index) {
                    form.set_text(&format!("$ATTACKABLEPROPERTIES[{index}]"), &show_opt(field));
                }
            }
            // `$ATTACKABLEPROPERTIES[5]` is a push button showing "0"/"1".
            match model.attackable.can_be_attacked_by_player.as_deref() {
                Some(value) => {
                    form.set_text("$ATTACKABLEPROPERTIES[5]", value);
                    form.set_bk_color_var(
                        "$ATTACKABLEPROPERTIES[5]",
                        Some(if autoit_int(value) == 0 {
                            COL_RED
                        } else {
                            COL_GREEN
                        }),
                    );
                }
                None => {
                    form.set_text("$ATTACKABLEPROPERTIES[5]", "");
                    form.set_bk_color_var("$ATTACKABLEPROPERTIES[5]", Some(COL_BACK));
                }
            }

            // Costs: 4 visible amount inputs, 6 hidden ingredient GUIDs.
            for index in 0..4 {
                let amount = model
                    .costs
                    .get(index)
                    .and_then(|item| item.amount.as_deref())
                    .unwrap_or("");
                form.set_text(&format!("$IAMOUNT{}", index + 1), amount);
            }
            for index in 0..6 {
                let ingredient = model
                    .costs
                    .get(index)
                    .and_then(|item| item.ingredient.as_deref())
                    .unwrap_or("");
                form.set_text(&format!("$IINGREDIENTGUID{}", index + 1), ingredient);
            }
            for index in 0..4 {
                let ingredient = model
                    .costs
                    .get(index)
                    .and_then(|item| item.ingredient.as_deref())
                    .unwrap_or("");
                self.icons().set_png(
                    form,
                    &format!("$BTINGREDIENT{}", index + 1),
                    ingredient,
                    "back_factory.bmp",
                );
            }
            // Hidden maintenance GUID inputs.
            for index in 0..2 {
                let product = model
                    .maintenances
                    .get(index)
                    .and_then(|item| item.product.as_deref())
                    .unwrap_or("");
                form.set_text(&format!("$IMAINTENANCEGUID{}", index + 1), product);
                self.icons().set_png(
                    form,
                    &format!("$BTMAINTENANCE{}", index + 1),
                    product,
                    "back_factory.bmp",
                );
            }

            // Expedition (`XMLREADEXPEDITION`).
            form.set_text("$IEXPBASEMORALE", &show_opt(&model.expedition.base_morale));
            let rows = state.expedition_rows(self.resources.editor_files.as_deref(), &self.texts);
            for (index, (label, amount, attribute)) in rows.iter().enumerate() {
                form.set_text(&format!("$BTEXP{}", index + 1), label);
                form.set_text(&format!("$IEXP{}", index + 1), amount);
                form.set_text(&format!("$IEXPGUID{}", index + 1), attribute);
            }

            // Trade settings and auto cargo checkbox.
            self.show_trade_controls();
            form.set_checked("$AUTOSHIPCARGO", self.auto_cargo);

            // Trigger panel.
            self.sync_trigger_values(&state.trigger);
            self.apply_trigger_mode(state.trigger.mode);
        }
        // `UPDATEAUTOCARGO` runs after every load (LOADVEHICLEXML 58945).
        self.apply_update_auto_cargo();
    }

    /// `HANDLETRIGGERRADIO` 57322–57390: radio state and
    /// enable/disable/visibility of the population/object target controls.
    fn apply_trigger_mode(&self, mode: TriggerMode) {
        let radios = [
            ("$CTRIGGERTRUE", TriggerMode::Always),
            ("$CTRIGGERPOPULATION", TriggerMode::Population),
            ("$CTRIGGEROBJECT", TriggerMode::Objects),
            ("$CTRIGGERUNLOCK", TriggerMode::Unlock),
        ];
        for (var, radio_mode) in radios {
            self.form.set_checked(var, radio_mode == mode);
        }
        let labels = ["$LBLTRIG1", "$LBLTRIG2"];
        let pop_controls = [
            "$BTTRIGGERUNHIDEPOPULATION",
            "$BTTRIGGERUNLOCKPOPULATION",
            "$ITRIGGERUNHIDEPOPULATION",
            "$ITRIGGERUNLOCKPOPULATION",
        ];
        let obj_buttons = ["$BTTRIGGERUNHIDEOBJECT", "$BTTRIGGERUNLOCKOBJECT"];
        let obj_inputs = ["$ITRIGGERUNHIDEOBJECT", "$ITRIGGERUNLOCKOBJECT"];
        match mode {
            TriggerMode::Always => {
                for var in labels {
                    self.form.set_enabled_var(var, false);
                }
                for var in pop_controls
                    .iter()
                    .chain(obj_buttons.iter())
                    .chain(obj_inputs.iter())
                {
                    self.form.set_enabled_var(var, false);
                }
            }
            TriggerMode::Population => {
                for var in labels {
                    self.form.set_enabled_var(var, true);
                }
                for var in obj_buttons.iter().chain(obj_inputs.iter()) {
                    self.form.set_visible_var(var, false);
                    self.form.set_enabled_var(var, false);
                }
                for var in pop_controls {
                    self.form.set_enabled_var(var, true);
                    self.form.set_visible_var(var, true);
                }
            }
            TriggerMode::Objects => {
                for var in labels {
                    self.form.set_enabled_var(var, true);
                }
                for var in pop_controls {
                    self.form.set_visible_var(var, false);
                    self.form.set_enabled_var(var, false);
                }
                for var in obj_buttons.iter().chain(obj_inputs.iter()) {
                    self.form.set_enabled_var(var, true);
                    self.form.set_visible_var(var, true);
                }
            }
            TriggerMode::Unlock => {
                for var in labels {
                    self.form.set_enabled_var(var, true);
                }
                for var in pop_controls {
                    self.form.set_visible_var(var, false);
                    self.form.set_enabled_var(var, false);
                }
                for var in obj_buttons {
                    self.form.set_enabled_var(var, true);
                    self.form.set_visible_var(var, true);
                }
                for var in obj_inputs {
                    self.form.set_enabled_var(var, true);
                    self.form.set_visible_var(var, false);
                }
            }
        }
    }

    fn sync_trigger_values(&self, trigger: &crate::product::TriggerState) {
        let pairs: [(&str, &str, &str, &crate::product::TriggerTarget); 4] = [
            (
                "$BTTRIGGERUNHIDEPOPULATION",
                "$ITRIGGERUNHIDEPOPULATION",
                "$ITRIGGERUNHIDEPOPULATIONGUID",
                &trigger.unhide_population,
            ),
            (
                "$BTTRIGGERUNLOCKPOPULATION",
                "$ITRIGGERUNLOCKPOPULATION",
                "$ITRIGGERUNLOCKPOPULATIONGUID",
                &trigger.unlock_population,
            ),
            (
                "$BTTRIGGERUNHIDEOBJECT",
                "$ITRIGGERUNHIDEOBJECT",
                "$ITRIGGERUNHIDEOBJECTGUID",
                &trigger.unhide_object,
            ),
            (
                "$BTTRIGGERUNLOCKOBJECT",
                "$ITRIGGERUNLOCKOBJECT",
                "$ITRIGGERUNLOCKOBJECTGUID",
                &trigger.unlock_object,
            ),
        ];
        for (button, amount, guid, target) in pairs {
            self.form.set_text(button, &target.label);
            self.form.set_text(amount, &target.amount);
            self.form.set_text(guid, &target.guid);
        }
    }

    /// `UPDATEAUTOCARGO` 58913–58926: sync `state.trade`, let the backend copy
    /// the matching global transfer amount into `ItemContainer/StackLimit`
    /// while auto-adjust is on and show the adjusted value / colour / tip.
    fn apply_update_auto_cargo(&mut self) {
        if let Some(state) = self.state.as_mut() {
            state.trade = self.trade.clone();
        }
        let tip = translate(self.lang, "Adjusted to match global settings");
        let Some(state) = self.state.as_mut() else {
            if self.auto_cargo {
                let value = self.trade.auto_cargo_stack_limit(None).to_owned();
                self.form.set_text("$ICARGOSTACK", &value);
                self.form.set_bk_color_var("$ICARGOSTACK", Some(COL_GREEN));
                self.form.update_tip("$ICARGOSTACK", &tip);
            } else {
                self.form.set_bk_color_var("$ICARGOSTACK", Some(COL_BACK));
                self.form.update_tip("$ICARGOSTACK", "");
            }
            return;
        };
        let adjusted = state.apply_auto_cargo(self.auto_cargo);
        if adjusted {
            let limit = show_opt(&state.editor.model.stack_limit);
            self.form.set_text("$ICARGOSTACK", &limit);
            self.form.set_bk_color_var("$ICARGOSTACK", Some(COL_GREEN));
            self.form.update_tip("$ICARGOSTACK", &tip);
        } else {
            self.form.set_bk_color_var("$ICARGOSTACK", Some(COL_BACK));
            self.form.update_tip("$ICARGOSTACK", "");
        }
    }

    // -----------------------------------------------------------------
    // Event dispatch
    // -----------------------------------------------------------------

    fn dispatch(&mut self, event: UiEvent) {
        if self.prompt.is_some() {
            self.dispatch_prompt(event);
            return;
        }
        if self.dispatch_model_viewer(event) {
            return;
        }
        if self.dispatch_help(event) {
            return;
        }
        self.dispatch_main(event);
    }

    /// Route events for the in-process model viewer (`$BTMODELVIEW`): events
    /// of the viewer window and `Esc` close it; closing drops the window and
    /// resets the button image.
    fn dispatch_model_viewer(&mut self, event: UiEvent) -> bool {
        let Some(viewer) = self.model_viewer.as_mut() else {
            return false;
        };
        let hwnd = viewer.hwnd() as isize;
        let targets_viewer = match &event {
            UiEvent::Close { window }
            | UiEvent::Destroyed { window }
            | UiEvent::Command { window, .. }
            | UiEvent::MenuCommand { window, .. }
            | UiEvent::Notify { window, .. }
            | UiEvent::ContextMenu { window, .. }
            | UiEvent::Wheel { window, .. }
            | UiEvent::Key { window, .. } => *window == hwnd,
        };
        let escape = matches!(event, UiEvent::Key { vk: 0x1B, .. });
        if targets_viewer || escape {
            let closed = viewer.handle_event(event);
            if closed || viewer.is_closed() {
                self.model_viewer = None;
                self.form.set_image(
                    "$BTMODELVIEW",
                    &self.resources,
                    model_viewer_button_image(false),
                );
            }
            return true;
        }
        false
    }

    /// Route events for the in-process help panel (`INFOBOX` → `HtmlPanel`):
    /// panel button clicks/close go through `HtmlPanel::handle_event`; `Esc`
    /// while the panel is visible closes it; the panel is dropped when hidden.
    /// Returns `true` when the event was consumed by the panel.
    fn dispatch_help(&mut self, event: UiEvent) -> bool {
        let Some(panel) = self.help_panel.as_mut() else {
            return false;
        };
        let panel_hwnd = panel.hwnd() as isize;
        let belongs = matches!(
            event,
            UiEvent::Command { window, .. }
                | UiEvent::Close { window }
                | UiEvent::Destroyed { window }
                if window == panel_hwnd
        );
        if belongs {
            let command = panel.handle_event(event);
            let website = matches!(command, Some(HtmlCommand::Website));
            let hide = matches!(command, Some(HtmlCommand::Hide))
                || matches!(event, UiEvent::Destroyed { .. });
            if website {
                let _ = panel.open_website();
            }
            if hide && let Some(panel) = self.help_panel.take() {
                panel.close();
            }
            return true;
        }
        if panel.is_visible() && matches!(event, UiEvent::Key { vk, .. } if vk == 0x1B) {
            if let Some(panel) = self.help_panel.take() {
                panel.close();
            }
            return true;
        }
        false
    }

    fn dispatch_prompt(&mut self, event: UiEvent) {
        let Some(prompt) = self.prompt.as_mut() else {
            return;
        };
        prompt.handle_event(event);
        if prompt.done {
            let prompt = self.prompt.take().expect("prompt");
            let accepted = prompt.accepted;
            let value = prompt.value.clone();
            let action = self.prompt_action.take();
            self.form.enable(true);
            self.form.foreground();
            if accepted && action == Some(PromptAction::CloneObject) {
                self.finish_clone(value);
            }
        }
    }

    fn dispatch_main(&mut self, event: UiEvent) {
        match event {
            UiEvent::Close { window } | UiEvent::Destroyed { window }
                if window == self.form.hwnd as isize =>
            {
                self.quit = true;
            }
            UiEvent::Command { window, id, code } if window == self.form.hwnd as isize => {
                self.handle_command(id, code);
            }
            UiEvent::MenuCommand { window, id } if window == self.form.hwnd as isize => {
                self.handle_menu_command(id);
            }
            UiEvent::ContextMenu { window, target } if window == self.form.hwnd as isize => {
                self.handle_context_menu(target);
            }
            UiEvent::Key { vk, ctrl, .. } => self.handle_key(vk, ctrl),
            _ => {}
        }
    }

    /// `CHECKKEYBOARD` 52123–52187 (the port follows the task mapping: F7 is
    /// the language switch like the Product editor, F8/F9/Ctrl+O notices).
    fn handle_key(&mut self, vk: u32, ctrl: bool) {
        if !crate::settings_ui::shortcut_allowed(&self.resources, vk, ctrl) {
            return;
        }
        match vk {
            0x70 /* F1 */ => self.request_editor(EditorKind::Product),
            0x71 /* F2 */ => self.request_editor(EditorKind::Farm),
            0x72 /* F3 */ => self.request_editor(EditorKind::Factory),
            0x73 /* F4 */ => self.request_editor(EditorKind::Item),
            0x74 /* F5 */ => {} // already the active editor
            0x75 /* F6 */ => self.request_editor(EditorKind::Public),
            0x76 /* F7 */ => {} // TOGGLEMODELVIEWER: this editor has no viewer in the port yet
            0x77 /* F8 */ => self.open_xml_search_dialog(),
            0x78 /* F9 */ => self.import_object(),
            0x79 /* F10 */ => self.export(),
            0x4F /* O */ if ctrl => self.import_object(),
            0x53 /* S */ if ctrl => self.export(),
            _ => {}
        }
    }

    fn handle_context_menu(&mut self, target: isize) {
        if target == 0 {
            return;
        }
        let Some(hwnd) = self.form.var_by_hwnd(target as HWND) else {
            return;
        };
        let command = if hwnd == "$BTFINDERCUR" {
            self.form.show_menu_at("$BTFINDERCUR", true)
        } else if hwnd == "$DEFTOOLS" {
            self.form.show_menu_at("$DEFTOOLS", true)
        } else {
            None
        };
        if let Some(command) = command {
            self.handle_menu_command(command);
        }
    }

    /// `SHOWMENU` commands for `$MTOOLSCONTEXT` and `$MHISTORYCONTEXT`.
    /// Tools menu `$M_DEFGLOBAL`: native `CREATEGLOBALGUI` (F43, 65044–65471).
    fn open_global_settings_dialog(&mut self) {
        let app_dir = crate::settings_ui::settings_app_root(&self.resources);
        let game_dir = modtool_features::settings::Settings::load(&app_dir)
            .map(|load| load.settings.game_path)
            .unwrap_or_default();
        let options = crate::settings_ui::GlobalSettingsOptions::new(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &app_dir,
            &game_dir,
        );
        if let Err(error) = crate::settings_ui::open_global_settings(options) {
            message_box(
                self.form.hwnd,
                &format!("Could not open the start options: {error}"),
                APP_TITLE,
                0x30,
            );
        }
    }

    /// Tools menu `$M_DEFSETTINGS`: native `CREATEABOUTGUI` (F44, 65472–65743).
    fn open_about_dialog(&mut self) {
        let app_dir = crate::settings_ui::settings_app_root(&self.resources);
        let options = crate::settings_ui::AboutOptions::new(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &app_dir,
        );
        match crate::settings_ui::open_about(options) {
            Ok(outcome) => {
                let hwnd = self.form.hwnd;
                if crate::app::apply_about_outcome(&self.resources, &outcome, |notice| {
                    message_box(hwnd, notice, APP_TITLE, 0x30);
                }) {
                    self.quit = true;
                    self.next_editor = None;
                }
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not open the configuration: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// Writable sandbox root for the tool dialogs (`@ScriptDir` equivalent;
    /// never the read-only shipped `ModTool_5.5/ModTool` tree).
    fn tool_sandbox_root(&self) -> std::path::PathBuf {
        crate::settings_ui::settings_app_root(&self.resources)
    }

    /// Tools menu `$M_DEFSPLITTER`: native `CREATESPLITASSETSGUI` (F50,
    /// 68571–68690). The dialog gets a writable sandbox `app_dir`
    /// (`<settings-app-root>/split-app`) seeded with the shipped
    /// `bin/assetsplit.txt`, `bin/assetsplit.Backup` and
    /// `bin/used_templates.txt`, so "Edit…" and "Standard" work without
    /// touching the read-only original `bin/`. `source_xml/` inputs are read
    /// from the sandbox when prepared, else read-only from the shipped
    /// `source_xml/` or the live retail extraction (see
    /// `splitter_readonly_source`).
    fn open_splitter_dialog(&mut self) {
        let sandbox = self.tool_sandbox_root().join("split-app");
        let bin = sandbox.join("bin");
        if let Some(shipped) = &self.resources.modtool_dir {
            let source_bin = shipped.join("bin");
            for name in ["assetsplit.txt", "assetsplit.Backup", "used_templates.txt"] {
                let target = bin.join(name);
                let source = source_bin.join(name);
                if !target.exists() && source.is_file() {
                    if std::fs::create_dir_all(&bin).is_ok() {
                        let _ = std::fs::copy(&source, &target);
                    }
                }
            }
        }
        let mut options = crate::split_ui::SplitOptions::new().with_app_dir(&sandbox);
        if !sandbox.join("source_xml").join("assets.xml").is_file() {
            if let Some(source) = splitter_readonly_source(&self.resources, self.lang) {
                options = options.with_source(source);
            }
        }
        let _ =
            crate::split_ui::open_split_assets(self.form.hwnd, self.lang, &self.resources, options);
    }

    /// Tools menu `$M_DEFEMERGENCY`: native `CREATEEMERGENCYGUI` (F41,
    /// 64325–64453). Reads `res/` (`zzzTrigger` template), `EditorFiles/` and
    /// `html/` read-only from the resources; the generated
    /// `<sorter>zzzTrigger` mod is written to the game `mods` folder
    /// ([`crate::paths::game_mods_dir`]), as in the original.
    fn open_emergency_dialog(&mut self) {
        let mods_dir = crate::paths::game_mods_dir(&self.resources);
        let mut options = crate::emergency_ui::EmergencyOptions::new().with_mods_dir(&mods_dir);
        if let Some(res_dir) = &self.resources.res_dir {
            options = options.with_res_dir(res_dir);
        }
        if let Some(editor_files) = &self.resources.editor_files {
            options = options.with_editor_files_dir(editor_files);
        }
        let _ = crate::emergency_ui::open_emergency(
            self.form.hwnd,
            self.lang,
            &self.resources,
            options,
        );
    }

    /// Tools menu `$M_DEFMODMAN` / `$M_DEFCOMPOSE`: native `CREATEMODMANGUI`
    /// (F42, 64454–64892) and `CREATEJOINGUI` (F40, 63742–64170). The dialogs
    /// jump to each other (`$BTJUMPCOMPOSER` / `$BTJUMPMODMAN`), so they are
    /// looped here until one closes. `ModManager` paths live in the writable
    /// sandbox `<settings-app-root>/mod-tools` (game dir `anno/`), never in
    /// the shipped `ModTool_5.5/ModTool/new_mods` or the game `mods` folder
    /// (deviation: read-only original tree).
    fn open_mod_tools_dialog(&mut self, start_manager: bool) {
        seed_sandbox_bonus_mods(&self.resources);
        let manager = mod_tools_manager(&self.resources, self.lang);
        let mut manager_page = start_manager;
        loop {
            if manager_page {
                let options = crate::modman_ui::ModManOptions::new(manager.clone());
                match crate::modman_ui::mod_manager(
                    self.form.hwnd,
                    self.lang,
                    &self.resources,
                    options,
                ) {
                    Some(crate::modman_ui::ModManExit::Composer) => manager_page = false,
                    _ => break,
                }
            } else {
                let options = crate::modman_ui::ComposerOptions::new(manager.clone());
                match crate::modman_ui::mod_composer(
                    self.form.hwnd,
                    self.lang,
                    &self.resources,
                    options,
                ) {
                    Some(crate::modman_ui::ComposerExit::ModManager) => manager_page = true,
                    _ => break,
                }
            }
        }
    }

    /// Tools menu `$M_DEFICONLIB`: native `GENICONLIB` (52234-52237).
    fn open_icon_library_dialog(&mut self) {
        let Some(app_dir) = self.resources.modtool_dir.clone() else {
            message_box(
                self.form.hwnd,
                "ModTool directory was not found (GENICONLIB needs EditorFiles and modgraphics).",
                APP_TITLE,
                0x30,
            );
            return;
        };
        let compatibility = modtool_features::modmanager::CompatibilityList::default();
        let library =
            modtool_features::icons::IconLibrary::load_modtool_caches(&app_dir, &compatibility);
        if let Some(report) = crate::icon_ui::select_and_generate_icon_library(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &library,
        ) {
            let message = format!(
                "Icon library written: {} icons copied ({} DDS converted); skipped: {} without text, {} without template, {} unclassified, {} missing source; {} failed.",
                report.copied.len(),
                report
                    .copied
                    .iter()
                    .filter(|icon| icon.converted_dds)
                    .count(),
                report.skipped_no_text.len(),
                report.skipped_no_template.len(),
                report.skipped_unclassified.len(),
                report.skipped_missing_source.len(),
                report.failed.len(),
            );
            message_box(self.form.hwnd, &message, APP_TITLE, 0x40);
        }
    }

    /// Tools menu `$M_DEFGUIDMGR`: native `CREATEGUIDMGR` (F47, 67854–67975).
    fn open_guid_manager_dialog(&mut self) {
        let options = guid_manager_options(self.form.hwnd, self.lang, &self.resources);
        crate::guid_ui::create_guid_manager(options, &self.resources);
    }

    /// Tools menu `$M_DEFFERTILITY`: native `CREATEFERTILITYGUI` (F29,
    /// 58707–58795).
    fn open_fertility_dialog(&mut self) {
        let options = fertility_options(self.form.hwnd, self.lang, &self.resources);
        if let Err(error) = crate::fertility_ui::create_fertility_gui(options, &self.resources) {
            message_box(
                self.form.hwnd,
                &format!("Could not open the Fertility Editor: {error}"),
                APP_TITLE,
                0x30,
            );
        }
    }

    /// Tools menu `$M_IGNOREMODS`: native `CREATEIGNOREGUI` (F27, 58370–58471).
    fn open_ignore_mods_dialog(&mut self) {
        let options = crate::ignore_ui::IgnoreModsOptions::sandbox(
            self.form.hwnd,
            self.lang,
            &self.resources,
        );
        let _ = crate::ignore_ui::create_ignore_gui(options, &self.resources);
    }

    /// Tools menu `$DEFXMLSEARCH` / F8: native `FILTERXML` (F54, 70818–71286).
    /// Preset files are writable copies under `<settings-app-root>/filterxml/`
    /// seeded from the shipped `res/filter_all.txt` / `filter_all.Backup`.
    fn open_xml_search_dialog(&mut self) {
        let dir = self.tool_sandbox_root().join("filterxml");
        let presets = dir.join("filter_all.txt");
        let backup = dir.join("filter_all.Backup");
        let result = {
            let options = crate::search_ui::FilterXmlOptions::new(
                &presets,
                &backup,
                self.loaded.as_ref(),
                &self.texts,
            );
            crate::search_ui::filter_xml(self.form.hwnd, self.lang, &self.resources, &options)
        };
        match result {
            crate::search_ui::FilterXmlResult::OpenAsset(guid) => {
                self.load_search_result_guid(&guid);
            }
            crate::search_ui::FilterXmlResult::ImportObject => {
                self.import_object();
            }
            crate::search_ui::FilterXmlResult::Cancelled => {}
        }
    }

    /// `LOADOBJECT($RES)` for a chosen GUID (72105–72174): hand off to the
    /// owning main editor when the template belongs elsewhere, otherwise clear
    /// this editor's quick files and load the Vehicle record.
    fn load_search_result_guid(&mut self, guid: &str) {
        let guid = guid.trim();
        if guid.is_empty() {
            return;
        }
        if let Some(kind) = crate::app::cross_editor_kind_for_guid(
            self.loaded.as_ref(),
            self.resources.editor_files.as_deref(),
            guid,
            EditorKind::Vehicle,
        ) {
            let workspace = self.quick_workspace();
            if let Some(quick_kind) = crate::app::quick_kind_for_editor(kind) {
                let _ = crate::app::clear_quick_kind(&workspace, quick_kind);
            }
            crate::app::request_load_guid(guid);
            self.request_editor(kind);
            return;
        }
        let workspace = self.quick_workspace();
        let _ = crate::app::clear_quick_kind(&workspace, crate::quicksave::QuickSaveKind::Vehicle);
        let index = self.loaded.as_ref().and_then(|loaded| {
            loaded
                .catalog
                .assets
                .iter()
                .position(|asset| asset.guid == guid)
        });
        match index {
            Some(index) => self.load_record(index),
            None => {
                message_box(
                    self.form.hwnd,
                    &format!("Asset {guid} is not in the loaded catalog."),
                    APP_TITLE,
                    0x40,
                );
            }
        }
    }

    /// Catalog entries for `GLOBALFINDER` seeded from the loaded catalog
    /// (guid, translated/asset name, effective template); falls back to the
    /// `EditorFiles` `xml.list` catalog when no catalog is loaded.
    fn finder_catalog(&self) -> FinderCatalog {
        let mut entries: Vec<FinderEntry> = Vec::new();
        if let Some(loaded) = &self.loaded {
            for asset in &loaded.catalog.assets {
                let guid = asset.guid.trim();
                if guid.is_empty() {
                    continue;
                }
                let translated = self.texts.text_for_id(guid);
                let text = if translated != guid {
                    translated
                } else if !asset.name.trim().is_empty() {
                    asset.name.trim().to_owned()
                } else {
                    guid.to_owned()
                };
                let template = if !asset.effective_template.trim().is_empty() {
                    Some(asset.effective_template.trim().to_owned())
                } else if !asset.template.trim().is_empty() {
                    Some(asset.template.trim().to_owned())
                } else {
                    None
                };
                entries.push(FinderEntry {
                    guid: guid.to_owned(),
                    text,
                    template,
                });
            }
        }
        if entries.is_empty() {
            return FinderCatalog::from_resources(&self.resources, self.lang, true);
        }
        FinderCatalog::from_entries(entries, true)
    }

    /// `$BTFINDER` / `$BTFINDERCUR` → native `GLOBALFINDER` (F55,
    /// `finder_ui::global_finder`). A chosen GUID is loaded through
    /// `load_search_result_guid`; cancel is a no-op. (Deviation from the 5.5
    /// source, where `$BTFINDER` launched the external XML editor and
    /// `$BTFINDERCUR` toggled the history list; history stays on its context
    /// menu and the Tools menu.)
    #[allow(dead_code)] // Source 5.5 never calls GLOBALFINDER; kept as an internal helper.
    fn open_global_finder(&mut self) {
        let catalog = self.finder_catalog();
        let text = translate(self.lang, "Global finder");
        let mut options = FinderOptions::new(&text, "");
        if let Some(guid) = crate::finder_ui::global_finder(
            self.form.hwnd,
            self.lang,
            &self.resources,
            catalog,
            &mut options,
        ) {
            self.load_search_result_guid(&guid);
        }
    }

    /// Tools menu/button `$BTTRANS`: native `GUITRANSLATOR` (F56, 74582–74710).
    /// `local/trans_<suffix>.xml` is created under the writable
    /// `<settings-app-root>/translator` sandbox; the shipped `res/trans_ger.xml`
    /// seed is only read. On changes the game-text dictionary reloads
    /// (`SETLANG($G_LANG)` equivalent).
    fn open_translator_dialog(&mut self) {
        let app_dir = self.tool_sandbox_root().join("translator");
        let options = crate::translator_ui::TranslatorOptions::new(&app_dir);
        match crate::translator_ui::gui_translator(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &options,
        ) {
            Ok(outcome) => {
                if outcome.changed {
                    self.texts = self.resources.load_texts(self.lang).unwrap_or_default();
                }
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not open the translation editor: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// Current `$CURRENTICON`: the last icon chosen in this session, else the
    /// loaded object's `<Standard><IconFilename>` under the shipped
    /// `modgraphics` folder (`@ScriptDir & "\modgraphics\" & IconFilename`).
    fn current_icon_path(&self) -> Option<String> {
        if let Some(icon) = &self.current_icon {
            return Some(icon.clone());
        }
        self.icons().icon_name(self.state.as_ref()?.guid())
    }

    /// `$BTICON`: `GETITEMIMAGE` + `UPDATEICON` (43645–43665, 43721–43740,
    /// 71755–71756 / 71975–71976 / 72471–72472 / 73442–73443 / 73739–73740 /
    /// 74242–74243). Converted icons go to the writable
    /// `<settings-app-root>/modgraphics` sandbox (deviation: the shipped
    /// `ModTool_5.5/ModTool/modgraphics` is never written).
    fn open_icon_chooser_dialog(&mut self) {
        let chosen = {
            let modgraphics = self.tool_sandbox_root().join("modgraphics");
            let current = self.current_icon_path();
            let options = crate::icon_ui::IconChooserOptions {
                current_icon: current.as_deref(),
                ctrl_pressed: unsafe {
                    (windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(
                        windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_CONTROL as i32,
                    ) as i16)
                        < 0
                },
                modgraphics_dir: Some(modgraphics.as_path()),
                pick_file: None,
                background: None,
            };
            crate::icon_ui::get_item_image(self.form.hwnd, self.lang, &self.resources, &options)
        };
        if let Some(path) = chosen {
            let icon = path.replace('/', "\\");
            self.current_icon = Some(icon.clone());
            self.icons()
                .update_icon(&self.form, &icon, "back_factory.bmp");
        }
    }

    /// Current object GUID + trigger panel state for `FINDTRIGGERS` /
    /// `IMPORTTRIGGERS`.
    fn trigger_current(&self) -> Option<(String, crate::product::TriggerState)> {
        let state = self.state.as_ref()?;
        Some((state.guid().to_owned(), state.trigger.clone()))
    }

    /// Apply a `FINDTRIGGERS` / `IMPORTTRIGGERS` state to the trigger panel
    /// (`HANDLETRIGGERRADIO`, 57322–57390).
    fn apply_output_trigger_state(&mut self, output: crate::trigger_output::TriggerState) {
        let bind = self
            .state
            .as_ref()
            .map(|state| state.trigger.bind)
            .unwrap_or(false);
        let mut converted = trigger_state_from_output(&output, &self.texts);
        converted.bind = bind;
        let mode = converted.mode;
        if let Some(state) = self.state.as_mut() {
            state.trigger = converted.clone();
        }
        self.sync_trigger_values(&converted);
        self.apply_trigger_mode(mode);
    }

    /// `$BTTRIGGERBIND` (52212–52218): toggle `$G_BIND_TRIGGERS` and its image.
    fn toggle_trigger_bind(&mut self) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        state.trigger.bind = !state.trigger.bind;
        let bind = state.trigger.bind;
        self.form.set_image(
            "$BTTRIGGERBIND",
            &self.resources,
            if bind {
                "bt_trigger_bind.bmp"
            } else {
                "bt_trigger_bind_d.bmp"
            },
        );
    }

    fn trigger_source(&self) -> crate::trigger_output::EditorTriggerSource {
        crate::trigger_output::EditorTriggerSource::Vehicle
    }

    fn trigger_pool_scope(&self) -> crate::trigger_output::AssetPoolScope {
        crate::trigger_output::AssetPoolScope::Default
    }

    /// `$BTFINDTRIGGER`: `FINDTRIGGERS($IGUID, 1)` (52207–52208, 63313–63482).
    fn find_triggers(&mut self) {
        let Some((guid, ui_state)) = self.trigger_current() else {
            return;
        };
        let Some(root) = trigger_editor_files(&self.resources) else {
            message_box(
                self.form.hwnd,
                "EditorFiles directory was not found.",
                APP_TITLE,
                0x30,
            );
            return;
        };
        let Some(target) = self
            .trigger_source()
            .find_target_guid(guid.trim().parse::<modtool_mods::Guid>().ok())
        else {
            message_box(
                self.form.hwnd,
                "The current object has no valid GUID.",
                APP_TITLE,
                0x40,
            );
            return;
        };
        let initial = trigger_output_state_from_ui(&ui_state);
        let store = crate::trigger_output::TriggerCacheStore::new(&root)
            .with_base_guid(modtool_features::export::BASE_GUID_LOWEST);
        let scope = self.trigger_pool_scope();
        let (pools, mut warnings) = trigger_asset_pools(&self.resources, scope);
        let report = match crate::trigger_ui::resolve_triggers_with_picker(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &store,
            &pools,
            target,
            &initial,
            &self.texts,
        ) {
            Ok(report) => report,
            Err(error) => {
                message_box(self.form.hwnd, &error, APP_TITLE, 0x30);
                return;
            }
        };
        warnings.extend(report.warnings.iter().cloned());
        show_trigger_warnings(self.form.hwnd, &warnings);
        match report.state {
            Some(state) => self.apply_output_trigger_state(state),
            None => {
                message_box(
                    self.form.hwnd,
                    "No trigger definitions were found in EditorFiles/Trigger.",
                    APP_TITLE,
                    0x40,
                );
            }
        }
    }

    /// `$BTIMPORTTRIGGER`: trigger import picker (`IMPORTTRIGGERS`,
    /// 52255–52257, 63483–63519); cache rows restore, definitions import.
    fn import_trigger(&mut self) {
        let Some((_, ui_state)) = self.trigger_current() else {
            return;
        };
        let Some(root) = trigger_editor_files(&self.resources) else {
            message_box(
                self.form.hwnd,
                "EditorFiles directory was not found.",
                APP_TITLE,
                0x30,
            );
            return;
        };
        let initial = trigger_output_state_from_ui(&ui_state);
        let outcome = {
            let candidates = crate::trigger_ui::trigger_import_candidates(&root, None, &self.texts);
            let options = crate::trigger_ui::TriggerImportPickOptions::new(
                &candidates,
                crate::trigger_output::TriggerRole::Unlock,
                &initial,
                &root,
            );
            crate::trigger_ui::pick_trigger_import(
                self.form.hwnd,
                self.lang,
                &self.resources,
                &options,
                &self.texts,
            )
        };
        if let Some(outcome) = outcome {
            show_trigger_warnings(self.form.hwnd, &outcome.warnings);
            self.apply_output_trigger_state(outcome.state);
        }
    }

    /// `$M_HIST_DEL` / `$M_HIST_SHOW` (58571–58606) and `$BTFINDERCUR`
    /// (58590–58595): native history panel (`open_history`, F28) over this
    /// editor's persistent `$G_HISTORY` stack (every loaded GUID is recorded
    /// via `History::add`; delete/clear/load mutations are kept from
    /// `HistoryResult::history`). Deviation: `open_history` is modal (Close
    /// hides it), whereas the AutoIt panel toggles as a non-modal side window.
    fn open_history_dialog(&mut self) {
        let guid = self
            .state
            .as_ref()
            .map(|state| state.guid().to_owned())
            .unwrap_or_default();
        if !guid.trim().is_empty() {
            let _ = self.history.add(guid.trim());
        }
        let lookup = history_lookup_for(self.loaded.as_ref(), &self.texts, &guid);
        let workspace = self.tool_sandbox_root().join("history").join("Workspace");
        let options = crate::history_ui::HistoryOptions::new()
            .with_workspace_dir(workspace)
            .with_current_guid(guid.clone())
            .with_history(self.history.clone())
            .with_lookup(Box::new(lookup));
        if let Some(result) =
            crate::history_ui::open_history(self.form.hwnd, self.lang, &self.resources, options)
        {
            self.history = result.history.clone();
            let load_guid = result.load_guid.trim().to_owned();
            if !load_guid.is_empty() && load_guid != guid {
                self.load_search_result_guid(&load_guid);
            }
        }
    }

    fn handle_menu_command(&mut self, id: u32) {
        let Some(var) = self.form.menu_var_by_id(id) else {
            return;
        };
        match var {
            "$M_HIST_DEL" | "$M_HIST_SHOW" => self.open_history_dialog(),
            "$M_DEFCOMPOSE" => self.open_mod_tools_dialog(false),
            "$M_DEFMODMAN" => self.open_mod_tools_dialog(true),
            "$M_DEFFERTILITY" => self.open_fertility_dialog(),
            "$M_DEFGLOBAL" => self.open_global_settings_dialog(),
            "$M_DEFWORLDMAPPER" => self.request_editor(EditorKind::WorldMap),
            "$M_DEFGUIDMGR" => self.open_guid_manager_dialog(),
            "$M_DEFEMERGENCY" => self.open_emergency_dialog(),
            "$M_IGNOREMODS" => self.open_ignore_mods_dialog(),
            "$M_DEFSPLITTER" => self.open_splitter_dialog(),
            "$M_DEFICONLIB" => self.open_icon_library_dialog(),
            "$M_DEFSETTINGS" => self.open_about_dialog(),
            _ => {}
        }
    }

    fn handle_command(&mut self, id: u32, code: u16) {
        let Some(var) = self.form.var_by_control_id(id) else {
            return;
        };
        match code {
            0x0300 => {
                // EN_CHANGE: commit the edited text immediately.
                let value = self.form.text(var);
                self.commit_value(var, &value);
                return;
            }
            1 => {
                // CBN_SELCHANGE
                self.handle_combo(var);
                return;
            }
            0 => {}
            _ => return,
        }
        self.handle_click(var);
    }

    /// Commit one `EN_CHANGE` edit into the UI-global trade settings or the
    /// bound `VehicleState` model.
    fn commit_value(&mut self, var: &str, value: &str) {
        if let Some(field) = trade_field_mut(&mut self.trade, var) {
            *field = value.to_owned();
            if let Some(state) = self.state.as_mut() {
                state.trade = self.trade.clone();
            }
            self.apply_update_auto_cargo();
            return;
        }
        if var == "$INAME" {
            self.form.set_text("$LBAPPTITLE", "");
        }
        let Some(state) = self.state.as_mut() else {
            return;
        };
        if matches!(
            var,
            "$IEXP1"
                | "$IEXP2"
                | "$IEXP3"
                | "$IEXP4"
                | "$IEXP5"
                | "$IEXP6"
                | "$IEXPGUID1"
                | "$IEXPGUID2"
                | "$IEXPGUID3"
                | "$IEXPGUID4"
                | "$IEXPGUID5"
                | "$IEXPGUID6"
        ) {
            // SAVEVEHICLE 59529–59550 reads amount and attribute GUID
            // together, so either edit rebuilds the expedition list from all
            // six GUI slots.
            let rows = std::array::from_fn(|index| {
                (
                    self.form.text(&format!("$BTEXP{}", index + 1)),
                    self.form.text(&format!("$IEXP{}", index + 1)),
                    self.form.text(&format!("$IEXPGUID{}", index + 1)),
                )
            });
            state.set_expedition_from_form(rows);
            return;
        }
        let model = &mut state.editor.model;
        match var {
            "$INAME" => {
                state.name = value.to_owned();
                model.standard.name = Some(value.to_owned());
            }
            "$IDESC" => state.description = value.to_owned(),
            "$IEXPBASEMORALE" => model.expedition.base_morale = opt_text(value),
            "$IINFLUENCE" => model.influence_cost_points = opt_text(value),
            "$IMAINTENANCE" => model.ship_maintenance = opt_text(value),
            "$INUMITEMSLOTS" => {
                model.socket_count = if autoit_int(value) > 0 {
                    opt_text(value)
                } else {
                    None
                };
            }
            "$INUMCARGOSLOTS" => model.slot_count = opt_text(value),
            "$ICARGOSTACK" => model.stack_limit = opt_text(value),
            "$ICRAFTINGTIME" => model.crafting_time_seconds = opt_text(value),
            "$IFIXEDCARGOGUID" => model.fixed_slot_content = opt_text(value),
            "$IMODELGUID" => {
                let guid = opt_text(value).unwrap_or_default();
                model.model_guid = if guid.is_empty() {
                    None
                } else {
                    Some(guid.clone())
                };
                state.model_guid = guid;
            }
            "$IAMOUNT1" | "$IAMOUNT2" | "$IAMOUNT3" | "$IAMOUNT4" | "$IAMOUNT5" | "$IAMOUNT6" => {
                if let Some(index) = amount_index(var) {
                    set_cost_field(&mut model.costs, index, value, false);
                }
            }
            "$IINGREDIENTGUID1" | "$IINGREDIENTGUID2" | "$IINGREDIENTGUID3"
            | "$IINGREDIENTGUID4" | "$IINGREDIENTGUID5" | "$IINGREDIENTGUID6" => {
                if let Some(index) = amount_index(var) {
                    set_cost_field(&mut model.costs, index, value, true);
                }
            }
            "$IMAINTENANCEGUID1" | "$IMAINTENANCEGUID2" => {
                let index = if var.ends_with('2') { 1 } else { 0 };
                set_maintenance_field(&mut model.maintenances, index, value);
            }
            "$ITRIGGERUNHIDEPOPULATION" => {
                state.trigger.unhide_population.amount = value.to_owned()
            }
            "$ITRIGGERUNLOCKPOPULATION" => {
                state.trigger.unlock_population.amount = value.to_owned()
            }
            "$ITRIGGERUNHIDEOBJECT" => state.trigger.unhide_object.amount = value.to_owned(),
            "$ITRIGGERUNLOCKOBJECT" => state.trigger.unlock_object.amount = value.to_owned(),
            "$ITRIGGERUNHIDEPOPULATIONGUID" => {
                state.trigger.unhide_population.guid = value.to_owned();
            }
            "$ITRIGGERUNLOCKPOPULATIONGUID" => {
                state.trigger.unlock_population.guid = value.to_owned();
            }
            "$ITRIGGERUNHIDEOBJECTGUID" => state.trigger.unhide_object.guid = value.to_owned(),
            "$ITRIGGERUNLOCKOBJECTGUID" => state.trigger.unlock_object.guid = value.to_owned(),
            other => {
                if let Some(index) = bracket_index(other, "$VEHICLEPROPERTIES[") {
                    if let Some(field) = walking_field_mut(model, index) {
                        *field = opt_text(value);
                    }
                } else if let Some(index) = bracket_index(other, "$ATTACKERPROPERTIES[") {
                    if let Some(field) = attacker_field_mut(model, index) {
                        *field = opt_text(value);
                    }
                } else if let Some(index) = bracket_index(other, "$ATTACKABLEPROPERTIES[") {
                    if index < 5 {
                        if let Some(field) = attackable_field_mut(model, index) {
                            *field = opt_text(value);
                        }
                    }
                }
            }
        }
    }

    fn handle_combo(&mut self, var: &str) {
        match var {
            "$CMESHPLACEMENT" => {
                let index = self.form.combo_selected("$CMESHPLACEMENT").unwrap_or(0);
                if let Some(state) = self.state.as_mut() {
                    state.editor.model.mesh_placement =
                        mesh_placement_value(index).map(str::to_owned);
                }
            }
            "$CPATHPLANNERLAYER" => {
                let index = self.form.combo_selected("$CPATHPLANNERLAYER").unwrap_or(0);
                if let Some(state) = self.state.as_mut() {
                    state.editor.model.path_planner_layer =
                        Some(path_planner_value(index).to_owned());
                }
            }
            "$CPROJECTILE" => {
                let Some(selected) = self.form.comboex_selected("$CPROJECTILE") else {
                    return;
                };
                let guid = if selected == 0 {
                    // Index 0 is the `"---"` entry (no projectile).
                    None
                } else {
                    self.projectiles
                        .get(selected - 1)
                        .map(|entry| entry.guid.clone())
                        .filter(|guid| !guid.trim().is_empty())
                };
                if let Some(state) = self.state.as_mut() {
                    state.projectile_guid = guid.clone();
                    state.editor.model.projectile_asset = guid;
                }
            }
            _ => {}
        }
    }

    fn handle_click(&mut self, var: &str) {
        // `$BTTEMPLATE`, `$BTSHOWMYITEMS`, `$BTOBJID`, `$CUNLOADALL`,
        // `$MAINFACTORYCHECK` and unknown control notifications are no-ops
        // like the original VEHICLE_EDITOR dispatch.
        if let Some(index) = bracket_index(var, "$TRADEROUTEPROPERTIESRESET[") {
            self.reset_trade_property(index);
            return;
        }
        match var {
            "$DEFEXPORT" => self.export(),
            "$DEFCANCEL" => {
                self.save_quick_state();
                self.quit = true;
            }
            "$BTMINIMIZE" => self.form.minimize(),
            "$BTGETFRESHGUID" => self.open_clone_prompt(),
            "$BTSWITCHLANG" => self.switch_language(),
            "$BTRELOAD" => self.reload(),
            "$BTHELP" => self.open_help("#shipeditor"),
            "$BTHELPTRIGGER" => self.open_help("#trigger"),
            "$BTDONATE" => self.open_about_dialog(),
            "$BTTRANS" => self.open_translator_dialog(),
            "$BTFINDER" => {
                if let Err(error) =
                    crate::app::open_external_xml_editor(self.form.hwnd, &self.resources)
                {
                    self.notice_status(&error);
                }
            }
            "$BTFINDERCUR" => self.open_history_dialog(),
            // Sidebar editor switches.
            "$DEFPRODUCT" => self.request_editor(EditorKind::Product),
            "$DEFFARM" => self.request_editor(EditorKind::Farm),
            "$DEFFACTORY" => self.request_editor(EditorKind::Factory),
            "$DEFITEM" => self.request_editor(EditorKind::Item),
            "$DEFPUBLIC" => self.request_editor(EditorKind::Public),
            "$DEFVEHICLE" => {}
            "$DEFDOCKLANDS" => self.request_editor(EditorKind::Docklands),
            "$DEFRESEARCH" => self.request_editor(EditorKind::Research),
            "$DEFTOOLS" => {
                if let Some(command) = self.form.show_menu_at("$DEFTOOLS", false) {
                    self.handle_menu_command(command);
                }
            }
            "$DEFXMLSEARCH" => self.open_xml_search_dialog(),
            "$DEFIMPORT" => self.import_object(),
            // Vehicle properties.
            "$CSPECIALMOVEMENTTYPE" => self.toggle_airship_type(),
            "$CSHIPSELECTABLE" => {
                let checked = self.form.is_checked("$CSHIPSELECTABLE");
                if let Some(state) = self.state.as_mut() {
                    state.editor.model.selectable = Some(checked);
                }
            }
            "$CSHIPMULTISELECTABLE" => {
                let checked = self.form.is_checked("$CSHIPMULTISELECTABLE");
                if let Some(state) = self.state.as_mut() {
                    state.editor.model.multi_selectable = Some(checked);
                }
            }
            "$ATTACKABLEPROPERTIES[5]" => self.toggle_can_be_attacked(),
            "$BTMODELDEF" => self.set_model_from_current_guid(),
            "$BTMODELVIEW" => self.toggle_model_viewer(),
            "$BTMODEL" => self.pick_model_dialog(),
            "$BTICON" => self.open_icon_chooser_dialog(),
            "$BTFIXEDCARGO" => self.pick_fixed_cargo(),
            // Skins.
            "$BTDELSKIN" => self.delete_selected_skin(),
            "$BTCLEARSKIN" => {
                self.form.listview_clear("$LSKINS");
                if let Some(state) = self.state.as_mut() {
                    state.editor.model.skins.clear();
                }
            }
            "$BTADDSKIN" => self.pick_skin(),
            "$BTCLONESKIN" => self.clone_skin_dialog(),
            // Global trade settings.
            "$AUTOSHIPCARGO" => {
                self.auto_cargo = self.form.is_checked("$AUTOSHIPCARGO");
                self.apply_update_auto_cargo();
            }
            "$BTHARBOURRANGERESET" => self.set_trade_value("$IHARBOURRANGE", "28"),
            "$BTRESTORECOST" => self.set_trade_value("$TRADERREROLLCOSTBASE", "5000"),
            "$BTRESTOREINCREASE" => self.set_trade_value("$TRADERREROLLCOSTINCREASE", "5000"),
            "$BTRESTOREINTERVALL" => self.set_trade_value("$TRADERREROLLINTERVALL", "300000"),
            "$BTRESTORETRADE" => self.reset_all_trade(),
            "$BTLOADTRADE" => self.load_trade(),
            "$BTSAVETRADE" => self.save_trade_dialog(),
            "$BTSESSIONEDITOR" => self.request_editor(EditorKind::WorldMap),
            "$BTSTARTOPTIONS" => self.open_global_settings_dialog(),
            // The 3x3 shipyard grid and its buttons are created hidden and
            // never shown in this editor (61567, 61791-61802).
            "$BTSHIPYARDTYPE" => self.pick_shipyard(),
            // Costs pickers (CHECKINGREDIENTS with $MAX_ING = 4).
            "$BTINGREDIENT1" | "$BTINGREDIENT2" | "$BTINGREDIENT3" | "$BTINGREDIENT4" => {
                if let Some(index) = var
                    .trim_start_matches("$BTINGREDIENT")
                    .parse::<usize>()
                    .ok()
                    .filter(|index| (1..=4).contains(index))
                {
                    self.pick_ingredient(index - 1);
                }
            }
            // Expedition picker (CHECKEXPEDITION → SETEXPEDITION 49320–49334).
            "$BTEXP1" | "$BTEXP2" | "$BTEXP3" | "$BTEXP4" | "$BTEXP5" | "$BTEXP6" => {
                if let Some(index) = var
                    .trim_start_matches("$BTEXP")
                    .parse::<usize>()
                    .ok()
                    .filter(|index| (1..=6).contains(index))
                {
                    self.pick_expedition(index - 1);
                }
            }
            // Triggers.
            "$CTRIGGERTRUE" | "$CTRIGGERPOPULATION" | "$CTRIGGEROBJECT" | "$CTRIGGERUNLOCK" => {
                if self.form.is_checked(var) {
                    let mode = match var {
                        "$CTRIGGERPOPULATION" => TriggerMode::Population,
                        "$CTRIGGEROBJECT" => TriggerMode::Objects,
                        "$CTRIGGERUNLOCK" => TriggerMode::Unlock,
                        _ => TriggerMode::Always,
                    };
                    if let Some(state) = self.state.as_mut() {
                        state.trigger.mode = mode;
                    }
                    self.apply_trigger_mode(mode);
                }
            }
            "$BTIMPORTTRIGGER" => self.import_trigger(),
            "$BTFINDTRIGGER" => self.find_triggers(),
            "$BTTRIGGERBIND" => self.toggle_trigger_bind(),
            "$BTTRIGGERUNHIDEPOPULATION"
            | "$BTTRIGGERUNLOCKPOPULATION"
            | "$BTTRIGGERUNHIDEOBJECT"
            | "$BTTRIGGERUNLOCKOBJECT" => self.pick_trigger_target_into(var),
            _ => {}
        }
    }

    /// `$BTMODEL` (`GETMODEL`, 73726–73732): native `_lModels` chooser; a
    /// picked model GUID updates `$BTMODEL`, `$IMODELGUID`, their tooltip and
    /// the bound model (`model_guid`).
    fn pick_model_dialog(&mut self) {
        let initial = self
            .state
            .as_ref()
            .map(|state| state.model_guid.clone())
            .filter(|guid| !guid.trim().is_empty())
            .or_else(|| {
                let text = self.form.text("$IMODELGUID");
                (!text.trim().is_empty()).then_some(text)
            });
        let Some(res) = pick_model(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            initial.as_deref(),
        ) else {
            return;
        };
        let label = self.text_for(&res);
        self.form.set_text("$BTMODEL", &label);
        self.form.set_text("$IMODELGUID", &res);
        self.form.update_tip("$BTMODEL", &res);
        if let Some(state) = self.state.as_mut() {
            state.model_guid = res.clone();
            state.model_label = label;
            state.editor.model.model_guid = Some(res);
        }
    }

    /// `$BTMODELVIEW` (`MODELVIEWER($IMODELGUID, 1)`, 73733–73734): toggle the
    /// in-process model viewer and update the button bitmap.
    fn toggle_model_viewer(&mut self) {
        if self.model_viewer.is_some() {
            if let Some(mut viewer) = self.model_viewer.take() {
                viewer.close();
            }
            self.form.set_image(
                "$BTMODELVIEW",
                &self.resources,
                model_viewer_button_image(false),
            );
            return;
        }
        let guid = {
            let form_guid = self.form.text("$IMODELGUID");
            if form_guid.trim().is_empty() {
                self.state
                    .as_ref()
                    .map(|state| state.model_guid.clone())
                    .unwrap_or_default()
            } else {
                form_guid
            }
        };
        let mut options = ModelViewerOptions::for_model_guid(self.lang, guid.trim());
        options = options.with_parent(self.form.hwnd);
        if let Some(dir) = self.resources.modtool_dir.clone() {
            options = options.with_app_dir(dir);
        }
        match open_model_viewer(&self.resources, &options) {
            Ok(Some(viewer)) => {
                self.form
                    .set_image("$BTMODELVIEW", &self.resources, viewer.button_image());
                self.model_viewer = Some(viewer);
            }
            Ok(None) => {}
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not open the model viewer: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// Pick a product from `#_pProducts` (QUICKLOAD mode 1).
    fn pick_product(&mut self) -> Option<String> {
        let title = translate(self.lang, "Choose");
        pick_filter(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "",
            &title,
            "#_pProducts",
            400,
            300,
        )
    }

    /// `$BTFIXEDCARGO` (73707–73717): Ctrl+click clears the fixed cargo to
    /// `All`; otherwise `QUICKLOAD("", "#_pProducts", 1, 0, …)` sets
    /// `$IFIXEDCARGOGUID` and the `TEXTFORID` label.
    fn pick_fixed_cargo(&mut self) {
        let ctrl = unsafe { (GetKeyState(VK_CONTROL as i32) as i16) < 0 };
        if ctrl {
            self.form.set_text("$IFIXEDCARGOGUID", "");
            self.form
                .set_text("$BTFIXEDCARGO", &translate(self.lang, "All"));
            if let Some(state) = self.state.as_mut() {
                state.editor.model.fixed_slot_content = None;
                state.fixed_cargo_label = translate(self.lang, "All");
            }
            return;
        }
        let Some(val) = self.pick_product() else {
            return;
        };
        let label = self.text_for(&val);
        self.form.set_text("$IFIXEDCARGOGUID", &val);
        self.form.set_text("$BTFIXEDCARGO", &label);
        if let Some(state) = self.state.as_mut() {
            state.editor.model.fixed_slot_content = Some(val);
            state.fixed_cargo_label = label;
        }
    }

    /// `$BTINGREDIENT1..4` (`CHECKINGREDIENTS`, 66826–66874): product from
    /// `#_pProducts`, hidden GUID input, default amount `10` when the input is
    /// empty/0 and the ingredient tooltip.
    fn pick_ingredient(&mut self, index: usize) {
        let Some(guid) = self.pick_product() else {
            return;
        };
        let n = index + 1;
        let amount_var = format!("$IAMOUNT{n}");
        let default_amount = autoit_int(&self.form.text(&amount_var)) == 0;
        self.form.set_text(&format!("$IINGREDIENTGUID{n}"), &guid);
        if default_amount {
            self.form.set_text(&amount_var, "10");
        }
        let label = self.text_for(&guid);
        self.form.update_tip(
            &format!("$BTINGREDIENT{n}"),
            &format!("{label}\nGUID: {guid}"),
        );
        if let Some(state) = self.state.as_mut() {
            set_cost_field(&mut state.editor.model.costs, index, &guid, true);
            if default_amount {
                set_cost_field(&mut state.editor.model.costs, index, "10", false);
            }
        }
    }

    /// `$BTEXP1..6` (`CHECKEXPEDITION` → `SETEXPEDITION`, 49320–49334): pick
    /// from `#_lExpedition`; map the GUID through `$ODICTEXP` to the attribute
    /// name (only when known), set the label and amount (`1` for `Perk…`,
    /// otherwise `15`), then rebuild the model's expedition rows.
    fn pick_expedition(&mut self, slot: usize) {
        let title = translate(self.lang, "Choose");
        let Some(guid) = pick_filter(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "",
            &title,
            "#_lExpedition",
            400,
            300,
        ) else {
            return;
        };
        let n = slot + 1;
        let label = self.text_for(&guid);
        let attribute = crate::product::expedition_attribute_for_guid(
            self.resources.editor_files.as_deref(),
            &guid,
        );
        let resolved = attribute.clone().unwrap_or_else(|| guid.clone());
        let amount = if resolved.to_ascii_lowercase().contains("perk") {
            "1"
        } else {
            "15"
        };
        self.form.set_text(&format!("$BTEXP{n}"), &label);
        if let Some(attribute) = attribute {
            self.form.set_text(&format!("$IEXPGUID{n}"), &attribute);
        }
        self.form.set_text(&format!("$IEXP{n}"), amount);
        if let Some(state) = self.state.as_mut() {
            let rows = std::array::from_fn(|index| {
                (
                    self.form.text(&format!("$BTEXP{}", index + 1)),
                    self.form.text(&format!("$IEXP{}", index + 1)),
                    self.form.text(&format!("$IEXPGUID{}", index + 1)),
                )
            });
            state.set_expedition_from_form(rows);
        }
    }

    /// `CHECKTRIGGERRADIO` (52262–52321): pick one of the four trigger target
    /// rows and apply the GUID + paired-button/bind semantics.
    fn pick_trigger_target_into(&mut self, var: &str) {
        let Some(kind) = trigger_target_kind_for_var(var) else {
            return;
        };
        let vars = trigger_target_var_names(kind);
        let initial = self.form.text(vars.guid);
        let Some(guid) = pick_trigger_target(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            kind,
            initial.trim(),
        ) else {
            return;
        };
        let next = {
            let Some(state) = self.state.as_ref() else {
                return;
            };
            apply_trigger_target_pick(&state.trigger, kind, &guid, &self.texts)
        };
        if let Some(state) = self.state.as_mut() {
            state.trigger = next.clone();
        }
        self.sync_trigger_values(&next);
    }

    fn toggle_airship_type(&mut self) {
        // VEHICLE_EDITOR 73718–73725: Airship checked -> "---"/"Air",
        // unchecked -> "OnWaterSlope"/"Water".
        let checked = self.form.is_checked("$CSPECIALMOVEMENTTYPE");
        self.form
            .combo_select("$CMESHPLACEMENT", if checked { 0 } else { 1 });
        self.form
            .combo_select("$CPATHPLANNERLAYER", if checked { 0 } else { 1 });
        if let Some(state) = self.state.as_mut() {
            state.editor.model.air_constant_height = checked;
            state.editor.model.mesh_placement =
                mesh_placement_value(if checked { 0 } else { 1 }).map(str::to_owned);
            state.editor.model.path_planner_layer =
                Some(path_planner_value(if checked { 0 } else { 1 }).to_owned());
        }
    }

    fn toggle_can_be_attacked(&mut self) {
        // VEHICLE_EDITOR 73709–73716: push button toggles "0" <-> "1".
        let current = self.form.text("$ATTACKABLEPROPERTIES[5]");
        let (next, color) = if current.trim() == "0" {
            ("1", COL_GREEN)
        } else {
            ("0", COL_RED)
        };
        self.form.set_text("$ATTACKABLEPROPERTIES[5]", next);
        self.form
            .set_bk_color_var("$ATTACKABLEPROPERTIES[5]", Some(color));
        if let Some(state) = self.state.as_mut() {
            state.editor.model.attackable.can_be_attacked_by_player = Some(next.to_owned());
        }
    }

    /// `$BTMODELDEF` (73727–73730): the legacy copied `$G_LASTGUID` (the
    /// asset GUID) into the model field; the asset GUID is always the current
    /// GUID here.
    fn set_model_from_current_guid(&mut self) {
        let Some(guid) = self.state.as_ref().map(|state| state.guid().to_owned()) else {
            return;
        };
        if guid.trim().is_empty() {
            return;
        }
        let label = self.text_for(&guid);
        let Some(state) = self.state.as_mut() else {
            return;
        };
        state.editor.model.model_guid = Some(guid.clone());
        state.model_guid = guid.clone();
        state.model_label = label.clone();
        self.form.set_text("$BTMODEL", &label);
        self.form.set_text("$IMODELGUID", &guid);
        self.form.update_tip("$BTMODEL", &guid);
    }

    fn delete_selected_skin(&mut self) {
        if self.form.listview_selected("$LSKINS").is_some() {
            self.form.listview_delete_selected("$LSKINS");
        }
        let count = self.form.listview_count("$LSKINS");
        let skins: Vec<String> = (0..count)
            .map(|row| self.form.listview_cell("$LSKINS", row, 1))
            .filter(|guid| !guid.trim().is_empty())
            .collect();
        if let Some(state) = self.state.as_mut() {
            state.editor.model.skins = skins;
        }
    }

    /// Restore one trade property to its documented default.  The legacy
    /// dispatch (73766–73776) wrote every reset value into index 0 (bug); the
    /// port restores the button's own field.
    fn reset_trade_property(&mut self, index: usize) {
        let defaults = GlobalTradeSettings::defaults();
        let value = match index {
            0 => defaults.max_good_transfer_amount_normal,
            1 => defaults.max_trade_actions_per_station_normal,
            2 => defaults.max_good_transfer_amount_oil,
            3 => defaults.max_trade_actions_per_station_oil,
            4 => defaults.max_good_transfer_amount_charter,
            _ => return,
        };
        let var = format!("$TRADEROUTEPROPERTIES[{index}]");
        self.form.set_text(&var, &value);
        if let Some(field) = trade_field_mut(&mut self.trade, &var) {
            *field = value;
        }
        if let Some(state) = self.state.as_mut() {
            state.trade = self.trade.clone();
        }
        self.apply_update_auto_cargo();
    }

    fn set_trade_value(&mut self, var: &str, value: &str) {
        self.form.set_text(var, value);
        if let Some(field) = trade_field_mut(&mut self.trade, var) {
            *field = value.to_owned();
        }
        if let Some(state) = self.state.as_mut() {
            state.trade = self.trade.clone();
        }
        self.apply_update_auto_cargo();
    }

    /// `$BTRESTORETRADE` -> `RESETGLOBALSETTINGS` (73540–73551).
    fn reset_all_trade(&mut self) {
        self.trade = GlobalTradeSettings::defaults();
        self.show_trade_controls();
        if let Some(state) = self.state.as_mut() {
            state.trade = self.trade.clone();
        }
        self.apply_update_auto_cargo();
    }

    /// `$BTADDSKIN`: add a skin of the game to the list.
    fn pick_skin(&mut self) {
        let mut guids: Vec<String> = self
            .new_skins
            .iter()
            .map(|skin| skin.guid.clone())
            .collect();
        guids.extend(
            self.loaded
                .as_ref()
                .map(vehicle_skins::all_skins)
                .unwrap_or_default(),
        );
        if let Some(guid) = self.pick_from_guids(&guids) {
            self.add_skin_row(&guid);
        }
    }

    fn pick_from_guids(&mut self, guids: &[String]) -> Option<String> {
        let title = translate(self.lang, "Choose");
        crate::app::pick_guids(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "",
            &title,
            guids,
            400,
            300,
            true,
        )
    }

    fn skin_name(&self, guid: &str) -> String {
        self.new_skins
            .iter()
            .find(|skin| skin.guid == guid)
            .map_or_else(|| self.text_for(guid), |skin| skin.name.clone())
    }

    fn add_skin_row(&mut self, guid: &str) {
        let name = self.skin_name(guid);
        let Some(state) = self.state.as_mut() else {
            return;
        };
        let skins = &mut state.editor.model.skins;
        if skins.iter().any(|skin| skin == guid) {
            return;
        }
        skins.push(guid.to_owned());
        let row = skins.len() - 1;
        self.form
            .listview_add_row("$LSKINS", &[name, guid.to_owned()]);
        self.form.listview_select("$LSKINS", row);
    }

    /// `$BTCLONESKIN` (73670-73697): ask for a name and description.
    fn clone_skin_dialog(&mut self) {
        let Some(row) = self.form.listview_selected("$LSKINS") else {
            message_box(
                self.form.hwnd,
                "Select the skin to clone in the list first.",
                APP_TITLE,
                0x40,
            );
            return;
        };
        let source = self.form.listview_cell("$LSKINS", row, 1);
        let name = self.skin_name(&source);
        let description = self
            .loaded
            .as_ref()
            .and_then(|loaded| vehicle_skins::description_guid(loaded, &source))
            .map(|guid| self.text_for(&guid))
            .unwrap_or_default();
        let heading = translate(self.lang, "New skin");
        let answer = crate::dialogs::get_user_values(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &crate::dialogs::GetUserValuesOptions {
                text: &heading,
                default_name: &name,
                default_desc: &description,
                clean: false,
                ..Default::default()
            },
        );
        if let Some((name, description)) = answer
            && let Err(error) = self.clone_skin(&source, &name, &description)
        {
            message_box(self.form.hwnd, &error, APP_TITLE, 0x30);
        }
    }

    fn clone_skin(&mut self, source: &str, name: &str, description: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(());
        }
        let (Some(loaded), Some(state)) = (self.loaded.as_ref(), self.state.as_ref()) else {
            return Err("Load a ship first.".to_owned());
        };
        let mut taken = vec![state.guid().to_owned(), state.description_guid.clone()];
        for skin in &self.new_skins {
            taken.extend(skin.texts().map(|(guid, _)| guid));
        }
        let ids: [String; 3] = std::array::from_fn(|_| {
            let used: Vec<&str> = taken.iter().map(String::as_str).collect();
            let guid = allocate_guid(loaded, self.allocator.as_ref(), &used);
            taken.push(guid.clone());
            guid
        });
        let skin = NewSkin::clone_from(loaded, source, ids, name, description.trim())?;
        let guid = skin.guid.clone();
        self.new_skins.push(skin);
        self.add_skin_row(&guid);
        Ok(())
    }

    /// Cloned skins that are still in the ship's skin list.
    fn exported_skins(&self) -> impl Iterator<Item = &NewSkin> {
        self.new_skins.iter().filter(|skin| {
            self.state
                .as_ref()
                .is_some_and(|state| state.editor.model.skins.contains(&skin.guid))
        })
    }

    /// `$BTSHIPYARDTYPE` (73775-73778): open a shipyard in its own editor.
    fn pick_shipyard(&mut self) {
        let assets: Vec<(String, String)> = self
            .loaded
            .as_ref()
            .map(|loaded| {
                loaded
                    .catalog
                    .assets
                    .iter()
                    .map(|asset| (asset.guid.clone(), asset.template.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let guids = modtool_features::editors_objects::list_shipyard_mods(&assets);
        if let Some(guid) = self.pick_from_guids(&guids) {
            self.load_search_result_guid(&guid);
        }
    }

    /// `new_mods` folder and sorter preference of the `0Global` mod.
    fn trade_mod_location(&self) -> (PathBuf, bool) {
        let root =
            crate::app::export_app_root(&self.resources, self.export_root_override.as_deref());
        let layout = crate::app::export_layout(&root, "");
        (root.join("new_mods"), layout.sorter() == "_")
    }

    /// `LOADTRADEROUTE` (59239-59272).
    fn load_trade(&mut self) {
        let (mods, first) = self.trade_mod_location();
        let path = modtool_features::docklands::trade_route_path(&mods, first);
        match modtool_features::docklands::load_traderoute(&path) {
            Ok(Some(saved)) => {
                let interval = self.trade.trader_reroll_interval.clone();
                self.trade = GlobalTradeSettings {
                    max_good_transfer_amount_normal: saved
                        .max_good_transfer_amount_normal
                        .to_string(),
                    max_trade_actions_per_station_normal: saved
                        .max_trade_actions_per_station_normal
                        .to_string(),
                    max_good_transfer_amount_oil: saved.max_good_transfer_amount_oil.to_string(),
                    max_trade_actions_per_station_oil: saved
                        .max_trade_actions_per_station_oil
                        .to_string(),
                    max_good_transfer_amount_charter: saved
                        .max_good_transfer_amount_charter
                        .to_string(),
                    harbour_range: saved.harbour_construction_area_radius.to_string(),
                    trader_reroll_interval: interval,
                    trader_reroll_cost_base: saved.trader_item_reroll_cost.to_string(),
                    trader_reroll_cost_increase: saved.trader_item_reroll_cost_increase.to_string(),
                };
                self.auto_cargo = saved.auto_adjust_ship_cargo;
                self.form.set_checked("$AUTOSHIPCARGO", self.auto_cargo);
                self.show_trade_controls();
                if let Some(state) = self.state.as_mut() {
                    state.trade = self.trade.clone();
                }
                self.apply_update_auto_cargo();
            }
            Ok(None) => {
                let text = translate(self.lang, "No saved settings found");
                message_box(self.form.hwnd, &text, APP_TITLE, 0x40);
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not read the saved settings: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// The trade fields as numbers; names the first field that is not one.
    fn trade_settings(&self) -> Result<modtool_features::docklands::TradeRouteSettings, String> {
        let number = |label: &str, value: &str| {
            value
                .trim()
                .parse::<u32>()
                .map_err(|_| format!("{label}: \"{value}\" is not a whole number."))
        };
        let trade = &self.trade;
        Ok(modtool_features::docklands::TradeRouteSettings {
            max_good_transfer_amount_normal: number(
                "Transfer amount (normal and mail)",
                &trade.max_good_transfer_amount_normal,
            )?,
            max_trade_actions_per_station_normal: number(
                "Trade actions (normal and mail)",
                &trade.max_trade_actions_per_station_normal,
            )?,
            max_good_transfer_amount_oil: number(
                "Transfer amount (oil)",
                &trade.max_good_transfer_amount_oil,
            )?,
            max_trade_actions_per_station_oil: number(
                "Trade actions (oil)",
                &trade.max_trade_actions_per_station_oil,
            )?,
            max_good_transfer_amount_charter: number(
                "Transfer amount (charter)",
                &trade.max_good_transfer_amount_charter,
            )?,
            harbour_construction_area_radius: number("Harbour range", &trade.harbour_range)?,
            trader_item_reroll_cost: number("Reroll cost", &trade.trader_reroll_cost_base)?,
            trader_item_reroll_cost_increase: number(
                "Reroll cost increase",
                &trade.trader_reroll_cost_increase,
            )?,
            auto_adjust_ship_cargo: self.auto_cargo,
        })
    }

    /// Write the `0Global` mod; returns its folder.
    fn save_trade(&self) -> Result<PathBuf, String> {
        let settings = self.trade_settings()?;
        let (mods, first) = self.trade_mod_location();
        modtool_features::docklands::save_traderoute_mod(&mods, first, &settings, true)
            .map(|outcome| outcome.package_dir)
            .map_err(|error| format!("Could not save the settings: {error}"))
    }

    /// `$BTSAVETRADE` (73801-73820): save, then offer to install.
    fn save_trade_dialog(&mut self) {
        const YES_NO_QUESTION: u32 = 0x24;
        const ID_YES: i32 = 6;
        let ask =
            |text: &str| message_box(self.form.hwnd, text, APP_TITLE, YES_NO_QUESTION) == ID_YES;
        let (mods, first) = self.trade_mod_location();
        if modtool_features::docklands::trade_route_path(&mods, first).is_file()
            && !ask("Replace the saved global settings?")
        {
            return;
        }
        let result = self.save_trade().and_then(|folder| {
            let Some(target) = crate::paths::install_dir(&self.resources) else {
                return Ok(format!("Saved to {}", folder.display()));
            };
            if !ask(&translate(self.lang, "Install MOD?")) {
                return Ok(format!("Saved to {}", folder.display()));
            }
            let name = folder
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            crate::paths::replace_mod(&folder, &target, &name)
                .map(|target| format!("Installed to {}", target.display()))
        });
        match result {
            Ok(text) => message_box(self.form.hwnd, &text, APP_TITLE, 0x40),
            Err(error) => message_box(self.form.hwnd, &error, APP_TITLE, 0x30),
        };
    }

    /// Writable quicksave workspace (`<settings_app_root>/quicksave`, or the
    /// test override).
    fn quick_workspace(&self) -> crate::quicksave::QuickSaveWorkspace {
        crate::app::quick_workspace(&self.resources, self.quick_root_override.as_deref())
    }

    /// Quick-save wiring is active for interactive launches and for tests that
    /// inject a workspace root; evidence runs keep the shared sandbox clean.
    fn quick_wiring_enabled(&self) -> bool {
        self.quick_root_override.is_some()
            || (self.opts.auto_close_ms.is_none()
                && !self.opts.exit_after_bind
                && self.opts.dump_report.is_none()
                && self.opts.auto_save.is_none()
                && !self.opts.no_load)
    }

    /// `DEFSAVE()` (72056–72072): capture the live controls into
    /// `Temp/vehicles.quick` (+ ListView sidecars).
    fn save_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        let icon = self.current_icon.clone().unwrap_or_default();
        if let Err(error) = crate::app::save_form_quick_compat(
            &self.form,
            &workspace,
            crate::quicksave::QuickSaveKind::Vehicle,
            icon,
        ) {
            eprintln!("warning: DEFSAVE failed: {error}");
        }
    }

    /// `DEFLOAD()` (72073–72089) into the freshly loaded Vehicle form.
    fn load_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        match crate::app::load_startup_quick(
            &self.form,
            &workspace,
            crate::quicksave::QuickSaveKind::Vehicle,
        ) {
            Ok(Some(report)) => {
                if let Some(icon) = report.current_icon.filter(|icon| !icon.trim().is_empty()) {
                    self.current_icon = Some(icon);
                }
            }
            Ok(None) => {}
            Err(error) => eprintln!("warning: DEFLOAD failed: {error}"),
        }
    }

    /// `IMPORTOBJECT()` (49386–49394): blocking native `QUICKLOAD("", "*", 2,
    /// 0, $PARENT)` → `LOADOBJECT($RES)`.
    fn import_object(&mut self) {
        let outcome = crate::app::pick_import_object_seam(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            self.loaded.as_ref(),
            &self.texts,
            5,
        );
        match outcome {
            Ok(Some(text)) => {
                if let Some(guid) = crate::app::parse_import_guid(&text) {
                    self.load_search_result_guid(&guid);
                }
            }
            Ok(None) => {}
            Err(error) => {
                self.notice_status(&format!("Import object (IMPORTOBJECT) failed: {error}"))
            }
        }
    }

    fn request_editor(&mut self, editor: EditorKind) {
        self.save_quick_state();
        self.next_editor = Some(editor);
        self.quit = true;
    }

    /// `INFOBOX($TAG, $_X, $_Y)` (68268–68274): in-process native `HtmlPanel`
    /// (F49 `html_ui`), opened lazily and reused for later anchors. The panel
    /// renders the shipped `html/<lang>/modtool.htm` (German fallback) as plain
    /// text and keeps its own honest fallback message when the file is missing;
    /// no external browser is launched.
    fn open_help(&mut self, anchor: &str) {
        if self.help_panel.is_none() {
            let options = HtmlPanelOptions {
                lang: self.lang,
                ..HtmlPanelOptions::default()
            };
            match HtmlPanel::open(options, &self.resources) {
                Ok(panel) => self.help_panel = Some(panel),
                Err(error) => {
                    message_box(
                        self.form.hwnd,
                        &format!("Could not open the help viewer (INFOBOX): {error}"),
                        APP_TITLE,
                        0x30,
                    );
                    return;
                }
            }
        }
        if let Some(panel) = self.help_panel.as_mut() {
            panel.info_box(anchor);
        }
    }

    // -----------------------------------------------------------------
    // Clone / reload / language
    // -----------------------------------------------------------------

    fn open_clone_prompt(&mut self) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let default = state.name.clone();
        // GT("New object:") in VEHICLE_EDITOR 73822.
        let message = translate(self.lang, "New object:");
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
                self.prompt_action = Some(PromptAction::CloneObject);
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not open the New object prompt: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// `$BTGETFRESHGUID` (73821–73828): new object GUID + new description
    /// GUID, empty description, yellow `$IGUID`.
    fn finish_clone(&mut self, value: String) {
        if value.is_empty() {
            return;
        }
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let new_guid = allocate_guid(loaded, self.allocator.as_ref(), &[]);
        let description_guid = allocate_guid(loaded, self.allocator.as_ref(), &[new_guid.as_str()]);
        let Some(state) = self.state.as_mut() else {
            return;
        };
        state.cloned = true;
        state.editor.is_new = true;
        // The clone is rendered with `render_new_asset`, which patches only
        // fields that differ from `editor.baseline`.  Reset the baseline to
        // the empty default model (the state of `VehicleEditor::new`) so the
        // clone is written as a complete ship asset.
        state.editor.baseline = VehicleModel::default();
        state.editor.model.guid = new_guid.clone();
        state.editor.model.standard.name = Some(value.clone());
        state.editor.model.standard.info_description = Some(description_guid.clone());
        state.name = value.clone();
        state.description = String::new();
        state.description_guid = description_guid.clone();
        state.baseline_description = String::new();
        self.form.set_text("$INAME", &value);
        self.form.set_text("$IGUID", &new_guid);
        self.form.set_text("$IGUID_D", &description_guid);
        self.form.set_text("$IDESC", "");
        self.form.set_bk_color_var("$IGUID", Some(COL_MOD_YELLOW));
        self.form.set_text("$LBAPPTITLE", "");
    }

    /// `$BTRELOAD`: discard unsaved edits and re-read the catalog record.
    fn reload(&mut self) {
        clear_quick_sandbox(&self.resources);
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let Some(index) = state.record_index else {
            return;
        };
        self.load_record(index);
    }

    /// `GUISWITCHLANG`: rebuild the native form in the other language while
    /// preserving the in-memory model and edits (same approach as
    /// `building_app`).
    fn switch_language(&mut self) {
        // The help panel holds translated chrome/content; close it so the
        // next `INFOBOX` reopens it in the new language (source SETLANG).
        if let Some(panel) = self.help_panel.take() {
            panel.close();
        }
        let new_lang = match self.lang {
            Lang::English => Lang::German,
            Lang::German => Lang::English,
        };
        let new_texts = self.resources.load_texts(new_lang).unwrap_or_default();
        let mut window = VEHICLE_WINDOW;
        window.title = APP_TITLE;
        let new_form = match NativeForm::create(
            &window,
            VEHICLE_CONTROLS,
            VEHICLE_MENUS,
            &self.resources,
            new_lang,
            CreateOptions {
                position: match (self.opts.x, self.opts.y) {
                    (Some(x), Some(y)) => Some((x, y)),
                    _ => None,
                },
                owner: None,
                manual_guid: self.opts.manual_guid,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        ) {
            Ok(form) => form,
            Err(error) => {
                self.notice_status(&format!("Language switch failed: {error}"));
                return;
            }
        };
        let old_form = std::mem::replace(&mut self.form, new_form);
        drop(old_form);
        self.lang = new_lang;
        self.texts = new_texts;
        if let Some(viewer) = self.model_viewer.as_mut() {
            if let Err(error) = viewer.set_language(&self.resources, new_lang) {
                if let Some(mut viewer) = self.model_viewer.take() {
                    viewer.close();
                }
                self.form.set_image(
                    "$BTMODELVIEW",
                    &self.resources,
                    model_viewer_button_image(false),
                );
                message_box(
                    self.form.hwnd,
                    &format!("Could not update the model viewer language: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
        self.form.show();
        self.initialise_controls();
        if self.model_viewer.is_some() {
            self.form.set_image(
                "$BTMODELVIEW",
                &self.resources,
                model_viewer_button_image(true),
            );
        }
        if let Some(state) = self.state.as_mut() {
            // Refresh localized derived labels.
            state.model_label = if state.model_guid.is_empty() {
                String::new()
            } else {
                self.texts.text_for_id(&state.model_guid)
            };
            state.fixed_cargo_label = match state.editor.model.fixed_slot_content.as_deref() {
                Some(guid) if !guid.trim().is_empty() => self.texts.text_for_id(guid),
                _ => translate(new_lang, "All"),
            };
        }
        self.sync_form_from_model();
    }

    fn notice_status(&self, message: &str) {
        message_box(self.form.hwnd, message, APP_TITLE, 0x40);
    }

    // -----------------------------------------------------------------
    // Save As (ModOps XML, XML part of SAVEVEHICLE)
    // -----------------------------------------------------------------

    fn export(&mut self) {
        let bundle = match self.build_export_bundle() {
            Ok(bundle) => bundle,
            Err(error) => {
                self.export_status = Some(format!("export_ok: false\nexport_error: {error}\n"));
                if self.opts.auto_save.is_none() {
                    message_box(
                        self.form.hwnd,
                        &format!("Export failed: {error}"),
                        APP_TITLE,
                        0x30,
                    );
                }
                return;
            }
        };
        let request = match self.create_mod_request_from_bundle(&bundle) {
            Ok(request) => {
                self.last_create_request = Some(request.clone());
                request
            }
            Err(error) => {
                if self.opts.auto_save.is_none() {
                    message_box(
                        self.form.hwnd,
                        &format!("Export failed: {error}"),
                        APP_TITLE,
                        0x30,
                    );
                }
                return;
            }
        };
        if let Some(path) = self.opts.auto_save.clone() {
            let _ = self.write_export_file(&path, &bundle, true);
            return;
        }
        match crate::createmod_ui::open_create_mod(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &request,
        ) {
            Some(result) => {
                crate::app::remember_auto_install_models(result.auto_install_models);
                self.export_status = Some(crate::app::create_mod_export_status(&result));
            }
            None => {
                self.export_status =
                    Some("createmod_cancelled: true\nexport_ok: false\n".to_owned());
            }
        }
    }

    /// Raw XML export helper used by tests/evidence (`--auto-save`).
    fn export_impl(&mut self, forced_path: Option<&Path>, silent: bool) -> Result<(), String> {
        let bundle = match self.build_export_bundle() {
            Ok(bundle) => bundle,
            Err(error) => {
                self.export_status = Some(format!("export_ok: false\nexport_error: {error}\n"));
                if !silent {
                    message_box(
                        self.form.hwnd,
                        &format!("Export failed: {error}"),
                        APP_TITLE,
                        0x30,
                    );
                }
                return Err(error);
            }
        };
        let auto_save = forced_path.is_none() && self.opts.auto_save.is_some();
        let silent = silent || auto_save;
        let path = match forced_path {
            Some(path) => path.to_path_buf(),
            None => match self.opts.auto_save.clone() {
                Some(path) => path,
                None => match save_file_dialog(
                    self.form.hwnd,
                    &format!("{} [{}].xml", bundle.guid, sanitize_file_name(&bundle.name)),
                ) {
                    Some(path) => path,
                    None => return Ok(()),
                },
            },
        };
        self.write_export_file(&path, &bundle, silent)
    }

    fn write_export_file(
        &mut self,
        path: &Path,
        bundle: &VehicleExportBundle,
        silent: bool,
    ) -> Result<(), String> {
        match std::fs::write(path, bundle.output.as_bytes()) {
            Ok(()) => {
                self.export_status = Some(format!(
                    "export_path: {}\nexport_ok: true\nexport_is_new: {}\nexport_changed: {}\nexport_description_guid: {}\nexport_notes: {:?}\n",
                    path.display(),
                    bundle.is_new,
                    bundle.changed,
                    bundle.description_guid,
                    bundle.notes
                ));
                if silent {
                    // Test/evidence helper: no modal confirmation box.
                    return Ok(());
                }
                let mut message = format!("Saved ModOps XML:\n{}\n", path.display());
                if bundle.is_new {
                    message.push_str(
                        "\nMod-range GUID: written with Type=\"addNextSibling\" (anchor 114341).\n",
                    );
                }
                if !bundle.notes.is_empty() {
                    message.push_str("\nNot written by this XML export:\n");
                    for note in &bundle.notes {
                        message.push_str(&format!("- {note}\n"));
                    }
                }
                message_box(self.form.hwnd, &message, APP_TITLE, 0x40);
                Ok(())
            }
            Err(error) => {
                self.export_status = Some(format!(
                    "export_path: {}\nexport_ok: false\nexport_error: {error}\n",
                    path.display()
                ));
                if !silent {
                    message_box(
                        self.form.hwnd,
                        &format!("Could not write {}: {error}", path.display()),
                        APP_TITLE,
                        0x30,
                    );
                }
                Err(error.to_string())
            }
        }
    }

    fn build_export_bundle(&mut self) -> Result<VehicleExportBundle, String> {
        let editor_files = self.resources.editor_files.clone();
        let outcome = {
            let (Some(loaded), Some(state)) = (self.loaded.as_mut(), self.state.as_mut()) else {
                return Err("no vehicle loaded".to_owned());
            };
            build_export(
                state,
                loaded,
                editor_files.as_deref(),
                self.allocator.as_ref(),
            )?
        };
        let mut outcome = outcome;
        let skins: String = self.exported_skins().map(NewSkin::modop_xml).collect();
        if !skins.is_empty() {
            let end = outcome
                .output
                .rfind("</ModOps>")
                .ok_or("the exported document has no <ModOps>")?;
            outcome.output.insert_str(end, &skins);
        }
        // Self-check the generated ModOps XML before anything is written:
        // fatal lint errors abort the export, lint notes join the notes.
        outcome
            .notes
            .extend(crate::packaging::validate_export_modops(&outcome.output)?);
        let (guid, description_guid, name, description, is_new) = match self.state.as_ref() {
            Some(state) => (
                state.guid().to_owned(),
                state.description_guid.clone(),
                state.name.clone(),
                state.description.clone(),
                state.editor.is_new,
            ),
            None => return Err("no vehicle loaded".to_owned()),
        };
        // 59429: OUTPUTTRIGGERS($TMPFILE, $GUID, "") for mod-range GUIDs.
        let trigger_ui_state = self
            .state
            .as_ref()
            .map(|state| state.trigger.clone())
            .unwrap_or_default();
        match append_export_triggers(
            &outcome.output,
            &guid,
            &[description_guid.as_str()],
            &trigger_ui_state,
            &self.texts,
            self.loaded.as_ref(),
        ) {
            Ok((xml, lint, collector)) => {
                outcome.output = xml;
                outcome.notes.extend(lint);
                if !collector.is_empty() {
                    outcome
                        .notes
                        .push(format!("trigger collector: {collector}"));
                }
            }
            Err(error) => outcome
                .notes
                .push(format!("trigger output not written: {error}")),
        }
        // 59572: SAVEMODTOOLDATA($OUTFILE, $YARDSTRING): insert the <ModTool>
        // block. The XML-only export does not run XMLSAVESHIPYARDS, so
        // ModToolMenu is omitted; regions are not tracked by the ship editor.
        let author = modtool_author(&self.resources);
        let modtool_data =
            base_modtool_data(&author, trigger_output_state_from_ui(&trigger_ui_state));
        apply_export_modtool_block(
            &mut outcome.output,
            modtool_mods::compiler::LegacyEditor::Vehicle,
            &modtool_data,
            &author,
            &mut outcome.notes,
        );
        // SAVEVEHICLE 59407 updates `$IGUID_D` before the save dialog opens.
        self.form.set_text("$IGUID_D", &description_guid);
        Ok(VehicleExportBundle {
            guid,
            description_guid,
            name,
            description,
            is_new,
            output: outcome.output,
            modtool_data,
            author,
            notes: outcome.notes,
            changed: outcome.changed,
        })
    }

    fn create_mod_request_from_bundle(
        &self,
        bundle: &VehicleExportBundle,
    ) -> Result<crate::createmod_ui::CreateModRequest, String> {
        let app_root =
            crate::app::export_app_root(&self.resources, self.export_root_override.as_deref());
        crate::app::ensure_export_resources(&self.resources, &app_root)?;
        let layout = crate::app::export_layout(&app_root, &bundle.author);
        let object_name = if bundle.name.trim().is_empty() {
            bundle.guid.clone()
        } else {
            bundle.name.clone()
        };
        let mut export = modtool_features::export::ExportRequest::new(
            layout,
            modtool_mods::compiler::LegacyEditor::Vehicle,
            object_name,
            bundle.guid.clone(),
        )
        .with_description(bundle.description.clone(), bundle.description_guid.clone())
        .with_region("")
        .with_save_xml(bundle.output.clone());
        export.modtool = bundle.modtool_data.clone();
        if let Some(icon) = self
            .current_icon_path()
            .map(PathBuf::from)
            .filter(|path| path.is_file())
        {
            export.icon_source = Some(icon);
        }
        let texts: Vec<(String, String)> = self.exported_skins().flat_map(NewSkin::texts).collect();
        if !texts.is_empty() {
            export
                .languages
                .get_or_insert_default()
                .extra_entries
                .extend(texts);
        }
        let graphics = [
            Some(app_root.join("modgraphics")),
            crate::icon_ui::resolve_modgraphics_dir(&self.resources),
        ];
        for skin in self.exported_skins() {
            export.extra_resources.extend(
                graphics
                    .iter()
                    .flatten()
                    .map(|root| skin.resources(root))
                    .find(|found| !found.is_empty())
                    .unwrap_or_default(),
            );
        }
        let mut request = crate::createmod_ui::CreateModRequest::new(export);
        let _ = bundle.is_new;
        crate::app::apply_create_mod_install_defaults(&mut request, &self.resources, &app_root);
        crate::app::attach_export_model(&mut request, &self.resources, &app_root, false);
        Ok(request)
    }

    /// F14 `CREATEMOD` request built from the current Vehicle model (test seam
    /// verifying name, GUIDs, XML, icon and suffix without opening F14).
    #[doc(hidden)]
    pub fn build_create_mod_request(
        &mut self,
    ) -> Result<crate::createmod_ui::CreateModRequest, String> {
        let bundle = self.build_export_bundle()?;
        let request = self.create_mod_request_from_bundle(&bundle)?;
        self.last_create_request = Some(request.clone());
        Ok(request)
    }

    /// Request of the last export attempt (test/evidence seam).
    #[doc(hidden)]
    pub fn test_last_create_request(&self) -> Option<&crate::createmod_ui::CreateModRequest> {
        self.last_create_request.as_ref()
    }

    /// Test/evidence instrumentation: writable `@ScriptDir` for F14 exports.
    #[doc(hidden)]
    pub fn test_set_export_root(&mut self, root: &Path) {
        self.export_root_override = Some(root.to_path_buf());
    }

    /// Test/evidence instrumentation: set `$CURRENTICON` for export requests.
    #[doc(hidden)]
    pub fn test_set_current_icon(&mut self, icon: &str) {
        self.current_icon = Some(icon.to_owned());
    }
    // -----------------------------------------------------------------
    // Test / evidence instrumentation
    // -----------------------------------------------------------------

    /// Test/evidence instrumentation: the live native form.
    pub fn test_form(&self) -> &NativeForm {
        &self.form
    }

    /// Test/evidence instrumentation: the bound editor state, if any.
    pub fn test_state(&self) -> Option<&VehicleState> {
        self.state.as_ref()
    }

    /// Test/evidence instrumentation: export status written by the last
    /// export attempt.
    pub fn test_export_status(&self) -> Option<&str> {
        self.export_status.as_deref()
    }

    /// Test/evidence instrumentation: write `value` into `var` and run the
    /// same `EN_CHANGE` commit path as a real edit.
    pub fn test_edit_text(&mut self, var: &str, value: &str) {
        self.form.set_text(var, value);
        self.commit_value(var, value);
    }

    /// Test/evidence instrumentation: run the `BN_CLICKED` handler for `var`.
    /// Only use it for handlers without a modal dialog/menu.
    pub fn test_click(&mut self, var: &str) {
        self.handle_click(var);
    }

    /// Test/evidence instrumentation: set a checkbox/radio and run the same
    /// `BN_CLICKED` handler as a real click.
    pub fn test_set_checked(&mut self, var: &str, checked: bool) {
        self.form.set_checked(var, checked);
        self.handle_click(var);
    }

    /// Test/evidence instrumentation: select a combo index and run the
    /// `CBN_SELCHANGE` handler.
    pub fn test_select_combo(&mut self, var: &str, index: usize) {
        self.form.combo_select(var, index);
        self.handle_combo(var);
    }

    /// Test/evidence instrumentation: select a `$CPROJECTILE` ComboBoxEx index
    /// (`None` clears the selection) and run the `CBN_SELCHANGE` handler.
    pub fn test_select_projectile(&mut self, index: Option<usize>) {
        match index {
            Some(index) => self.form.comboex_select("$CPROJECTILE", index),
            None => self.form.comboex_clear_selection("$CPROJECTILE"),
        }
        if index.is_some() {
            self.handle_combo("$CPROJECTILE");
        }
    }

    /// Test/evidence instrumentation: run the Clone action as if the name
    /// prompt was accepted with `name`.
    pub fn test_clone(&mut self, name: &str) {
        self.finish_clone(name.to_owned());
    }

    /// Test/evidence instrumentation: run the keyboard handler.
    pub fn test_key(&mut self, vk: u32, ctrl: bool) {
        self.handle_key(vk, ctrl);
    }

    /// Test/evidence instrumentation: export to `path` without a modal dialog
    /// or message box.
    pub fn test_export_to(&mut self, path: &Path) -> Result<(), String> {
        self.export_impl(Some(path), true)
    }

    /// Test/evidence instrumentation: the in-process help panel, if open.
    #[doc(hidden)]
    pub fn test_help_panel(&self) -> Option<&HtmlPanel> {
        self.help_panel.as_ref()
    }

    /// Test/evidence instrumentation: the `GLOBALFINDER` catalog built from
    /// the loaded catalog.
    #[doc(hidden)]
    pub fn test_finder_catalog(&self) -> FinderCatalog {
        self.finder_catalog()
    }

    /// Test/evidence instrumentation: apply a `GLOBALFINDER` result GUID.
    #[doc(hidden)]
    pub fn test_load_finder_result(&mut self, guid: &str) {
        self.load_search_result_guid(guid);
    }

    /// Test/evidence instrumentation: canned result for the next picker arm.
    #[doc(hidden)]
    pub fn test_set_picker_result(&mut self, guid: &str) {
        self.picker_seam.picked = Some(guid.to_owned());
    }

    /// Test/evidence instrumentation: open model viewer state (`None` when
    /// closed).
    #[doc(hidden)]
    pub fn test_model_viewer(&self) -> Option<&ModelViewer> {
        self.model_viewer.as_ref()
    }

    /// Test/evidence instrumentation: canned `IMPORTOBJECT` picker result.
    #[doc(hidden)]
    pub fn test_set_import_result(&mut self, outcome: Option<&str>) {
        self.picker_seam.import = Some(Ok(outcome.map(str::to_owned)));
    }

    /// Test/evidence instrumentation: simulate a picker failure.
    #[doc(hidden)]
    pub fn test_set_import_error(&mut self, error: &str) {
        self.picker_seam.import = Some(Err(error.to_owned()));
    }

    /// Test/evidence instrumentation: use a temp sandbox quicksave root.
    #[doc(hidden)]
    pub fn test_set_quick_root(&mut self, root: &Path) {
        self.quick_root_override = Some(root.to_path_buf());
    }

    /// Test/evidence instrumentation: run `DEFLOAD` on the live form.
    #[doc(hidden)]
    pub fn test_quick_load(&mut self) {
        self.load_quick_state();
    }

    /// Test/evidence instrumentation: run `DEFSAVE`.
    #[doc(hidden)]
    pub fn test_quick_save(&mut self) {
        self.save_quick_state();
    }

    /// Test/evidence instrumentation: current `next_editor` request.
    #[doc(hidden)]
    pub fn test_next_editor(&self) -> Option<EditorKind> {
        self.next_editor
    }

    // -----------------------------------------------------------------
    // Native inspection report (evidence for `--dump-report`)
    // -----------------------------------------------------------------

    fn write_report(&mut self) {
        if self.report_written {
            return;
        }
        let Some(path) = self.opts.dump_report.clone() else {
            self.report_written = true;
            return;
        };
        self.report_written = true;
        let mut out = String::new();
        out.push_str("ModTool native Win32 GUI inspection report\n");
        out.push_str("runtime: Rust + windows-sys (Win32 FFI), no AutoIt/.NET/egui\n");
        out.push_str("editor: Vehicle (Vehicle)\n");
        out.push_str(&format!("window_title: {APP_TITLE}\n"));
        out.push_str(&format!("language: {:?}\n", self.lang));
        out.push_str(&format!("assets_loaded: {}\n", self.loaded.is_some()));
        if let Some(loaded) = &self.loaded {
            out.push_str(&format!("assets_file: {}\n", loaded.path.display()));
            out.push_str(&format!(
                "catalog_assets: {}\n",
                loaded.catalog.assets.len()
            ));
            out.push_str(&format!("dom_nodes: {}\n", loaded.node_count));
            out.push_str(&format!("load_ms: {}\n", loaded.load_duration.as_millis()));
        }
        out.push_str(&format!("texts_entries: {}\n", self.texts.len()));
        {
            let form = &self.form;
            let mut rect: RECT = unsafe { std::mem::zeroed() };
            let mut client: RECT = unsafe { std::mem::zeroed() };
            unsafe {
                GetWindowRect(form.hwnd, &mut rect);
                GetClientRect(form.hwnd, &mut client);
            }
            let style = unsafe { GetWindowLongPtrW(form.hwnd, GWL_STYLE) as u32 };
            let exstyle = unsafe { GetWindowLongPtrW(form.hwnd, GWL_EXSTYLE) as u32 };
            out.push_str(&format!(
                "main_window: rect=({}, {}, {}, {}) client={}x{} style=0x{style:08X} exstyle=0x{exstyle:08X} visible={}\n",
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                client.right - client.left,
                client.bottom - client.top,
                form.is_visible()
            ));
            let children = crate::native::inspect::children(form.hwnd);
            out.push_str(&format!("main_child_windows: {}\n", children.len()));
            let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
            for child in &children {
                *by_class.entry(child.class.clone()).or_default() += 1;
            }
            out.push_str(&format!("main_classes: {by_class:?}\n"));
            out.push_str(
                "\n# main native controls (HWND order, with AutoIt instance/source line)\n",
            );
            for child in &children {
                let id = child.id as u32;
                let var = form.var_by_control_id(id).unwrap_or("");
                let instance = form.instance_by_control_id(id).unwrap_or("");
                let text = unsafe {
                    let hwnd = child.hwnd as HWND;
                    let len =
                        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW(hwnd);
                    let mut buffer = vec![0u16; len.max(0) as usize + 1];
                    let copied = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW(
                        hwnd,
                        buffer.as_mut_ptr(),
                        buffer.len() as i32,
                    );
                    String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
                };
                let font = crate::native::inspect::font_face(child.hwnd as HWND)
                    .map(|(face, height)| format!("{face} {height}"))
                    .unwrap_or_default();
                let visible = unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(child.hwnd as HWND)
                        != 0
                };
                out.push_str(&format!(
                    "{instance}\t{var}\tclass={}\tid={}\tstyle=0x{:08X}\trect=({},{},{},{})\tvisible={}\ttext={:?}\tfont={:?}\n",
                    child.class, child.id, child.style, child.rect.0, child.rect.1, child.rect.2, child.rect.3, visible, text, font
                ));
            }
        }
        if let Some(state) = &self.state {
            let model = &state.editor.model;
            out.push_str("\n# bound editor model\n");
            out.push_str(&format!("guid: {}\n", state.guid()));
            out.push_str(&format!("name: {}\n", state.name));
            out.push_str(&format!("description: {}\n", state.description));
            out.push_str(&format!("description_guid: {}\n", state.description_guid));
            out.push_str(&format!(
                "description_baseline: {}\n",
                state.baseline_description
            ));
            out.push_str(&format!("template: {}\n", model.template));
            out.push_str(&format!("model_filename: {:?}\n", model.model_filename));
            out.push_str(&format!("model_guid: {}\n", state.model_guid));
            out.push_str(&format!("model_label: {}\n", state.model_label));
            out.push_str(&format!("fixed_cargo_label: {}\n", state.fixed_cargo_label));
            out.push_str(&format!(
                "projectile: asset={:?} selected={:?}\n",
                model.projectile_asset,
                self.form.comboex_selected("$CPROJECTILE")
            ));
            out.push_str(&format!(
                "selectable: {:?} checkbox={}\n",
                model.selectable,
                model.selectable_checkbox()
            ));
            out.push_str(&format!(
                "multi_selectable: {:?} checkbox={}\n",
                model.multi_selectable,
                model.multi_selectable_checkbox()
            ));
            out.push_str(&format!(
                "air_constant_height: {}\n",
                model.air_constant_height
            ));
            out.push_str(&format!("mesh_placement: {:?}\n", model.mesh_placement));
            out.push_str(&format!(
                "path_planner_layer: {:?}\n",
                model.path_planner_layer
            ));
            out.push_str(&format!("socket_count: {:?}\n", model.socket_count));
            out.push_str(&format!("slot_count: {:?}\n", model.slot_count));
            out.push_str(&format!("stack_limit: {:?}\n", model.stack_limit));
            out.push_str(&format!(
                "fixed_slot_content: {:?}\n",
                model.fixed_slot_content
            ));
            out.push_str(&format!("ship_maintenance: {:?}\n", model.ship_maintenance));
            out.push_str(&format!(
                "influence_cost_points: {:?}\n",
                model.influence_cost_points
            ));
            out.push_str(&format!(
                "influence_cost_type: {:?}\n",
                model.influence_cost_type
            ));
            out.push_str(&format!(
                "crafting_time_seconds: {:?}\n",
                model.crafting_time_seconds
            ));
            let walking = [
                ("forward_speed", &model.walking.forward_speed),
                ("acceleration", &model.walking.acceleration),
                ("deceleration", &model.walking.deceleration),
                ("turn_radius", &model.walking.turn_radius),
                ("turn_speed", &model.walking.turn_speed),
                ("turn_speed_in_place", &model.walking.turn_speed_in_place),
                ("leaning_max_angle", &model.walking.leaning_max_angle),
                (
                    "wind_min_slowdown_factor",
                    &model.walking.wind_min_slowdown_factor,
                ),
                (
                    "wind_max_speedup_factor",
                    &model.walking.wind_max_speedup_factor,
                ),
            ];
            for (name, value) in walking {
                out.push_str(&format!("walking.{name}: {value:?}\n"));
            }
            let attacker = [
                ("attack_range", &model.attacker.attack_range),
                ("line_of_sight_range", &model.attacker.line_of_sight_range),
                ("reload_time", &model.attacker.reload_time),
                ("base_damage", &model.attacker.base_damage),
                ("accuracy_base", &model.attacker.accuracy_base),
                (
                    "accuracy_increase_over_distance",
                    &model.attacker.accuracy_increase_over_distance,
                ),
                ("accuracy_speed_decay", &model.attacker.accuracy_speed_decay),
                ("projectile_count", &model.attacker.projectile_count),
            ];
            for (name, value) in attacker {
                out.push_str(&format!("attacker.{name}: {value:?}\n"));
            }
            let attackable = [
                ("maximum_hit_points", &model.attackable.maximum_hit_points),
                (
                    "self_heal_per_heal_tick",
                    &model.attackable.self_heal_per_heal_tick,
                ),
                ("accuracy_width", &model.attackable.accuracy_width),
                ("alert_range", &model.attackable.alert_range),
                (
                    "self_heal_paused_time_if_attacked",
                    &model.attackable.self_heal_paused_time_if_attacked,
                ),
                (
                    "can_be_attacked_by_player",
                    &model.attackable.can_be_attacked_by_player,
                ),
            ];
            for (name, value) in attackable {
                out.push_str(&format!("attackable.{name}: {value:?}\n"));
            }
            out.push_str(&format!(
                "costs: {:?}\n",
                model
                    .costs
                    .iter()
                    .map(|item| format!(
                        "{}+{}",
                        item.ingredient.as_deref().unwrap_or(""),
                        item.amount.as_deref().unwrap_or("")
                    ))
                    .collect::<Vec<_>>()
            ));
            out.push_str(&format!(
                "maintenances: {:?}\n",
                model
                    .maintenances
                    .iter()
                    .map(|item| format!(
                        "{}+{}+{}",
                        item.product.as_deref().unwrap_or(""),
                        item.amount.as_deref().unwrap_or(""),
                        item.inactive_amount.as_deref().unwrap_or("")
                    ))
                    .collect::<Vec<_>>()
            ));
            out.push_str(&format!("skins: {:?}\n", model.skins));
            out.push_str(&format!(
                "expedition.base_morale: {:?}\n",
                model.expedition.base_morale
            ));
            out.push_str(&format!(
                "expedition.item_difficulties: {:?}\n",
                model.expedition.item_difficulties
            ));
            out.push_str(&format!(
                "expedition.fluff_text: {:?}\n",
                model.expedition.fluff_text
            ));
            let rows = state.expedition_rows(self.resources.editor_files.as_deref(), &self.texts);
            for (index, (label, amount, attribute)) in rows.iter().enumerate() {
                out.push_str(&format!(
                    "expedition_row.{index}: label={label:?} amount={amount:?} guid={attribute:?}\n"
                ));
            }
            let trade = &self.trade;
            out.push_str(&format!(
                "trade.max_good_transfer_amount_normal: {}\n",
                trade.max_good_transfer_amount_normal
            ));
            out.push_str(&format!(
                "trade.max_trade_actions_per_station_normal: {}\n",
                trade.max_trade_actions_per_station_normal
            ));
            out.push_str(&format!(
                "trade.max_good_transfer_amount_oil: {}\n",
                trade.max_good_transfer_amount_oil
            ));
            out.push_str(&format!(
                "trade.max_trade_actions_per_station_oil: {}\n",
                trade.max_trade_actions_per_station_oil
            ));
            out.push_str(&format!(
                "trade.max_good_transfer_amount_charter: {}\n",
                trade.max_good_transfer_amount_charter
            ));
            out.push_str(&format!("trade.harbour_range: {}\n", trade.harbour_range));
            out.push_str(&format!(
                "trade.trader_reroll_interval: {}\n",
                trade.trader_reroll_interval
            ));
            out.push_str(&format!(
                "trade.trader_reroll_cost_base: {}\n",
                trade.trader_reroll_cost_base
            ));
            out.push_str(&format!(
                "trade.trader_reroll_cost_increase: {}\n",
                trade.trader_reroll_cost_increase
            ));
            out.push_str(&format!("auto_cargo: {}\n", self.auto_cargo));
            out.push_str(&format!("trigger_mode: {:?}\n", state.trigger.mode));
            out.push_str(&format!("trigger.bind: {}\n", state.trigger.bind));
            let targets = [
                ("unhide_population", &state.trigger.unhide_population),
                ("unlock_population", &state.trigger.unlock_population),
                ("unhide_object", &state.trigger.unhide_object),
                ("unlock_object", &state.trigger.unlock_object),
            ];
            for (name, target) in targets {
                out.push_str(&format!(
                    "trigger.{name}: label={:?} amount={:?} guid={:?}\n",
                    target.label, target.amount, target.guid
                ));
            }
            out.push_str(&format!("cloned: {}\n", state.cloned));
        }
        {
            // Selected GUI state, so tests can prove model -> form sync.
            let form = &self.form;
            out.push_str("\n# bound form controls (selected)\n");
            for var in [
                "$IGUID",
                "$IGUID_D",
                "$INAME",
                "$IDESC",
                "$BTTEMPLATE",
                "$IMODELGUID",
                "$BTMODEL",
                "$INUMITEMSLOTS",
                "$INUMCARGOSLOTS",
                "$ICARGOSTACK",
                "$IMAINTENANCE",
                "$IINFLUENCE",
                "$ICRAFTINGTIME",
                "$IFIXEDCARGOGUID",
                "$BTFIXEDCARGO",
                "$IEXPBASEMORALE",
                "$ATTACKABLEPROPERTIES[5]",
                "$LBAPPTITLE",
            ] {
                out.push_str(&format!("form.{var}: {}\n", form.text(var)));
            }
            for var in [
                "$AUTOSHIPCARGO",
                "$CSHIPSELECTABLE",
                "$CSHIPMULTISELECTABLE",
                "$CSPECIALMOVEMENTTYPE",
                "$CTRIGGERTRUE",
                "$CTRIGGERPOPULATION",
                "$CTRIGGEROBJECT",
                "$CTRIGGERUNLOCK",
            ] {
                out.push_str(&format!("form.{var}: {}\n", form.is_checked(var)));
            }
            out.push_str(&format!(
                "form.$CMESHPLACEMENT: {:?}\n",
                form.combo_selected("$CMESHPLACEMENT")
            ));
            out.push_str(&format!(
                "form.$CPATHPLANNERLAYER: {:?}\n",
                form.combo_selected("$CPATHPLANNERLAYER")
            ));
            out.push_str(&format!(
                "form.$CPROJECTILE: {:?}\n",
                form.comboex_selected("$CPROJECTILE")
            ));
            let skin_rows: Vec<Vec<String>> = (0..form.listview_count("$LSKINS"))
                .map(|row| form.listview_cells("$LSKINS", row, 2))
                .collect();
            out.push_str(&format!("form.$LSKINS: {skin_rows:?}\n"));
        }
        if let Some(status) = &self.export_status {
            out.push_str("\n# export (test helper)\n");
            out.push_str(status);
        }
        let _ = std::fs::write(&path, out);
    }
}

fn amount_index(var: &str) -> Option<usize> {
    match var {
        "$IAMOUNT1" | "$IINGREDIENTGUID1" => Some(0),
        "$IAMOUNT2" | "$IINGREDIENTGUID2" => Some(1),
        "$IAMOUNT3" | "$IINGREDIENTGUID3" => Some(2),
        "$IAMOUNT4" | "$IINGREDIENTGUID4" => Some(3),
        "$IAMOUNT5" | "$IINGREDIENTGUID5" => Some(4),
        "$IAMOUNT6" | "$IINGREDIENTGUID6" => Some(5),
        _ => None,
    }
}

/// Parse `$PREFIX[<index>]` returning `<index>`.
fn bracket_index(var: &str, prefix: &str) -> Option<usize> {
    let rest = var.strip_prefix(prefix)?.strip_suffix(']')?;
    rest.parse::<usize>().ok()
}

/// Read-only `SOURCE_XML` inputs for the Asset Splitter when the sandbox has no
/// prepared `source_xml/`: prefer the shipped `source_xml/`, else the live
/// retail extraction (`target/retail-current`, `extract-latest` layout).
/// Mirrors `split_ui::derive_split_source` (including the `texts_german.xml`
/// fallback) and never writes to these locations.
fn splitter_readonly_source(
    resources: &Resources,
    lang: Lang,
) -> Option<modtool_anno::legacy_split::LocalSource> {
    let language = match lang {
        Lang::English => "english",
        Lang::German => "german",
    };
    if let Some(dir) = &resources.modtool_dir {
        let root = dir.join("source_xml");
        if root.join("assets.xml").is_file() {
            let mut texts = root.join(format!("texts_{language}.xml"));
            if !texts.is_file() {
                let german = root.join("texts_german.xml");
                if german.is_file() {
                    texts = german;
                }
            }
            let texts = if texts.is_file() { Some(texts) } else { None };
            return Some(modtool_anno::legacy_split::LocalSource {
                assets: root.join("assets.xml"),
                templates: root.join("templates.xml"),
                properties: root.join("properties.xml"),
                texts,
            });
        }
    }
    if let Some(workspace) = &resources.workspace_root {
        let retail = workspace.join("target").join("retail-current");
        let assets = retail.join("data33/data/config/export/main/asset/assets.xml");
        if assets.is_file() {
            let mut texts = retail.join(format!("data33/data/config/gui/texts_{language}.xml"));
            if !texts.is_file() {
                let german = retail.join("data33/data/config/gui/texts_german.xml");
                if german.is_file() {
                    texts = german;
                }
            }
            let texts = if texts.is_file() { Some(texts) } else { None };
            return Some(modtool_anno::legacy_split::LocalSource {
                assets,
                templates: retail.join("data27/data/config/export/main/asset/templates.xml"),
                properties: retail.join("data31/data/config/export/main/asset/properties.xml"),
                texts,
            });
        }
    }
    None
}

/// `ModManager` rooted in the writable tool sandbox
/// (`<settings-app-root>/mod-tools`, game dir `anno/`), never the shipped
/// `ModTool_5.5/ModTool/new_mods` or the user's game `mods` folder (deviation:
/// keeps the read-only original tree hash-identical).
fn mod_tools_manager(
    resources: &Resources,
    lang: Lang,
) -> modtool_features::modmanager::ModManager {
    let root = crate::settings_ui::settings_app_root(resources).join("mod-tools");
    let anno = crate::paths::game_dir(resources);
    let language = match lang {
        Lang::English => "english",
        Lang::German => "german",
    };
    let mut manager =
        modtool_features::modmanager::ModManager::new(&root, &anno).with_language(language);
    // The folder every editor exports to, so new mods show up in the manager.
    manager.new_mods_dir = crate::paths::new_mods_dir(resources);
    manager
}

/// Seed the shipped bundled `res/BonusMods` into the writable `mod-tools`
/// sandbox once, so source mode 3 of the MOD manager lists the bundled bonus
/// mods without reading or writing the read-only shipped tree.
fn seed_sandbox_bonus_mods(resources: &Resources) {
    let sandbox = crate::settings_ui::settings_app_root(resources)
        .join("mod-tools")
        .join("res")
        .join("BonusMods");
    if sandbox.exists() {
        return;
    }
    let Some(shipped) = &resources.modtool_dir else {
        return;
    };
    let source = shipped.join("res").join("BonusMods");
    if source.is_dir() {
        let _ = copy_sandbox_tree(&source, &sandbox);
    }
}

/// Recursive copy used to seed the writable tool sandbox from read-only
/// shipped resources. Never overwrites existing sandbox files.
fn copy_sandbox_tree(source: &std::path::Path, target: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(target)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let from = entry.path();
        let to = target.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_sandbox_tree(&from, &to)?;
        } else if entry.file_type()?.is_file() && !to.exists() {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// Opening options for `CREATEGUIDMGR` (F47) in the writable MOD-tools
/// sandbox: `new_mods` is shared with the MOD composer (`$M_DEFMODMAN` /
/// `$M_DEFCOMPOSE`) and the fertility editor, and `guids.cache` lives in the
/// sandbox `Temp/` — never the shipped `ModTool_5.5/ModTool` tree.
fn guid_manager_options(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
) -> crate::guid_ui::GuidManagerOptions {
    let root = crate::settings_ui::settings_app_root(resources).join("mod-tools");
    crate::guid_ui::GuidManagerOptions {
        parent,
        lang,
        new_mods_dir: root.join("new_mods"),
        cache_path: root.join("Temp").join("guids.cache"),
        suppress_dialogs: false,
    }
}

/// Opening options for `CREATEFERTILITYGUI` (F29): the module's sandbox
/// layout keeps the pristine `EditorFiles/Fertility` template read-only from
/// the resources, while the working copy, `new_mods` and the auto-install game
/// `mods` folder live in the writable `<settings-app-root>/mod-tools` sandbox
/// (deviation: the original installed into `$GGANNOPATH\mods`; the shipped
/// tree and the user's game folder stay untouched).
fn fertility_options(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
) -> crate::fertility_ui::FertilityOptions {
    let root = crate::settings_ui::settings_app_root(resources).join("mod-tools");
    let mut options = crate::fertility_ui::FertilityOptions::sandbox(parent, lang, resources);
    options.layout.work_dir = root.join("Temp").join("Fertility");
    options.layout.new_mods_dir = crate::paths::new_mods_dir(resources);
    options.layout.game_mods_dir = Some(crate::paths::game_mods_dir(resources));
    // `$G_AUTOINSTALL` (38377, default 1) from the settings INI.
    options.auto_install = modtool_features::settings::Settings::load(
        &crate::settings_ui::settings_app_root(resources),
    )
    .map(|load| load.settings.auto_install)
    .unwrap_or(true);
    options
}

/// `BTRELOAD` (72197–72201): `FileDelete($APPTEMP & "*.quick")` in the
/// writable quick-save sandbox (never the shipped `Temp/`).
fn clear_quick_sandbox(resources: &Resources) {
    let workspace = crate::quicksave::QuickSaveWorkspace::new(
        crate::settings_ui::settings_app_root(resources).join("quicksave"),
    );
    let _ = crate::quicksave::clear_quick_files(&workspace);
}

/// `HistoryLookup` for the history panel: every asset of the loaded catalog
/// (name/template; region empty) plus the current object GUID, falling back to
/// `TEXTFORID` names. Built per panel open as a `MemoryLookup` so the panel
/// needs no borrowed catalog.
fn history_lookup_for(
    loaded: Option<&crate::loader::LoadedCatalog>,
    texts: &GameTexts,
    current_guid: &str,
) -> crate::history_ui::MemoryLookup {
    let mut lookup = crate::history_ui::MemoryLookup::new();
    let current = current_guid.trim();
    let mut current_found = false;
    if let Some(loaded) = loaded {
        for asset in &loaded.catalog.assets {
            if asset.guid == current {
                current_found = true;
            }
            let name = if asset.name.trim().is_empty() {
                texts.text_for_id(&asset.guid)
            } else {
                asset.name.clone()
            };
            let template = if !asset.effective_template.is_empty() {
                asset.effective_template.clone()
            } else {
                asset.template.clone()
            };
            lookup.insert(&asset.guid, &name, &template, "");
        }
    }
    if !current.is_empty() && !current_found {
        let name = texts.text_for_id(current);
        lookup.insert(current, &name, "", "");
    }
    lookup
}

/// `OUTPUTTRIGGERS($OUTFILE, $GUID, $CHAINGUID)` (53493, 54074, 56041, 56381,
/// 59429, 60734): append the generated trigger ModOps to an editor-built
/// `<ModOps>` document for mod-range GUIDs (`$GUID >= $G_BASEGUIDLOWEST`).
/// The `GuidRegistry` is seeded with the loaded catalog and the exported
/// companion GUIDs so allocated trigger GUIDs never collide. Returns the final
/// XML, the lint findings and the `$GGUIDCOLLECTOR` segment; non-mod GUIDs
/// return the input unchanged.
fn append_export_triggers(
    output: &str,
    object_guid: &str,
    extra_guids: &[&str],
    ui_state: &crate::product::TriggerState,
    texts: &GameTexts,
    loaded: Option<&crate::loader::LoadedCatalog>,
) -> Result<(String, Vec<String>, String), String> {
    let Ok(number) = object_guid.trim().parse::<u32>() else {
        return Ok((output.to_owned(), Vec::new(), String::new()));
    };
    let asset = modtool_mods::Guid::new(number);
    if !crate::trigger_output::should_output_triggers(
        asset,
        modtool_features::export::BASE_GUID_LOWEST,
    ) {
        return Ok((output.to_owned(), Vec::new(), String::new()));
    }
    let state = trigger_output_state_from_ui(ui_state);
    let options = crate::trigger_output::OutputTriggersOptions::new();
    let names = crate::trigger_output::trigger_names_for(asset, &state, &options.output, texts);
    let mut registry = modtool_mods::GuidRegistry::new();
    if let Some(loaded) = loaded {
        registry.collect_catalog(&loaded.catalog);
    }
    registry.insert(asset, "exported asset");
    for extra in extra_guids {
        if let Ok(value) = extra.trim().parse::<u32>() {
            if value > 0 {
                registry.insert(modtool_mods::Guid::new(value), "exported companion");
            }
        }
    }
    let report = crate::trigger_output::append_output_triggers(
        output,
        &mut registry,
        asset,
        &state,
        &options,
        &names,
    )?;
    Ok((report.xml, report.lint_findings, report.collector))
}

/// Writable working `EditorFiles` root for `FINDTRIGGERS` / `IMPORTTRIGGERS`:
/// `<settings_app_root>/trigger-work/EditorFiles` seeded with the small
/// read-only caches from the shipped `EditorFiles` (`Trigger/`, `_tTriggers/`,
/// `_lAssets/`, `_lAssets_Items/`). Cache writes (`SAVETRIGGERS`) therefore land
/// in the sandbox, never in `ModTool_5.5/`.
fn trigger_editor_files(resources: &Resources) -> Option<std::path::PathBuf> {
    let shipped = resources.editor_files.as_ref()?;
    let root = crate::settings_ui::settings_app_root(resources)
        .join("trigger-work")
        .join("EditorFiles");
    for relative in ["Trigger", "_tTriggers", "_lAssets", "_lAssets_Items"] {
        let source = shipped.join(relative);
        if source.is_dir() {
            let _ = copy_sandbox_tree(&source, &root.join(relative));
        }
    }
    let _ = std::fs::create_dir_all(root.join("Trigger"));
    Some(root)
}

/// Asset-pool index for `FINDTRIGGERS` (`FINDINASSETPOOL`): empty when the
/// shipped `EditorFiles/_tAll` pool-file cache is absent.
fn trigger_asset_pools(
    resources: &Resources,
    scope: crate::trigger_output::AssetPoolScope,
) -> (crate::trigger_output::AssetPoolIndex, Vec<String>) {
    let Some(shipped) = resources.editor_files.as_ref() else {
        return (Default::default(), Vec::new());
    };
    if !shipped.join("_tAll").is_dir() {
        return (Default::default(), Vec::new());
    }
    match crate::trigger_output::load_asset_pools(shipped, scope) {
        Ok(pools) => {
            let warnings = pools.warnings().to_vec();
            (pools, warnings)
        }
        Err(error) => (Default::default(), vec![error]),
    }
}

fn show_trigger_warnings(parent: HWND, warnings: &[String]) {
    if warnings.is_empty() {
        return;
    }
    let mut lines: Vec<String> = warnings.iter().take(6).cloned().collect();
    if warnings.len() > 6 {
        lines.push(format!("... and {} more warning(s)", warnings.len() - 6));
    }
    message_box(
        parent,
        &format!("Trigger warnings:\n{}", lines.join("\n")),
        APP_TITLE,
        0x30,
    );
}

/// Convert the editors' string-based trigger panel state (`crate::product` /
/// `HANDLETRIGGERRADIO`) into the `trigger_output` state used by
/// `FINDTRIGGERS`/`IMPORTTRIGGERS`.
fn trigger_output_state_from_ui(
    state: &crate::product::TriggerState,
) -> crate::trigger_output::TriggerState {
    use crate::product::TriggerMode as UiMode;
    use crate::trigger_output::{
        TriggerMode as OutMode, TriggerState as OutState, TriggerTarget as OutTarget,
    };
    let mode = match state.mode {
        UiMode::Always => OutMode::AlwaysTrue,
        UiMode::Population => OutMode::Population,
        UiMode::Objects => OutMode::Objects,
        UiMode::Unlock => OutMode::Unlock,
    };
    let target = |target: &crate::product::TriggerTarget| -> OutTarget {
        let guid = target.guid.trim();
        OutTarget {
            guid: if guid.is_empty() {
                None
            } else {
                guid.parse::<modtool_mods::Guid>().ok()
            },
            amount: target.amount.trim().parse::<u32>().ok(),
        }
    };
    OutState {
        mode,
        unhide_object: target(&state.unhide_object),
        unlock_object: target(&state.unlock_object),
        unhide_population: target(&state.unhide_population),
        unlock_population: target(&state.unlock_population),
    }
}

/// Convert a `trigger_output` / `trigger_ui` state back into the editors'
/// string-based trigger panel state (labels from `TEXTFORID`).
fn trigger_state_from_output(
    state: &crate::trigger_output::TriggerState,
    texts: &GameTexts,
) -> crate::product::TriggerState {
    use crate::product::{
        TriggerMode as UiMode, TriggerState as UiState, TriggerTarget as UiTarget,
    };
    use crate::trigger_output::TriggerMode as OutMode;
    let mode = match state.mode {
        OutMode::AlwaysTrue => UiMode::Always,
        OutMode::Population => UiMode::Population,
        OutMode::Objects => UiMode::Objects,
        OutMode::Unlock => UiMode::Unlock,
    };
    let target = |target: &crate::trigger_output::TriggerTarget| -> UiTarget {
        let guid = target.guid.map(|guid| guid.to_string()).unwrap_or_default();
        let label = if guid.is_empty() {
            String::new()
        } else {
            texts.text_for_id(&guid)
        };
        UiTarget {
            label,
            amount: target
                .amount
                .map(|amount| amount.to_string())
                .unwrap_or_default(),
            guid,
        }
    };
    UiState {
        mode,
        unhide_population: target(&state.unhide_population),
        unlock_population: target(&state.unlock_population),
        unhide_object: target(&state.unhide_object),
        unlock_object: target(&state.unlock_object),
        bind: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const ASSETS: &str = "<AssetList><Assets><Asset><Template>SailShip</Template><Values><Standard><GUID>100438</GUID><Name>Schooner</Name></Standard><Object><Skins><SkinList /></Skins></Object><Walking><ForwardSpeed>5</ForwardSpeed></Walking></Values></Asset><Asset><Template>Skin</Template><Values><Standard><GUID>133344</GUID><Name>Red</Name></Standard><Skin><SkinName>5001</SkinName><SkinDescription>5002</SkinDescription></Skin></Values></Asset></Assets></AssetList>";

    #[test]
    fn trade_settings_and_cloned_skins_reach_their_mods() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("app");
        let assets = dir.path().join("assets.xml");
        fs::write(&assets, ASSETS).unwrap();
        let editor_files = dir.path().join("EditorFiles");
        fs::create_dir_all(&editor_files).unwrap();
        let mut app = VehicleApp::new(LaunchOptions {
            editor: EditorKind::Vehicle,
            assets: Some(assets),
            editor_files: Some(editor_files),
            guid: Some("100438".to_owned()),
            exit_after_bind: true,
            auto_close_ms: Some(30_000),
            ..Default::default()
        })
        .unwrap();
        app.run_loop();
        app.test_set_export_root(&root);

        // Trade settings: save, reset, load.
        app.set_trade_value("$TRADEROUTEPROPERTIES[2]", "444");
        app.set_trade_value("$IHARBOURRANGE", "31");
        let folder = app.save_trade().unwrap();
        assert!(folder.ends_with("new_mods/_0Global"), "{folder:?}");
        assert!(folder.join("modtool.tag").is_file());
        app.reset_all_trade();
        app.handle_click("$BTLOADTRADE");
        assert_eq!(app.form.text("$TRADEROUTEPROPERTIES[2]"), "444");
        assert_eq!(app.form.text("$IHARBOURRANGE"), "31");
        app.set_trade_value("$IHARBOURRANGE", "far");
        assert!(app.save_trade().unwrap_err().contains("far"));

        // Skins: add one of the game, clone it, export both.
        app.picker_seam.picked = Some("133344".to_owned());
        app.handle_click("$BTADDSKIN");
        app.clone_skin("133344", "Blue & White", "A new look")
            .unwrap();
        assert_eq!(app.form.listview_count("$LSKINS"), 2);
        assert_eq!(app.form.listview_cell("$LSKINS", 1, 0), "Blue & White");
        let request = app.build_create_mod_request().unwrap();
        let built = modtool_features::export::build_mod(&request.export).unwrap();
        let read = |path: &str| fs::read_to_string(built.mod_dir.join(path)).unwrap();
        let xml = read("data/config/export/main/asset/assets.xml");
        let skin = app.new_skins[0].clone();
        assert!(xml.contains(&format!("<SkinAssetGuid>{}</SkinAssetGuid>", skin.guid)));
        assert!(xml.contains("<SkinAssetGuid>133344</SkinAssetGuid>"));
        assert!(xml.contains(&format!("<GUID>{}</GUID>", skin.guid)));
        assert_eq!(xml.matches("<Template>Skin</Template>").count(), 1);
        let texts = read("data/config/gui/texts_english.xml");
        assert!(texts.contains(&skin.name_guid) && texts.contains("A new look"));

        // The session editor button switches editors.
        app.handle_click("$BTSESSIONEDITOR");
        assert_eq!(app.next_editor, Some(EditorKind::WorldMap));
    }
}
