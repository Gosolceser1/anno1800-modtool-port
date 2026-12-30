//! Native Item editor application (Item tab of ModTool 5.5).
//!
//! Mirrors `CREATEITEMGUI` (61809–62634), the `ITEM_EDITOR` loop
//! (72712–73502), `LOADITEMXML` (49395–49436), `LOADITEMXML_INTERNAL`
//! (49437–50082), `ZEROITEM` (52718–52880), `SAVEITEM` (56331–57265) and the
//! shared helpers (`HANDLETRIGGERRADIO`, `CHECKTRIGGERRADIO`,
//! `HANDLENATECONTROL`, `ITEMHANDLECALC`, `CHECKKEYBOARD`, `CHECKDEFBUTTONS`,
//! `SCOLONSTRINGTOLISTVIEW`, `PASSIVETRADESTRINGTOLISTVIEW`,
//! `GETUSAGELISTS`, `QREFRESHLIST`).
//!
//! The data layer is the tested backend `modtool_features::editors_objects`
//! (`ItemEditor` / `ItemModel`): the form drives the typed model, and export
//! uses `ItemEditor::save_node` for an existing asset or
//! `ItemEditor::render_new_asset` for a clone/new item.
//!
//! # Ported behaviour
//!
//! * Form creation (`CREATEITEMGUI`), 571 inventory instances, native tab
//!   control with 7 pages, 8 ListViews, 76 Updowns, 2 context menus.
//! * Binding: default GUID `110936` (`opts.guid` / `MODTOOL_GUID` override),
//!   fallbacks to the default GUID and the first asset of `ITEM_TEMPLATES`.
//!   Reward-pool contents (`PassiveTradeGoodGenUpgrade/GenPool`) and origin /
//!   NATE usage lists (`EditorFiles/_lAllSources`, `_lNate`) are resolved from
//!   the catalog like `GETUSAGELISTS`.
//! * Every visible Input/Edit/Checkbox/Radio/Combo/ListView is driven from the
//!   `ItemModel` (or a documented GUI-only default) and committed back on
//!   `EN_CHANGE` / `BN_CLICKED` / `CBN_SELCHANGE`.  Updown buddy edits are
//!   committed through the Updown `UDN_DELTAPOS` notification or the buddy's
//!   `EN_CHANGE`.
//! * Straightforward buttons work for real: list Clear/Delete for all 8
//!   ListViews, `$BTREMOVEMODE` (with the legacy 1591/1955 replace-input rows),
//!   `$BTREMOVECLEAR`, `$BTZEROALL` (confirm + `ZEROITEM()`), `$ILINK`,
//!   `$BTCALC` (`ITEMHANDLECALC`), the six default effect-target buttons and
//!   the six origin/trader filter buttons (`QREFRESHLIST` over the
//!   `EditorFiles/_lEffects*` / `_sGameplay*` `xml.list` caches),
//!   `$BTRESEARCHORIGINLIST` (when `EditorFiles/_tAll` exists),
//!   `$CNATETRELAWNEY`/`$CNATEARCTIC` (`HANDLENATECONTROL`), trigger radio
//!   panel (`HANDLETRIGGERRADIO`), `$BTTRIGGERBIND`, `$BTFINDTRIGGER` (trigger
//!   cache), Clone (`$BTGETFRESHGUID`), Reload, language switch (`F7` /
//!   flag), Help (`INFOBOX` anchors) and editor switches.
//! * Export: `<ModOps>` XML with the exact `SAVEITEM` wrapper
//!   (`<ModOp GUID='{guid}' Type="Replace" Path="/">` for retail GUIDs,
//!   `<ModOp GUID='191388' Type="addNextSibling">` for mod GUIDs), companion
//!   ModOps from `ItemSaveReport` (origin pools, craftable regions, new
//!   `RewardPool` asset) and a new description GUID when the description text
//!   changed.
//!
//! # Wave 7a picker wiring
//!
//! `$BTADDTARGETGROUP`, `$BTADDORIGINGROUP`, `$BTREPLACEWORKFORCE`,
//! `$BTADDFERTILITY`, `$BTREPLACEADD` (`GETOBJECTREPLACE`), `$LREMOVE`,
//! `$BTADDITIONAL`, `$BTALLOW1..4`, `$BTADDPASSIVELIST`, `$BTCRAFTING`
//! (`GETOBJECTPERCENT`, default `$ICRAFTAMOUNT` 15), `$BTADDRESBONUS`,
//! `$BTNEEDPROVIDEADD`, `$BTPROVIDEBUILDING`/`$BTPROVIDEPRODUCT`,
//! `$BTEXP1..6` (`SETEXPEDITION`, `$ODICTEXP` mapping, Perk amount 1 else 15),
//! `$BTACTIONBUFF` (`#_tBuff` + `PROPSPREVIEW`), the four trigger-target
//! buttons and `$BTSHOWMYITEMS` (`catalog_query::find_related_items` → native
//! picker → `LOADOBJECT`) use the native pickers / shared helpers
//! (`PickerSeam`); `$BTICON` uses the native icon chooser.  `GENICONLIB` runs
//! the native icon-library dialog and shows an explicit message when the
//! ModTool directory is missing.  `PROPSPREVIEW` is also wired through
//! `$BTACTIONBUFFPEEK` (F10 preview; panels close/replace on bound-GUID or
//! `$IACTIONBUFF` changes and on editor close).
//!
//! # Wave 7b wiring
//!
//! * `IMPORTOBJECT` (49386–49394) on F9 / Ctrl+O / `$DEFIMPORT` and XML-search
//!   results via `app::pick_import_object_seam` (`quickload::pick_import_object[_preview]_with`,
//!   `$APPMODE` 4 Item selecting `#_iItems`; preview when `Settings::item_preview`)
//!   → `parse_import_guid` → `load_search_result_guid`; same-editor Item GUIDs
//!   load locally, cross-editor GUIDs queue `PENDING_LOAD_GUID` and switch editor.
//! * `$BTPEEK` effect-target list contents: traces GUID column 1 of
//!   `$LTARGETLIST` (selected rows if any, else all rows;
//!   `TRACELISTFROMLV($LISTVIEW, 0)` 53011–53033) and opens
//!   `effectlist_ui::peek_list_rows` (`LVS_SORTASCENDING` list).
//! * Cross-editor handoff (`template_for_guid` / `template_editor_kind` with
//!   `_tAll` fallback) from Finder, related items and import.
//! * `DEFSAVE`/`DEFLOAD` quick files (`items.quick` family + sidecars) in the
//!   writable `<settings-app-root>/quicksave` sandbox: `$DEFCANCEL` and editor
//!   switches save, the startup bind loads. **Gap:** `DEFLOAD` restores form
//!   controls only, the typed `ItemModel` is not refreshed.
//! * First-run `#welcome` help (`settings_ui::welcome_if_due`).
//! * `$BTFINDER` opens the configured external editor on
//!   `Temp/export/current/assets.xml` via `ShellExecuteW` (honest notice when
//!   missing); `$BTFINDERCUR` opens `history_ui::open_history` over the
//!   persistent `History` stack (`History::add` on each load, returned
//!   mutations kept; modal deviation). F44 About outcomes that request
//!   `RELOADAPP` prepare the restart and re-enter `app::run` in-process.
//! * `$DEFEXPORT` (SAVEITEM 57219 → `CREATEMOD`) opens the native F14 dialog
//!   (`createmod_ui::open_create_mod`) with a `CreateModRequest` built by
//!   `build_create_mod_request` (display name, GUIDs, save XML, `<ModTool>`
//!   data, icon, install defaults; Item names carry no region suffix);
//!   `--auto-save` keeps the raw ModOps XML output.
//!
//! # Remaining gaps (honest notices)
//!
//! * `$BTBOOSTER` resident booster analysis (`ITEMHANDLECALC` refresh:
//!   effect-list trace + `EditorFiles/Population` ResidentMax cache) is not a
//!   picker; the population cache is absent from the recovered distribution
//!   and the button shows an honest notice.
//! * The 12 resident demand labels (`$LBLFARMER`..`$LBLELDER`) show the
//!   `QUICKCHOICE` population-cache notice for the same reason.
//! * List double-click row editors (crafting cost / need bonus / replace
//!   input / additional output) are not wired.
//! * Picker dialogs return a single selection; legacy multi-select loops
//!   (`#_pProducts` in extra goods / needs / resident bonus / passive list)
//!   add one row per pick.
//!
//! # Deliberate deviations / fixed defects
//!
//! * `LOADITEMXML_INTERNAL` displayed `TEXTFORID(GUID)` as name; the port keeps
//!   that display but only marks `Standard/Name` changed when the displayed
//!   name actually differs from the loaded one, so an unchanged save does not
//!   rewrite `Name`/`IconFilename` (backend defect fix #13 respected).
//! * `ItemAction/CanEndItemAction` was loaded with
//!   `GUICtrlSetState($ctrl, $VAL)` (1/2 instead of `$GUI_CHECKED`); the port
//!   checks the box from the model value.
//! * `InputAmountUpgrade` silently dropped all but the last row in the legacy
//!   editor; the port edits the last row (as displayed) and keeps the rest.
//! * `PopulationUpgrade/InputBenefitModifier` scalars (`$ISUPPLYAMOUNT`,
//!   `$IHAPPINESS`, `$ITAX`, `$IRESEARCH`) edit the row whose values are shown
//!   (the last loaded row) instead of overwriting every product's bonuses.
//! * `ResidenceUpgrade/NeedProvideNeedUpgrade` edits the last pair (the one
//!   shown) instead of collapsing the list.
//! * The QT/booster population cache (`EditorFiles/Population/*.xml`) is not in
//!   the recovered data; the 12 offscreen resident checkboxes/labels stay
//!   unchecked/disabled (defaults) and `$BTBOOSTER`/label info show notices.
//! * `$BTREMOVEAMOUNT`/Updown: native.rs only attaches Updown buddies whose
//!   target spec is `Kind::Input`; the three Updowns on the Item Action page
//!   target Checkboxes (`$IACTIONISDESTROYEDAFTERCOOLDOWN`,
//!   `$IACTIONCANENDITEMACTION`, `$IACTIONSTOPMOVEMENTONINTERACTION`) and are
//!   therefore created without a buddy (they are meaningless in AutoIt too).
//!   The remaining 73 Updowns attach to their Inputs.
//! * Trigger state is read from the `_tTriggers` cache; mod-range exports
//!   (`$GUID >= $G_BASEGUIDLOWEST`) append the legacy `OUTPUTTRIGGERS` trigger
//!   XML via `trigger_output::append_output_triggers` (56381).
//! * Clone/new uses a fresh `ItemEditor` with an empty baseline (so
//!   `render_new_asset` writes all typed fields); unknown/untyped XML sections
//!   of the source asset (e.g. `ItemEffect/BuildingDecoration`, `Text`,
//!   `CultureUpgrade/ChangeModule`) are not part of `ItemModel` and are not
//!   carried into the rendered clone.
//! * Interactive export writes the full mod folder through F14
//!   (`createmod_ui::open_create_mod` → `package_mod`/`derive_export_names`,
//!   final-folder `ASKOVERWRITE` + MODDELETE wrappers, `modtool.tag`,
//!   `data/config/gui` texts, icon, optional install; Item names carry no
//!   region suffix and never had the Product-style early `ASKOVERWRITE`
//!   defect). `--auto-save`/`test_export_to` still write only the raw
//!   `<ModOps>` XML/`<ModTool>` block. `PICKUPMODS` and custom model files
//!   are not wired. Because the new description Text asset is not written
//!   into the working DOM, re-binding an exported item from the working DOM
//!   shows the new text GUID in `$IDESC` (`TEXTFORID` fallback) until the
//!   text exists in the game texts.
//! * `$BTICON` renders the rarity backdrop (`res/back_<rarity>.bmp`, blended
//!   with the icon by the original); the game 3D icon PNGs are not part of the
//!   repository, so only the backdrop and the icon-filename tooltip are shown.
//! * The hidden inputs `$IADDITIONALGUID`, `$INEEDPRODUCTGUID`,
//!   `$IADDPRODUCTGUID`, `$IADDBUILDINGGUID` and `$ICRAFTINGGUID` are legacy
//!   leftovers that `ITEM_EDITOR` never reads or writes; they stay empty.
//!   `$G_LBAUTHOR` also stays empty (`LOADMODTOOLDATA` is not ported).
//! * `multiselect` list deletion: all selected rows are removed from the
//!   ListView and the model (legacy `_GUICtrlListView_DeleteItemsSelected`).
//! * `QREFRESHLIST` Ctrl-click append mode is not distinguished (clicks always
//!   reset the list like an unmodified click).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetClientRect, GetWindowLongPtrW, GetWindowRect, SendMessageW,
};

use modtool_core::asset_xml::NodeId;
use modtool_features::editors_objects::{
    ALLOCATIONS, AdditionalOutput, CraftableCost, ExpeditionAttribute, GoodConsumption,
    ITEM_ANCHOR_GUID, ITEM_TEMPLATES, InputAmount, InputBenefit, ItemEditor, ItemModel,
    ItemSaveOptions, ModOpRequest, NeedProvideNeed, OriginRow, PassiveTradeGen,
    REWARD_POOL_ANCHOR_GUID, ReplaceInput, RewardPoolItem, autoit_int, item_handle_calc,
    item_origin_modops, read_reward_pool_items, reward_pool_xml,
};

use crate::app::{
    APP_TITLE, EditorKind, LaunchOptions, PickerSeam, Prompt, apply_export_modtool_block,
    apply_trigger_target_pick, base_modtool_data, build_prompt, modtool_author, pick_filter,
    pick_object_percent, pick_object_replace, pick_trigger_target, sanitize_file_name,
    trigger_target_kind_for_var, trigger_target_var_names,
};
use crate::finder_ui::{FinderCatalog, FinderEntry, FinderOptions};
use crate::form::{Kind, Lang, translate};
use crate::form_data_item::{ITEM_CONTROLS, ITEM_MENUS, ITEM_WINDOW};
use crate::html_ui::{HtmlCommand, HtmlPanel, HtmlPanelOptions};
use crate::loader::{CatalogLoader, LoadedCatalog, LoaderEvent};
use crate::native::{
    CONTROL_ID_BASE, CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages,
};
use crate::product::{
    GuidAllocator, TriggerMode, TriggerState, TriggerTarget, expedition_label, load_trigger_state,
};
use crate::resources::Resources;
use crate::texts::GameTexts;

/// Default item GUID bound by the Item editor (GuildhouseItem "Writing
/// Machine", 110936).
pub const DEFAULT_ITEM_GUID: &str = "110936";

/// `$COL_YELLOW` (38609): cloned / mod-range GUID background.
const COL_YELLOW: u32 = 15_843_084;
/// `$C_BACKCOLOR` (38945): default GUID background.
const COL_BACKCOLOR: u32 = 14_340_007;

/// `$ARRRARITIES` (39319).
const RARITY_VALUES: [&str; 5] = ["Common", "Uncommon", "Rare", "Epic", "Legendary"];
/// `$G_ITEM_TYPES` (72736).
const ITEM_TYPES: [&str; 3] = ["Normal", "Specialist", "Animal"];
/// `$ODICTITEMTARGETS` (44296–44314).
const ITEM_TARGET_LABELS: [(&str, &str); 6] = [
    ("2001744", "Special Action"),
    ("501575", "Torpedo"),
    ("2001747", "Military Water"),
    ("501232", "Heal"),
    ("2001748", "Repair"),
    ("500659", "Area Item"),
];
/// `$ITEMACTIONS` (62478).
const ACTION_COMBO: [&str; 10] = [
    " - ",
    "BUFF_OTHER",
    "PLACE_MINE",
    "NOACTION",
    "KAMIKAZE",
    "ITEM",
    "SHIELD",
    "HEAL_INCIDENT",
    "REPAIR",
    "CHANNEL",
];
/// `$ITEMSCOPES` (62484).
const SCOPE_COMBO: [&str; 5] = [" - ", "SelfRadius", "Self", "TargetRadius", "Target"];
/// `$ITEMTARGETS` (62490).
const TARGET_COMBO: [&str; 7] = [
    " - ", "2001744", "501575", "2001747", "501232", "2001748", "500659",
];
/// Controls disabled by `DELETEACTIONITEMTAB` / enabled by
/// `CREATEACTIONITEMTAB` (74804–74831).
const ACTION_TAB_CONTROLS: [&str; 12] = [
    "$BTACTIONBUFF",
    "$BTACTIONBUFFPEEK",
    "$IACTIONISDESTROYEDAFTERCOOLDOWN",
    "$IACTIONCANENDITEMACTION",
    "$IACTIONSTOPMOVEMENTONINTERACTION",
    "$IACTIONITEMACTION",
    "$IACTIONTARGET",
    "$IACTIONSCOPE",
    "$IACTIONACTIONDURATION",
    "$IACTIONACTIONCOOLDOWN",
    "$IACTIONCHARGES",
    "$IACTIONACTIONDISTANCE",
];
/// The 12 offscreen resident checkboxes in `ITEM_EDITOR` 72763 order.
const RESIDENT_CHECKBOXES: [&str; 12] = [
    "$CFARMER",
    "$CWORKER",
    "$CARTISAN",
    "$CENGINEER",
    "$CINVESTOR",
    "$CSCHOLAR",
    "$CJOURNALERO",
    "$COBRERO",
    "$CEXPLORER",
    "$CTECHNICIAN",
    "$CSHEPHERD",
    "$CELDER",
];
/// Simple text inputs mapped 1:1 to an `Option<String>` model field.
const OPTION_INPUT_VARS: &[&str] = &[
    "$IPRODUCTIVITY",
    "$IWORKFORCE",
    "$IMAINTENANCEUPGRADE",
    "$IMODULES",
    "$INEEDEDAREA",
    "$IADDFERTILITYGUID",
    "$IEXPBASEMORALE",
    "$ISERVICEDISTANCE",
    "$IPOWERDISTANCE",
    "$IIRRIGATION",
    "$IHEATER",
    "$IREPLACEWORKFORCEGUID",
    "$IMOREVISITOR",
    "$IPIERUPGRADE",
    "$IREPAIRRADIUS",
    "$IREPAIRSPEED",
    "$IWORKFORCEMODIFIERINPERCENT",
    "$IADDITIONALHAPPINESS",
    "$IATTRACTIVITY",
    "$IADDITIONALINCOME",
    "$IWORKINGCONDITIONS",
    "$IRESIDENTSMAX",
    "$IINFLUENCE",
    "$IFIREINC",
    "$IFIREINF",
    "$IILLNESSINC",
    "$IILLNESSINF",
    "$IRIOTINC",
    "$IRIOTINF",
    "$IEXPLOSIONINC",
    "$IARCTICILLNESSINC",
    "$IHAPPINESSINF",
    "$IRESOLVERUNITCOUNTUPGRADE",
    "$IRESOLVERUNITDECREASEUPGRADE",
    "$IATTACKRANGE",
    "$IBASEDAMAGE",
    "$IHEALING",
    "$IACCURACY",
    "$IHITPOINTS",
    "$IRESISTCANNON",
    "$IRESISTBERTA",
    "$IRESISTTORPEDO",
    "$IRESISTSHIPS",
    "$IDAMAGEBUILDING",
    "$IDAMAGESAILSHIP",
    "$IDAMAGESTEAMSHIP",
    "$ISHIPMAINTENANCE",
    "$ITRADEPRICES",
    "$ILOADINGSPEED",
    "$IIGNOREDAMAGE",
    "$IFORWARDSPEED",
    "$IIGNOREWEIGHT",
    "$IPRICE",
    "$IMAXSTACK",
    "$IACTIONACTIONDURATION",
    "$IACTIONACTIONCOOLDOWN",
    "$IACTIONCHARGES",
    "$IACTIONACTIONDISTANCE",
    "$IRARITYWEIGHTUPGRADE_UNCOMMON",
    "$IRARITYWEIGHTUPGRADE_RARE",
    "$IRARITYWEIGHTUPGRADE_EPIC",
    "$IRARITYWEIGHTUPGRADE_LEGENDARY",
    "$IALLOCATIONWEIGHTUPGRADE_GUILDHOUSE",
    "$IALLOCATIONWEIGHTUPGRADE_TOWNHALL",
    "$IALLOCATIONWEIGHTUPGRADE_HARBOROFFICE",
    "$IALLOCATIONWEIGHTUPGRADE_SHIP",
    "$IALLOCATIONWEIGHTUPGRADE_SAILSHIP",
    "$IALLOCATIONWEIGHTUPGRADE_STEAMSHIP",
    "$IALLOCATIONWEIGHTUPGRADE_WARSHIP",
    "$IALLOCATIONWEIGHTUPGRADE_TRADESHIP",
    "$IALLOCATIONWEIGHTUPGRADE_MUSEUM",
    "$IALLOCATIONWEIGHTUPGRADE_ZOO",
    "$ISCRAPAMOUNTLEVELUPGRADE",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PromptAction {
    CloneObject,
}

#[derive(Debug, Clone)]
struct ItemExportBundle {
    guid: String,
    is_new: bool,
    description_guid: String,
    display_name: String,
    description: String,
    output: String,
    modtool_data: modtool_features::export::ModToolData,
    author: String,
    notes: Vec<String>,
    warnings: Vec<String>,
    changed: bool,
    companion_count: usize,
}

pub struct ItemApp {
    opts: LaunchOptions,
    resources: Resources,
    lang: Lang,
    form: NativeForm,
    loader: CatalogLoader,
    loaded: Option<LoadedCatalog>,
    texts: GameTexts,
    editor: Option<ItemEditor>,
    current_icon: Option<String>,
    /// `PROPSPREVIEW` non-modal F10 preview panel for `$IACTIONBUFF` / the
    /// current item (closed/replaced on GUID change, buff change, close).
    item_preview: Option<crate::itempreview_ui::ItemPreview>,
    record_index: Option<usize>,
    node: Option<NodeId>,
    /// `$INAME` (initialized from `TEXTFORID(GUID)` at load, prompt value after
    /// Clone).
    display_name: String,
    /// `$IDESC` (description text).
    description: String,
    /// Text the current `$IGUID_D` corresponds to; a different `$IDESC` on
    /// export allocates a new description GUID (`SAVEITEM` 56357–56361).
    description_source_text: String,
    /// `$IGUID_D` hidden input.
    description_guid: String,
    trigger: TriggerState,
    /// `$G_ITEM_LINK_RANGE` (39606) — `$ILINK`.
    item_link_range: bool,
    /// Offscreen `$CFARMER`..`$CELDER` flags (population cache not ported).
    resident_flags: [bool; 12],
    /// GUI-only helper inputs (`$ICRAFTAMOUNT`, `$IBASE`, `$INEEDAMOUNT`,
    /// `$IADDPRODUCT`, `$ICYCLE`, `$CRANDOMRATIO`).
    craft_amount: String,
    base_residents: String,
    need_amount: String,
    add_product_ratio: String,
    add_cycle_ratio: String,
    random_ratio: bool,
    prompt: Option<Prompt>,
    prompt_action: Option<PromptAction>,
    /// In-process native help panel (`INFOBOX` → `HtmlPanel`, F49).
    help_panel: Option<HtmlPanel>,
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
    allocator: Option<GuidAllocator>,
    quit: bool,
    next_editor: Option<EditorKind>,
    started: Instant,
    bound_once: bool,
    report_written: bool,
    load_error_reported: bool,
    export_status: Option<String>,
}

fn opt(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn is_mod_guid(guid: &str) -> bool {
    guid.trim()
        .parse::<u64>()
        .is_ok_and(|value| value >= 1_400_000_000)
}

/// First free mod GUID (`GETFREEGUID($G_BASEGUID)`, 57401–57410) skipping
/// catalog GUIDs and the GUIDs already allocated in this export. With a
/// registered-range [`GuidAllocator`] (`--creator` + `--guid-registry`) the
/// GUID is allocated inside the creator's registered range first and falls
/// back to the legacy base `1400000000` when unconfigured or exhausted.
fn next_free_guid(
    loaded: Option<&LoadedCatalog>,
    allocator: Option<&GuidAllocator>,
    used: &[&str],
) -> String {
    if let (Some(loaded), Some(allocator)) = (loaded, allocator) {
        let extra: Vec<u32> = used
            .iter()
            .filter_map(|guid| guid.trim().parse::<u32>().ok())
            .collect();
        if let Some(guid) = allocator.allocate(loaded, &extra) {
            return guid;
        }
    }
    let mut candidate = 1_400_000_000u64;
    loop {
        let text = candidate.to_string();
        let in_catalog = loaded
            .is_some_and(|loaded| loaded.catalog.assets.iter().any(|asset| asset.guid == text));
        if !in_catalog && !used.iter().any(|used_guid| **used_guid == text) {
            return text;
        }
        candidate += 1;
    }
}

/// Parse one `xml.list` line (`123456 [Name with spaces].xml`).
fn parse_list_entry(line: &str) -> Option<(String, String)> {
    let line = line.trim().trim_start_matches('\u{feff}');
    if line.is_empty() {
        return None;
    }
    let stem = line.strip_suffix(".xml").unwrap_or(line).trim();
    if let Some(open) = stem.find(" [") {
        let guid = stem[..open].trim();
        let name = stem[open + 2..]
            .strip_suffix(']')
            .unwrap_or(&stem[open + 2..])
            .trim();
        if guid.is_empty() {
            return None;
        }
        Some((guid.to_owned(), name.to_owned()))
    } else if !stem.is_empty() {
        Some((stem.to_owned(), stem.to_owned()))
    } else {
        None
    }
}

/// `xml.list` of an `EditorFiles` cache folder as `(guid, file name)`.
fn read_xml_list(editor_files: &Path, folder: &str) -> Vec<(String, String)> {
    let Ok(contents) = fs::read_to_string(editor_files.join(folder).join("xml.list")) else {
        return Vec::new();
    };
    contents.lines().filter_map(parse_list_entry).collect()
}

/// Combo selection index for an action combo (`0` = " - " = `None`).
fn combo_index(values: &[&str], current: &Option<String>) -> usize {
    let Some(value) = current
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty() && *v != "-")
    else {
        return 0;
    };
    values
        .iter()
        .position(|item| *item == value)
        .or_else(|| {
            values
                .iter()
                .position(|item| item.eq_ignore_ascii_case(value))
        })
        .unwrap_or(0)
}

/// Combo value for an action combo (`index 0` = " - " = `None`).
fn combo_value(values: &[&str], index: usize) -> Option<String> {
    if index == 0 {
        None
    } else {
        values.get(index).map(|value| (*value).to_owned())
    }
}

/// `_GUICTRLSETDICTDATA($LBACTIONTARGET, value, $ODICTITEMTARGETS)`.
fn action_target_label(target: Option<&str>, from_combo: bool) -> String {
    match target.map(str::trim).filter(|value| !value.is_empty()) {
        None => {
            if from_combo {
                " - ".to_owned()
            } else {
                "-".to_owned()
            }
        }
        Some(value) => ITEM_TARGET_LABELS
            .iter()
            .find(|(key, _)| *key == value)
            .map(|(_, label)| (*label).to_owned())
            .unwrap_or_else(|| value.to_owned()),
    }
}

fn exped_slot(var: &str, prefix: &str) -> Option<usize> {
    let rest = var.strip_prefix(prefix)?;
    let number: usize = rest.parse().ok()?;
    if (1..=6).contains(&number) {
        Some(number - 1)
    } else {
        None
    }
}

fn resident_index(var: &str) -> Option<usize> {
    RESIDENT_CHECKBOXES.iter().position(|name| *name == var)
}

/// `SAVEITEM` wrapper (56363–56370 + companion ModOps 57130–57207).
fn modops_wrapper(guid: &str, asset_xml: &str, companions: &[ModOpRequest]) -> String {
    let mut output = String::new();
    output.push_str("<?xml version=\"1.0\"?>\n");
    output.push_str("<!-- Author: Pogobuckel -->\n");
    output.push_str("<ModOps>\n");
    if is_mod_guid(guid) {
        output.push_str(&format!(
            "<ModOp GUID='{ITEM_ANCHOR_GUID}' Type=\"addNextSibling\">\n"
        ));
    } else {
        output.push_str(&format!(
            "<ModOp GUID='{guid}' Type=\"Replace\" Path=\"/\">\n"
        ));
    }
    output.push_str(asset_xml);
    output.push_str("\n</ModOp>\n");
    for companion in companions {
        output.push_str(&companion.to_xml());
        output.push('\n');
    }
    output.push_str("</ModOps>\n");
    output
}

/// Mutable mapping from a simple input variable to its `ItemModel` field.
fn option_field<'a>(model: &'a mut ItemModel, var: &str) -> Option<&'a mut Option<String>> {
    Some(match var {
        "$IPRODUCTIVITY" => &mut model.factory.productivity,
        "$IWORKFORCE" => &mut model.building.workforce_amount,
        "$IMAINTENANCEUPGRADE" => &mut model.building.maintenance,
        "$IMODULES" => &mut model.module_limit_percent,
        "$INEEDEDAREA" => &mut model.factory.needed_area_percent,
        "$IADDFERTILITYGUID" => &mut model.factory.added_fertility,
        "$IEXPBASEMORALE" => &mut model.expedition.base_morale,
        "$ISERVICEDISTANCE" => &mut model.building.public_service_full_satisfaction_distance,
        "$IPOWERDISTANCE" => &mut model.powerplant_industrialization_range,
        "$IIRRIGATION" => &mut model.irrigation_pipe_capacity,
        "$IHEATER" => &mut model.heater_range,
        "$IREPLACEWORKFORCEGUID" => &mut model.building.replacing_workforce,
        "$IMOREVISITOR" => &mut model.visitor_harbor_spawn_probability,
        "$IPIERUPGRADE" => &mut model.pier_speed,
        "$IREPAIRRADIUS" => &mut model.repair_crane.heal_radius,
        "$IREPAIRSPEED" => &mut model.repair_crane.heal_per_minute,
        "$IWORKFORCEMODIFIERINPERCENT" => &mut model.residence.workforce_modifier_in_percent,
        "$IADDITIONALHAPPINESS" => &mut model.residence.additional_happiness,
        "$IATTRACTIVITY" => &mut model.attractiveness,
        "$IADDITIONALINCOME" => &mut model.residence.tax_modifier_in_percent,
        "$IWORKINGCONDITIONS" => &mut model.population.stress_upgrade,
        "$IRESIDENTSMAX" => &mut model.population.residents_upgrade,
        "$IINFLUENCE" => &mut model.influence_amount,
        "$IHAPPINESSINF" => &mut model.incident_influencer.special_unit_happiness_threshold,
        "$IFIREINC" => &mut model.incident_infectable.fire,
        "$IFIREINF" => &mut model.incident_influencer.fire,
        "$IILLNESSINC" => &mut model.incident_infectable.illness,
        "$IILLNESSINF" => &mut model.incident_influencer.illness,
        "$IRIOTINC" => &mut model.incident_infectable.riot,
        "$IRIOTINF" => &mut model.incident_influencer.riot,
        "$IEXPLOSIONINC" => &mut model.incident_infectable.explosion,
        "$IARCTICILLNESSINC" => &mut model.incident_infectable.arctic_illness,
        "$IRESOLVERUNITCOUNTUPGRADE" => &mut model.building.resolver_unit_count,
        "$IRESOLVERUNITDECREASEUPGRADE" => &mut model.building.resolver_unit_decrease,
        "$IATTACKRANGE" => &mut model.attacker.attack_range,
        "$IBASEDAMAGE" => &mut model.attacker.base_damage,
        "$IHEALING" => &mut model.attackable.self_heal,
        "$IACCURACY" => &mut model.attacker.accuracy,
        "$IHITPOINTS" => &mut model.attackable.max_hitpoints,
        "$IRESISTCANNON" => &mut model.attackable.resist_cannon,
        "$IRESISTBERTA" => &mut model.attackable.resist_big_bertha,
        "$IRESISTTORPEDO" => &mut model.attackable.resist_torpedo,
        "$IRESISTSHIPS" => &mut model.attackable.resist_ships,
        "$IDAMAGEBUILDING" => &mut model.attacker.damage_building,
        "$IDAMAGESAILSHIP" => &mut model.attacker.damage_sail_ship,
        "$IDAMAGESTEAMSHIP" => &mut model.attacker.damage_steam_ship,
        "$ISHIPMAINTENANCE" => &mut model.vehicle.maintainance,
        "$ITRADEPRICES" => &mut model.trade_ship.active_trade_price_in_percent,
        "$ILOADINGSPEED" => &mut model.trade_ship.loading_speed,
        "$IIGNOREDAMAGE" => &mut model.vehicle.ignore_damage_factor,
        "$IFORWARDSPEED" => &mut model.vehicle.forward_speed,
        "$IIGNOREWEIGHT" => &mut model.vehicle.ignore_weight_factor,
        "$IPRICE" => &mut model.item.trade_price,
        "$IMAXSTACK" => &mut model.item.max_stack_size,
        "$IACTIONACTIONDURATION" => &mut model.item_action.action_duration,
        "$IACTIONACTIONCOOLDOWN" => &mut model.item_action.action_cooldown,
        "$IACTIONCHARGES" => &mut model.item_action.charges,
        "$IACTIONACTIONDISTANCE" => &mut model.item_action.action_distance,
        "$IRARITYWEIGHTUPGRADE_UNCOMMON" => &mut model.diving_bell.rarity_uncommon,
        "$IRARITYWEIGHTUPGRADE_RARE" => &mut model.diving_bell.rarity_rare,
        "$IRARITYWEIGHTUPGRADE_EPIC" => &mut model.diving_bell.rarity_epic,
        "$IRARITYWEIGHTUPGRADE_LEGENDARY" => &mut model.diving_bell.rarity_legendary,
        "$IALLOCATIONWEIGHTUPGRADE_GUILDHOUSE" => &mut model.diving_bell.allocation_guild_house,
        "$IALLOCATIONWEIGHTUPGRADE_TOWNHALL" => &mut model.diving_bell.allocation_town_hall,
        "$IALLOCATIONWEIGHTUPGRADE_HARBOROFFICE" => &mut model.diving_bell.allocation_harbor_office,
        "$IALLOCATIONWEIGHTUPGRADE_SHIP" => &mut model.diving_bell.allocation_ship,
        "$IALLOCATIONWEIGHTUPGRADE_SAILSHIP" => &mut model.diving_bell.allocation_sail_ship,
        "$IALLOCATIONWEIGHTUPGRADE_STEAMSHIP" => &mut model.diving_bell.allocation_steam_ship,
        "$IALLOCATIONWEIGHTUPGRADE_WARSHIP" => &mut model.diving_bell.allocation_warship,
        "$IALLOCATIONWEIGHTUPGRADE_TRADESHIP" => &mut model.diving_bell.allocation_tradeship,
        "$IALLOCATIONWEIGHTUPGRADE_MUSEUM" => &mut model.diving_bell.allocation_museum,
        "$IALLOCATIONWEIGHTUPGRADE_ZOO" => &mut model.diving_bell.allocation_zoo,
        "$ISCRAPAMOUNTLEVELUPGRADE" => &mut model.diving_bell.scrap_amount_level,
        _ => return None,
    })
}

impl ItemApp {
    /// Icon drawing with this editor's data.
    fn icons(&self) -> crate::object_icon::IconContext<'_> {
        crate::object_icon::IconContext {
            loaded: self.loaded.as_ref(),
            resources: &self.resources,
            texts: &self.texts,
            lang: self.lang,
        }
    }

    pub fn new(opts: LaunchOptions) -> Result<Self, String> {
        let resources = Resources::discover(
            opts.assets.as_deref(),
            opts.res.as_deref(),
            opts.editor_files.as_deref(),
            opts.texts.as_deref(),
            opts.modtool_dir.as_deref(),
        );
        let lang = opts.lang;
        let allocator = crate::app::guid_allocator_from_options(&opts)?;
        let texts = resources.load_texts(lang).unwrap_or_default();
        let mut window = ITEM_WINDOW;
        window.title = APP_TITLE;
        let form = NativeForm::create(
            &window,
            ITEM_CONTROLS,
            ITEM_MENUS,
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
            editor: None,
            current_icon: None,
            item_preview: None,
            record_index: None,
            node: None,
            display_name: String::new(),
            description: String::new(),
            description_source_text: String::new(),
            description_guid: String::new(),
            trigger: TriggerState::default(),
            item_link_range: true,
            resident_flags: [false; 12],
            craft_amount: String::new(),
            base_residents: String::new(),
            need_amount: String::new(),
            add_product_ratio: String::new(),
            add_cycle_ratio: String::new(),
            random_ratio: false,
            prompt: None,
            prompt_action: None,
            help_panel: None,
            picker_seam: PickerSeam::default(),
            quick_root_override: None,
            history: modtool_features::history::History::new(),
            export_root_override: None,
            last_create_request: None,
            allocator,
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

    /// `TEXTFORID` with the `"0"` → `""` quirk of the AutoIt helper.
    fn text_for(&self, guid: &str) -> String {
        let guid = guid.trim();
        if guid.is_empty() {
            return String::new();
        }
        if guid == "0" && !self.texts.contains("0") {
            return String::new();
        }
        self.texts.text_for_id(guid)
    }

    /// `ITEM_EDITOR` setup (72720–72752): combo items, defaults, trigger radio.
    fn initialise_controls(&mut self) {
        let form = &self.form;
        let lang = self.lang;
        let rarities: Vec<String> = RARITY_VALUES
            .iter()
            .map(|rarity| translate(lang, rarity))
            .collect();
        form.combo_set_items("$CBRARITY", &rarities, Some(4));
        let actions: Vec<String> = ACTION_COMBO.iter().map(|s| (*s).to_owned()).collect();
        form.combo_set_items("$IACTIONITEMACTION", &actions, Some(0));
        let targets: Vec<String> = TARGET_COMBO.iter().map(|s| (*s).to_owned()).collect();
        form.combo_set_items("$IACTIONTARGET", &targets, Some(0));
        let scopes: Vec<String> = SCOPE_COMBO.iter().map(|s| (*s).to_owned()).collect();
        form.combo_set_items("$IACTIONSCOPE", &scopes, Some(0));
        let allocations: Vec<String> = ALLOCATIONS
            .iter()
            .map(|allocation| translate(lang, allocation))
            .collect();
        form.combo_set_items("$CBALLOCATION", &allocations, Some(0));
        let item_types: Vec<String> = ITEM_TYPES.iter().map(|s| (*s).to_owned()).collect();
        form.combo_set_items("$CBITEMTYPE", &item_types, Some(1));
        form.set_text("$LBAPPTITLE", "");
        form.set_text("$IPRICE", "100000");
        self.apply_trigger_mode(TriggerMode::Always);
        self.form
            .set_image("$BTTRIGGERBIND", &self.resources, "bt_trigger_bind_d.bmp");
        let tip = translate(
            lang,
            "Manual settings are NOT recommended!\\nUse [Choose boosters] instead.",
        )
        .replace("\\n", "\n");
        self.form.update_tip("$BTADDRESBONUS", &tip);
        self.form.update_tip("$BTDELETERESBONUS", &tip);
        self.form.update_tip("$BTCLEARRESBONUS", &tip);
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
        self.close_item_preview();
        if let Some(panel) = self.help_panel.take() {
            panel.close();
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
            .unwrap_or_else(|| DEFAULT_ITEM_GUID.to_owned())
    }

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
                .position(|asset| asset.guid == DEFAULT_ITEM_GUID);
        }
        if record_index.is_none() {
            record_index = loaded.catalog.assets.iter().position(|asset| {
                ITEM_TEMPLATES.contains(&asset.template.as_str())
                    || ITEM_TEMPLATES.contains(&asset.effective_template.as_str())
            });
        }
        match record_index {
            Some(index) => {
                self.load_record(index);
                if self.editor.is_some() {
                    self.load_quick_state();
                }
            }
            None => {
                message_box(
                    self.form.hwnd,
                    &format!("No item asset found in the catalog for GUID {requested}."),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// Template of a catalog GUID (`MODGETTEMPLATE`): declared, else effective.
    fn template_of(&self, guid: &str) -> Option<String> {
        let loaded = self.loaded.as_ref()?;
        let asset = loaded
            .catalog
            .assets
            .iter()
            .find(|asset| asset.guid == guid)?;
        if asset.template.is_empty() {
            Some(asset.effective_template.clone())
        } else {
            Some(asset.template.clone())
        }
    }

    /// `GETUSAGELISTS(..., "_lAllSources", "ItemLink")`: origin lists
    /// (`RewardPool` assets) that already reference this item.
    fn discover_origins(&self, item_guid: &str) -> Vec<OriginRow> {
        let Some(loaded) = self.loaded.as_ref() else {
            return Vec::new();
        };
        let Some(editor_files) = self.resources.editor_files.as_deref() else {
            return Vec::new();
        };
        let document = &loaded.document;
        let mut rows = Vec::new();
        for (list_guid, file_name) in read_xml_list(editor_files, "_lAllSources") {
            let Some(node) = loaded.index.first_node_for_guid(&list_guid) else {
                continue;
            };
            let Some(items_pool) = document.find_path(node, &["Values", "RewardPool", "ItemsPool"])
            else {
                continue;
            };
            for item in document.children_named(items_pool, "Item") {
                let link = document
                    .child_text(item, "ItemLink")
                    .map(|text| text.trim().to_owned())
                    .unwrap_or_default();
                if link != item_guid {
                    continue;
                }
                let weight = document
                    .child_text(item, "Weight")
                    .map(|text| text.trim().to_owned())
                    .filter(|text| !text.is_empty());
                let label = if self.texts.contains(&list_guid) {
                    self.text_for(&list_guid)
                } else {
                    file_name.clone()
                };
                rows.push(OriginRow {
                    name: Some(label),
                    list_type: list_guid.clone(),
                    weight,
                });
                break;
            }
        }
        rows
    }

    /// `GETUSAGELISTS(..., "_lNate", "Item", "CraftableItems")`: NATE crafter
    /// flags (77 = Cape Trelawney, 117422 = Arctic).
    fn discover_nate_flags(&self, item_guid: &str) -> (bool, bool) {
        let Some(loaded) = self.loaded.as_ref() else {
            return (false, false);
        };
        let Some(editor_files) = self.resources.editor_files.as_deref() else {
            return (false, false);
        };
        let document = &loaded.document;
        let mut trelawney = false;
        let mut arctic = false;
        for (list_guid, _) in read_xml_list(editor_files, "_lNate") {
            let Some(node) = loaded.index.first_node_for_guid(&list_guid) else {
                continue;
            };
            let contains = document
                .descendants_named(node, "CraftableItems")
                .any(|section| {
                    document.children_named(section, "Item").any(|entry| {
                        document
                            .child_text(entry, "Item")
                            .is_some_and(|text| text.trim() == item_guid)
                    })
                });
            if contains {
                if list_guid == "77" {
                    trelawney = true;
                } else if list_guid == "117422" {
                    arctic = true;
                }
            }
        }
        (trelawney, arctic)
    }

    fn load_record(&mut self, record_index: usize) {
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let Some(record) = loaded.catalog.assets.get(record_index) else {
            return;
        };
        let guid = record.guid.clone();
        let node = loaded
            .index
            .node_for_record(record_index, record)
            .or_else(|| loaded.index.first_node_for_guid(&guid));
        let mut editor = match ItemEditor::load(&loaded.document, &guid) {
            Ok(editor) => editor,
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not load item asset {guid}: {error}"),
                    APP_TITLE,
                    0x30,
                );
                return;
            }
        };
        // LOADITEMXML_INTERNAL 49732–49745: read the referenced RewardPool.
        if let Some(pool_guid) = editor
            .model
            .passive_trade
            .as_ref()
            .and_then(|passive| passive.gen_pool.clone())
        {
            let items = loaded
                .index
                .first_node_for_guid(&pool_guid)
                .map(|pool_node| read_reward_pool_items(&loaded.document, pool_node))
                .unwrap_or_default();
            editor.attach_passive_pool_items(items);
        }
        // GETUSAGELISTS: origin lists + NATE flags are part of the loaded state.
        let origins: Vec<OriginRow> = self
            .discover_origins(&guid)
            .into_iter()
            .map(|mut row| {
                row.weight = self.origin_weight(&row.list_type, row.weight.as_deref());
                row
            })
            .collect();
        let (nate_trelawney, nate_arctic) = self.discover_nate_flags(&guid);
        editor.model.origins = origins.clone();
        editor.baseline.origins = origins;
        editor.model.nate_trelawney = nate_trelawney;
        editor.baseline.nate_trelawney = nate_trelawney;
        editor.model.nate_arctic = nate_arctic;
        editor.baseline.nate_arctic = nate_arctic;
        editor.model.craftable_flag = None;
        editor.baseline.craftable_flag = None;

        // Standard object fields (LOADITEMXML_INTERNAL 49452–49466).
        let display_name = self.text_for(&guid);
        let (description_guid, description) = match editor
            .model
            .standard
            .info_description
            .clone()
            .filter(|value| !value.trim().is_empty())
        {
            Some(existing) => {
                let text = self.text_for(&existing);
                (existing, text)
            }
            None => {
                // GETFREEGUID + ADDTEXT($VAL, "") + TEXTFORID($VAL).
                let allocated =
                    next_free_guid(Some(loaded), self.allocator.as_ref(), &[guid.as_str()]);
                let text = self.text_for(&allocated);
                (allocated, text)
            }
        };
        // Trigger cache (FINDTRIGGERS).
        let trigger =
            load_trigger_state(self.resources.editor_files.as_deref(), &guid, &self.texts);
        self.close_item_preview();
        self.current_icon = None;
        let _ = self.history.add(&guid);
        self.editor = Some(editor);
        self.record_index = Some(record_index);
        self.node = node;
        self.display_name = display_name;
        self.description = description.clone();
        self.description_source_text = description;
        self.description_guid = description_guid;
        self.trigger = trigger;
        // ZEROITEM() clears the GUI-only fields before LOADITEMXML_INTERNAL.
        self.item_link_range = true;
        self.resident_flags = [false; 12];
        self.craft_amount.clear();
        self.base_residents.clear();
        self.need_amount.clear();
        self.add_product_ratio.clear();
        self.add_cycle_ratio.clear();
        self.random_ratio = false;
        self.sync_form_from_model();
        self.bound_once = true;
        self.form.set_text("$LBAPPTITLE", "");
    }

    // -----------------------------------------------------------------
    // Model -> form
    // -----------------------------------------------------------------

    fn origin_weight(&self, list_guid: &str, raw: Option<&str>) -> Option<String> {
        if let Some(weight) = raw.map(str::trim).filter(|value| !value.is_empty()) {
            return Some(weight.to_owned());
        }
        if self.template_of(list_guid).as_deref() == Some("RewardItemPool") {
            Some("50".to_owned())
        } else {
            None
        }
    }

    fn update_icon(&self) {
        let rarity = self
            .editor
            .as_ref()
            .and_then(|editor| editor.model.item.rarity.clone())
            .unwrap_or_else(|| "Common".to_owned());
        let mut file = format!("back_{}.bmp", rarity.trim().to_lowercase());
        if self.resources.res_file(&file).is_none() {
            file = "back_factory.bmp".to_owned();
        }
        let icon = self
            .current_icon
            .clone()
            .or_else(|| {
                self.editor
                    .as_ref()
                    .and_then(|editor| editor.model.standard.icon_filename.clone())
            })
            .unwrap_or_default();
        self.icons().update_icon(&self.form, &icon, &file);
    }

    /// `HANDLENATECONTROL` (72697–72711).
    fn handle_nate_control(&self) {
        let enabled = self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.nate_controls_enabled());
        for var in [
            "$ICRAFTAMOUNT",
            "$LCRAFTITEMS",
            "$BTCRAFTING",
            "$BTCRAFTCLEAR",
            "$BTCRAFTREMOVE",
        ] {
            self.form.set_enabled_var(var, enabled);
        }
    }

    /// `HANDLETRIGGERRADIO` (57322–57390).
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
            TriggerMode::Objects => {
                for var in labels {
                    self.form.set_enabled_var(var, true);
                }
                for var in obj_buttons.iter().chain(obj_inputs.iter()) {
                    self.form.set_enabled_var(var, true);
                    self.form.set_visible_var(var, true);
                }
                for var in pop_controls {
                    self.form.set_visible_var(var, false);
                }
            }
            TriggerMode::Population => {
                for var in labels {
                    self.form.set_enabled_var(var, true);
                }
                for var in obj_buttons.iter().chain(obj_inputs.iter()) {
                    self.form.set_visible_var(var, false);
                }
                for var in pop_controls {
                    self.form.set_enabled_var(var, true);
                    self.form.set_visible_var(var, true);
                }
            }
            TriggerMode::Unlock => {
                for var in labels {
                    self.form.set_enabled_var(var, true);
                }
                for var in obj_buttons {
                    self.form.set_enabled_var(var, true);
                    self.form.set_visible_var(var, true);
                }
                for var in obj_inputs {
                    self.form.set_enabled_var(var, true);
                    self.form.set_visible_var(var, false);
                }
                for var in pop_controls {
                    self.form.set_visible_var(var, false);
                }
            }
        }
    }

    fn sync_trigger_values(&self) {
        let pairs: [(&str, &str, &str, &TriggerTarget); 4] = [
            (
                "$BTTRIGGERUNHIDEPOPULATION",
                "$ITRIGGERUNHIDEPOPULATION",
                "$ITRIGGERUNHIDEPOPULATIONGUID",
                &self.trigger.unhide_population,
            ),
            (
                "$BTTRIGGERUNLOCKPOPULATION",
                "$ITRIGGERUNLOCKPOPULATION",
                "$ITRIGGERUNLOCKPOPULATIONGUID",
                &self.trigger.unlock_population,
            ),
            (
                "$BTTRIGGERUNHIDEOBJECT",
                "$ITRIGGERUNHIDEOBJECT",
                "$ITRIGGERUNHIDEOBJECTGUID",
                &self.trigger.unhide_object,
            ),
            (
                "$BTTRIGGERUNLOCKOBJECT",
                "$ITRIGGERUNLOCKOBJECT",
                "$ITRIGGERUNLOCKOBJECTGUID",
                &self.trigger.unlock_object,
            ),
        ];
        for (button, amount, guid, target) in pairs {
            self.form.set_text(button, &target.label);
            self.form.set_text(amount, &target.amount);
            self.form.set_text(guid, &target.guid);
        }
    }

    /// Rebuild all 8 ListViews from the model.
    fn refresh_lists(&self) {
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        let model = &editor.model;
        let form = &self.form;
        let text_for = |guid: &str| self.text_for(guid);

        // $LREPLACE: Replace | with | GUID 1 | GUID 2
        form.listview_clear("$LREPLACE");
        for entry in &model.factory.replace_inputs {
            let old = entry.old_input.clone().unwrap_or_default();
            let new = entry.new_input.clone().unwrap_or_default();
            form.listview_add_row("$LREPLACE", &[text_for(&old), text_for(&new), old, new]);
        }

        // $LGUILDHOUSEACTIONS: Produkt | Ratio | ID (regular additional outputs)
        form.listview_clear("$LGUILDHOUSEACTIONS");
        for entry in model
            .factory
            .additional_outputs
            .iter()
            .filter(|entry| !entry.is_boost())
        {
            let product = entry.product.clone().unwrap_or_default();
            let amount = entry.amount.clone().unwrap_or_default();
            let cycle = entry.additional_output_cycle.clone().unwrap_or_default();
            form.listview_add_row(
                "$LGUILDHOUSEACTIONS",
                &[text_for(&product), format!("{amount}/{cycle}"), product],
            );
        }

        // $LTARGETLIST: List | ID (ItemEffect/EffectTargets)
        form.listview_clear("$LTARGETLIST");
        for target in &model.item_effect.targets {
            form.listview_add_row("$LTARGETLIST", &[text_for(target), target.clone()]);
        }

        // $LORIGINSLIST: List | ID | Weight
        form.listview_clear("$LORIGINSLIST");
        for row in &model.origins {
            let name = row.name.clone().unwrap_or_else(|| text_for(&row.list_type));
            form.listview_add_row(
                "$LORIGINSLIST",
                &[
                    name,
                    row.list_type.clone(),
                    row.weight.clone().unwrap_or_default(),
                ],
            );
        }

        // $LNEEDBONUS: Product | Bonus | GUID
        form.listview_clear("$LNEEDBONUS");
        for entry in &model.residence.good_consumptions {
            let need = entry.provided_need.clone().unwrap_or_default();
            let amount = entry.amount_in_percent.clone().unwrap_or_default();
            form.listview_add_row(
                "$LNEEDBONUS",
                &[text_for(&need), format!("{amount} %"), need],
            );
        }

        // $LCRAFTITEMS: Objekt | Menge | ID
        form.listview_clear("$LCRAFTITEMS");
        for entry in &model.crafting_costs {
            let product = entry.product.clone().unwrap_or_default();
            form.listview_add_row(
                "$LCRAFTITEMS",
                &[
                    text_for(&product),
                    entry.amount.clone().unwrap_or_default(),
                    product,
                ],
            );
        }

        // $LPASSIVELIST: Produkt | ID
        form.listview_clear("$LPASSIVELIST");
        if let Some(passive) = &model.passive_trade {
            for item in &passive.pool_items {
                let link = item.item_link.clone().unwrap_or_default();
                form.listview_add_row("$LPASSIVELIST", &[text_for(&link), link]);
            }
        }

        // $LRESIDENTBONUS: Produkt | . | .
        form.listview_clear("$LRESIDENTBONUS");
        for entry in &model.population.input_benefits {
            let product = entry.product.clone().unwrap_or_default();
            form.listview_add_row(
                "$LRESIDENTBONUS",
                &[text_for(&product), " ".to_owned(), product],
            );
        }
    }

    fn sync_form_from_model(&mut self) {
        let Some(probe) = self.editor.clone() else {
            return;
        };
        let model = &probe.model;
        let form = &self.form;

        // ---- Standard object ----------------------------------------
        form.set_text("$IGUID", &model.guid);
        if is_mod_guid(&model.guid) {
            form.set_bk_color_var("$IGUID", Some(COL_YELLOW));
        } else {
            form.set_bk_color_var("$IGUID", Some(COL_BACKCOLOR));
        }
        form.set_text("$IGUID_D", &self.description_guid);
        form.set_text("$INAME", &self.display_name);
        form.set_text("$IDESC", &self.description);
        form.set_text("$BTTEMPLATE", &model.template);
        form.update_tip("$BTTEMPLATE", &format!("Template: {}", model.template));

        // ---- Combos ---------------------------------------------------
        let allocation_items: Vec<String> = ALLOCATIONS
            .iter()
            .map(|allocation| translate(self.lang, allocation))
            .collect();
        let allocation_index = match model.item.allocation.as_deref() {
            Some(value) => ALLOCATIONS
                .iter()
                .position(|allocation| allocation.eq_ignore_ascii_case(value.trim()))
                .unwrap_or(0),
            None => 0,
        };
        form.combo_set_items("$CBALLOCATION", &allocation_items, Some(allocation_index));
        let rarity_items: Vec<String> = RARITY_VALUES
            .iter()
            .map(|rarity| translate(self.lang, rarity))
            .collect();
        let rarity_index = match model.item.rarity.as_deref() {
            Some(value) => RARITY_VALUES
                .iter()
                .position(|rarity| rarity.eq_ignore_ascii_case(value.trim()))
                .unwrap_or(0),
            None => 0,
        };
        form.combo_set_items("$CBRARITY", &rarity_items, Some(rarity_index));
        let item_type_items: Vec<String> = ITEM_TYPES.iter().map(|s| (*s).to_owned()).collect();
        let item_type_index = match model.item.item_type.as_deref() {
            Some(value) => ITEM_TYPES
                .iter()
                .position(|item_type| item_type.eq_ignore_ascii_case(value.trim()))
                .unwrap_or(1),
            None => 1,
        };
        form.combo_set_items("$CBITEMTYPE", &item_type_items, Some(item_type_index));

        // ---- Simple inputs -------------------------------------------
        let mut probe_mut = probe.clone();
        for var in OPTION_INPUT_VARS {
            if let Some(field) = option_field(&mut probe_mut.model, var) {
                form.set_text(var, field.as_deref().unwrap_or(""));
            }
        }

        // ---- Checkboxes ----------------------------------------------
        form.set_checked("$CINDUSTRIALIZABLEUPGRADE", model.provide_industrialization);
        form.set_checked("$CSOCKETCOUNTUPGRADE", model.socket_count_upgrade);
        form.set_checked("$CRANDOMRATIO", self.random_ratio);
        form.set_checked("$CNATETRELAWNEY", model.nate_trelawney);
        form.set_checked("$CNATEARCTIC", model.nate_arctic);
        form.set_checked("$CBLOCKBUYSHARE", model.kontor.block_buy_share);
        form.set_checked("$CIGNOREMORALE", model.kontor.happiness_ignores_morale);
        form.set_checked(
            "$CBLOCKHOSTILETAKEOVER",
            model.kontor.block_hostile_takeover,
        );
        for (index, var) in RESIDENT_CHECKBOXES.iter().enumerate() {
            form.set_checked(var, self.resident_flags[index]);
        }
        form.set_checked("$CFLAMETHROWER", model.attacker.flamethrower);
        form.set_checked("$CACTIVEHEALING", model.attackable.active_healing);
        form.set_checked(
            "$IACTIONISDESTROYEDAFTERCOOLDOWN",
            model.item_action.is_destroyed_after_cooldown,
        );
        form.set_checked(
            "$IACTIONCANENDITEMACTION",
            model.item_action.can_end_item_action,
        );
        form.set_checked(
            "$IACTIONSTOPMOVEMENTONINTERACTION",
            model.item_action.stop_movement_on_interaction,
        );

        // ---- Item Action page ----------------------------------------
        let action_enabled = model.template == "ItemSpecialAction";
        for var in ACTION_TAB_CONTROLS {
            form.set_enabled_var(var, action_enabled);
        }
        let action = &model.item_action;
        let actions: Vec<String> = ACTION_COMBO.iter().map(|s| (*s).to_owned()).collect();
        form.combo_set_items(
            "$IACTIONITEMACTION",
            &actions,
            Some(combo_index(&ACTION_COMBO, &action.item_action)),
        );
        let targets: Vec<String> = TARGET_COMBO.iter().map(|s| (*s).to_owned()).collect();
        form.combo_set_items(
            "$IACTIONTARGET",
            &targets,
            Some(combo_index(&TARGET_COMBO, &action.action_target)),
        );
        let scopes: Vec<String> = SCOPE_COMBO.iter().map(|s| (*s).to_owned()).collect();
        form.combo_set_items(
            "$IACTIONSCOPE",
            &scopes,
            Some(combo_index(&SCOPE_COMBO, &action.action_scope)),
        );
        let active_buff = action.active_buff.clone().unwrap_or_default();
        form.set_text("$IACTIONBUFF", &active_buff);
        form.set_text("$BTACTIONBUFF", &self.text_for(&active_buff));
        form.update_tip("$BTACTIONBUFF", &active_buff);
        form.set_text(
            "$LBACTIONTARGET",
            &action_target_label(action.action_target.as_deref(), false),
        );

        // ---- Expedition panel ----------------------------------------
        for index in 0..6 {
            let (attribute, amount) = match model.expedition.attributes.get(index) {
                Some(entry) => (
                    entry.attribute.clone().unwrap_or_default(),
                    entry.amount.clone().unwrap_or_default(),
                ),
                None => (String::new(), String::new()),
            };
            let label = expedition_label(
                self.resources.editor_files.as_deref(),
                &attribute,
                &self.texts,
            );
            form.set_text(&format!("$BTEXP{}", index + 1), &label);
            form.set_text(&format!("$IEXP{}", index + 1), &amount);
            form.set_text(&format!("$IEXPGUID{}", index + 1), &attribute);
        }

        // ---- Icon -----------------------------------------------------
        self.update_icon();

        // ---- FactoryUpgrade/InputAmountUpgrade (single edited row) ----
        let last_input = model.factory.input_amounts.last();
        let input_product = last_input
            .and_then(|entry| entry.product.clone())
            .unwrap_or_default();
        let input_amount = last_input
            .and_then(|entry| entry.amount.clone())
            .unwrap_or_default();
        form.set_text("$LREMOVE", &self.text_for(&input_product));
        form.set_text("$LREMOVEGUID", &input_product);
        form.set_text("$IREMOVEAMOUNT", &input_amount);
        form.set_image(
            "$BTREMOVEMODE",
            &self.resources,
            if autoit_int(&input_amount) > 0 {
                "bt_add.bmp"
            } else {
                "bt_remove.bmp"
            },
        );

        // ---- Boost output (FactoryUpgrade/AdditionalOutput boost) -----
        let boost = model.factory.boost_output();
        form.set_text(
            "$IBOOSTOUTPUTAMOUNT",
            boost
                .and_then(|entry| entry.amount.clone())
                .as_deref()
                .unwrap_or(""),
        );
        form.set_text(
            "$IBOOSTOUTPUTRATIO",
            boost
                .and_then(|entry| entry.additional_output_cycle.clone())
                .as_deref()
                .unwrap_or(""),
        );

        // ---- Linked GUID buttons -------------------------------------
        form.set_text(
            "$BTREPLACEWORKFORCE",
            &self.text_for(model.building.replacing_workforce.as_deref().unwrap_or("")),
        );
        form.set_text(
            "$BTADDFERTILITY",
            &self.text_for(model.factory.added_fertility.as_deref().unwrap_or("")),
        );

        // ---- ResidenceUpgrade/NeedProvideNeedUpgrade (last pair) ------
        let pair = model.residence.need_provides.last();
        let provided = pair
            .and_then(|entry| entry.provided_need.clone())
            .unwrap_or_default();
        let substitute = pair
            .and_then(|entry| entry.substitute_need.clone())
            .unwrap_or_default();
        form.set_text("$IPROVIDEBUILDINGGUID", &provided);
        form.set_text("$IPROVIDEPRODUCTGUID", &substitute);
        form.set_text("$BTPROVIDEBUILDING", &self.text_for(&provided));
        form.set_text("$BTPROVIDEPRODUCT", &self.text_for(&substitute));

        // ---- PopulationUpgrade/InputBenefitModifier scalars -----------
        let benefit = model.population.input_benefits.last();
        form.set_text(
            "$ISUPPLYAMOUNT",
            benefit
                .and_then(|entry| entry.additional_supply.clone())
                .as_deref()
                .unwrap_or(""),
        );
        form.set_text(
            "$IHAPPINESS",
            benefit
                .and_then(|entry| entry.additional_happiness.clone())
                .as_deref()
                .unwrap_or(""),
        );
        form.set_text(
            "$ITAX",
            benefit
                .and_then(|entry| entry.additional_money.clone())
                .as_deref()
                .unwrap_or(""),
        );
        form.set_text(
            "$IRESEARCH",
            benefit
                .and_then(|entry| entry.additional_research.clone())
                .as_deref()
                .unwrap_or(""),
        );
        form.set_text("$IBASE", &self.base_residents);

        // ---- GUI-only helper inputs ----------------------------------
        form.set_text("$ICRAFTAMOUNT", &self.craft_amount);
        form.set_text("$IADDPRODUCT", &self.add_product_ratio);
        form.set_text("$ICYCLE", &self.add_cycle_ratio);
        form.set_text("$INEEDAMOUNT", &self.need_amount);

        // ---- Passive trade probability -------------------------------
        form.set_text(
            "$IPASSIVETRADE",
            model
                .passive_trade
                .as_ref()
                .and_then(|passive| passive.probability.clone())
                .as_deref()
                .unwrap_or(""),
        );

        // ---- ShipyardUpgrade/AddAssemblyOptions ----------------------
        for index in 0..4 {
            let guid = model
                .shipyard_assembly_options
                .get(index)
                .cloned()
                .unwrap_or_default();
            form.set_text(&format!("$IALLOWGUID{}", index + 1), &guid);
            form.set_text(&format!("$BTALLOW{}", index + 1), &self.text_for(&guid));
        }

        // ---- Link picture, trigger panel, NATE controls --------------
        form.set_image(
            "$ILINK",
            &self.resources,
            if self.item_link_range {
                "bt_link_6x30.bmp"
            } else {
                "bt_link_6x30_d.bmp"
            },
        );
        self.refresh_lists();
        self.apply_trigger_mode(self.trigger.mode);
        self.sync_trigger_values();
        form.set_image(
            "$BTTRIGGERBIND",
            &self.resources,
            if self.trigger.bind {
                "bt_trigger_bind.bmp"
            } else {
                "bt_trigger_bind_d.bmp"
            },
        );
        self.handle_nate_control();
    }

    // -----------------------------------------------------------------
    // Form -> model (editing)
    // -----------------------------------------------------------------

    fn commit_value(&mut self, var: &str, value: &str) {
        match var {
            "$INAME" => {
                self.display_name = value.to_owned();
                let loaded_display = match self.editor.as_ref() {
                    Some(editor) if !editor.baseline.guid.is_empty() => {
                        Some(self.text_for(&editor.baseline.guid))
                    }
                    _ => None,
                };
                if let Some(editor) = self.editor.as_mut() {
                    editor.model.standard.name = match loaded_display {
                        Some(display) if value == display => editor.baseline.standard.name.clone(),
                        _ => Some(value.to_owned()),
                    };
                }
            }
            "$IDESC" => {
                self.description = value.to_owned();
            }
            "$IGUID_D" => {
                let guid = value.trim().to_owned();
                if guid != self.description_guid {
                    self.description_guid = guid.clone();
                    self.description_source_text = self.text_for(&guid);
                    let stored = if guid.is_empty() { None } else { Some(guid) };
                    if let Some(editor) = self.editor.as_mut() {
                        editor.model.standard.info_description = stored;
                    }
                }
            }
            "$IGUID" => {
                let guid = value.trim().to_owned();
                if let Some(editor) = self.editor.as_mut() {
                    editor.model.guid = guid;
                }
                self.update_guid_color();
            }
            "$ISERVICEDISTANCE" => {
                let trimmed = value.trim();
                let previous = self
                    .editor
                    .as_ref()
                    .and_then(|editor| {
                        editor
                            .model
                            .building
                            .public_service_full_satisfaction_distance
                            .clone()
                    })
                    .unwrap_or_default();
                let changed = previous != trimmed;
                if let Some(editor) = self.editor.as_mut() {
                    editor
                        .model
                        .building
                        .public_service_full_satisfaction_distance = opt(trimmed);
                }
                // `$G_EN_CHANGE = $ISERVICEDISTANCE` handler (72834–72843).
                if changed {
                    if trimmed.is_empty() {
                        self.form.set_enabled_var("$IPOWERDISTANCE", false);
                    } else {
                        self.form.set_enabled_var("$IPOWERDISTANCE", true);
                        if self.item_link_range {
                            self.form.set_text("$IPOWERDISTANCE", trimmed);
                            if let Some(editor) = self.editor.as_mut() {
                                editor.model.powerplant_industrialization_range = opt(trimmed);
                            }
                        }
                    }
                }
            }
            "$IREPLACEWORKFORCEGUID" => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.model.building.replacing_workforce = opt(value);
                }
                self.form
                    .set_text("$BTREPLACEWORKFORCE", &self.text_for(value.trim()));
            }
            "$IADDFERTILITYGUID" => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.model.factory.added_fertility = opt(value);
                }
                self.form
                    .set_text("$BTADDFERTILITY", &self.text_for(value.trim()));
            }
            "$IACTIONBUFF" => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.model.item_action.active_buff = opt(value);
                }
                self.close_item_preview();
            }
            "$ICRAFTAMOUNT" => self.craft_amount = value.to_owned(),
            "$IBASE" => self.base_residents = value.to_owned(),
            "$INEEDAMOUNT" => self.need_amount = value.to_owned(),
            "$IADDPRODUCT" => self.add_product_ratio = value.to_owned(),
            "$ICYCLE" => self.add_cycle_ratio = value.to_owned(),
            "$IREMOVEAMOUNT" => self.commit_input_amount_amount(value),
            "$LREMOVEGUID" => self.commit_input_amount_product(value),
            "$IBOOSTOUTPUTAMOUNT" | "$IBOOSTOUTPUTRATIO" => {
                let amount = self.form.text("$IBOOSTOUTPUTAMOUNT");
                let ratio = self.form.text("$IBOOSTOUTPUTRATIO");
                if let Some(editor) = self.editor.as_mut() {
                    editor
                        .model
                        .factory
                        .set_boost_output(opt(&amount), opt(&ratio));
                }
            }
            "$IPASSIVETRADE" => {
                let probability = opt(value);
                if let Some(editor) = self.editor.as_mut() {
                    match (&mut editor.model.passive_trade, probability) {
                        (Some(passive), probability) => passive.probability = probability,
                        (slot @ None, Some(probability)) => {
                            *slot = Some(PassiveTradeGen {
                                probability: Some(probability),
                                ..PassiveTradeGen::default()
                            });
                        }
                        (None, None) => {}
                    }
                }
            }
            "$IPROVIDEBUILDINGGUID" | "$IPROVIDEPRODUCTGUID" => {
                let provided = var == "$IPROVIDEBUILDINGGUID";
                let value_opt = opt(value);
                if let Some(editor) = self.editor.as_mut() {
                    let list = &mut editor.model.residence.need_provides;
                    if let Some(last) = list.last_mut() {
                        if provided {
                            last.provided_need = value_opt;
                        } else {
                            last.substitute_need = value_opt;
                        }
                    } else if value_opt.is_some() {
                        let mut entry = NeedProvideNeed::default();
                        if provided {
                            entry.provided_need = value_opt;
                        } else {
                            entry.substitute_need = value_opt;
                        }
                        list.push(entry);
                    }
                }
                let button = if provided {
                    "$BTPROVIDEBUILDING"
                } else {
                    "$BTPROVIDEPRODUCT"
                };
                self.form.set_text(button, &self.text_for(value.trim()));
            }
            "$ISUPPLYAMOUNT" | "$IHAPPINESS" | "$ITAX" | "$IRESEARCH" => {
                self.commit_input_benefit(var, value);
            }
            "$IALLOWGUID1" | "$IALLOWGUID2" | "$IALLOWGUID3" | "$IALLOWGUID4" => {
                self.sync_assembly_from_controls();
            }
            "$ITRIGGERUNHIDEPOPULATION"
            | "$ITRIGGERUNLOCKPOPULATION"
            | "$ITRIGGERUNHIDEOBJECT"
            | "$ITRIGGERUNLOCKOBJECT" => {
                let amount = value.trim().to_owned();
                match var {
                    "$ITRIGGERUNHIDEPOPULATION" => {
                        self.trigger.unhide_population.amount = amount;
                    }
                    "$ITRIGGERUNLOCKPOPULATION" => {
                        self.trigger.unlock_population.amount = amount;
                    }
                    "$ITRIGGERUNHIDEOBJECT" => {
                        self.trigger.unhide_object.amount = amount;
                    }
                    _ => {
                        self.trigger.unlock_object.amount = amount;
                    }
                }
            }
            "$ITRIGGERUNHIDEPOPULATIONGUID"
            | "$ITRIGGERUNLOCKPOPULATIONGUID"
            | "$ITRIGGERUNHIDEOBJECTGUID"
            | "$ITRIGGERUNLOCKOBJECTGUID" => {
                let guid = value.trim().to_owned();
                let label = self.text_for(&guid);
                match var {
                    "$ITRIGGERUNHIDEPOPULATIONGUID" => {
                        self.trigger.unhide_population.guid = guid;
                        self.trigger.unhide_population.label = label;
                    }
                    "$ITRIGGERUNLOCKPOPULATIONGUID" => {
                        self.trigger.unlock_population.guid = guid;
                        self.trigger.unlock_population.label = label;
                    }
                    "$ITRIGGERUNHIDEOBJECTGUID" => {
                        self.trigger.unhide_object.guid = guid;
                        self.trigger.unhide_object.label = label;
                    }
                    _ => {
                        self.trigger.unlock_object.guid = guid;
                        self.trigger.unlock_object.label = label;
                    }
                }
                self.sync_trigger_values();
            }
            other
                if exped_slot(other, "$IEXP").is_some()
                    || exped_slot(other, "$IEXPGUID").is_some() =>
            {
                let amount_edit = exped_slot(other, "$IEXPGUID").is_none();
                let slot = if amount_edit {
                    exped_slot(other, "$IEXP")
                } else {
                    exped_slot(other, "$IEXPGUID")
                }
                .unwrap_or(0);
                self.commit_expedition_slot(slot, amount_edit, value);
            }
            other => {
                let mut handled = false;
                if let Some(editor) = self.editor.as_mut() {
                    if let Some(field) = option_field(&mut editor.model, other) {
                        *field = opt(value);
                        handled = true;
                    }
                }
                let _ = handled;
            }
        }
    }

    fn update_guid_color(&self) {
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        if is_mod_guid(&editor.model.guid) {
            self.form.set_bk_color_var("$IGUID", Some(COL_YELLOW));
        } else {
            self.form.set_bk_color_var("$IGUID", Some(COL_BACKCOLOR));
        }
    }

    fn commit_expedition_slot(&mut self, slot: usize, amount_edit: bool, value: &str) {
        if let Some(editor) = self.editor.as_mut() {
            let attributes = &mut editor.model.expedition.attributes;
            let tail = if attributes.len() > 6 {
                attributes.split_off(6)
            } else {
                Vec::new()
            };
            attributes.resize(6, ExpeditionAttribute::default());
            let trimmed = value.trim();
            let stored = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            };
            if amount_edit {
                attributes[slot].amount = stored;
            } else {
                attributes[slot].attribute = stored;
            }
            if tail.is_empty() {
                while attributes
                    .last()
                    .is_some_and(|entry| entry.attribute.is_none() && entry.amount.is_none())
                {
                    attributes.pop();
                }
            } else {
                attributes.extend(tail);
            }
        }
        if !amount_edit {
            let label = expedition_label(
                self.resources.editor_files.as_deref(),
                value.trim(),
                &self.texts,
            );
            self.form.set_text(&format!("$BTEXP{}", slot + 1), &label);
        }
    }

    /// `FactoryUpgrade/InputAmountUpgrade`: the GUI edits the last entry.
    fn commit_input_amount_amount(&mut self, value: &str) {
        let product = self.form.text("$LREMOVEGUID");
        let amount = opt(value);
        if let Some(editor) = self.editor.as_mut() {
            let list = &mut editor.model.factory.input_amounts;
            if let Some(last) = list.last_mut() {
                last.amount = amount;
            } else if !product.trim().is_empty() {
                list.push(InputAmount {
                    product: opt(&product),
                    amount,
                });
            }
        }
    }

    fn commit_input_amount_product(&mut self, value: &str) {
        let product = opt(value);
        let amount = opt(&self.form.text("$IREMOVEAMOUNT"));
        if let Some(editor) = self.editor.as_mut() {
            let list = &mut editor.model.factory.input_amounts;
            if product.is_none() {
                list.clear();
            } else if let Some(last) = list.last_mut() {
                last.product = product;
            } else {
                list.push(InputAmount { product, amount });
            }
        }
    }

    /// `PopulationUpgrade/InputBenefitModifier` scalar: edit the row whose
    /// values are displayed (the last loaded row), preserving other rows.
    fn commit_input_benefit(&mut self, var: &str, value: &str) {
        let value_opt = opt(value);
        if let Some(editor) = self.editor.as_mut() {
            let list = &mut editor.model.population.input_benefits;
            let entry = match list.last_mut() {
                Some(entry) => entry,
                None => {
                    if value_opt.is_none() {
                        return;
                    }
                    list.push(Default::default());
                    list.last_mut().expect("just pushed")
                }
            };
            match var {
                "$ISUPPLYAMOUNT" => entry.additional_supply = value_opt,
                "$IHAPPINESS" => entry.additional_happiness = value_opt,
                "$ITAX" => entry.additional_money = value_opt,
                _ => entry.additional_research = value_opt,
            }
        }
    }

    fn sync_assembly_from_controls(&mut self) {
        let mut options = Vec::new();
        for index in 1..=4 {
            let text = self.form.text(&format!("$IALLOWGUID{index}"));
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                options.push(trimmed.to_owned());
            }
        }
        if let Some(editor) = self.editor.as_mut() {
            editor.model.shipyard_assembly_options = options;
        }
        for index in 1..=4 {
            let text = self.form.text(&format!("$IALLOWGUID{index}"));
            let label = self.text_for(text.trim());
            self.form.set_text(&format!("$BTALLOW{index}"), &label);
        }
    }

    fn commit_check(&mut self, var: &str, checked: bool) {
        if let Some(index) = resident_index(var) {
            self.resident_flags[index] = checked;
            return;
        }
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let model = &mut editor.model;
        match var {
            "$CINDUSTRIALIZABLEUPGRADE" => model.provide_industrialization = checked,
            "$CSOCKETCOUNTUPGRADE" => model.socket_count_upgrade = checked,
            "$CRANDOMRATIO" => self.random_ratio = checked,
            "$CNATETRELAWNEY" => {
                model.nate_trelawney = checked;
                self.handle_nate_control();
            }
            "$CNATEARCTIC" => {
                model.nate_arctic = checked;
                self.handle_nate_control();
            }
            "$CBLOCKBUYSHARE" => model.kontor.block_buy_share = checked,
            "$CIGNOREMORALE" => model.kontor.happiness_ignores_morale = checked,
            "$CBLOCKHOSTILETAKEOVER" => model.kontor.block_hostile_takeover = checked,
            "$CFLAMETHROWER" => model.attacker.flamethrower = checked,
            "$CACTIVEHEALING" => model.attackable.active_healing = checked,
            "$IACTIONISDESTROYEDAFTERCOOLDOWN" => {
                model.item_action.is_destroyed_after_cooldown = checked;
            }
            "$IACTIONCANENDITEMACTION" => model.item_action.can_end_item_action = checked,
            "$IACTIONSTOPMOVEMENTONINTERACTION" => {
                model.item_action.stop_movement_on_interaction = checked;
            }
            _ => {}
        }
    }

    fn handle_combo(&mut self, var: &str) {
        let Some(index) = self.form.combo_selected(var) else {
            return;
        };
        match var {
            "$CBALLOCATION" => {
                if let Some(editor) = self.editor.as_mut() {
                    if let Some(name) = ALLOCATIONS.get(index) {
                        editor.model.item.allocation = Some((*name).to_owned());
                    }
                }
            }
            "$CBRARITY" => {
                if let Some(editor) = self.editor.as_mut() {
                    if let Some(name) = RARITY_VALUES.get(index) {
                        editor.model.item.rarity = Some((*name).to_owned());
                    }
                }
                self.update_icon();
            }
            "$CBITEMTYPE" => {
                if let Some(editor) = self.editor.as_mut() {
                    if let Some(name) = ITEM_TYPES.get(index) {
                        editor.model.item.item_type = Some((*name).to_owned());
                    }
                }
            }
            "$IACTIONITEMACTION" => {
                let value = combo_value(&ACTION_COMBO, index);
                if let Some(editor) = self.editor.as_mut() {
                    editor.model.item_action.item_action = value;
                }
            }
            "$IACTIONSCOPE" => {
                let value = combo_value(&SCOPE_COMBO, index);
                if let Some(editor) = self.editor.as_mut() {
                    editor.model.item_action.action_scope = value;
                }
            }
            "$IACTIONTARGET" => {
                let value = combo_value(&TARGET_COMBO, index);
                if let Some(editor) = self.editor.as_mut() {
                    editor.model.item_action.action_target = value.clone();
                }
                let label = action_target_label(value.as_deref(), true);
                self.form.set_text("$LBACTIONTARGET", &label);
            }
            _ => {}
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
        self.dispatch_main(event);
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

    fn dispatch_main(&mut self, event: UiEvent) {
        // `PROPSPREVIEW` panel events: route its own window events and Esc
        // (the panel closes on Esc / WM_CLOSE; `ItemPreview::handle_event`).
        if let Some(preview) = self.item_preview.as_mut() {
            let hwnd = preview.hwnd() as isize;
            let escape = matches!(event, UiEvent::Key { vk: 0x1B, .. });
            let targets_preview = match &event {
                UiEvent::Close { window }
                | UiEvent::Destroyed { window }
                | UiEvent::Command { window, .. }
                | UiEvent::MenuCommand { window, .. }
                | UiEvent::Notify { window, .. }
                | UiEvent::ContextMenu { window, .. }
                | UiEvent::Wheel { window, .. }
                | UiEvent::Key { window, .. } => *window == hwnd,
            };
            if targets_preview || escape {
                let closed = preview.handle_event(event);
                if closed || preview.is_closed() {
                    self.item_preview = None;
                }
                return;
            }
        }
        if self.dispatch_help(event) {
            return;
        }
        match event {
            UiEvent::Close { window } if window == self.form.hwnd as isize => self.quit = true,
            UiEvent::Destroyed { window } if window == self.form.hwnd as isize => self.quit = true,
            UiEvent::Command { window, id, code } if window == self.form.hwnd as isize => {
                self.handle_command(id, code);
            }
            UiEvent::MenuCommand { window, id } if window == self.form.hwnd as isize => {
                self.handle_menu_command(id);
            }
            UiEvent::Notify { window, id, .. } if window == self.form.hwnd as isize => {
                match self.form.kind_by_control_id(id) {
                    Some(Kind::Tab) => {
                        self.form.sync_tab_from_control(id);
                    }
                    Some(Kind::Updown) => {
                        // Updown buddy value changed: commit the buddy input
                        // (only Input buddies are attached by native.rs; the
                        // three Checkbox updowns on the Item Action page have
                        // no buddy).
                        let index = id.saturating_sub(CONTROL_ID_BASE) as usize;
                        if let Some(spec) = self.form.specs.get(index) {
                            let buddy = spec.parent;
                            let buddy_is_input =
                                !buddy.is_empty()
                                    && self.form.specs.iter().any(|other| {
                                        other.var == buddy && other.kind == Kind::Input
                                    });
                            if buddy_is_input {
                                let value = self.form.text(buddy);
                                self.commit_value(buddy, &value);
                            }
                        }
                    }
                    _ => {}
                }
            }
            UiEvent::ContextMenu { window, target } if window == self.form.hwnd as isize => {
                self.handle_context_menu(target);
            }
            UiEvent::Key { vk, ctrl, .. } => self.handle_key(vk, ctrl),
            _ => {}
        }
    }

    /// `CHECKKEYBOARD` (52123–52187) + `CHECKDEFBUTTONS`.
    fn handle_key(&mut self, vk: u32, ctrl: bool) {
        if !crate::settings_ui::shortcut_allowed(&self.resources, vk, ctrl) {
            return;
        }
        match vk {
            0x70 /* F1 */ => self.request_editor(EditorKind::Product),
            0x71 /* F2 */ => self.request_editor(EditorKind::Farm),
            0x72 /* F3 */ => self.request_editor(EditorKind::Factory),
            0x73 /* F4 */ => {} // current editor
            0x74 /* F5 */ => self.request_editor(EditorKind::Vehicle),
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

    /// Tools menu `$M_DEFBUILDMENU`: native `CREATEBUILDMENUGUI` (F63,
    /// 78249–78546; 52250–52251).
    fn open_build_menu_pager(&mut self) {
        let options = crate::buildmenu_ui::BuildMenuPagerOptions {
            parent: Some(self.form.hwnd),
            current_guid: self.form.text("$IGUID").trim().to_owned(),
            ..Default::default()
        };
        let _ = crate::buildmenu_ui::create_build_menu_gui(
            &self.resources,
            self.lang,
            crate::buildmenu_ui::BuildMenuContext::from_resources(&self.resources, self.lang),
            options,
        );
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
    /// this editor's quick files and load the Item record.
    fn load_search_result_guid(&mut self, guid: &str) {
        let guid = guid.trim();
        if guid.is_empty() {
            return;
        }
        if let Some(kind) = crate::app::cross_editor_kind_for_guid(
            self.loaded.as_ref(),
            self.resources.editor_files.as_deref(),
            guid,
            EditorKind::Item,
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
        let _ = crate::app::clear_quick_kind(&workspace, crate::quicksave::QuickSaveKind::Item);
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
        let editor = self.editor.as_ref()?;
        let icon = editor
            .model
            .standard
            .icon_filename
            .as_deref()
            .unwrap_or("")
            .trim();
        if icon.is_empty() {
            return None;
        }
        let root = crate::icon_ui::resolve_modgraphics_dir(&self.resources)?;
        Some(
            root.join(icon.replace('/', "\\"))
                .to_string_lossy()
                .into_owned(),
        )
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
            self.update_icon();
        }
    }

    /// `$BTNEWLIST`: `CREATEEFFECTLISTGUI($LTARGETLIST)` (68123–68267,
    /// 73009–73011). The dialog saves a new `lst_<clean>` effect-list mod in
    /// the writable `<settings-app-root>/mod-tools/new_mods` sandbox and
    /// returns its GUID, which is appended to `$LTARGETLIST` (`$TABREFRESH = 1`).
    fn open_new_effect_list_dialog(&mut self) {
        let mods_root = crate::paths::new_mods_dir(&self.resources);
        let new_guid = {
            let mut options = crate::effectlist_ui::EffectListOptions::new(&self.texts);
            options.loaded = self.loaded.as_ref();
            options.editor_files = self.resources.editor_files.as_deref();
            options.mods_root = Some(mods_root.as_path());
            crate::effectlist_ui::effect_list_dialog(
                self.form.hwnd,
                self.lang,
                &self.resources,
                &options,
            )
        };
        if let Some(new_guid) = new_guid {
            if let Some(editor) = self.editor.as_mut() {
                editor.model.item_effect.targets.push(new_guid);
            }
            self.refresh_lists();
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
            .editor
            .as_ref()
            .map(|editor| editor.model.guid.clone())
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

    /// Close the `PROPSPREVIEW` panel if one is open (`_GUIDELETE($PROPSGUI)`,
    /// 72692–72694).
    fn close_item_preview(&mut self) {
        if let Some(mut preview) = self.item_preview.take() {
            preview.close();
        }
    }

    /// Absolute `$G_GUI_X + 1024, $G_GUI_Y + 180` (72931/72934) from the
    /// editor window origin.
    fn item_preview_position(&self) -> (i32, i32) {
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        let ok = unsafe { GetWindowRect(self.form.hwnd, &mut rect) };
        let (x, y) = if ok != 0 {
            (rect.left, rect.top)
        } else {
            (self.opts.x.unwrap_or(0), self.opts.y.unwrap_or(0))
        };
        (x + 1024, y + 180)
    }

    /// Materialise the `EditorFiles/_tAll/<id> [name].xml` wrapper (or
    /// `Temp/export/current/assets.xml` for id `0`) in the writable preview
    /// sandbox from the loaded catalog DOM. The recovered distribution ships
    /// no `_tAll` cache, so the wrapper is rebuilt on demand; the shipped tree
    /// is never written.
    fn materialise_item_preview_wrapper(&self, app_dir: &Path, id: &str) {
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        if id.trim() == "0" || id.trim().is_empty() {
            let Some(node) = self.node else {
                return;
            };
            let Ok(asset_xml) = modtool_anno::splitter::serialize_asset_xml(&loaded.document, node)
            else {
                return;
            };
            let guid = self
                .editor
                .as_ref()
                .map(|editor| editor.model.guid.clone())
                .unwrap_or_default();
            let path = app_dir
                .join("Temp")
                .join("export")
                .join("current")
                .join("assets.xml");
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let wrapper = format!(
                "<ModOps>\n<ModOp GUID=\"{guid}\" Type=\"replace\" Path=\"/\">\n{asset_xml}\n</ModOp>\n</ModOps>\n"
            );
            let _ = fs::write(path, wrapper);
            return;
        }
        let Some(node) = loaded.index.first_node_for_guid(id) else {
            return;
        };
        let t_all = app_dir.join("EditorFiles").join("_tAll");
        let prefix = format!("{id} ");
        let exists = fs::read_dir(&t_all)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .any(|item| item.file_name().to_string_lossy().starts_with(&prefix));
        if exists {
            return;
        }
        let Ok(asset_xml) = modtool_anno::splitter::serialize_asset_xml(&loaded.document, node)
        else {
            return;
        };
        let name = self.text_for(id);
        let safe_name = if name.trim().is_empty() {
            id.to_owned()
        } else {
            sanitize_file_name(name.trim())
        };
        let wrapper = format!(
            "<ModOps>\n<ModOp GUID=\"{id}\" Type=\"replace\" Path=\"/\">\n{asset_xml}\n</ModOp>\n</ModOps>\n"
        );
        let _ = fs::create_dir_all(&t_all);
        let _ = fs::write(t_all.join(format!("{id} [{safe_name}].xml")), wrapper);
    }

    /// `PROPSPREVIEW($ID, $ITEMGUI, $G_GUI_X + 1024, $G_GUI_Y + 180, 1)`
    /// (72690–72696, 72931/72934): show the native F10 preview for
    /// `$IACTIONBUFF` (`"0"`/empty previews the current item). The previous
    /// panel is closed first. `$G_ITEM_PREVIEW` (`settings.item_preview`,
    /// default true) disables the panel when false.
    fn open_item_props_preview(&mut self) {
        self.close_item_preview();
        let raw_id = self.form.text("$IACTIONBUFF").trim().to_owned();
        let id = if raw_id.is_empty() {
            "0".to_owned()
        } else {
            raw_id
        };
        let sandbox = self.tool_sandbox_root().join("item-preview");
        self.materialise_item_preview_wrapper(&sandbox, &id);
        let enabled = modtool_features::settings::Settings::load(
            &crate::settings_ui::settings_app_root(&self.resources),
        )
        .map(|load| load.settings.item_preview)
        .unwrap_or(true);
        let mut options = crate::itempreview_ui::ItemPreviewOptions::for_id(&id);
        options.enabled = enabled;
        options.position = Some(self.item_preview_position());
        options.app_dir = Some(sandbox);
        options.close_param = 1;
        options.prefer_mods = false;
        match crate::itempreview_ui::ItemPreview::open(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &options,
        ) {
            Ok(Some(preview)) => self.item_preview = Some(preview),
            Ok(None) => {}
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not open the item preview: {error}"),
                    APP_TITLE,
                    0x30,
                );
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
            "$M_DEFBUILDMENU" => self.open_build_menu_pager(),
            _ => {}
        }
    }

    fn handle_command(&mut self, id: u32, code: u16) {
        let Some(var) = self.form.var_by_control_id(id) else {
            return;
        };
        if self.form.kind_by_control_id(id) == Some(Kind::Tab) {
            return;
        }
        match code {
            0x0300 => {
                // EN_CHANGE: commit the edited text immediately.
                let value = self.form.text(var);
                self.commit_value(var, &value);
            }
            1 => {
                // CBN_SELCHANGE
                self.handle_combo(var);
            }
            0 => {
                // BN_CLICKED / STN_CLICKED
                match self.form.kind_by_control_id(id) {
                    Some(Kind::Checkbox) => {
                        let checked = self.form.is_checked(var);
                        self.commit_check(var, checked);
                    }
                    Some(Kind::Radio) => {
                        if self.form.is_checked(var) {
                            let mode = match var {
                                "$CTRIGGERPOPULATION" => TriggerMode::Population,
                                "$CTRIGGEROBJECT" => TriggerMode::Objects,
                                "$CTRIGGERUNLOCK" => TriggerMode::Unlock,
                                _ => TriggerMode::Always,
                            };
                            self.trigger.mode = mode;
                            self.apply_trigger_mode(mode);
                        }
                    }
                    _ => self.handle_click(var),
                }
            }
            _ => {}
        }
    }

    fn handle_click(&mut self, var: &str) {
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
            "$BTHELP" => self.open_help("#itemeditor"),
            "$BTHELPTRIGGER" => self.open_help("#trigger"),
            "$BTHELPTARGETLIST" => self.open_help("#targetlist"),
            "$BTHELPORIGINLIST" => self.open_help("#originlist"),
            "$BTHELPINPUT" => self.open_help("#changeinput"),
            "$BTHELPGUILDHOUSEACTIONS" => self.open_help("#addGoods"),
            "$BTHELPPASSIVELIST" => self.open_help("#harbouractivity"),
            "$BTHELPBOOST" => self.open_help("#booster"),
            "$DEFPRODUCT" => self.request_editor(EditorKind::Product),
            "$DEFFARM" => self.request_editor(EditorKind::Farm),
            "$DEFFACTORY" => self.request_editor(EditorKind::Factory),
            "$DEFITEM" => {
                // CHECKDEFBUTTONS: already active → no-op.
            }
            "$DEFVEHICLE" => self.request_editor(EditorKind::Vehicle),
            "$DEFPUBLIC" => self.request_editor(EditorKind::Public),
            "$DEFDOCKLANDS" => self.request_editor(EditorKind::Docklands),
            "$DEFRESEARCH" => self.request_editor(EditorKind::Research),
            "$DEFTOOLS" => {
                if let Some(command) = self.form.show_menu_at("$DEFTOOLS", false) {
                    self.handle_menu_command(command);
                }
            }
            "$DEFXMLSEARCH" => self.open_xml_search_dialog(),
            "$DEFIMPORT" => self.import_object(),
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
            "$BTSHOWMYITEMS" => self.show_related_items(),
            "$BTICON" => self.open_icon_chooser_dialog(),
            "$BTTEMPLATE" => {
                // ITEM_EDITOR has no handler for the template button.
            }
            "$BTNEWLIST" => self.open_new_effect_list_dialog(),
            "$BTPEEK" => self.peek_target_list(),
            "$BTADDTARGETGROUP" => self.add_target_group(),
            "$BTCLEARTARGET" => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.model.item_effect.targets.clear();
                }
                self.refresh_lists();
            }
            "$BTREMOVETARGET" => self.delete_selected_rows("$LTARGETLIST"),
            "$BTRESEARCHORIGINLIST" => self.add_research_origin(),
            "$BTCLEARORIGIN" => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.model.origins.clear();
                }
                self.refresh_lists();
            }
            "$BTREMOVEORIGIN" => self.delete_selected_rows("$LORIGINSLIST"),
            "$BTADDORIGINGROUP" => self.add_origin_group(),
            "$BTDEFAULTEFFECTTARGETSGH" => {
                self.refresh_target_picklist(&["_lEffectsGuildhouse"]);
            }
            "$BTDEFAULTEFFECTTARGETSTH" => {
                self.refresh_target_picklist(&["_lEffectsTownhall"]);
            }
            "$BTDEFAULTEFFECTTARGETSVH" => {
                self.refresh_target_picklist(&["_lEffectsVehicle"]);
            }
            "$BTDEFAULTEFFECTTARGETSAG" => {
                self.refresh_target_picklist(&["_lEffectsFarms"]);
            }
            "$BTDEFAULTEFFECTTARGETSPB" => {
                self.refresh_target_picklist(&["_lEffectsPublic"]);
            }
            "$BTDEFAULTEFFECTTARGETSHV" => {
                self.refresh_target_picklist(&["_lEffectsHeavy"]);
            }
            "$BTTRADER" => self.refresh_origins_picklist(""),
            "$BTOLDNATE" => self.refresh_origins_picklist("old nate "),
            "$BTELI" => self.refresh_origins_picklist("eli "),
            "$BTBLAKE" => self.refresh_origins_picklist("blake "),
            "$BTKAHINA" => self.refresh_origins_picklist("kahina"),
            "$BTKETEMA" => self.refresh_origins_picklist("ketema "),
            "$BTZEROALL" => self.confirm_zero_all(),
            "$BTREPLACEWORKFORCE" => self.pick_replace_workforce(),
            "$BTADDFERTILITY" => self.pick_add_fertility(),
            "$BTREPLACEADD" => self.pick_replace_add(),
            "$BTREPLACECLEAR" => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.model.factory.replace_inputs.clear();
                }
                self.refresh_lists();
            }
            "$BTREPLACEDEL" => self.delete_selected_rows("$LREPLACE"),
            "$LREMOVE" => self.pick_remove_product(),
            "$BTREMOVEMODE" => self.toggle_remove_mode(),
            "$BTREMOVECLEAR" => {
                self.form.set_text("$LREMOVE", "");
                self.form.set_text("$LREMOVEGUID", "");
                if let Some(editor) = self.editor.as_mut() {
                    editor.model.factory.input_amounts.clear();
                }
            }
            "$BTADDITIONAL" => self.pick_additional_output(),
            "$BTCLEARACTIONLIST" => {
                if let Some(editor) = self.editor.as_mut() {
                    editor
                        .model
                        .factory
                        .additional_outputs
                        .retain(|entry| entry.is_boost());
                }
                self.refresh_lists();
            }
            "$BTREMOVEACTIONLIST" => self.delete_selected_rows("$LGUILDHOUSEACTIONS"),
            "$BTALLOW1" | "$BTALLOW2" | "$BTALLOW3" | "$BTALLOW4" => {
                if let Some(index) = var
                    .trim_start_matches("$BTALLOW")
                    .parse::<usize>()
                    .ok()
                    .filter(|index| (1..=4).contains(index))
                {
                    self.pick_allow_ship(index - 1);
                }
            }
            "$BTCLEARPASSIVELIST" => {
                if let Some(passive) = self
                    .editor
                    .as_mut()
                    .and_then(|editor| editor.model.passive_trade.as_mut())
                {
                    passive.pool_items.clear();
                }
                self.refresh_lists();
            }
            "$BTDELETEPASSIVELIST" => self.delete_selected_rows("$LPASSIVELIST"),
            "$BTADDPASSIVELIST" => self.pick_passive_product(),
            "$BTCRAFTING" => self.pick_crafting_cost(),
            "$BTCRAFTCLEAR" => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.model.crafting_costs.clear();
                }
                self.refresh_lists();
            }
            "$BTCRAFTREMOVE" => self.delete_selected_rows("$LCRAFTITEMS"),
            "$BTADDRESBONUS" => self.pick_resident_bonus(),
            "$BTCLEARRESBONUS" => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.model.population.input_benefits.clear();
                }
                self.refresh_lists();
            }
            "$BTDELETERESBONUS" => self.delete_selected_rows("$LRESIDENTBONUS"),
            "$BTCALC" => self.handle_calc(),
            "$BTBOOSTER" => {
                self.not_ported("Resident booster analysis (ITEMHANDLECALC refresh)");
            }
            "$BTNEEDPROVIDEADD" => self.add_need_provide(),
            "$BTNEEDPROVIDEDEL" => self.delete_selected_rows("$LNEEDBONUS"),
            "$BTNEEDPROVIDECLEAR" => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.model.residence.good_consumptions.clear();
                }
                self.refresh_lists();
            }
            "$BTPROVIDEPRODUCT" | "$BTPROVIDEBUILDING" => self.pick_provide_relation(var),
            "$LBLFARMER" | "$LBLWORKER" | "$LBLARTISAN" | "$LBLENGINEER" | "$LBLINVESTOR"
            | "$LBLSCHOLAR" | "$LBLJOURNALERO" | "$LBLOBRERO" | "$LBLEXPLORER"
            | "$LBLTECHNICIAN" | "$LBLSHEPHERD" | "$LBLELDER" => {
                self.not_ported("Resident demand information (QUICKCHOICE)");
            }
            "$BTEXP1" | "$BTEXP2" | "$BTEXP3" | "$BTEXP4" | "$BTEXP5" | "$BTEXP6" => {
                if let Some(slot) = var
                    .trim_start_matches("$BTEXP")
                    .parse::<usize>()
                    .ok()
                    .filter(|index| (1..=6).contains(index))
                {
                    self.pick_expedition(slot - 1);
                }
            }
            "$BTACTIONBUFF" => self.pick_action_buff(),
            "$BTACTIONBUFFPEEK" => self.open_item_props_preview(),
            "$ILINK" => self.toggle_item_link(),
            "$BTTRIGGERBIND" => self.toggle_trigger_bind(),
            "$BTIMPORTTRIGGER" => self.import_trigger(),
            "$BTFINDTRIGGER" => self.find_triggers(),
            "$BTTRIGGERUNHIDEPOPULATION"
            | "$BTTRIGGERUNLOCKPOPULATION"
            | "$BTTRIGGERUNHIDEOBJECT"
            | "$BTTRIGGERUNLOCKOBJECT" => self.pick_trigger_target_into(var),
            _ => {}
        }
    }

    /// Pick a GUID from a QuickLoad filter string (native QUICKFROMDICT
    /// picker over the shipped `EditorFiles` list caches).
    fn pick_filter_title(&mut self, filter: &str) -> Option<String> {
        let title = translate(self.lang, "Choose");
        pick_filter(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "",
            &title,
            filter,
            400,
            300,
        )
    }

    /// Pick a product from `#_pProducts` (QUICKLOAD mode 1).
    fn pick_product(&mut self) -> Option<String> {
        self.pick_filter_title("#_pProducts")
    }

    /// `$BTADDTARGETGROUP` (73433–73441): effect targets / residents / ship
    /// yards / buildings from the legacy multi-folder filter.
    fn add_target_group(&mut self) {
        let Some(guid) = self.pick_filter_title(
            "_lEffects;_lEffectsMODs;_lResidents;_tShipYards;_tFarmsAll;_tFarmsMODs;_tPublicAll;_tPublicMODs;_tFactoriesAll;_tFactoriesMODs",
        ) else {
            return;
        };
        if let Some(editor) = self.editor.as_mut() {
            editor.model.item_effect.targets.push(guid);
        }
        self.refresh_lists();
    }

    /// `$BTADDORIGINGROUP` (73428–73432): `_sResearch; $FLTALLTRADERS;
    /// RewardItemPool; RewardPool`.
    fn add_origin_group(&mut self) {
        let Some(guid) = self.pick_filter_title(
            "_sResearch;_sGameplayEnd game;_sGameplayMid game;_sGameplayEarly game;RewardItemPool;RewardPool",
        ) else {
            return;
        };
        let label = self.text_for(&guid);
        let weight = self.origin_weight(&guid, None);
        if let Some(editor) = self.editor.as_mut() {
            editor.model.origins.push(OriginRow {
                name: Some(label),
                list_type: guid,
                weight,
            });
        }
        self.refresh_lists();
    }

    /// `$BTREPLACEWORKFORCE` (73278–73283): `_lWorkforce`.
    fn pick_replace_workforce(&mut self) {
        let Some(guid) = self.pick_filter_title("_lWorkforce") else {
            return;
        };
        self.form.set_text("$IREPLACEWORKFORCEGUID", &guid);
        self.commit_value("$IREPLACEWORKFORCEGUID", &guid);
    }

    /// `$BTADDFERTILITY` (73284–73289): `#_lFertility`.
    fn pick_add_fertility(&mut self) {
        let Some(guid) = self.pick_filter_title("#_lFertility") else {
            return;
        };
        self.form.set_text("$IADDFERTILITYGUID", &guid);
        self.commit_value("$IADDFERTILITYGUID", &guid);
    }

    /// `$BTREPLACEADD` (72980–72985, dblclick 72900–72906):
    /// `GETOBJECTREPLACE("#_pProducts", …)` adds an OldInput → NewInput row.
    fn pick_replace_add(&mut self) {
        let Some((source, target)) = pick_object_replace(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "#_pProducts",
            "",
            "",
        ) else {
            return;
        };
        if let Some(editor) = self.editor.as_mut() {
            let mut row = ReplaceInput::default();
            modtool_features::editors_objects::ObjectReplace::new(source, target)
                .apply_to_replace_input(&mut row);
            editor.model.factory.replace_inputs.push(row);
        }
        self.refresh_lists();
    }

    /// `$LREMOVE` (72973–72979): `QUICKLOAD("", "#_pProduct", 3, 0)` sets
    /// `$LREMOVE` (`TEXTFORID`) and `$LREMOVEGUID`.
    fn pick_remove_product(&mut self) {
        let Some(guid) = self.pick_filter_title("#_pProduct") else {
            return;
        };
        let guid = guid.split(';').next().unwrap_or("").trim().to_owned();
        if guid.is_empty() {
            return;
        }
        let label = self.text_for(&guid);
        self.form.set_text("$LREMOVEGUID", &guid);
        self.form.set_text("$LREMOVE", &label);
        self.commit_value("$LREMOVEGUID", &guid);
    }

    /// `$BTADDITIONAL` (73444–73458): product from `#_pProducts` with the
    /// `$IADDPRODUCT` (default 1) / `$ICYCLE` (default random 2..10 when 0 or
    /// `$CRANDOMRATIO`) ratio.
    fn pick_additional_output(&mut self) {
        let Some(guid) = self.pick_product() else {
            return;
        };
        let mut ratio1 = autoit_int(&self.form.text("$IADDPRODUCT"));
        if ratio1 == 0 {
            ratio1 = 1;
        }
        let mut ratio2 = autoit_int(&self.form.text("$ICYCLE"));
        if ratio2 == 0 || self.random_ratio {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.subsec_nanos())
                .unwrap_or(0);
            ratio2 = (nanos % 9 + 2) as i64;
        }
        if let Some(editor) = self.editor.as_mut() {
            editor
                .model
                .factory
                .additional_outputs
                .push(AdditionalOutput {
                    product: Some(guid),
                    force_same_as_factory_output: false,
                    additional_output_cycle: Some(ratio2.to_string()),
                    amount: Some(ratio1.to_string()),
                });
        }
        self.refresh_lists();
    }

    /// `$BTALLOW1..4` (73471–73494): ship from `#_sShips` sets
    /// `$IALLOWGUIDn` / `$BTALLOWn` and the assembly options list.
    fn pick_allow_ship(&mut self, index: usize) {
        let Some(guid) = self.pick_filter_title("#_sShips") else {
            return;
        };
        let n = index + 1;
        let var = format!("$IALLOWGUID{n}");
        self.form.set_text(&var, &guid);
        self.commit_value(&var, &guid);
    }

    /// `$BTADDPASSIVELIST` (73023–73027): product from `#_pProducts` added to
    /// the passive trade pool items.
    fn pick_passive_product(&mut self) {
        let Some(guid) = self.pick_product() else {
            return;
        };
        if let Some(editor) = self.editor.as_mut() {
            let passive = editor
                .model
                .passive_trade
                .get_or_insert_with(PassiveTradeGen::default);
            passive.pool_items.push(RewardPoolItem {
                item_link: Some(guid),
                min_amount: None,
                max_amount: None,
                weight: None,
            });
        }
        self.refresh_lists();
    }

    /// `$BTCRAFTING` (73294–73304): `GETOBJECTPERCENT("#_pProducts", …)` with
    /// `$ICRAFTAMOUNT` (default `15`) adds a crafting-cost row (dblclick
    /// 72868–72875 edits the selected row through the same dialog).
    fn pick_crafting_cost(&mut self) {
        let mut amount = self.form.text("$ICRAFTAMOUNT");
        if autoit_int(&amount) == 0 {
            amount = "15".to_owned();
            self.craft_amount = amount.clone();
            self.form.set_text("$ICRAFTAMOUNT", &amount);
        }
        let Some((object, percent)) = pick_object_percent(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "#_pProducts",
            "",
            &amount,
            false,
        ) else {
            return;
        };
        if object.is_empty() || percent.is_empty() {
            return;
        }
        if let Some(editor) = self.editor.as_mut() {
            editor.model.crafting_costs.push(CraftableCost {
                product: Some(object),
                amount: Some(percent),
            });
        }
        self.refresh_lists();
    }

    /// `$BTADDRESBONUS` (73034–73048): `_pProductsBasics;_pProductsLuxury;
    /// _pProductsMODs`, de-duplicated by displayed name.
    fn pick_resident_bonus(&mut self) {
        let Some(guid) = self.pick_filter_title("_pProductsBasics;_pProductsLuxury;_pProductsMODs")
        else {
            return;
        };
        let label = self.text_for(&guid);
        let duplicate = self.editor.as_ref().is_some_and(|editor| {
            editor.model.population.input_benefits.iter().any(|entry| {
                entry
                    .product
                    .as_deref()
                    .is_some_and(|product| self.text_for(product) == label)
            })
        });
        if duplicate {
            return;
        }
        if let Some(editor) = self.editor.as_mut() {
            editor.model.population.input_benefits.push(InputBenefit {
                product: Some(guid),
                ..Default::default()
            });
        }
        self.refresh_lists();
    }

    /// `$BTNEEDPROVIDEADD` (72990–73002): product from `#_pProducts` with
    /// `$INEEDAMOUNT` as the percent column.
    fn add_need_provide(&mut self) {
        let Some(guid) = self.pick_product() else {
            return;
        };
        let percent = self.form.text("$INEEDAMOUNT");
        if let Some(editor) = self.editor.as_mut() {
            editor
                .model
                .residence
                .good_consumptions
                .push(GoodConsumption {
                    provided_need: Some(guid),
                    amount_in_percent: Some(percent),
                });
        }
        self.refresh_lists();
    }

    /// `$BTPROVIDEPRODUCT` / `$BTPROVIDEBUILDING` (73459–73470): product from
    /// `#_pProducts` sets the hidden GUID control and updates the last
    /// `NeedProvideNeedUpgrade` pair.
    fn pick_provide_relation(&mut self, var: &str) {
        let Some(guid) = self.pick_product() else {
            return;
        };
        let hidden = if var == "$BTPROVIDEBUILDING" {
            "$IPROVIDEBUILDINGGUID"
        } else {
            "$IPROVIDEPRODUCTGUID"
        };
        self.form.set_text(hidden, &guid);
        self.commit_value(hidden, &guid);
    }

    /// `$BTEXP1..6` (`CHECKEXPEDITION` → `SETEXPEDITION`, 49320–49334):
    /// `#_lExpedition`, `$ODICTEXP` attribute mapping (only when known),
    /// amount `1` for `Perk…` and `15` otherwise.
    fn pick_expedition(&mut self, slot: usize) {
        let Some(guid) = self.pick_filter_title("#_lExpedition") else {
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
            let guid_var = format!("$IEXPGUID{n}");
            self.form.set_text(&guid_var, &attribute);
            self.commit_value(&guid_var, &attribute);
        }
        let amount_var = format!("$IEXP{n}");
        self.form.set_text(&amount_var, amount);
        self.commit_value(&amount_var, amount);
    }

    /// `$BTACTIONBUFF` (72924–72932): `#_tBuff` → `$IACTIONBUFF` /
    /// `$BTACTIONBUFF` and the PROPSPREVIEW panel.
    fn pick_action_buff(&mut self) {
        let Some(guid) = self.pick_filter_title("#_tBuff") else {
            return;
        };
        let label = self.text_for(&guid);
        self.form.set_text("$IACTIONBUFF", &guid);
        self.commit_value("$IACTIONBUFF", &guid);
        self.form.set_text("$BTACTIONBUFF", &label);
        self.form.update_tip("$BTACTIONBUFF", &guid);
        self.open_item_props_preview();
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
        self.trigger = apply_trigger_target_pick(&self.trigger, kind, &guid, &self.texts);
        self.sync_trigger_values();
    }

    /// `$BTSHOWMYITEMS` (`SHOWRELATEDITEMS`, 43780–43793): related items via
    /// `catalog_query::find_related_items` → native picker → `LOADOBJECT`.
    fn show_related_items(&mut self) {
        let Some(guid) = self.editor.as_ref().map(|editor| editor.model.guid.clone()) else {
            return;
        };
        let guids = {
            let Some(loaded) = self.loaded.as_ref() else {
                message_box(
                    self.form.hwnd,
                    "Load an assets.xml first (the related-items query needs the catalog).",
                    APP_TITLE,
                    0x30,
                );
                return;
            };
            crate::catalog_query::find_related_items(loaded, &[guid]).merged_guids()
        };
        let title1 = translate(self.lang, "Choose");
        let Some(chosen) = crate::app::pick_guids(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "",
            &title1,
            &guids,
            400,
            300,
            true,
        ) else {
            return;
        };
        self.load_search_result_guid(&chosen);
    }

    fn toggle_item_link(&mut self) {
        self.item_link_range = !self.item_link_range;
        self.form.set_image(
            "$ILINK",
            &self.resources,
            if self.item_link_range {
                "bt_link_6x30.bmp"
            } else {
                "bt_link_6x30_d.bmp"
            },
        );
    }

    fn toggle_trigger_bind(&mut self) {
        self.trigger.bind = !self.trigger.bind;
        self.form.set_image(
            "$BTTRIGGERBIND",
            &self.resources,
            if self.trigger.bind {
                "bt_trigger_bind.bmp"
            } else {
                "bt_trigger_bind_d.bmp"
            },
        );
    }

    /// Current object GUID + trigger panel state for `FINDTRIGGERS` /
    /// `IMPORTTRIGGERS`.
    fn trigger_current(&self) -> Option<(String, crate::product::TriggerState)> {
        let editor = self.editor.as_ref()?;
        Some((editor.model.guid.clone(), self.trigger.clone()))
    }

    /// Apply a `FINDTRIGGERS` / `IMPORTTRIGGERS` state to the trigger panel
    /// (`HANDLETRIGGERRADIO`, 57322–57390).
    fn apply_output_trigger_state(&mut self, output: crate::trigger_output::TriggerState) {
        let mut converted = trigger_state_from_output(&output, &self.texts);
        converted.bind = self.trigger.bind;
        self.trigger = converted;
        self.apply_trigger_mode(self.trigger.mode);
        self.sync_trigger_values();
    }

    fn trigger_source(&self) -> crate::trigger_output::EditorTriggerSource {
        crate::trigger_output::EditorTriggerSource::Item
    }

    fn trigger_pool_scope(&self) -> crate::trigger_output::AssetPoolScope {
        crate::trigger_output::AssetPoolScope::Items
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

    /// Rows of a pick list assembled from `EditorFiles/<folder>/xml.list`
    /// caches (`QREFRESHLIST` with `$INDEX = 0`).
    fn picklist_rows(&self, folders: &[&str], only: &str) -> Vec<(String, String)> {
        let Some(editor_files) = self.resources.editor_files.as_deref() else {
            return Vec::new();
        };
        let needle = only.to_lowercase();
        let mut seen: Vec<String> = Vec::new();
        let mut rows = Vec::new();
        for folder in folders {
            for (guid, file_name) in read_xml_list(editor_files, folder) {
                if seen.iter().any(|item| item == &guid) {
                    continue;
                }
                let label = if self.texts.contains(&guid) {
                    self.text_for(&guid)
                } else {
                    file_name
                };
                if !needle.is_empty()
                    && !label.to_lowercase().contains(&needle)
                    && !guid.to_lowercase().contains(&needle)
                {
                    continue;
                }
                seen.push(guid.clone());
                rows.push((label, guid));
            }
        }
        rows
    }

    /// Default effect target buttons (`QREFRESHLIST($LTARGETLIST, "_lEffects*")`).
    fn refresh_target_picklist(&mut self, folders: &[&str]) {
        let rows = self.picklist_rows(folders, "");
        if rows.is_empty() {
            return;
        }
        let targets: Vec<String> = rows.into_iter().map(|(_, guid)| guid).collect();
        if let Some(editor) = self.editor.as_mut() {
            editor.model.item_effect.targets = targets;
        }
        self.refresh_lists();
    }

    /// Trader/origin filter buttons (`QREFRESHLIST($LORIGINSLIST, $FLTALLTRADERS, ...)`).
    fn refresh_origins_picklist(&mut self, only: &str) {
        let rows = self.picklist_rows(
            &[
                "_sGameplayEnd game",
                "_sGameplayMid game",
                "_sGameplayEarly game",
            ],
            only,
        );
        if rows.is_empty() {
            return;
        }
        let origins: Vec<OriginRow> = rows
            .into_iter()
            .map(|(label, guid)| OriginRow {
                name: Some(label),
                weight: self.origin_weight(&guid, None),
                list_type: guid,
            })
            .collect();
        if let Some(editor) = self.editor.as_mut() {
            editor.model.origins = origins;
        }
        self.refresh_lists();
    }

    /// `$BTRESEARCHORIGINLIST` (73327–73390): adds the matching research list
    /// from the `EditorFiles/_tAll` cache (not shipped with the recovered data).
    fn add_research_origin(&mut self) {
        let rarity_index = self.form.combo_selected("$CBRARITY").unwrap_or(0);
        if rarity_index == 0 {
            self.notice_status(&translate(
                self.lang,
                "We need at least a level UNCOMMON item.",
            ));
            return;
        }
        let class = RARITY_VALUES[rarity_index];
        let template = self.form.text("$BTTEMPLATE");
        let mut base = if template.contains("GuildhouseItem") {
            "Prod"
        } else if template.contains("HarborOfficeItem") {
            "Harbour"
        } else if template.contains("TownhallItem") {
            "City"
        } else if template.contains("VehicleItem") || template.contains("ShipSpecialist") {
            "Harbour"
        } else {
            ""
        };
        let item_type = self.form.text("$CBITEMTYPE");
        let mut type_part = if item_type.contains("Normal") {
            "Tech"
        } else if item_type.contains("Specialist") {
            "Talent"
        } else {
            ""
        };
        let mut class = class;
        if base.is_empty() {
            base = "AnimalsHigh";
            type_part = "";
            class = "";
        }
        let list_name = format!("{base}{type_part}{class}");
        let Some(editor_files) = self.resources.editor_files.clone() else {
            self.notice_status("Research origin list cache (EditorFiles/_tAll) is not available.");
            return;
        };
        let dir = editor_files.join("_tAll");
        if !dir.is_dir() {
            self.notice_status(
                "Research origin list cache (EditorFiles/_tAll) is not available in the recovered data.",
            );
            return;
        }
        let mut found: Option<(String, String)> = None;
        if let Ok(entries) = fs::read_dir(&dir) {
            let mut names: Vec<String> = entries
                .flatten()
                .filter_map(|entry| entry.file_name().into_string().ok())
                .collect();
            names.sort();
            for name in names {
                // FileFindFirstFile pattern: "?????? [<LISTNAME>*.xml".
                let digits = name.chars().take_while(|ch| ch.is_ascii_digit()).count();
                if digits != 6 {
                    continue;
                }
                let Some(open) = name.find(" [") else {
                    continue;
                };
                if open != digits || !name[open + 2..].starts_with(&list_name) {
                    continue;
                }
                let guid = name[..digits].to_owned();
                let stem = name.trim_end_matches(".xml");
                let label_name = stem[open + 2..]
                    .trim_end_matches(']')
                    .trim_end_matches('*')
                    .to_owned();
                found = Some((guid, label_name));
                break;
            }
        }
        let Some((guid, file_name)) = found else {
            return;
        };
        let label = if self.texts.contains(&guid) {
            self.text_for(&guid)
        } else {
            file_name
        };
        let weight = self.origin_weight(&guid, None);
        if let Some(editor) = self.editor.as_mut() {
            if !editor.model.origins.iter().any(|row| row.list_type == guid) {
                editor.model.origins.push(OriginRow {
                    name: Some(label),
                    weight,
                    list_type: guid,
                });
            }
        }
        self.refresh_lists();
    }

    /// `item_handle_calc` caller (`ITEMHANDLECALC` 66764–66790).
    fn handle_calc(&mut self) {
        let stages = self
            .resident_flags
            .iter()
            .filter(|checked| **checked)
            .count();
        let goods = self
            .editor
            .as_ref()
            .map(|editor| editor.model.population.input_benefits.len())
            .unwrap_or(0);
        let supply = self.form.text("$ISUPPLYAMOUNT");
        let base = self.form.text("$IBASE");
        let result = item_handle_calc(stages, &supply, &base, goods);
        self.form.set_text("$IRESIDENTSMAX", &result);
        let stored = if autoit_int(&result) != 0 {
            Some(result)
        } else {
            None
        };
        if let Some(editor) = self.editor.as_mut() {
            editor.model.population.residents_upgrade = stored;
        }
    }

    /// `$BTREMOVEMODE` (72935–72969).
    fn toggle_remove_mode(&mut self) {
        let val = self.form.text("$IREMOVEAMOUNT");
        if autoit_int(&val) < 0 {
            // Switch to "add" mode.
            self.form
                .set_image("$BTREMOVEMODE", &self.resources, "bt_add.bmp");
            let has_special =
                self.editor.as_ref().is_some_and(|editor| {
                    editor.model.factory.replace_inputs.iter().any(|entry| {
                        matches!(entry.old_input.as_deref(), Some("1591") | Some("1955"))
                    })
                });
            if !has_special {
                let mut target = self.form.text("$LREMOVEGUID");
                if autoit_int(&target) == 0 {
                    target = "1010222".to_owned();
                }
                if let Some(editor) = self.editor.as_mut() {
                    editor.model.factory.replace_inputs.push(ReplaceInput {
                        old_input: Some("1591".to_owned()),
                        new_input: Some(target.clone()),
                    });
                    editor.model.factory.replace_inputs.push(ReplaceInput {
                        old_input: Some("1955".to_owned()),
                        new_input: Some(target.clone()),
                    });
                }
                self.form.set_text("$LREMOVEGUID", &target);
                let label = self.text_for(&target);
                self.form.set_text("$LREMOVE", &label);
                self.refresh_lists();
            }
            self.form.set_text("$IREMOVEAMOUNT", "1");
            self.commit_value("$IREMOVEAMOUNT", "1");
        } else {
            // Switch to "remove" mode: drop the generated 1591/1955 rows.
            self.form
                .set_image("$BTREMOVEMODE", &self.resources, "bt_remove.bmp");
            if let Some(editor) = self.editor.as_mut() {
                editor.model.factory.replace_inputs.retain(|entry| {
                    !matches!(entry.old_input.as_deref(), Some("1591") | Some("1955"))
                });
            }
            self.refresh_lists();
            self.form.set_text("$IREMOVEAMOUNT", "-1");
            self.commit_value("$IREMOVEAMOUNT", "-1");
        }
    }

    /// Row indices currently selected in a ListView (`LVM_GETNEXTITEM` /
    /// `LVNI_SELECTED`), ascending.
    fn selected_rows(&self, list_var: &str) -> Vec<usize> {
        let Some(hwnd) = self.form.hwnd_by_var(list_var) else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        let mut start = usize::MAX; // -1
        loop {
            let index = unsafe {
                SendMessageW(
                    hwnd, 0x100C, // LVM_GETNEXTITEM
                    start, 0x2, // LVNI_SELECTED
                )
            };
            if index < 0 {
                break;
            }
            rows.push(index as usize);
            start = index as usize;
            if rows.len() > 10_000 {
                break;
            }
        }
        rows
    }

    /// `_GUICtrlListView_DeleteItemsSelected`: remove every selected row from
    /// the model and rebuild the ListView.
    #[allow(clippy::collapsible_match)]
    fn delete_selected_rows(&mut self, list_var: &str) {
        let mut rows = self.selected_rows(list_var);
        if rows.is_empty() {
            return;
        }
        rows.sort_unstable();
        rows.dedup();
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let model = &mut editor.model;
        for &row in rows.iter().rev() {
            match list_var {
                "$LREPLACE" => {
                    if row < model.factory.replace_inputs.len() {
                        model.factory.replace_inputs.remove(row);
                    }
                }
                "$LGUILDHOUSEACTIONS" => {
                    let index = model
                        .factory
                        .additional_outputs
                        .iter()
                        .enumerate()
                        .filter(|(_, entry)| !entry.is_boost())
                        .nth(row)
                        .map(|(index, _)| index);
                    if let Some(index) = index {
                        model.factory.additional_outputs.remove(index);
                    }
                }
                "$LRESIDENTBONUS" => {
                    if row < model.population.input_benefits.len() {
                        model.population.input_benefits.remove(row);
                    }
                }
                "$LNEEDBONUS" => {
                    if row < model.residence.good_consumptions.len() {
                        model.residence.good_consumptions.remove(row);
                    }
                }
                "$LCRAFTITEMS" => {
                    if row < model.crafting_costs.len() {
                        model.crafting_costs.remove(row);
                    }
                }
                "$LPASSIVELIST" => {
                    if let Some(passive) = model.passive_trade.as_mut() {
                        if row < passive.pool_items.len() {
                            passive.pool_items.remove(row);
                        }
                    }
                }
                "$LTARGETLIST" => {
                    if row < model.item_effect.targets.len() {
                        model.item_effect.targets.remove(row);
                    }
                }
                "$LORIGINSLIST" => {
                    if row < model.origins.len() {
                        model.origins.remove(row);
                    }
                }
                _ => {}
            }
        }
        self.refresh_lists();
    }

    /// `$BTZEROALL` (73290–73293): confirm then `ZEROITEM()`.
    fn confirm_zero_all(&mut self) {
        let text = translate(self.lang, "OK to reset all properties?");
        let answer = message_box(self.form.hwnd, &text, APP_TITLE, 0x24);
        if answer == 6 {
            self.reset_properties();
        }
    }

    /// `ZEROITEM($ALL = 0)` (52718–52880) on the typed model: clears the
    /// editable properties while keeping GUID/template/name/description and
    /// the `Item` base fields (price, stack, rarity, type, allocation).
    fn reset_properties(&mut self) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let model = &mut editor.model;
        model.item_action = Default::default();
        model.diving_bell = Default::default();
        model.factory = Default::default();
        model.item_effect.targets.clear();
        model.expedition.base_morale = None;
        model.expedition.attributes.clear();
        model.residence = Default::default();
        model.population = Default::default();
        model.crafting_costs.clear();
        model.craftable_flag = None;
        model.nate_trelawney = false;
        model.nate_arctic = false;
        model.trade_ship = Default::default();
        model.vehicle = Default::default();
        // `LineOfSightRangeUpgrade` has no GUI control since the legacy load
        // never read it (defect fix #4); keep it untouched.
        let line_of_sight = model.attacker.line_of_sight_range.clone();
        model.attacker = Default::default();
        model.attacker.line_of_sight_range = line_of_sight;
        model.attackable = Default::default();
        // `PublicServiceNoSatisfactionDistance` has no control (legacy save
        // mirrored the full distance); keep it unless explicitly edited.
        let no_satisfaction = model
            .building
            .public_service_no_satisfaction_distance
            .clone();
        model.building = Default::default();
        model.building.public_service_no_satisfaction_distance = no_satisfaction;
        model.module_limit_percent = None;
        model.influence_amount = None;
        model.powerplant_industrialization_range = None;
        model.attractiveness = None;
        model.visitor_harbor_spawn_probability = None;
        model.kontor = Default::default();
        let heal_buildings = model.repair_crane.heal_buildings_per_minute.clone();
        model.repair_crane = Default::default();
        model.repair_crane.heal_buildings_per_minute = heal_buildings;
        model.provide_industrialization = false;
        model.socket_count_upgrade = false;
        model.heater_range = None;
        model.irrigation_pipe_capacity = None;
        model.pier_speed = None;
        model.shipyard_assembly_options.clear();
        model.passive_trade = None;
        model.incident_influencer = Default::default();
        model.incident_infectable = Default::default();
        model.origins.clear();

        self.craft_amount.clear();
        self.base_residents.clear();
        self.need_amount.clear();
        self.add_product_ratio.clear();
        self.add_cycle_ratio.clear();
        self.random_ratio = false;
        self.resident_flags = [false; 12];
        self.sync_form_from_model();
    }

    fn not_ported(&self, feature: &str) {
        message_box(
            self.form.hwnd,
            &format!("{feature} is not ported yet."),
            APP_TITLE,
            0x40,
        );
    }

    fn notice_status(&self, message: &str) {
        message_box(self.form.hwnd, message, APP_TITLE, 0x40);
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
    /// `Temp/items.quick` (+ ListView sidecars).
    fn save_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        let icon = self.current_icon.clone().unwrap_or_default();
        if let Err(error) = crate::app::save_form_quick_compat(
            &self.form,
            &workspace,
            crate::quicksave::QuickSaveKind::Item,
            icon,
        ) {
            eprintln!("warning: DEFSAVE failed: {error}");
        }
    }

    /// `DEFLOAD()` (72073–72089) into the freshly loaded Item form.
    fn load_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        match crate::app::load_startup_quick(
            &self.form,
            &workspace,
            crate::quicksave::QuickSaveKind::Item,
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
            4,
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

    /// `$BTPEEK` (ITEM_EDITOR 73012–73014): trace the selected (else all)
    /// `$LTARGETLIST` GUID rows and show the read-only contents chooser.
    fn peek_target_list(&mut self) {
        let rows = crate::app::traced_list_rows(&self.form, "$LTARGETLIST", 1);
        if rows.is_empty() {
            return;
        }
        if crate::app::capture_peek_rows(&mut self.picker_seam, &rows) {
            return;
        }
        crate::effectlist_ui::peek_list_rows(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            &rows,
            self.resources.editor_files.as_deref(),
        );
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
    // Clone / Reload / Language switch
    // -----------------------------------------------------------------

    fn open_clone_prompt(&mut self) {
        if self.editor.is_none() {
            return;
        }
        let default = self.form.text("$INAME");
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

    /// `$BTGETFRESHGUID` (73319–73324) + `GETFREEGUID`: new GUID, new
    /// description GUID, fresh `ItemEditor` rendered by `render_new_asset`.
    fn finish_clone(&mut self, value: String) -> Option<(String, String)> {
        if value.is_empty() {
            return None;
        }
        let new_guid = next_free_guid(self.loaded.as_ref(), self.allocator.as_ref(), &[]);
        let new_description_guid = next_free_guid(
            self.loaded.as_ref(),
            self.allocator.as_ref(),
            &[new_guid.as_str()],
        );
        self.close_item_preview();
        let editor = self.editor.take()?;
        let mut model = editor.model.clone();
        model.guid = new_guid.clone();
        model.standard.name = Some(value.clone());
        // SAVEITEM 56401 always derives the mod icon from the display name.
        model.standard.icon_filename = None;
        model.standard.info_description = Some(new_description_guid.clone());
        if model.expedition.fluff_text.is_none() {
            model.expedition.fluff_text = Some(new_description_guid.clone());
        }
        let template = model.template.clone();
        let mut fresh = ItemEditor::new(&template, &new_guid);
        fresh.model = model;
        fresh.is_new = true;
        self.editor = Some(fresh);
        self.display_name = value.clone();
        self.description_guid = new_description_guid.clone();
        // The clone keeps the shown description text under the new text GUID.
        self.description_source_text = self.description.clone();
        self.form.set_text("$INAME", &value);
        self.form.set_text("$IGUID", &new_guid);
        self.form.set_text("$IGUID_D", &new_description_guid);
        self.form.set_bk_color_var("$IGUID", Some(COL_YELLOW));
        self.form.set_text("$LBAPPTITLE", "");
        Some((new_guid, new_description_guid))
    }

    /// `$BTRELOAD` (72197–72201): re-read the bound record from the working DOM
    /// (unsaved edits are discarded).
    fn reload(&mut self) {
        clear_quick_sandbox(&self.resources);
        let Some(index) = self.record_index else {
            return;
        };
        self.load_record(index);
        self.notice_status("Object reloaded from assets.xml (unsaved edits discarded).");
    }

    /// `CHECKDEFBUTTONS` `$BTSWITCHLANG`: rebuild the native form in the other
    /// language and re-sync the model (edits are preserved).
    fn switch_language(&mut self) {
        self.close_item_preview();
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
        let mut window = ITEM_WINDOW;
        window.title = APP_TITLE;
        let new_form = match NativeForm::create(
            &window,
            ITEM_CONTROLS,
            ITEM_MENUS,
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
        self.form.show();
        self.initialise_controls();
        if self.editor.is_some() {
            // Refresh localized trigger labels from their GUIDs.
            let guids = [
                self.trigger.unhide_population.guid.clone(),
                self.trigger.unlock_population.guid.clone(),
                self.trigger.unhide_object.guid.clone(),
                self.trigger.unlock_object.guid.clone(),
            ];
            let labels: Vec<String> = guids
                .iter()
                .map(|guid| {
                    if guid.is_empty() {
                        String::new()
                    } else {
                        self.text_for(guid)
                    }
                })
                .collect();
            if !guids[0].is_empty() {
                self.trigger.unhide_population.label = labels[0].clone();
            }
            if !guids[1].is_empty() {
                self.trigger.unlock_population.label = labels[1].clone();
            }
            if !guids[2].is_empty() {
                self.trigger.unhide_object.label = labels[2].clone();
            }
            if !guids[3].is_empty() {
                self.trigger.unlock_object.label = labels[3].clone();
            }
            self.sync_form_from_model();
        }
    }

    // -----------------------------------------------------------------
    // Save As (ModOps XML, SAVEITEM 56331–57265)
    // -----------------------------------------------------------------

    /// SAVEITEM 56357–56361: a changed description text gets a fresh text GUID.
    fn prepare_description(&mut self) -> Vec<String> {
        let mut notes = Vec::new();
        let Some(editor) = self.editor.as_ref() else {
            return notes;
        };
        if self.description == self.description_source_text {
            return notes;
        }
        let item_guid = editor.model.guid.clone();
        let used = [item_guid.as_str(), self.description_guid.as_str()];
        let new_guid = next_free_guid(self.loaded.as_ref(), self.allocator.as_ref(), &used);
        self.description_guid = new_guid.clone();
        self.description_source_text = self.description.clone();
        if let Some(editor) = self.editor.as_mut() {
            editor.model.standard.info_description = Some(new_guid.clone());
        }
        self.form.set_text("$IGUID_D", &new_guid);
        notes.push(format!(
            "Description text changed: new text GUID {new_guid} assigned in the asset (language files / SAVELANGUAGES are not written by this XML export)."
        ));
        notes
    }

    /// Companion ModOps for a rendered new/clone asset (the render call does
    /// not return the plan).
    fn new_asset_companion_modops(&self, model: &ItemModel) -> Vec<ModOpRequest> {
        let mut requests = Vec::new();
        if let Some(passive) = &model.passive_trade {
            let probability = passive.probability.as_deref().unwrap_or("");
            if autoit_int(probability) > 0 {
                if let Some(pool_guid) = passive.gen_pool.as_deref() {
                    if !passive.pool_items.is_empty() {
                        let payload = reward_pool_xml(pool_guid, &passive.pool_items);
                        requests.push(ModOpRequest::new(
                            "addnextSibling",
                            REWARD_POOL_ANCHOR_GUID,
                            "",
                            payload,
                        ));
                    }
                }
            }
        }
        if !model.origins.is_empty()
            || (model.is_craftable() && (model.nate_trelawney || model.nate_arctic))
        {
            requests.extend(item_origin_modops(model));
        }
        requests
    }

    /// Perform the whole export (DOM patch or render, serialization, wrapper,
    /// file write) and update `export_status`.
    /// Perform the whole export (DOM patch or render, serialization, wrapper)
    /// into an in-memory bundle (no file written).
    fn build_export_bundle(&mut self) -> Result<ItemExportBundle, String> {
        let Some(editor_check) = self.editor.as_ref() else {
            return Err("No item is bound.".to_owned());
        };
        if editor_check.model.template.trim().is_empty() {
            // SAVEITEM 56333–56335: silently refuses to save without a template.
            return Err("The item has no template.".to_owned());
        }
        let notes = self.prepare_description();
        let (guid, is_new, description_guid) = {
            let editor = self.editor.as_ref().expect("checked above");
            (
                editor.model.guid.clone(),
                editor.is_new,
                self.description_guid.clone(),
            )
        };
        let description_note = notes.clone();
        let pool_guid = next_free_guid(
            self.loaded.as_ref(),
            self.allocator.as_ref(),
            &[guid.as_str(), description_guid.as_str()],
        );
        let options = ItemSaveOptions {
            new_pool_guid: Some(pool_guid),
        };
        let (asset_xml, companions, warnings, changed) = if is_new {
            let rendered = {
                let Some(editor) = self.editor.as_mut() else {
                    return Err("No item is bound.".to_owned());
                };
                let document = editor
                    .render_new_asset(&options)
                    .map_err(|error| format!("Could not render the new item asset: {error}"))?;
                let root = document
                    .root_element()
                    .ok_or_else(|| "Rendered item asset has no root element".to_owned())?;
                let xml = modtool_anno::splitter::serialize_asset_xml(&document, root)
                    .map_err(|error| format!("Could not serialize the rendered asset: {error}"))?;
                (xml, editor.model.clone())
            };
            let companions = self.new_asset_companion_modops(&rendered.1);
            (rendered.0, companions, Vec::new(), true)
        } else {
            let loaded = self
                .loaded
                .as_mut()
                .ok_or_else(|| "No catalog is loaded.".to_owned())?;
            let node = self
                .node
                .ok_or_else(|| "The item asset node is not available.".to_owned())?;
            let editor = self.editor.as_mut().expect("checked above");
            let report = editor
                .save_node(&mut loaded.document, node, &options)
                .map_err(|error| format!("Could not apply the item model to the asset: {error}"))?;
            let xml = modtool_anno::splitter::serialize_asset_xml(&loaded.document, node)
                .map_err(|error| format!("Could not serialize the asset: {error}"))?;
            (
                xml,
                report.companion_modops,
                report.warnings,
                report.changed,
            )
        };
        let companion_count = companions.len();
        let mut output = modops_wrapper(&guid, &asset_xml, &companions);
        // 56381: OUTPUTTRIGGERS($OUTFILE, $GUID, "") for mod-range GUIDs.
        let mut trigger_lint: Vec<String> = Vec::new();
        let mut trigger_collector = String::new();
        match append_export_triggers(
            &output,
            &guid,
            &[description_guid.as_str()],
            &self.trigger,
            &self.texts,
            self.loaded.as_ref(),
        ) {
            Ok((xml, lint, collector)) => {
                output = xml;
                trigger_lint = lint;
                trigger_collector = collector;
            }
            Err(error) => trigger_lint.push(format!("trigger output not written: {error}")),
        }
        // 57226: SAVEMODTOOLDATA($OUTFILE, ""): insert the <ModTool> block.
        let author = modtool_author(&self.resources);
        let modtool_data = {
            let editor = self.editor.as_ref().expect("checked above");
            let model = &editor.model;
            modtool_features::export::ModToolData {
                item_harbour_activity: model
                    .passive_trade
                    .as_ref()
                    .map(|passive| {
                        passive
                            .pool_items
                            .iter()
                            .filter_map(|item| item.item_link.as_deref())
                            .map(str::trim)
                            .filter(|link| !link.is_empty())
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default(),
                item_origins: model
                    .origins
                    .iter()
                    .filter(|row| !row.list_type.trim().is_empty())
                    .map(|row| {
                        (
                            row.list_type.trim().to_owned(),
                            row.weight.as_deref().unwrap_or("").trim().to_owned(),
                        )
                    })
                    .collect(),
                item_craftable: Some((model.nate_trelawney, model.nate_arctic)),
                ..base_modtool_data(&author, trigger_output_state_from_ui(&self.trigger))
            }
        };
        // Self-check the generated ModOps XML before writing it.
        let mut lint_notes = description_note;
        lint_notes.extend(trigger_lint);
        if !trigger_collector.is_empty() {
            lint_notes.push(format!("trigger collector: {trigger_collector}"));
        }
        apply_export_modtool_block(
            &mut output,
            modtool_mods::compiler::LegacyEditor::Item,
            &modtool_data,
            &author,
            &mut lint_notes,
        );
        lint_notes.extend(crate::packaging::validate_export_modops(&output)?);
        Ok(ItemExportBundle {
            guid,
            is_new,
            description_guid,
            display_name: self.display_name.clone(),
            description: self.description.clone(),
            output,
            modtool_data,
            author,
            notes: lint_notes,
            warnings,
            changed,
            companion_count,
        })
    }

    fn write_export_file(&mut self, path: &Path, bundle: &ItemExportBundle) -> Result<(), String> {
        match fs::write(path, bundle.output.as_bytes()) {
            Ok(()) => {
                self.export_status = Some(format!(
                    "export_path: {}\nexport_ok: true\nexport_guid: {}\nexport_is_new: {}\nexport_changed: {}\nexport_companion_modops: {}\nexport_notes: {:?}\nexport_warnings: {:?}\n",
                    path.display(),
                    bundle.guid,
                    bundle.is_new,
                    bundle.changed,
                    bundle.companion_count,
                    bundle.notes,
                    bundle.warnings
                ));
                Ok(())
            }
            Err(error) => {
                self.export_status = Some(format!(
                    "export_path: {}\nexport_ok: false\nexport_guid: {}\nexport_is_new: {}\nexport_error: {error}\n",
                    path.display(),
                    bundle.guid,
                    bundle.is_new
                ));
                Err(format!("Could not write {}: {error}", path.display()))
            }
        }
    }

    /// Raw XML export helper used by tests/evidence (`--auto-save`).
    fn export_to(&mut self, path: &Path) -> Result<(), String> {
        let bundle = self.build_export_bundle()?;
        self.write_export_file(path, &bundle)
    }

    /// `SAVEITEM` (56331–57265) → `CREATEMOD` (57219): interactive export opens
    /// the native F14 dialog; `--auto-save` keeps the raw ModOps XML output.
    fn export(&mut self) {
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        let model = editor.model.clone();
        if model.template.trim().is_empty() {
            return;
        }
        let bundle = match self.build_export_bundle() {
            Ok(bundle) => bundle,
            Err(error) => {
                if self.opts.auto_save.is_none() {
                    message_box(self.form.hwnd, &error, APP_TITLE, 0x30);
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
            let _ = self.write_export_file(&path, &bundle);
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

    fn create_mod_request_from_bundle(
        &self,
        bundle: &ItemExportBundle,
    ) -> Result<crate::createmod_ui::CreateModRequest, String> {
        let app_root =
            crate::app::export_app_root(&self.resources, self.export_root_override.as_deref());
        crate::app::ensure_export_resources(&self.resources, &app_root)?;
        let layout = crate::app::export_layout(&app_root, &bundle.author);
        let object_name = if bundle.display_name.trim().is_empty() {
            bundle.guid.clone()
        } else {
            bundle.display_name.clone()
        };
        let mut export = modtool_features::export::ExportRequest::new(
            layout,
            modtool_mods::compiler::LegacyEditor::Item,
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
        let mut request = crate::createmod_ui::CreateModRequest::new(export);
        crate::app::apply_create_mod_install_defaults(&mut request, &self.resources, &app_root);
        Ok(request)
    }

    /// F14 `CREATEMOD` request built from the current Item model (test seam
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

    // -----------------------------------------------------------------
    // Native inspection report (--dump-report)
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
        out.push_str("editor: Item (Item)\n");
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
        let form = &self.form;
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        let mut client: RECT = unsafe { std::mem::zeroed() };
        unsafe {
            GetWindowRect(form.hwnd, &mut rect);
            GetClientRect(form.hwnd, &mut client);
        }
        let style = unsafe { GetWindowLongPtrW(form.hwnd, GWL_STYLE) as u32 };
        let exstyle = unsafe {
            GetWindowLongPtrW(
                form.hwnd,
                windows_sys::Win32::UI::WindowsAndMessaging::GWL_EXSTYLE,
            ) as u32
        };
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
        out.push_str("\n# main native controls (HWND order, with AutoIt instance/source line)\n");
        for child in &children {
            let id = child.id as u32;
            let var = form.var_by_control_id(id).unwrap_or("");
            let instance = form.instance_by_control_id(id).unwrap_or("");
            let text = unsafe {
                let hwnd = child.hwnd as HWND;
                let len = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW(hwnd);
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
        let pages = form.tab_page_count("$TAB1");
        out.push_str(&format!(
            "\nmain_tab: items={} pages={} selected={:?} visible_pages={:?}\n",
            form.tab_item_count("$TAB1"),
            pages,
            form.tab_selected("$TAB1"),
            (0..pages)
                .map(|page| form.tab_page_visible("$TAB1", page))
                .collect::<Vec<_>>()
        ));
        if let Some(editor) = &self.editor {
            let model = &editor.model;
            out.push_str("\n# bound editor model\n");
            out.push_str(&format!("guid: {}\n", model.guid));
            out.push_str(&format!("name: {}\n", self.display_name));
            out.push_str(&format!("description: {}\n", self.description));
            out.push_str(&format!("description_guid: {}\n", self.description_guid));
            out.push_str(&format!("template: {}\n", model.template));
            out.push_str(&format!(
                "icon_filename: {}\n",
                model.standard.icon_filename.as_deref().unwrap_or("")
            ));
            out.push_str(&format!("standard: {:?}\n", model.standard));
            out.push_str(&format!("is_new: {}\n", editor.is_new));
            out.push_str(&format!(
                "record_index: {}\n",
                self.record_index
                    .map(|index| index.to_string())
                    .unwrap_or_default()
            ));
            out.push_str(&format!("item_fields: {:?}\n", model.item));
            out.push_str(&format!("item_action: {:?}\n", model.item_action));
            out.push_str(&format!("factory: {:?}\n", model.factory));
            out.push_str(&format!("diving_bell: {:?}\n", model.diving_bell));
            out.push_str(&format!("item_effect: {:?}\n", model.item_effect));
            out.push_str(&format!("expedition: {:?}\n", model.expedition));
            out.push_str(&format!("residence: {:?}\n", model.residence));
            out.push_str(&format!("population: {:?}\n", model.population));
            out.push_str(&format!("crafting_costs: {:?}\n", model.crafting_costs));
            out.push_str(&format!("trade_ship: {:?}\n", model.trade_ship));
            out.push_str(&format!("vehicle: {:?}\n", model.vehicle));
            out.push_str(&format!("attacker: {:?}\n", model.attacker));
            out.push_str(&format!("attackable: {:?}\n", model.attackable));
            out.push_str(&format!("building: {:?}\n", model.building));
            out.push_str(&format!(
                "upgrades: module_limit_percent={:?} influence_amount={:?} powerplant_industrialization_range={:?} attractiveness={:?} visitor_harbor_spawn_probability={:?}\n",
                model.module_limit_percent,
                model.influence_amount,
                model.powerplant_industrialization_range,
                model.attractiveness,
                model.visitor_harbor_spawn_probability
            ));
            out.push_str(&format!("kontor: {:?}\n", model.kontor));
            out.push_str(&format!("repair_crane: {:?}\n", model.repair_crane));
            out.push_str(&format!(
                "flags: provide_industrialization={} socket_count_upgrade={} heater_range={:?} irrigation_pipe_capacity={:?} pier_speed={:?}\n",
                model.provide_industrialization,
                model.socket_count_upgrade,
                model.heater_range,
                model.irrigation_pipe_capacity,
                model.pier_speed
            ));
            out.push_str(&format!(
                "shipyard_assembly_options: {:?}\n",
                model.shipyard_assembly_options
            ));
            out.push_str(&format!("passive_trade: {:?}\n", model.passive_trade));
            out.push_str(&format!(
                "incident_influencer: {:?}\n",
                model.incident_influencer
            ));
            out.push_str(&format!(
                "incident_infectable: {:?}\n",
                model.incident_infectable
            ));
            out.push_str(&format!("origins: {:?}\n", model.origins));
            out.push_str(&format!(
                "nate: trelawney={} arctic={} craftable={}\n",
                model.nate_trelawney,
                model.nate_arctic,
                model.is_craftable()
            ));
            out.push_str(&format!(
                "rows: replace={} guildhouse_actions={} resident_bonus={} need_bonus={} craft_items={} target_list={} passive_list={} origins={}\n",
                model.factory.replace_inputs.len(),
                model
                    .factory
                    .additional_outputs
                    .iter()
                    .filter(|entry| !entry.is_boost())
                    .count(),
                model.population.input_benefits.len(),
                model.residence.good_consumptions.len(),
                model.crafting_costs.len(),
                model.item_effect.targets.len(),
                model
                    .passive_trade
                    .as_ref()
                    .map(|passive| passive.pool_items.len())
                    .unwrap_or(0),
                model.origins.len()
            ));
            out.push_str(&format!(
                "gui_tab_lists: target_rows={} origin_rows={} resident_bonus_rows={} need_bonus_rows={} craft_rows={} passive_rows={} replace_rows={} action_rows={}\n",
                form.listview_count("$LTARGETLIST"),
                form.listview_count("$LORIGINSLIST"),
                form.listview_count("$LRESIDENTBONUS"),
                form.listview_count("$LNEEDBONUS"),
                form.listview_count("$LCRAFTITEMS"),
                form.listview_count("$LPASSIVELIST"),
                form.listview_count("$LREPLACE"),
                form.listview_count("$LGUILDHOUSEACTIONS"),
            ));
            out.push_str(&format!("trigger_mode: {:?}\n", self.trigger.mode));
            out.push_str(&format!("trigger_bind: {}\n", self.trigger.bind));
            out.push_str(&format!("item_link_range: {}\n", self.item_link_range));
            out.push_str(&format!("is_dirty: {}\n", editor.is_dirty()));
            out.push_str(&format!("cloned: {}\n", editor.is_new));
        }
        if let Some(status) = &self.export_status {
            out.push_str("\n# export (test helper)\n");
            out.push_str(status);
        }
        let _ = fs::write(&path, out);
    }

    // -----------------------------------------------------------------
    // Test / evidence helpers (not used by the UI)
    // -----------------------------------------------------------------

    /// The live native form (tests).
    #[doc(hidden)]
    pub fn test_form(&self) -> &NativeForm {
        &self.form
    }

    /// The bound typed model (tests).
    #[doc(hidden)]
    pub fn test_model(&self) -> Option<&ItemModel> {
        self.editor.as_ref().map(|editor| &editor.model)
    }

    /// The trigger panel state (tests).
    #[doc(hidden)]
    pub fn test_trigger(&self) -> &TriggerState {
        &self.trigger
    }

    /// Whether the editor was bound to an asset and whether it is a clone/new.
    #[doc(hidden)]
    pub fn test_is_bound(&self) -> bool {
        self.bound_once
    }

    #[doc(hidden)]
    pub fn test_is_new(&self) -> bool {
        self.editor.as_ref().is_some_and(|editor| editor.is_new)
    }

    /// Simulate `EN_CHANGE` for `var` with `value`.
    #[doc(hidden)]
    pub fn test_commit(&mut self, var: &str, value: &str) {
        self.form.set_text(var, value);
        self.commit_value(var, value);
    }

    /// Simulate a checkbox click.
    #[doc(hidden)]
    pub fn test_check(&mut self, var: &str, checked: bool) {
        self.form.set_checked(var, checked);
        self.commit_check(var, checked);
    }

    /// Simulate a combo selection (`CBN_SELCHANGE`).
    #[doc(hidden)]
    pub fn test_select(&mut self, var: &str, index: usize) {
        self.form.combo_select(var, index);
        self.handle_combo(var);
    }

    /// Simulate a button click.
    #[doc(hidden)]
    pub fn test_click(&mut self, var: &str) {
        self.handle_click(var);
    }

    /// Simulate a radio click.
    #[doc(hidden)]
    pub fn test_radio(&mut self, var: &str) {
        let mode = match var {
            "$CTRIGGERPOPULATION" => TriggerMode::Population,
            "$CTRIGGEROBJECT" => TriggerMode::Objects,
            "$CTRIGGERUNLOCK" => TriggerMode::Unlock,
            _ => TriggerMode::Always,
        };
        self.trigger.mode = mode;
        self.apply_trigger_mode(mode);
    }

    /// Clone the current item to `new_name` (same code path as
    /// `$BTGETFRESHGUID` + prompt OK).  Returns `(new_guid, new_desc_guid)`.
    #[doc(hidden)]
    pub fn test_clone(&mut self, new_name: &str) -> Option<(String, String)> {
        self.finish_clone(new_name.to_owned())
    }

    /// Export to `path` without the Save-As dialog.
    #[doc(hidden)]
    pub fn test_export_to(&mut self, path: &Path) -> Result<(), String> {
        self.export_to(path)
    }

    /// The last export status block (tests).
    #[doc(hidden)]
    pub fn test_export_status(&self) -> Option<&str> {
        self.export_status.as_deref()
    }

    /// Bind another catalog GUID.
    #[doc(hidden)]
    pub fn test_bind_guid(&mut self, guid: &str) -> bool {
        let Some(loaded) = self.loaded.as_ref() else {
            return false;
        };
        let Some(index) = loaded
            .catalog
            .assets
            .iter()
            .position(|asset| asset.guid == guid)
        else {
            return false;
        };
        self.load_record(index);
        self.editor
            .as_ref()
            .is_some_and(|editor| editor.model.guid == guid)
    }

    /// Re-run `sync_form_from_model` (tests after external changes).
    #[doc(hidden)]
    pub fn test_sync(&mut self) {
        self.sync_form_from_model();
    }

    /// Rebuild the form in the other language (same path as F7 / `$BTSWITCHLANG`).
    #[doc(hidden)]
    pub fn test_switch_language(&mut self) {
        self.switch_language();
    }

    /// The GUI-only helper state `(craft_amount, base_residents, need_amount)`.
    #[doc(hidden)]
    pub fn test_helper_state(&self) -> (String, String, String) {
        (
            self.craft_amount.clone(),
            self.base_residents.clone(),
            self.need_amount.clone(),
        )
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

    /// Test/evidence instrumentation: canned `GETOBJECTPERCENT` result.
    #[doc(hidden)]
    pub fn test_set_picker_percent(&mut self, object: &str, percent: &str) {
        self.picker_seam.percent = Some((object.to_owned(), percent.to_owned()));
    }

    /// Test/evidence instrumentation: canned `GETOBJECTREPLACE` result.
    #[doc(hidden)]
    pub fn test_set_picker_replace(&mut self, source: &str, target: &str) {
        self.picker_seam.replace = Some((source.to_owned(), target.to_owned()));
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

    /// Test/evidence instrumentation: capture `$BTPEEK` rows without a dialog.
    #[doc(hidden)]
    pub fn test_capture_peek(&mut self) {
        self.picker_seam.peek_capture = Some(Vec::new());
    }

    /// Test/evidence instrumentation: rows captured by `$BTPEEK`.
    #[doc(hidden)]
    pub fn test_peek_rows(&self) -> Option<Vec<String>> {
        self.picker_seam.peek_capture.clone()
    }

    /// Test/evidence instrumentation: use a temp sandbox quicksave root.
    #[doc(hidden)]
    pub fn test_set_quick_root(&mut self, root: &Path) {
        self.quick_root_override = Some(root.to_path_buf());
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

    /// Test/evidence instrumentation: trigger CHECKKEYBOARD handling.
    #[doc(hidden)]
    pub fn test_key(&mut self, vk: u32, ctrl: bool) {
        self.handle_key(vk, ctrl);
    }
}

/// Parse the `["a", "b"]` debug list of a `export_notes:`/`export_warnings:`
/// status line back into strings (used for the confirmation box).
#[cfg(test)]
fn parse_debug_string_list(list: &str) -> Vec<String> {
    let trimmed = list.trim();
    let inner = trimmed
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .unwrap_or(trimmed);
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_string = false;
    let mut escaped = false;
    for ch in inner.chars() {
        if in_string {
            if escaped {
                current.push(match ch {
                    'n' => '\n',
                    't' => '\t',
                    other => other,
                });
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                out.push(std::mem::take(&mut current));
                in_string = false;
            } else {
                current.push(ch);
            }
        } else if ch == '"' {
            in_string = true;
            current.clear();
        }
    }
    out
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

    #[test]
    fn wrapper_matches_saveitem_casing() {
        let asset = "<Asset><Template>GuildhouseItem</Template></Asset>";
        let original = modops_wrapper("110936", asset, &[]);
        assert!(original.contains("<!-- Author: Pogobuckel -->"));
        assert!(original.contains("<ModOp GUID='110936' Type=\"Replace\" Path=\"/\">"));
        assert!(!original.contains("addNextSibling"));

        let companion = ModOpRequest::new(
            "add",
            "190802",
            "/Values/RewardPool/ItemsPool",
            "<Item><ItemLink>1400000000</ItemLink></Item>",
        );
        let cloned = modops_wrapper("1400000000", asset, &[companion]);
        assert!(cloned.contains("<ModOp GUID='191388' Type=\"addNextSibling\">"));
        assert!(cloned.contains(
            "<ModOp Type=\"add\" GUID=\"190802\" Path=\"/Values/RewardPool/ItemsPool\"><Item><ItemLink>1400000000</ItemLink></Item></ModOp>"
        ));
        assert!(cloned.contains(asset));
        assert!(modtool_core::asset_xml::Document::parse(&cloned).is_ok());
    }

    #[test]
    fn list_entry_and_guid_helpers() {
        assert_eq!(
            parse_list_entry("112188 [Deserter Reward Pool].xml"),
            Some(("112188".to_owned(), "Deserter Reward Pool".to_owned()))
        );
        assert_eq!(
            parse_list_entry("77 [Alter Nate].xml"),
            Some(("77".to_owned(), "Alter Nate".to_owned()))
        );
        assert_eq!(parse_list_entry("   "), None);
        assert_eq!(next_free_guid(None, None, &[]), "1400000000");
        assert_eq!(next_free_guid(None, None, &["1400000000"]), "1400000001");
        assert!(is_mod_guid("1400000000"));
        assert!(!is_mod_guid("110936"));
        assert_eq!(opt("  12 "), Some("12".to_owned()));
        assert_eq!(opt("   "), None);
    }

    #[test]
    fn action_combo_mapping_and_labels() {
        assert_eq!(combo_index(&ACTION_COMBO, &None), 0);
        assert_eq!(combo_index(&ACTION_COMBO, &Some("SHIELD".to_owned())), 6);
        assert_eq!(combo_value(&ACTION_COMBO, 0), None);
        assert_eq!(combo_value(&ACTION_COMBO, 6), Some("SHIELD".to_owned()));
        assert_eq!(combo_value(&SCOPE_COMBO, 2), Some("Self".to_owned()));
        assert_eq!(combo_value(&TARGET_COMBO, 2), Some("501575".to_owned()));
        assert_eq!(action_target_label(Some("501575"), true), "Torpedo");
        assert_eq!(action_target_label(Some("999"), true), "999");
        assert_eq!(action_target_label(None, false), "-");
        assert_eq!(action_target_label(None, true), " - ");
        assert_eq!(exped_slot("$IEXP3", "$IEXP"), Some(2));
        assert_eq!(exped_slot("$IEXPGUID6", "$IEXPGUID"), Some(5));
        assert_eq!(exped_slot("$IEXPGUID7", "$IEXPGUID"), None);
        assert_eq!(exped_slot("$IEXPX", "$IEXP"), None);
        assert_eq!(resident_index("$CFARMER"), Some(0));
        assert_eq!(resident_index("$CELDER"), Some(11));
        assert_eq!(resident_index("$NOPE"), None);
    }

    #[test]
    fn debug_list_round_trip_for_export_notes() {
        let notes = vec![
            "first note".to_owned(),
            "second \"quoted\"\nline".to_owned(),
        ];
        let debug = format!("{notes:?}");
        assert_eq!(parse_debug_string_list(&debug), notes);
        assert!(parse_debug_string_list("[]").is_empty());
    }

    #[test]
    fn option_fields_cover_every_listed_var() {
        // Every listed variable must map to a real model field.
        for var in OPTION_INPUT_VARS {
            let mut model = ItemModel::default();
            assert!(
                option_field(&mut model, var).is_some(),
                "{var} is listed in OPTION_INPUT_VARS but has no option_field mapping"
            );
        }
        // No duplicates in the sync list.
        let mut sorted: Vec<&str> = OPTION_INPUT_VARS.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), OPTION_INPUT_VARS.len());
    }
}
