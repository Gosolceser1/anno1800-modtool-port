//! Native Public buildings editor application.
//!
//! Ports the AutoIt Public editor GUI 1:1 from the recovered source
//! (`_research/autoit/AssetEditor.decoded.au3`):
//!
//! * `CREATEPUBLICGUI` 61083-61275 and its builders `CREATEBACKGROUND`
//!   (67740-67783), `CREATESTANDARDOBJECTGUI` (66572-66623),
//!   `FARMCREATECOSTS` (66268-66350), `FARMCREATETERRAIN` (66221-66267),
//!   `CREATETRIGGERGUI` (66624-66746, layout 0), `FARMCREATEREGIONS`
//!   (66188-66204), `FARMCREATEBUILDMENU` (66389-66456), `SHOWBUILDMENU`
//!   (67784-67799), `FARMCREATEEFFECTSLIST` (66160-66187),
//!   `FARMCREATECUSTOMMENUS` (66124-66139), `CREATEASSEMBLY` (74747-74771),
//!   `CREATEDEFBUTTONS` (65812-65909).
//! * `PUBLIC_EDITOR` 73862-74314: combo items, default build-menu host
//!   `25000189`, event loop cases.
//! * `LOADPUBLICXML` 60261-60304 / `__LOADPUBLICXML` 60305-60571 (via the
//!   backend `PublicEditor::load_node` plus the cache lookups `MENUSUSING`,
//!   `GETMODELID`, `GETEFFECTLISTS`), `ZEROPUBLIC` 59959-59996,
//!   `UPDATEPUBLICGUI` 59997-60208 (via `PublicUiProfile`),
//!   `RESETPUBLICSETTINGS` defaults, `XMLGETCOSTSFARMSFACTORIES`
//!   51196-51256, `SETREGIONSTRING`/`GETREGIONSTRING` 47650/48226,
//!   `UPDATEGUIDLABEL` 50552.
//! * `SAVEPUBLIC` 60688-61082 (via the backend `PublicEditor::save_node` /
//!   `render_new_asset`, `PublicSaveOptions`, build menu, WorkforceConnector
//!   and EffectForward companion ModOps).
//! * `HANDLETRIGGERRADIO` 57322-57387, `CONVERTREGION` 57765-57886,
//!   `MENUSUSING` 47590-47623, `LOADMENU` 66902-66915, `MENUSHOWSELECTED` /
//!   `UPDATEMENUPREVIEW` 67176-67414, `CHECKBUILDMENU` 67523-67689,
//!   `SETBUILDMENUENTRIES` / `SETBUILDMENUPOS` 60595-60638, `SHIPYARDDRAW`
//!   61486-61509, `CHECKTRIGGERRADIO` 52254-52322, `CHECKDEFBUTTONS`
//!   72185-72266, `CHECKKEYBOARD` 52123-52187.
//!
//! # Deliberate deviations / fixed defects
//!
//! 1. **Dead range-tab controls**: the original `PUBLIC_EDITOR` references
//!    `$IGUILDHOUSE*`, `$ITOWNHALL*`, `$IHARBOOUROFFICE*`, `$IDOCKLAND*`,
//!    `$BTPUBGH/TH/HO/DO`, `$TGUILDHOUSEOVERLAP`, ... but
//!    `CREATEPUBLICGUI` never creates them (they stay `0`).  The generated
//!    form (`PUBLIC_CONTROLS`) faithfully contains no such controls;
//!    `RESETPUBLICSETTINGS` / the range-tab handlers are consequently
//!    unreachable and not simulated.  The backend `PublicSettingsReset`
//!    defaults are reported in `--dump-report`.
//! 2. **Radios without `WS_GROUP`**: the generated specs have no group style
//!    on the trigger/resolver radios, so the port manages the selection
//!    explicitly (one radio checked per group and sibling radios cleared on
//!    every click/sync).  Likewise `$CMENUPOSITION`'s `BS_AUTO3STATE` style
//!    is normalized to `BS_GROUPBOX` by `NativeForm`'s forced checkbox bits;
//!    the insert mode is tracked in `state.build_mode` and cycled
//!    before → after → replace on click (`SETBUILDMENUPOS` caption/image).
//! 3. **Trigger mode always selected**: like `BuildingApp`, the trigger
//!    panel always has a mode radio checked (`TriggerMode::Always` default
//!    when the trigger cache is missing); the original could leave all four
//!    radios unchecked when no cache file existed.
//! 4. **Clone keeps the full loaded asset**: `BTGETFRESHGUID` marks the
//!    editor as a new object, allocates a new object and description GUID;
//!    export deep-copies the loaded `<Asset>` XML and runs the backend
//!    `save_node` patch against the original baseline (the legacy
//!    `SAVEPUBLIC` rewrote the loaded working copy).  The shell-based
//!    `PublicEditor::render_new_asset` would drop inherited template data
//!    (Skins, BuildingCategoryName, Attackable, ...) and is therefore only
//!    documented as the from-scratch path, not used for existing-asset clones.
//! 5. **Description GUID reuse**: the clone allocates a fresh description
//!    GUID once and remembers the current text as baseline; saving only
//!    allocates another GUID when the description was actually edited
//!    (the original burned a second GUID on the first save after cloning
//!    because `TEXTFORID(new_guid)` never equals the copied text).
//! 6. **Description fallback**: `$IDESC` falls back to the inline `Text`
//!    asset and `"11143"` when the game text cache lacks the key; the
//!    description-change check compares against the displayed baseline
//!    text instead of `TEXTFORID($IGUID_D)` (which caused spurious new
//!    description GUIDs when the text cache was missing an entry).
//! 7. **Cost/maintenance display**: ingredient/maintenance button bitmaps
//!    fall back to `back_factory.bmp` (modgraphics PNG icons are not shipped
//!    in the recovered data); the hidden effective regional material shown
//!    in `$IINGREDIENTGUIDn` stays display-only when the XML item has no
//!    explicit `Ingredient`, so editing an amount keeps inherited raw cost
//!    placeholders untouched.  Existing raw maintenance entries keep their
//!    `InactiveAmount` unless the amount of product `1010017` is edited
//!    (then it is recomputed by the backend).
//! 8. **Build-menu preview**: `LOADMENU` reads the recovered
//!    `EditorFiles/_lGlobalBuildMenu/000000 BuildMenus.xml` directly and
//!    keeps entries without a generated PNG icon (the original filtered
//!    them out; the recovered distribution has no icon cache at all).
//!    Preview buttons show BMP fallback artwork instead of GUICTRLPUREPNG
//!    icon blends; the 15-slot viewport/marker/insert logic follows
//!    `UPDATEMENUPREVIEW`/`CHECKBUILDMENU` with a clean deterministic model
//!    (`$MENUARR`, `$MENUMARKERARR`, `$PRODCHAINMARKERARR`,
//!    `$CONSTRUCTIONMARKERARR`, add/remove/clear, fallback double-click
//!    edit, mode cycling via `$PICMENUMODE` / `$CMENUPOSITION`).
//! 9. **`$BTBUILDMENU` host picker**: the QUICKLOAD mode-4 chooser is
//!    replaced by the native GETUSERVALUE prompt for the host menu GUID
//!    (the host menu GUID is also editable when selecting build-menu rows).
//! 10. **Influence cost type chooser**: `$BTCHOOSEINFLUENCECOSTTYPE` uses
//!     the native GETUSERVALUE prompt instead of the `QUICKCHOICE` dialog.
//! 11. **Wave 7a pickers** (`PickerSeam` + shared helpers in `app.rs`):
//!     `$BTOBJID` (no `PUBLIC_EDITOR` handler exists in the source; wired over
//!     `public_ids.cache` into the button and `PublicState::object_id`,
//!     GUI-only), `$BTSOUND` (`#_tFarms;#_tFactories` → `$BTSOUND` /
//!     `$ISOUNDGUID`, kept in `PublicState::sound_guid` since `PublicModel`
//!     has no SoundGuid field; `$BTSOUNDDEF` resets it), `$BTOUTPUT` /
//!     `$BTOUTPUTPOWER` (`#_pProducts` → hidden GUID + family model field),
//!     `$IPICKINGASSET` / `$IWAREHOUSEUPGRADE` (`_tPublicWarehouse;_tPublicMODs`
//!     → model `picking_asset` / `upgrade_guid` + label/tooltip),
//!     `$BTINGREDIENT1..6` / `$BTMAINTENANCE1/2` (`#_pProducts`, defaults
//!     `10` / `25` / `250`), `$BTADDTARGETGROUP` (`#_lEffects` → list +
//!     `model.effect_lists`), `$BTMODEL` / `$BTMODELDEF` / `$BTMODELVIEW`
//!     (in-process `ModelViewer` toggle; Esc/close/language/run-loop cleanup,
//!     button images), the four trigger-target buttons
//!     (`apply_trigger_target_pick` + `sync_trigger_values`), the shipyard
//!     empty-cell `$SHIPYARD[slot]` picker and `$YARDMENUADD` context command
//!     (`#_sShips`, insert at cell / after selection), and `$BTSHOWMYITEMS`
//!     (`catalog_query::find_related_items` → native picker → `LOADOBJECT`).
//!     Picker dialogs return a single selection; product-icon PNG blits and
//!     the `$ODICTICONS` main-icon swap are skipped (BMP fallbacks).
//! 12. **Icons/tooltips**: the `$BTICON` chooser uses `icon_ui::get_item_image`
//!     (writes converted icons to the sandbox, never the shipped tree);
//!     product/preview icons use the shipped BMP fallbacks (modgraphics PNGs
//!     are absent).  Runtime `update_tip` only affects controls that already
//!     have a tooltip spec entry in `form_data_public` (a `NativeForm`
//!     limitation).
//! 13. **Right-click on `$IRESOLVERCOUNT`** decrements the count (legacy
//!     mouse-button handling); the legacy left-click increment is not
//!     delivered by Win32 for EDIT controls, the value is directly editable.
//! 14. **`$BTMODELDEF` / `$BTSOUNDDEF`** reset to the originally loaded
//!     object GUID (`$G_LASTGUID`); after a clone this stays the source GUID
//!     like the AutoIt globals.
//! 15. **Export packaging**: interactive `$DEFEXPORT` (SAVEPUBLIC 61053 →
//!     `CREATEMOD`) opens the native F14 dialog (`createmod_ui::open_create_mod`)
//!     with a `CreateModRequest` built by `build_create_mod_request` (name,
//!     GUIDs, raw XML, `<ModTool>`, icon, region suffix, install defaults):
//!     the dialog writes the full mod folder (`assets.xml`, `modtool.tag`/
//!     `modtool.desc`, `data/config/gui` texts, icon, `modinfo.json`, optional
//!     install) and handles final-folder overwrite (`plan_export`, 53254)
//!     plus `MODDELETE` wrappers. `--auto-save`/`test_export_to` keep the raw
//!     ModOps XML (`<ModOp>`, build-menu, companion ModOps, `<ModTool>`)
//!     output; `PICKUPMODS` and custom model files (`ExportRequest::model`)
//!     are not wired.
//! 16. **Build menu mode reset**: the legacy `LOADPUBLICXML` left
//!     `$CMENUPOSITION` in "replace" after loading an object without menu
//!     rows; the port resets it to "after" (the startup default).
//! 17. **Harbor picture**: `UPDATEPUBLICGUI` overwrote the harbor-depot
//!     `$PCULTURE` image with the warehouse image right after
//!     `__LOADPUBLICXML` set it; the port keeps the specific harbor-depot
//!     bitmap (`bk_pbl_harbordepot.bmp`) for harbor depot / pier templates.
//! 18. **`$HISTORY`/quick files**: `DEFSAVE`/`DEFLOAD` quick files
//!     (`public.quick` family + sidecars) are wired in the writable
//!     `<settings-app-root>/quicksave` sandbox (`$DEFCANCEL`/editor switches
//!     save, startup bind loads; **gap**: `DEFLOAD` restores form controls
//!     only, the typed `PublicState` model is not refreshed). The history list
//!     and screenshot transitions remain unported.
//! 19. **`$IWAREHOUSENEXT` / `$IPICKINGASSETLOAD`**: load the referenced
//!     asset from the catalog into this editor (legacy `LOADPUBLICXML`).
//! 20. **Wave 7b**: `IMPORTOBJECT` (49386–49394) on F9 / Ctrl+O /
//!     `$DEFIMPORT` and XML-search results via
//!     `quickload::pick_import_object[_preview]_with` (`$APPMODE` 6 Public →
//!     `#_tPublic`; preview when `Settings::item_preview`) → `parse_import_guid`
//!     → `load_search_result_guid`; `$BTPEEK` traces GUID column 1 of
//!     `$LTARGETLIST` (selected rows if any, else all rows;
//!     `TRACELISTFROMLV($LISTVIEW, 0)` 53011–53033) and opens
//!     `effectlist_ui::peek_list_rows`; cross-editor handoff
//!     (`template_for_guid` / `template_editor_kind` with `_tAll` fallback)
//!     from Finder, related items and import; first-run `#welcome` help
//!     (`settings_ui::welcome_if_due`); `$BTFINDER` opens the configured
//!     external editor on `Temp/export/current/assets.xml` via `ShellExecuteW`
//!     (honest notice when missing); `$BTFINDERCUR` opens
//!     `history_ui::open_history` over the persistent `History` stack (modal
//!     deviation); F44 `RELOADAPP` outcomes re-enter `app::run` in-process.
//!
//! # Not ported (honest notices on click)
//!
//! The dead legacy range-tab controls documented above.  `GENICONLIB` uses the
//! native icon-library dialog and shows a message when the ModTool directory
//! is missing; XML search, history, finder, translation editor, ModTool tools
//! and build-menu dialogs are wired through their native helpers.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use modtool_core::asset_xml::Document;
use modtool_features::editors_objects::{
    AppMode, CostItem, CultureKind, MaintenanceItem, MenuMode, ModOpRequest, PUBLIC_ANCHOR_GUID,
    PUBLIC_TEMPLATES, PublicBuildMenuRow, PublicEditor, PublicFamily, PublicModel,
    PublicSaveOptions, PublicUiProfile, ResolverKind, SERVICE_TAGS, TerrainType,
    apply_build_menu_mode, build_menu_rows_from_menus, effective_cost_ingredient,
    mod_icon_filename,
};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetClientRect, GetWindowLongPtrW, GetWindowRect, SendMessageW,
};

use crate::app::{
    APP_TITLE, EditorKind, LaunchOptions, PickerSeam, Prompt, apply_export_modtool_block,
    apply_trigger_target_pick, base_modtool_data, build_prompt, modtool_author, pick_filter,
    pick_id_cache, pick_model, pick_trigger_target, trigger_target_kind_for_var,
    trigger_target_var_names,
};
use crate::finder_ui::{FinderCatalog, FinderEntry, FinderOptions};
use crate::form::{Kind, Lang, MenuItemSpec, MenuSpec, translate};
use crate::form_data_public::{PUBLIC_CONTROLS, PUBLIC_MENUS, PUBLIC_WINDOW};
use crate::html_ui::{HtmlCommand, HtmlPanel, HtmlPanelOptions};
use crate::loader::{CatalogLoader, LoadedCatalog, LoaderEvent};
use crate::model_viewer::{
    ModelViewer, ModelViewerOptions, model_viewer_button_image, open_model_viewer,
};
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages};
use crate::product::{
    GuidAllocator, TriggerMode, TriggerState, TriggerTarget, find_text_element,
    free_guid_with_extra, load_trigger_state, parse_list_file_name,
};
use crate::resources::Resources;
use crate::texts::GameTexts;

/// Default public building opened when no GUID is requested: Guildhouse
/// `1010516` ("Trade Union"), verified in the 96,102-asset live catalog.
pub const DEFAULT_PUBLIC_GUID: &str = "1010516";

/// `$G_BASEGUID` / `$G_BASEGUIDLOWEST` (38957-38958).
const MOD_GUID_BASE: u64 = 1_400_000_000;
/// Default build-menu host (`PUBLIC_EDITOR` 73895): Workers menu.
const DEFAULT_BUILD_MENU_GUID: &str = "25000189";
/// `$COL_YELLOW` / `$COL_BACKCOLOR` (38609, 38611).
const COLOR_YELLOW: u32 = 15_843_084;
const COLOR_BACKCOLOR: u32 = 14_340_007;
/// `$G_ONLINE_BUILDMENU` (38332).
const ONLINE_BUILD_MENU_URL: &str =
    "https://annomodtool.wixsite.com/main/kopie-von-baumen%C3%BC-probleme";
/// `$ARRWF_*` (38948-38951).
const WORKFORCE_MODERATE: [&str; 6] = [
    "1010052", "1010115", "1010116", "1010117", "1010128", "124478",
];
const WORKFORCE_COLONY01: [&str; 2] = ["1010366", "1010367"];
const WORKFORCE_ARCTIC: [&str; 2] = ["112653", "112654"];
const WORKFORCE_AFRICA: [&str; 2] = ["114340", "114341"];

/// `GETTIP` (67202-67211): `Name\r\nTemplate\r\nguid (Mod|Original)`.
fn get_tip(label: &str, template: &str, guid: &str) -> String {
    format!(
        "{label}\r\n{template}\r\n{guid} ({})",
        if is_mod_guid(guid) { "Mod" } else { "Original" }
    )
}

fn is_mod_guid(guid: &str) -> bool {
    guid.trim()
        .parse::<u64>()
        .is_ok_and(|value| value >= MOD_GUID_BASE)
}

/// `CLEANSTRING`-style trimmed optional field (`None` for empty input).
fn opt_trimmed(value: &str) -> Option<String> {
    let text = value.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_owned())
    }
}

/// AutoIt `Int()` approximation for the cost/maintenance zero checks.
fn autoit_int(text: &str) -> i64 {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return 0;
    }
    trimmed
        .parse::<f64>()
        .map(|value| value as i64)
        .unwrap_or(0)
}

/// `$CBTERRAINTYPE` items (PUBLIC_EDITOR 73878-73881 / TERRAIN_OPTIONS).
fn terrain_items(lang: Lang) -> Vec<String> {
    [
        "Solid ground",
        "Coast only",
        "Water only",
        "Water and coast",
    ]
    .iter()
    .map(|key| translate(lang, key))
    .collect()
}

/// `$MPUBLICYARDCONTEXT` (PUBLIC_EDITOR 73869-73877): created dynamically on
/// a Dummy after `CREATEPUBLICGUI`, so it is not part of `PUBLIC_MENUS`.
static YARD_MENU_ITEMS: [MenuItemSpec; 6] = [
    MenuItemSpec {
        var: "$YARDMENULEFT",
        text_en: "Move left",
        text_de: "Nach links",
        line: 73871,
        separator: false,
        disabled: false,
    },
    MenuItemSpec {
        var: "$YARDMENURIGHT",
        text_en: "Move right",
        text_de: "Nach rechts",
        line: 73872,
        separator: false,
        disabled: false,
    },
    MenuItemSpec {
        var: "",
        text_en: "",
        text_de: "",
        line: 73873,
        separator: true,
        disabled: false,
    },
    MenuItemSpec {
        var: "$YARDMENUADD",
        text_en: "Add",
        text_de: "Hinzu",
        line: 73874,
        separator: false,
        disabled: false,
    },
    MenuItemSpec {
        var: "$YARDMENUREMOVE",
        text_en: "Remove",
        text_de: "Entfernen",
        line: 73875,
        separator: false,
        disabled: false,
    },
    MenuItemSpec {
        var: "$YARDMENURESET",
        text_en: "Reset",
        text_de: "Reset",
        line: 73876,
        separator: false,
        disabled: false,
    },
];

static YARD_MENU: MenuSpec = MenuSpec {
    var: "$MPUBLICYARDCONTEXT",
    owner: "$HLASTBUTTON",
    line: 73869,
    items: &YARD_MENU_ITEMS,
};

/// `PUBLIC_MENUS` plus the dynamically created shipyard assembly menu.
fn app_menus() -> &'static [MenuSpec] {
    static MENUS: OnceLock<Vec<MenuSpec>> = OnceLock::new();
    MENUS
        .get_or_init(|| {
            let mut menus = PUBLIC_MENUS.to_vec();
            menus.push(YARD_MENU);
            menus
        })
        .as_slice()
}

// ---------------------------------------------------------------------------
// Filesystem lookups (EditorFiles caches)
// ---------------------------------------------------------------------------

/// `GETMODELID` 47529-47547: scan `EditorFiles/_tAll/*.xml` for
/// `<Filename>{filename}</Filename>` and return the cache file's GUID.
fn resolve_model_guid(editor_files: Option<&Path>, filename: &str) -> Option<String> {
    let editor_files = editor_files?;
    let dir = editor_files.join("_tAll");
    let entries = fs::read_dir(&dir).ok()?;
    let needle = format!("<Filename>{filename}</Filename>");
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("xml") {
            continue;
        }
        let Some(name) = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
        else {
            continue;
        };
        let Ok(contents) = fs::read_to_string(&path) else {
            continue;
        };
        if contents.lines().any(|line| line.contains(&needle)) {
            return parse_list_file_name(&name).map(|(guid, _)| guid);
        }
    }
    None
}

/// `XGETMODELSTRING` (54613-54618 / SAVEPUBLIC 60758): first
/// `Object/Variations/Item/Filename` in `EditorFiles/_tAll/<GUID> [*.xml`.
fn model_filename_for_guid(editor_files: Option<&Path>, model_guid: &str) -> Option<String> {
    let editor_files = editor_files?;
    let dir = editor_files.join("_tAll");
    let entries = fs::read_dir(&dir).ok()?;
    let prefix = format!("{model_guid} [");
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with(&prefix) || !name.ends_with(".xml") {
            continue;
        }
        let Ok(contents) = fs::read_to_string(entry.path()) else {
            continue;
        };
        let mut inside_object = false;
        for line in contents.lines() {
            let trimmed = line.trim();
            if trimmed.contains("<Object>") {
                inside_object = true;
                continue;
            }
            if inside_object {
                if trimmed.contains("</Object>") {
                    break;
                }
                if let Some(start) = trimmed.find("<Filename>") {
                    let rest = &trimmed[start + "<Filename>".len()..];
                    if let Some(end) = rest.find("</Filename>") {
                        return Some(rest[..end].to_owned());
                    }
                }
            }
        }
    }
    None
}

/// Find the cached menu XML for `menu_guid` in the EditorFiles menu layers
/// (`FILENAMEWILD` lookup of `MENUSUSING`).
fn find_menu_xml(editor_files: &Path, menu_guid: &str) -> Option<String> {
    let prefix = format!("{menu_guid} [");
    let layers = [
        editor_files.join("_lGlobalBuildMenu").join("all"),
        editor_files.join("_lGlobalBuildMenu"),
        editor_files.join("_lMenuAll"),
        editor_files.join("_lMenuConsumable"),
        editor_files.join("_lMenuGoods"),
        editor_files.join("_lMenuResidents"),
        editor_files.join("_lMenuTown"),
        editor_files.join("_lMenuMODs"),
    ];
    for dir in layers {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(&prefix)
                && name.ends_with(".xml")
                && let Ok(contents) = fs::read_to_string(entry.path())
            {
                return Some(contents);
            }
        }
    }
    None
}

/// `GETPRODCHAIN` (47548-47588) for a building GUID: production-chain asset
/// GUIDs whose `ProductionChain` section lists `<Building>{guid}</Building>`.
fn production_chain_guids(editor_files: Option<&Path>, building_guid: &str) -> Vec<String> {
    let Some(editor_files) = editor_files else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(editor_files.join("ProductionChain")) else {
        return Vec::new();
    };
    let needle = format!("<Building>{building_guid}</Building>");
    let mut chains = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.ends_with(".xml") {
            continue;
        }
        let Ok(contents) = fs::read_to_string(entry.path()) else {
            continue;
        };
        let Some(section) = contents.find("<ProductionChain>") else {
            continue;
        };
        if contents[section..].contains(&needle)
            && let Some((guid, _)) = parse_list_file_name(&name)
            && !chains.contains(&guid)
        {
            chains.push(guid);
        }
    }
    chains
}

/// `MENUSUSING` 47590-47623: scan the `_lMenuAll/xml.list` host menus for
/// `<Building>{object or chain GUID}</Building>`.
fn menus_using(editor_files: Option<&Path>, object_guid: &str) -> Vec<String> {
    let Some(editor_files) = editor_files else {
        return Vec::new();
    };
    let Ok(list) = fs::read_to_string(editor_files.join("_lMenuAll").join("xml.list")) else {
        return Vec::new();
    };
    let mut search_guids = production_chain_guids(Some(editor_files), object_guid);
    if search_guids.is_empty() {
        search_guids.push(object_guid.to_owned());
    }
    let needles: Vec<String> = search_guids
        .iter()
        .map(|guid| format!("<Building>{guid}</Building>"))
        .collect();
    let mut menus = Vec::new();
    for line in list.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((menu_guid, _)) = parse_list_file_name(line) else {
            continue;
        };
        let Some(xml) = find_menu_xml(editor_files, &menu_guid) else {
            continue;
        };
        if needles.iter().any(|needle| xml.contains(needle)) && !menus.contains(&menu_guid) {
            menus.push(menu_guid);
        }
    }
    menus
}

/// `GETEFFECTLISTS` 47450-47471: scan `EditorFiles/_lEffects/*.xml` for
/// `<GUID>{object_guid}</GUID>` and return the effect-list GUIDs.
fn get_effect_lists(editor_files: Option<&Path>, object_guid: &str) -> Vec<String> {
    let Some(editor_files) = editor_files else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(editor_files.join("_lEffects")) else {
        return Vec::new();
    };
    let needle = format!("<GUID>{object_guid}</GUID>");
    let mut lists = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.ends_with(".xml") {
            continue;
        }
        let Ok(contents) = fs::read_to_string(entry.path()) else {
            continue;
        };
        if contents.lines().any(|line| line.contains(&needle))
            && let Some((guid, _)) = parse_list_file_name(&name)
            && !lists.contains(&guid)
        {
            lists.push(guid);
        }
    }
    lists
}

/// `LOADMENU` 66902-66915: read the `Building` GUIDs of a ConstructionCategory
/// asset from `EditorFiles/_lGlobalBuildMenu/000000 BuildMenus.xml`.
///
/// Deviation: the legacy icon-cache filter (`ICONFORID(val) = val`) is not
/// applied because the recovered distribution ships no generated PNG icons.
fn load_menu_entries(editor_files: Option<&Path>, menu_guid: &str) -> Vec<String> {
    let menu_guid = menu_guid.trim();
    if menu_guid.is_empty() {
        return Vec::new();
    }
    let Some(editor_files) = editor_files else {
        return Vec::new();
    };
    let contents = fs::read_to_string(
        editor_files
            .join("_lGlobalBuildMenu")
            .join("000000 BuildMenus.xml"),
    )
    .or_else(|_| {
        find_menu_xml(editor_files, menu_guid)
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "menu xml missing"))
    });
    let Ok(contents) = contents else {
        return Vec::new();
    };
    let Ok(doc) = Document::parse(&contents) else {
        return Vec::new();
    };
    let Some(root) = doc.root_element() else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for asset in doc.descendants_named(root, "Asset") {
        let guid = doc
            .path_text(asset, &["Values", "Standard", "GUID"])
            .map(|text| text.trim().to_owned())
            .unwrap_or_default();
        if guid != menu_guid {
            continue;
        }
        let Some(values) = doc.child(asset, "Values") else {
            continue;
        };
        let Some(list) = doc.find_path(values, &["ConstructionCategory", "BuildingList"]) else {
            continue;
        };
        for item in doc.children_named(list, "Item") {
            if let Some(building) = doc.child_text(item, "Building") {
                let building = building.trim().to_owned();
                if !building.is_empty() {
                    entries.push(building);
                }
            }
        }
        break;
    }
    entries
}

/// `_lWorkforce/xml.list` GUIDs (`FOLDERTOARRAY` 57722-57731).
fn workforce_guids(editor_files: Option<&Path>) -> Vec<String> {
    let mut guids = Vec::new();
    if let Some(editor_files) = editor_files
        && let Ok(contents) = fs::read_to_string(editor_files.join("_lWorkforce").join("xml.list"))
    {
        for line in contents.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some((guid, _)) = parse_list_file_name(line) {
                guids.push(guid);
            }
        }
    }
    if guids.is_empty() {
        for list in [
            &WORKFORCE_MODERATE[..],
            &WORKFORCE_COLONY01[..],
            &WORKFORCE_ARCTIC[..],
            &WORKFORCE_AFRICA[..],
        ] {
            guids.extend(list.iter().map(|guid| (*guid).to_owned()));
        }
    }
    guids
}

/// `CONVERTGUID` 57732-57764: convert a workforce maintenance product to
/// the first product of the selected region, or `None` (clear) for
/// multi-region selections.
fn convert_guid_for_region(guid: &str, region: &str, workforce: &[String]) -> Option<String> {
    if !workforce.iter().any(|entry| entry == guid) {
        return Some(guid.to_owned());
    }
    if region.contains(';') {
        return None;
    }
    let list: &[&str] = match region {
        "Moderate" => &WORKFORCE_MODERATE,
        "Colony01" => &WORKFORCE_COLONY01,
        "Arctic" => &WORKFORCE_ARCTIC,
        "Africa" => &WORKFORCE_AFRICA,
        _ => return Some(guid.to_owned()),
    };
    if list.contains(&guid) {
        Some(guid.to_owned())
    } else {
        Some(list[0].to_owned())
    }
}

/// `TEXTFORID` plus fallback to `Standard/Name`, catalog record name, then
/// the GUID itself.
fn display_name(
    guid: &str,
    xml_name: Option<&str>,
    record_name: &str,
    texts: &GameTexts,
) -> String {
    if texts.contains(guid) {
        let localized = texts.text_for_id(guid);
        if !localized.trim().is_empty() {
            return localized;
        }
    }
    if let Some(name) = xml_name.map(str::trim).filter(|name| !name.is_empty()) {
        return name.to_owned();
    }
    if !record_name.trim().is_empty() {
        return record_name.to_owned();
    }
    guid.to_owned()
}

/// `__LOADPUBLICXML` 60517-60526: `InfoDescription` text from the game text
/// cache, the inline `Text` asset, or the fallback text `"11143"`.
fn description_text(loaded: &LoadedCatalog, texts: &GameTexts, guid: &str) -> String {
    if texts.contains(guid) {
        let text = texts.text_for_id(guid);
        if !text.trim().is_empty() {
            return text;
        }
    }
    if let Some(node) = find_text_element(loaded, guid)
        && let Some(text) = loaded.document.text_content(node)
    {
        let text = text.trim();
        if !text.is_empty() {
            return text.to_owned();
        }
    }
    texts.text_for_id("11143")
}

/// `GETFREEGUID` 57401-57410: lowest unused mod-range GUID.  `used` plays
/// the role of `$G_USEDGUIDS` (each allocation is added to it).
///
/// With `--creator`/`--guid-registry` the registered creator range
/// (`GuidAllocator`) is preferred via `free_guid_with_extra`, reserving every
/// GUID already allocated in this session; the legacy `1400000000` scan is
/// the fallback when the range is exhausted or no allocator is configured.
fn next_free_guid(
    loaded: Option<&LoadedCatalog>,
    allocator: Option<&GuidAllocator>,
    used: &mut Vec<String>,
) -> Option<String> {
    let loaded = loaded?;
    if let Some(allocator) = allocator {
        let extra_used: Vec<u32> = used
            .iter()
            .filter_map(|guid| guid.trim().parse::<u32>().ok())
            .collect();
        let candidate = free_guid_with_extra(loaded, Some(allocator), &extra_used);
        if !used.iter().any(|guid| guid == &candidate)
            && !loaded
                .catalog
                .assets
                .iter()
                .any(|asset| asset.guid == candidate)
        {
            used.push(candidate.clone());
            return Some(candidate);
        }
    }
    let mut candidate = MOD_GUID_BASE;
    loop {
        let text = candidate.to_string();
        if !used.iter().any(|guid| guid == &text)
            && !loaded.catalog.assets.iter().any(|asset| asset.guid == text)
        {
            used.push(text.clone());
            return Some(text);
        }
        candidate += 1;
    }
}

/// `LBUILDMENULIST` row cells (columns: menu name, mode label, object name,
/// menu GUID, position GUID, flag, fallback position).
fn build_menu_cells(row: &PublicBuildMenuRow, texts: &GameTexts, lang: Lang) -> Vec<String> {
    vec![
        texts.text_for_id(&row.menu_guid),
        translate(lang, row.mode.label()),
        texts.text_for_id(&row.position_guid),
        row.menu_guid.clone(),
        row.position_guid.clone(),
        row.mode.flag().to_string(),
        row.emergency_position.to_string(),
    ]
}

/// `XMLOUTPUTTERRAINTYPE`'s ModOps envelope of `SAVEPUBLIC` (60714-60721,
/// 61050-61058) with the build-menu ModOps and companion ModOps.
fn modops_wrapper(
    guid: &str,
    asset_xml: &str,
    build_menu_xml: &str,
    companion: &[ModOpRequest],
) -> String {
    let mut output = String::new();
    output.push_str("<?xml version=\"1.0\"?>\n");
    output.push_str("<!-- Author: Pogobuckel -->\n");
    output.push_str("<ModOps>\n");
    if is_mod_guid(guid) {
        output.push_str(&format!(
            "<ModOp GUID='{PUBLIC_ANCHOR_GUID}' Type=\"addNextSibling\">\n"
        ));
    } else {
        output.push_str(&format!(
            "<ModOp GUID='{guid}' Type=\"Replace\" Path=\"/\">\n"
        ));
    }
    output.push_str(asset_xml);
    output.push('\n');
    output.push_str("</ModOp>\n");
    let menu_xml = build_menu_xml.trim();
    if !menu_xml.is_empty() {
        output.push_str(menu_xml);
        output.push('\n');
    }
    for request in companion {
        output.push_str(&request.to_xml());
        output.push('\n');
    }
    output.push_str("</ModOps>\n");
    output
}

fn set_check_state(form: &NativeForm, var: &str, state: usize) {
    if let Some(hwnd) = form.hwnd_by_var(var) {
        unsafe {
            SendMessageW(hwnd, 0x00F1 /* BM_SETCHECK */, state, 0);
        }
    }
}

fn check_state(form: &NativeForm, var: &str) -> usize {
    form.hwnd_by_var(var)
        .map(|hwnd| unsafe {
            SendMessageW(hwnd, 0x00F0 /* BM_GETCHECK */, 0, 0) as usize
        })
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Application state
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PromptAction {
    CloneObject,
    InfluenceCostType,
    HostMenuGuid,
    FallbackPosition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PostCommit {
    None,
    Costs,
    Maintenance,
    Picking,
    Upgrade,
    ModelLabel,
    PreviewMenu,
}

/// ModOps parts produced by one export (`SAVEPUBLIC` XML part).
struct ExportOutcome {
    asset_xml: String,
    build_menu_xml: String,
    menu_string: String,
    companion: Vec<ModOpRequest>,
    warnings: Vec<String>,
    changed: bool,
}

/// GUI-facing state of one bound public building.
#[derive(Clone)]
struct PublicState {
    /// Backend model + incremental baseline + new-object flag.
    editor: PublicEditor,
    /// Baseline at load time; used when exporting a clone of this asset.
    source_baseline: PublicModel,
    /// Catalog record of the loaded source asset (`None` for from-scratch).
    record_index: Option<usize>,
    /// `$INAME` displayed/edited name.
    name: String,
    /// `$IDESC` free description text.
    description: String,
    /// `$IGUID_D` description text GUID.
    description_guid: String,
    /// Text displayed in `$IDESC` right after bind / clone / export; a
    /// different `description` allocates a new description GUID on export.
    baseline_description: String,
    /// `$IMODELGUID` (resolved via `_tAll` or fallback own GUID).
    model_guid: String,
    /// `$BTMODEL` label (`TEXTFORID(model_guid)`).
    model_label: String,
    /// `$BTOBJID` cached object-id choice (GUI state; the public asset model
    /// has no ObjectId field).
    object_id: String,
    /// `$ISOUNDGUID` / `$BTSOUND` (GUI state; the public asset model has no
    /// SoundGuid field, so this is not written on export).
    sound_guid: String,
    /// `$IPICKINGASSETGUID` / `$IPICKINGASSET`.
    picking_guid: String,
    /// `$IWAREHOUSEUPGRADEGUID` / `$IWAREHOUSEUPGRADE`.
    upgrade_guid: String,
    /// `$LTARGETLIST` rows (`[TEXTFORID, GUID]`).
    effect_rows: Vec<[String; 2]>,
    /// Trigger panel state (`FINDTRIGGERS`).
    trigger: TriggerState,
    /// `$CMENUPOSITION` selection (0 before / 1 after / 2 replace).
    build_mode: MenuMode,
    /// `$SHIPYARD` grid scroll offset (vehicles index of the first cell).
    ship_start: usize,
    /// `$LASTYARDNUM` selected shipyard tile (vehicles index).
    ship_selected: Option<usize>,
    /// `$G_LASTGUID`: originally loaded GUID (model/sound default buttons).
    last_guid: String,
    /// `Standard/IconFilename` of the loaded asset (non-empty → icon button
    /// fallback artwork).
    icon_filename: String,
}

#[derive(Clone)]
struct PublicExportBundle {
    state: PublicState,
    output: String,
    modtool_data: modtool_features::export::ModToolData,
    author: String,
    is_new: bool,
    changed: bool,
    warnings: Vec<String>,
    notes: Vec<String>,
    build_menu_modops: usize,
    companion_modops: usize,
    menu_string: String,
    trigger_collector: String,
}

pub struct PublicApp {
    opts: LaunchOptions,
    resources: Resources,
    lang: Lang,
    form: NativeForm,
    loader: CatalogLoader,
    loaded: Option<LoadedCatalog>,
    texts: GameTexts,
    state: Option<PublicState>,
    current_icon: Option<String>,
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
    /// GUIDs allocated in this session (`$G_USEDGUIDS`).
    used_new_guids: Vec<String>,
    /// Registered creator GUID range (`--creator` + `--guid-registry`).
    allocator: Option<GuidAllocator>,
    /// Build-menu preview state (`$VMENUPOS`, `$G_MENUBUTTONSTART`,
    /// `$LASTBUTTONPRESSED`, `$G_MENUMODE`).
    preview_menu: String,
    preview_entries: Vec<String>,
    preview_scroll: usize,
    preview_selected: Option<usize>,
    preview_enabled: bool,
    quit: bool,
    next_editor: Option<EditorKind>,
    started: Instant,
    bound_once: bool,
    report_written: bool,
    load_error_reported: bool,
    export_status: Option<String>,
}

impl PublicApp {
    pub fn new(opts: LaunchOptions) -> Result<Self, String> {
        let resources = Resources::discover(
            opts.assets.as_deref(),
            opts.res.as_deref(),
            opts.editor_files.as_deref(),
            opts.texts.as_deref(),
            opts.modtool_dir.as_deref(),
        );
        let lang = opts.lang;
        let texts = resources.load_texts(lang).unwrap_or_default();
        let mut window = PUBLIC_WINDOW;
        window.title = APP_TITLE;
        let form = NativeForm::create(
            &window,
            PUBLIC_CONTROLS,
            app_menus(),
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
        let allocator = crate::app::guid_allocator_from_options(&opts)?;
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
            prompt: None,
            prompt_action: None,
            help_panel: None,
            model_viewer: None,
            picker_seam: PickerSeam::default(),
            quick_root_override: None,
            history: modtool_features::history::History::new(),
            export_root_override: None,
            last_create_request: None,
            used_new_guids: Vec::new(),
            allocator,
            preview_menu: String::new(),
            preview_entries: Vec::new(),
            preview_scroll: 0,
            preview_selected: None,
            preview_enabled: false,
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

    fn text_for(&self, guid: &str) -> String {
        if guid.is_empty() {
            String::new()
        } else {
            self.texts.text_for_id(guid)
        }
    }

    /// Initial control state from `PUBLIC_EDITOR` 73878-73901 and the
    /// creation-time hidden state (`UPDATEPUBLICGUI` baseline).
    fn initialise_controls(&mut self) {
        let terrain = terrain_items(self.lang);
        self.form
            .combo_set_items("$CBTERRAINTYPE", &terrain, Some(0));
        self.form.set_text("$LBAPPTITLE", "");
        // `GUICtrlSetData($CMENUPOSITION, GUI_TRANSLATE("after"))` +
        // `GUICtrlSetState($CMENUPOSITION, $GUI_CHECKED)` (73892-73893).
        self.form
            .set_text("$CMENUPOSITION", &translate(self.lang, "after"));
        set_check_state(&self.form, "$CMENUPOSITION", 1);
        // `$G_MENUMODE` starts at 1 → `$CBUILDMENUMODE` is unchecked and the
        // global becomes 3 (preview disabled) (66424-66430).
        self.form.set_checked("$CBUILDMENUMODE", false);
        self.preview_enabled = false;
        self.form
            .set_image("$BTTRIGGERBIND", &self.resources, "bt_trigger_bind_d.bmp");
        self.form
            .set_image("$BTMODELVIEW", &self.resources, "bt_modelview_d.bmp");
        let profile = PublicUiProfile::for_template("");
        self.apply_ui_profile(&profile);
        // Default host menu 25000189 (73894-73898).
        let menu = DEFAULT_BUILD_MENU_GUID.to_owned();
        self.preview_menu = menu.clone();
        self.form.set_text("$IBUILDMENUGUID", &menu);
        self.form
            .set_text("$BTBUILDMENU", &self.texts.text_for_id(&menu));
        self.preview_entries = load_menu_entries(self.resources.editor_files.as_deref(), &menu);
        self.preview_scroll = 0;
        self.preview_selected = None;
        self.render_menu_preview();
        let _ = drain_events();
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
            if let Some(deadline) = deadline
                && Instant::now() >= deadline
            {
                self.write_report();
                self.quit = true;
                break;
            }
            if !pump_messages(15) {
                break;
            }
            let events = drain_events();
            for event in events {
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
            .unwrap_or_else(|| DEFAULT_PUBLIC_GUID.to_owned())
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
                .position(|asset| asset.guid == DEFAULT_PUBLIC_GUID);
        }
        if record_index.is_none() {
            record_index = loaded.catalog.assets.iter().position(|asset| {
                PUBLIC_TEMPLATES.contains(&asset.template.as_str())
                    || PUBLIC_TEMPLATES.contains(&asset.effective_template.as_str())
                    || PublicFamily::of(&asset.template) != PublicFamily::Other
                    || PublicFamily::of(&asset.effective_template) != PublicFamily::Other
            });
        }
        match record_index {
            Some(index) => {
                if !self.load_record(index) {
                    self.form.set_text("$LBAPPTITLE", "");
                } else {
                    self.load_quick_state();
                }
            }
            None => {
                message_box(
                    self.form.hwnd,
                    &format!("No public building asset found in the catalog for GUID {requested}."),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// Bind catalog record `record_index`: `LOADPUBLICXML` 60261-60571 with
    /// the `MENUSUSING` / `GETMODELID` / `GETEFFECTLISTS` cache lookups.
    fn load_record(&mut self, record_index: usize) -> bool {
        let Some(loaded) = self.loaded.as_ref() else {
            return false;
        };
        let Some(record) = loaded.catalog.assets.get(record_index) else {
            return false;
        };
        let Some(node) = loaded.index.node_for_record(record_index, record) else {
            message_box(
                self.form.hwnd,
                &format!("no <Asset> node found for catalog record #{record_index}"),
                APP_TITLE,
                0x30,
            );
            return false;
        };
        let guid = record.guid.clone();
        let record_name = record.name.clone();
        let editor_files = self.resources.editor_files.clone();
        let mut editor = match PublicEditor::load_node(&loaded.document, node) {
            Ok(editor) => editor,
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not bind public building asset: {error}"),
                    APP_TITLE,
                    0x30,
                );
                return false;
            }
        };
        // LOADPUBLICXML 60261-60303 + load_with_lookup lookups.
        let menus = menus_using(editor_files.as_deref(), &guid);
        editor.model.build_menu = build_menu_rows_from_menus(&menus, &guid);
        editor.model.model_guid = if let Some(filename) = editor.model.model_filename.clone() {
            resolve_model_guid(editor_files.as_deref(), &filename).or_else(|| Some(guid.clone()))
        } else {
            Some(guid.clone())
        };
        let effect_ids = get_effect_lists(editor_files.as_deref(), &guid);
        editor.model.effect_lists = effect_ids.clone();
        editor.baseline = editor.model.clone();

        let mut used = std::mem::take(&mut self.used_new_guids);
        if is_mod_guid(&guid) && !used.iter().any(|entry| entry == &guid) {
            used.push(guid.clone());
        }
        let mut description_guid = editor
            .model
            .standard
            .info_description
            .clone()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .unwrap_or_default();
        let mut fresh_description = false;
        if description_guid.is_empty() {
            // __LOADPUBLICXML 60521-60525: GETFREEGUID + ADDTEXT(val, "").
            if let Some(new_guid) = next_free_guid(Some(loaded), self.allocator.as_ref(), &mut used)
            {
                description_guid = new_guid.clone();
                editor.model.standard.info_description = Some(new_guid);
                fresh_description = true;
            }
        }
        self.used_new_guids = used;

        let description = if fresh_description {
            String::new()
        } else {
            description_text(loaded, &self.texts, &description_guid)
        };
        let name = display_name(
            &guid,
            editor.model.standard.name.as_deref(),
            &record_name,
            &self.texts,
        );
        let model_guid = editor
            .model
            .model_guid
            .clone()
            .unwrap_or_else(|| guid.clone());
        let model_label = self.text_for(&model_guid);
        let picking_guid = editor.model.picking_asset.clone().unwrap_or_default();
        let upgrade_guid = editor.model.upgrade_guid.clone().unwrap_or_default();
        let effect_rows: Vec<[String; 2]> = effect_ids
            .iter()
            .map(|id| [self.text_for(id), id.clone()])
            .collect();
        let trigger = load_trigger_state(editor_files.as_deref(), &guid, &self.texts);
        let build_mode = if editor.model.build_menu.is_empty() {
            MenuMode::After
        } else {
            MenuMode::Replace
        };
        let icon_filename = editor
            .model
            .standard
            .icon_filename
            .clone()
            .unwrap_or_default();
        let source_baseline = editor.baseline.clone();
        let state = PublicState {
            editor,
            source_baseline,
            record_index: Some(record_index),
            name,
            baseline_description: description.clone(),
            description,
            description_guid,
            model_guid,
            model_label,
            object_id: String::new(),
            sound_guid: guid.clone(),
            picking_guid,
            upgrade_guid,
            effect_rows,
            trigger,
            build_mode,
            ship_start: 0,
            ship_selected: None,
            last_guid: guid,
            icon_filename,
        };
        self.current_icon = None;
        let _ = self.history.add(&state.last_guid);
        self.state = Some(state);
        self.bound_once = true;
        self.sync_form_from_model();
        self.form.set_text("$LBAPPTITLE", "");
        true
    }

    // -----------------------------------------------------------------
    // Model -> form
    // -----------------------------------------------------------------

    fn template_for_guid(&self, guid: &str) -> String {
        let Some(loaded) = self.loaded.as_ref() else {
            return String::new();
        };
        loaded
            .catalog
            .assets
            .iter()
            .find(|asset| asset.guid == guid)
            .map(|asset| {
                if asset.effective_template.is_empty() {
                    asset.template.clone()
                } else {
                    asset.effective_template.clone()
                }
            })
            .unwrap_or_default()
    }

    /// `UPDATEPUBLICGUI` 59997-60208 baseline profile (visibility, labels,
    /// warehouse-2 enable state, effect list / assembly visibility).
    fn apply_ui_profile(&self, profile: &PublicUiProfile) {
        let form = &self.form;
        let lang = self.lang;
        // Never shown by the original (`LBLWAREHOUSE4/6`, `IWAREHOUSE4/6`,
        // `CWAREHOUSE4`).
        for var in [
            "$LBLWAREHOUSE4",
            "$IWAREHOUSE4",
            "$CWAREHOUSE4",
            "$LBLWAREHOUSE6",
            "$IWAREHOUSE6",
        ] {
            form.set_visible_var(var, false);
        }
        let visibility: [(&str, bool); 52] = [
            ("$LBLWAREHOUSE1", profile.show_warehouse1),
            ("$IWAREHOUSE1", profile.show_warehouse1),
            ("$LBLWAREHOUSE2", profile.show_warehouse2),
            ("$IWAREHOUSE2", profile.show_warehouse2),
            ("$LBLWAREHOUSE3", profile.show_warehouse3),
            // Guildhouse-like templates show the label ("Allow overlapping")
            // and $CWAREHOUSE3 but never $IWAREHOUSE3 (60194-60196).
            (
                "$IWAREHOUSE3",
                profile.show_warehouse3 && !profile.show_warehouse3_checkbox,
            ),
            ("$CWAREHOUSE3", profile.show_warehouse3_checkbox),
            ("$LBLWAREHOUSEUPGRADE", profile.show_warehouse_upgrade),
            ("$IWAREHOUSEUPGRADE", profile.show_warehouse_upgrade),
            ("$IWAREHOUSENEXT", profile.show_warehouse_next),
            ("$LBLPICKINGASSET", profile.show_picking_asset),
            ("$IPICKINGASSET", profile.show_picking_asset),
            ("$IPICKINGASSETLOAD", profile.show_picking_asset_load),
            ("$PCULTURE", profile.show_culture),
            ("$EFFLABEL", profile.show_effects_label),
            (
                "$LBLFULLSATISFACTIONDISTANCE",
                profile.show_full_satisfaction_label,
            ),
            ("$IFULLSATISFACTIONDISTANCE", profile.show_full_satisfaction),
            (
                "$LBLNOSATISFACTIONDISTANCE",
                profile.show_no_satisfaction_label,
            ),
            ("$INOSATISFACTIONDISTANCE", profile.show_no_satisfaction),
            ("$LBLDISTANCE", profile.show_distance_label),
            ("$LBLRESOLVER", profile.show_resolver),
            ("$CPOLICE", profile.show_resolver),
            ("$CHOSPITAL", profile.show_resolver),
            ("$CFIRE", profile.show_resolver),
            ("$CPOLAR", profile.show_resolver),
            ("$LBLRESOLVERCOUNT", profile.show_resolver),
            ("$IRESOLVERCOUNT", profile.show_resolver),
            ("$BTINPUT1", profile.show_input1),
            ("$BTSTORAGE1", profile.show_storage1),
            ("$BTOUTPUT", profile.show_output),
            ("$LBLSERVICE1", profile.show_service_slots),
            ("$LBLSERVICE2", profile.show_service_slots),
            ("$LBLSERVICE3", profile.show_service_slots),
            ("$LBLSERVICE4", profile.show_service_slots),
            ("$LBLSERVICE5", profile.show_service_slots),
            ("$BTSERVICEDISTANCE0", profile.show_service_slots),
            ("$BTSERVICEDISTANCE1", profile.show_service_slots),
            ("$BTSERVICEDISTANCE2", profile.show_service_slots),
            ("$BTSERVICEDISTANCE3", profile.show_service_slots),
            ("$BTSERVICEDISTANCE4", profile.show_service_slots),
            ("$BTSERVICEDISTANCE5", profile.show_service_slots),
            ("$BTSERVICEVALUE0", profile.show_service_slots),
            ("$BTSERVICEVALUE1", profile.show_service_slots),
            ("$BTSERVICEVALUE2", profile.show_service_slots),
            ("$BTSERVICEVALUE3", profile.show_service_slots),
            ("$BTSERVICEVALUE4", profile.show_service_slots),
            ("$BTSERVICEVALUE5", profile.show_service_slots),
            ("$LBLOUTPUTPOWER", profile.show_output_power),
            ("$LBLOUTPUTPOWER_TEXT1", profile.show_output_power),
            ("$LBLOUTPUTPOWER_TEXT2", profile.show_output_power),
            ("$BTOUTPUTPOWER", profile.show_output_power),
            ("$BTSWITCHLANG", true),
        ];
        for (var, show) in visibility {
            form.set_visible_var(var, show);
        }
        // SHOWASSEMBLY / HIDEASSEMBLY (74772-74797).
        for var in [
            "$LBYARD",
            "$BTRESTOREYARD",
            "$BTSHIPYARDUP",
            "$BTSHIPYARDDOWN",
            "$CNEEDSPOWER",
        ] {
            form.set_visible_var(var, profile.show_assembly);
        }
        for index in 0..9 {
            form.set_visible_var(&format!("$SHIPYARD[{index}]"), profile.show_assembly);
        }
        // FARMSHOWEFFECTSLIST / FARMHIDEEFFECTSLIST (66140-66159).
        for var in [
            "$G_EFF_LABEL",
            "$BTTARGETCLEAR",
            "$BTTARGETDEL",
            "$BTTARGETDEF",
            "$BTPEEK",
            "$BTADDTARGETGROUP",
            "$BTHELPTARGETLIST",
            "$LTARGETLIST",
        ] {
            form.set_visible_var(var, !profile.hide_effect_list);
        }
        form.set_text("$EFFLABEL", &translate(lang, profile.effects_label));
        form.set_text(
            "$LBLFULLSATISFACTIONDISTANCE",
            &translate(lang, profile.label_full_satisfaction),
        );
        form.set_text(
            "$LBLNOSATISFACTIONDISTANCE",
            &translate(lang, profile.label_no_satisfaction),
        );
        form.set_text("$LBLDISTANCE", &translate(lang, profile.label_distance));
        if !profile.label_warehouse1.is_empty() {
            form.set_text("$LBLWAREHOUSE1", &translate(lang, profile.label_warehouse1));
        }
        if !profile.label_warehouse2.is_empty() {
            form.set_text("$LBLWAREHOUSE2", &translate(lang, profile.label_warehouse2));
        }
        if profile.show_warehouse3 {
            // Warehouse/pier keep the creation caption "Current tier"; only
            // Guildhouse-like templates override it with "Allow overlapping".
            let label = if profile.label_warehouse3.is_empty() {
                translate(lang, "Current tier")
            } else {
                translate(lang, profile.label_warehouse3)
            };
            form.set_text("$LBLWAREHOUSE3", &label);
        }
        // Baseline enables warehouse-2 controls; only HarborDepot /
        // DocklandStorageModule disable them (60059-60060, 60088-60091,
        // 60111-60114).
        form.set_enabled_var("$LBLWAREHOUSE2", profile.warehouse2_enabled);
        form.set_enabled_var("$IWAREHOUSE2", profile.warehouse2_enabled);
    }

    /// `XMLGETCOSTSFARMSFACTORIES` 51196-51256 cost/maintenance/influence
    /// controls.
    fn sync_costs_and_maintenance(&self, state: &PublicState) {
        let model = &state.editor.model;
        let form = &self.form;
        for index in 0..6 {
            let item = model.costs.get(index).cloned().unwrap_or_default();
            let explicit = item
                .ingredient
                .clone()
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty());
            let effective =
                effective_cost_ingredient(model.region.africa, index, &item).unwrap_or_default();
            let has_amount = item
                .amount
                .as_deref()
                .is_some_and(|value| !value.trim().is_empty());
            // Deviation: keep an explicit Ingredient visible even when the
            // legacy both-nonempty condition blanked it.
            let display_guid = if let Some(ingredient) = &explicit {
                ingredient.clone()
            } else if has_amount {
                effective
            } else {
                String::new()
            };
            let mut amount = item.amount.clone().unwrap_or_default();
            if autoit_int(&amount) == 0 {
                amount.clear();
            }
            let n = index + 1;
            form.set_text(&format!("$IINGREDIENTGUID{n}"), &display_guid);
            form.set_text(&format!("$IAMOUNT{n}"), &amount);
            form.set_image(
                &format!("$BTINGREDIENT{n}"),
                &self.resources,
                "back_factory.bmp",
            );
            let tip = if display_guid.is_empty() {
                String::new()
            } else {
                self.text_fallback(&display_guid)
            };
            form.update_tip(&format!("$BTINGREDIENT{n}"), &tip);
        }
        for index in 0..2 {
            let item = model.maintenances.get(index).cloned().unwrap_or_default();
            let product = item.product.clone().unwrap_or_default();
            let n = index + 1;
            form.set_text(&format!("$IMAINTENANCEGUID{n}"), &product);
            form.set_text(
                &format!("$IMAINTENANCEAMOUNT{n}"),
                item.amount.as_deref().unwrap_or(""),
            );
            form.set_image(
                &format!("$BTMAINTENANCE{n}"),
                &self.resources,
                "back_factory.bmp",
            );
            let tip = if product.trim().is_empty() {
                String::new()
            } else {
                self.text_fallback(&product)
            };
            form.update_tip(&format!("$BTMAINTENANCE{n}"), &tip);
        }
        form.set_text(
            "$BTCHOOSEINFLUENCECOSTTYPE",
            model.influence_cost_type.as_deref().unwrap_or(""),
        );
        form.set_text(
            "$IINFLUENCECOSTPOINTS",
            model.influence_cost_points.as_deref().unwrap_or(""),
        );
    }

    fn text_fallback(&self, guid: &str) -> String {
        self.texts.text_for_id(guid.trim())
    }

    /// Lightweight cost/maintenance refresh after an in-place edit: only the
    /// ingredient button images/tooltips change; the text inputs are left
    /// untouched so typing does not lose the caret or clear a typed "0".
    fn refresh_cost_visuals(&self, state: &PublicState) {
        let model = &state.editor.model;
        let form = &self.form;
        for index in 0..6 {
            let item = model.costs.get(index).cloned().unwrap_or_default();
            let explicit = item
                .ingredient
                .clone()
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty());
            let has_amount = item
                .amount
                .as_deref()
                .is_some_and(|value| !value.trim().is_empty());
            let display_guid = if let Some(ingredient) = &explicit {
                ingredient.clone()
            } else if has_amount {
                effective_cost_ingredient(model.region.africa, index, &item).unwrap_or_default()
            } else {
                String::new()
            };
            let n = index + 1;
            form.set_image(
                &format!("$BTINGREDIENT{n}"),
                &self.resources,
                "back_factory.bmp",
            );
            let tip = if display_guid.is_empty() {
                String::new()
            } else {
                self.text_fallback(&display_guid)
            };
            form.update_tip(&format!("$BTINGREDIENT{n}"), &tip);
        }
        for index in 0..2 {
            let item = model.maintenances.get(index).cloned().unwrap_or_default();
            let product = item.product.clone().unwrap_or_default();
            let n = index + 1;
            form.set_image(
                &format!("$BTMAINTENANCE{n}"),
                &self.resources,
                "back_factory.bmp",
            );
            let tip = if product.trim().is_empty() {
                String::new()
            } else {
                self.text_fallback(&product)
            };
            form.update_tip(&format!("$BTMAINTENANCE{n}"), &tip);
        }
    }

    /// Warehouse / landing-pier fields (`__LOADPUBLICXML` 60359-60399).
    fn sync_warehouse_refs(&self, state: &PublicState) {
        let model = &state.editor.model;
        let form = &self.form;
        let (first, second) = match model.family() {
            PublicFamily::LandingPier => (
                model.loading_speed.as_deref(),
                model.num_of_piers.as_deref(),
            ),
            PublicFamily::Warehouse => (
                model.storage_max.as_deref(),
                model.processing_queue_parallel.as_deref(),
            ),
            _ => (None, None),
        };
        form.set_text("$IWAREHOUSE1", first.unwrap_or(""));
        form.set_text("$IWAREHOUSE2", second.unwrap_or(""));
        form.set_text("$IWAREHOUSE3", model.current_tier.as_deref().unwrap_or(""));
        form.set_text("$IPICKINGASSETGUID", &state.picking_guid);
        let picking_label = if state.picking_guid.is_empty() {
            "---".to_owned()
        } else {
            self.text_fallback(&state.picking_guid)
        };
        form.set_text("$IPICKINGASSET", &picking_label);
        let picking_tip = if state.picking_guid.is_empty() {
            String::new()
        } else {
            format!(
                "{} ({})",
                self.text_fallback(&state.picking_guid),
                state.picking_guid
            )
        };
        form.update_tip("$IPICKINGASSET", &picking_tip);
        form.set_text("$IWAREHOUSEUPGRADEGUID", &state.upgrade_guid);
        let upgrade_label = if state.upgrade_guid.is_empty() {
            "---".to_owned()
        } else {
            self.text_fallback(&state.upgrade_guid)
        };
        form.set_text("$IWAREHOUSEUPGRADE", &upgrade_label);
        let upgrade_tip = if state.upgrade_guid.is_empty() {
            String::new()
        } else {
            format!(
                "{} ({})",
                self.text_fallback(&state.upgrade_guid),
                state.upgrade_guid
            )
        };
        form.update_tip("$IWAREHOUSEUPGRADE", &upgrade_tip);
    }

    /// `HANDLETRIGGERRADIO` 57322-57387: radio selection + enabled/visible
    /// target rows.
    fn set_trigger_radio_checked(&self, mode: TriggerMode) {
        for (var, radio_mode) in [
            ("$CTRIGGERTRUE", TriggerMode::Always),
            ("$CTRIGGERPOPULATION", TriggerMode::Population),
            ("$CTRIGGEROBJECT", TriggerMode::Objects),
            ("$CTRIGGERUNLOCK", TriggerMode::Unlock),
        ] {
            self.form.set_checked(var, radio_mode == mode);
        }
    }

    fn apply_trigger_mode_visuals(&self, mode: TriggerMode) {
        let form = &self.form;
        let object_controls = [
            "$BTTRIGGERUNHIDEOBJECT",
            "$BTTRIGGERUNLOCKOBJECT",
            "$ITRIGGERUNHIDEOBJECT",
            "$ITRIGGERUNLOCKOBJECT",
        ];
        let population_controls = [
            "$BTTRIGGERUNHIDEPOPULATION",
            "$BTTRIGGERUNLOCKPOPULATION",
            "$ITRIGGERUNHIDEPOPULATION",
            "$ITRIGGERUNLOCKPOPULATION",
        ];
        match mode {
            TriggerMode::Always => {
                for var in ["$LBLTRIG1", "$LBLTRIG2"]
                    .into_iter()
                    .chain(object_controls)
                    .chain(population_controls)
                {
                    form.set_enabled_var(var, false);
                }
            }
            TriggerMode::Objects => {
                for var in ["$LBLTRIG1", "$LBLTRIG2"]
                    .into_iter()
                    .chain(object_controls)
                {
                    form.set_enabled_var(var, true);
                    form.set_visible_var(var, true);
                }
                for var in population_controls {
                    form.set_visible_var(var, false);
                }
            }
            TriggerMode::Population => {
                for var in ["$LBLTRIG1", "$LBLTRIG2"]
                    .into_iter()
                    .chain(population_controls)
                {
                    form.set_enabled_var(var, true);
                    form.set_visible_var(var, true);
                }
                for var in object_controls {
                    form.set_visible_var(var, false);
                }
            }
            TriggerMode::Unlock => {
                for var in ["$LBLTRIG1", "$LBLTRIG2"]
                    .into_iter()
                    .chain(object_controls)
                {
                    form.set_enabled_var(var, true);
                }
                form.set_visible_var("$BTTRIGGERUNHIDEOBJECT", true);
                form.set_visible_var("$BTTRIGGERUNLOCKOBJECT", true);
                form.set_visible_var("$ITRIGGERUNHIDEOBJECT", false);
                form.set_visible_var("$ITRIGGERUNLOCKOBJECT", false);
                for var in population_controls {
                    form.set_visible_var(var, false);
                }
            }
        }
    }

    fn sync_trigger_values(&self, trigger: &TriggerState) {
        let pairs: [(&str, &str, &str, &TriggerTarget); 4] = [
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
        self.set_trigger_radio_checked(trigger.mode);
        self.form.set_image(
            "$BTTRIGGERBIND",
            &self.resources,
            if trigger.bind {
                "bt_trigger_bind.bmp"
            } else {
                "bt_trigger_bind_d.bmp"
            },
        );
    }

    fn sync_resolver_radios(&self, kind: ResolverKind) {
        for (var, radio_kind) in [
            ("$CHOSPITAL", ResolverKind::Hospital),
            ("$CFIRE", ResolverKind::Fire),
            ("$CPOLICE", ResolverKind::Police),
            ("$CPOLAR", ResolverKind::Arctic),
        ] {
            self.form.set_checked(var, kind == radio_kind);
        }
    }

    /// `SHIPYARDDRAW` 61486-61509 over the 3x3 `$SHIPYARD[0..8]` grid.
    fn draw_shipyard(&self, state: &PublicState) {
        let model = &state.editor.model;
        let vehicles: &[String] = model
            .shipyard
            .as_ref()
            .map(|shipyard| shipyard.vehicles.as_slice())
            .unwrap_or(&[]);
        for offset in 0..9 {
            let var = format!("$SHIPYARD[{offset}]");
            if let Some(guid) = vehicles.get(state.ship_start + offset) {
                let is_mod = is_mod_guid(guid);
                self.form.set_image(
                    &var,
                    &self.resources,
                    if is_mod {
                        "back_uncommon.bmp"
                    } else {
                        "back_factory.bmp"
                    },
                );
                self.form.set_text(&var, guid);
                let template = self.template_for_guid(guid);
                let tip = get_tip(&self.text_fallback(guid), &template, guid);
                self.form.update_tip(&var, &tip);
            } else {
                self.form
                    .set_image(&var, &self.resources, "back_factory.bmp");
                self.form.set_text(&var, "");
                self.form.update_tip(&var, "");
            }
        }
    }

    /// `SETBUILDMENUPOS` 60619-60638 + `SETBUILDMENUENTRIES` row columns.
    fn apply_build_mode_controls(&self, mode: MenuMode) {
        self.form
            .set_text("$CMENUPOSITION", &translate(self.lang, mode.label()));
        let state = match mode {
            MenuMode::Before => 0,
            MenuMode::After => 1,
            MenuMode::Replace => 2,
        };
        set_check_state(&self.form, "$CMENUPOSITION", state);
        self.form
            .set_image("$PICMENUMODE", &self.resources, mode.icon());
    }

    fn set_build_mode(&mut self, mode: MenuMode) {
        if let Some(state) = self.state.as_mut() {
            state.build_mode = mode;
        }
        self.apply_build_mode_controls(mode);
        self.render_menu_preview();
    }

    fn refresh_build_menu_listview(&self) {
        self.form.listview_clear("$LBUILDMENULIST");
        let Some(state) = self.state.as_ref() else {
            return;
        };
        for row in &state.editor.model.build_menu {
            let cells = build_menu_cells(row, &self.texts, self.lang);
            self.form.listview_add_row("$LBUILDMENULIST", &cells);
        }
    }

    fn update_build_menu_mode_cells(&self, mode: MenuMode) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        for row in 0..state.editor.model.build_menu.len() {
            self.form.listview_set_cell(
                "$LBUILDMENULIST",
                row,
                1,
                &translate(self.lang, mode.label()),
            );
            self.form
                .listview_set_cell("$LBUILDMENULIST", row, 5, &mode.flag().to_string());
        }
    }

    /// `UPDATEMENUPREVIEW` 67215-67414: 15 preview buttons, markers, arrows
    /// and the insert-object slot.
    fn render_menu_preview(&self) {
        let form = &self.form;
        let entries = &self.preview_entries;
        let len = entries.len();
        let max_scroll = len.saturating_sub(1);
        let scroll = self.preview_scroll.min(max_scroll);
        let (build_mode, current_guid, current_template, has_state) = match self.state.as_ref() {
            Some(state) => (
                state.build_mode,
                state.editor.model.guid.clone(),
                state.editor.model.template.clone(),
                true,
            ),
            None => (MenuMode::After, String::new(), String::new(), false),
        };
        let selected = self.preview_selected.filter(|index| *index < len);
        let mut slots: Vec<Option<String>> = (0..15)
            .map(|index| entries.get(scroll + index).cloned())
            .collect();
        let marker_entry: Option<usize> = selected.map(|index| match build_mode {
            MenuMode::Before => index,
            MenuMode::After => index + 1,
            MenuMode::Replace => index,
        });
        if let Some(marker) = marker_entry
            && has_state
            && self.preview_enabled
        {
            let slot = marker.saturating_sub(scroll);
            if marker >= scroll && slot < 15 {
                match build_mode {
                    MenuMode::Replace => slots[slot] = Some(current_guid.clone()),
                    MenuMode::Before | MenuMode::After => {
                        slots.insert(slot, Some(current_guid.clone()));
                        slots.truncate(15);
                    }
                }
            }
        }
        let marker_button: Option<usize> = if let Some(marker) = marker_entry {
            if marker >= scroll && marker - scroll < 15 {
                Some(marker - scroll)
            } else {
                None
            }
        } else if selected.is_none() && len > 0 && build_mode == MenuMode::After {
            // `LASTBUTTONPRESSED = 0` + mode "after" → marker on button 1.
            Some(0)
        } else {
            None
        };
        for index in 0..15 {
            let button = format!("$MENUARR[{}]", index + 1);
            let marker_var = format!("$MENUMARKERARR[{}]", index + 1);
            let chain_var = format!("$PRODCHAINMARKERARR[{}]", index + 1);
            let category_var = format!("$CONSTRUCTIONMARKERARR[{}]", index + 1);
            match slots.get(index).cloned().flatten() {
                Some(guid) => {
                    let is_mod = is_mod_guid(&guid);
                    form.set_image(
                        &button,
                        &self.resources,
                        if is_mod {
                            "back_uncommon.bmp"
                        } else {
                            "back_factory.bmp"
                        },
                    );
                    form.set_text(&button, &guid);
                    let template = if has_state && guid == current_guid {
                        current_template.clone()
                    } else {
                        self.template_for_guid(&guid)
                    };
                    let tip = get_tip(&self.text_fallback(&guid), &template, &guid);
                    form.update_tip(&button, &tip);
                    form.set_visible_var(&chain_var, template == "ProductionChain");
                    form.set_visible_var(&category_var, template == "ConstructionCategory");
                }
                None => {
                    form.set_image(&button, &self.resources, "back_button48.bmp");
                    form.set_text(&button, "");
                    form.update_tip(&button, "");
                    form.set_visible_var(&chain_var, false);
                    form.set_visible_var(&category_var, false);
                }
            }
            form.set_visible_var(&marker_var, marker_button == Some(index));
        }
        form.set_image(
            "$BTPREVMENU",
            &self.resources,
            if scroll > 0 {
                "bt_arr_left.bmp"
            } else {
                "bt_arr_left_d.bmp"
            },
        );
        form.set_image(
            "$BTNEXTMENU",
            &self.resources,
            if scroll + 15 < len {
                "bt_arr_right.bmp"
            } else {
                "bt_arr_right_d.bmp"
            },
        );
        form.set_image("$PICMENUMODE", &self.resources, build_mode.icon());
        let can_add = has_state
            && selected.is_some()
            && marker_button.is_some()
            && !self.preview_menu.is_empty();
        form.set_enabled_var("$BTADDBUILDMENU", can_add);
    }

    fn load_preview_for_menu(&mut self, menu_guid: &str, search_guid: Option<&str>) {
        let menu_guid = menu_guid.trim().to_owned();
        self.preview_menu = menu_guid.clone();
        self.preview_entries =
            load_menu_entries(self.resources.editor_files.as_deref(), &menu_guid);
        self.preview_selected = search_guid
            .and_then(|search| self.preview_entries.iter().position(|guid| guid == search));
        self.preview_scroll = match self.preview_selected {
            Some(index) if index >= 15 => index - 14,
            _ => 0,
        };
        self.form.set_text("$IBUILDMENUGUID", &menu_guid);
        self.form
            .set_text("$BTBUILDMENU", &self.texts.text_for_id(&menu_guid));
        self.render_menu_preview();
        let _ = drain_events();
    }

    /// Complete form sync (`__LOADPUBLICXML` + `UPDATEPUBLICGUI` +
    /// `RESETPUBLICSETTINGS` defaults).
    fn sync_form_from_model(&mut self) {
        let Some(state) = self.state.clone() else {
            return;
        };
        let model = &state.editor.model;
        let profile = PublicUiProfile::for_template(&model.template);
        self.apply_ui_profile(&profile);
        {
            let form = &self.form;
            // ---- Standard object ------------------------------------
            form.set_text("$IGUID", &model.guid);
            form.set_bk_color_var(
                "$IGUID",
                Some(if is_mod_guid(&model.guid) {
                    COLOR_YELLOW
                } else {
                    COLOR_BACKCOLOR
                }),
            );
            form.set_text("$IGUID_D", &state.description_guid);
            form.set_text("$INAME", &state.name);
            form.set_text("$IDESC", &state.description);
            form.set_text("$BTTEMPLATE", &model.template);
            form.set_text("$BTOBJID", &state.object_id);
            form.set_text("$BTSOUND", &self.text_fallback(&state.sound_guid));
            form.set_text("$ISOUNDGUID", &state.sound_guid);
            if !state.icon_filename.trim().is_empty() {
                form.set_image("$BTICON", &self.resources, "back_factory.bmp");
            }
            form.set_text("$IMODELGUID", &state.model_guid);
            form.set_text("$BTMODEL", &state.model_label);
            form.update_tip("$BTMODEL", &state.model_guid);

            // ---- Family picture (`__LOADPUBLICXML` 60361-60496) -----
            match profile.family {
                PublicFamily::Warehouse => {
                    let harbor = model.template.contains("HarborDepot")
                        || model.template.contains("DocklandStorageModule");
                    form.set_image(
                        "$PCULTURE",
                        &self.resources,
                        if harbor {
                            "bk_pbl_harbordepot.bmp"
                        } else {
                            "bk_pbl_warehouse.bmp"
                        },
                    );
                }
                PublicFamily::LandingPier => {
                    form.set_image("$PCULTURE", &self.resources, "bk_pbl_harbordepot.bmp");
                }
                PublicFamily::Culture => {
                    let image = match model.culture_kind {
                        CultureKind::Museum => "bk_cul_museum.bmp",
                        CultureKind::BotanicGarden => "bk_cul_botanic.bmp",
                        CultureKind::Zoo => "bk_cul_zoo.bmp",
                    };
                    form.set_image("$PCULTURE", &self.resources, image);
                }
                PublicFamily::GuildhouseLike => {
                    form.set_image("$PCULTURE", &self.resources, "bk_guildhouse.bmp");
                }
                _ => {}
            }

            // ---- Regions / terrain / decal ---------------------------
            form.set_checked("$CMODERATE", model.region.moderate);
            form.set_checked("$CCOLONY01", model.region.colony01);
            form.set_checked("$CARCTIC", model.region.arctic);
            form.set_checked("$CAFRICA", model.region.africa);
            let terrain = model.terrain.unwrap_or(TerrainType::Terrain);
            form.combo_select("$CBTERRAINTYPE", terrain.combo_index() as usize);
            form.set_checked("$CADDDECAL", model.add_decal);
            form.set_enabled_var("$CADDDECAL", terrain.is_water());

            // ---- Distances -------------------------------------------
            form.set_text(
                "$IFULLSATISFACTIONDISTANCE",
                model.full_satisfaction_distance.as_deref().unwrap_or(""),
            );
            form.set_text(
                "$INOSATISFACTIONDISTANCE",
                model.no_satisfaction_distance.as_deref().unwrap_or(""),
            );

            // ---- Output / input fields -------------------------------
            let output_guid = match profile.family {
                PublicFamily::Powerplant | PublicFamily::HeaterArctic => {
                    model.factory_input_product.as_deref()
                }
                PublicFamily::PublicService | PublicFamily::Market => {
                    model.public_service_output_product.as_deref()
                }
                _ => None,
            };
            form.set_text("$IOUTPUTGUID", output_guid.unwrap_or(""));
            form.set_text(
                "$BTINPUT1",
                model.factory_input_amount.as_deref().unwrap_or(""),
            );
            form.set_text(
                "$BTSTORAGE1",
                model.factory_input_storage.as_deref().unwrap_or(""),
            );
            form.set_image("$BTOUTPUT", &self.resources, "back_factory.bmp");
            let (power_guid, power_text1, power_text2) =
                if profile.family == PublicFamily::Powerplant {
                    match model
                        .public_service_output_product
                        .as_deref()
                        .filter(|value| !value.trim().is_empty())
                    {
                        Some(guid) => (
                            guid,
                            translate(self.lang, "PublicServiceOutputs"),
                            self.text_fallback(guid),
                        ),
                        None => ("", String::new(), String::new()),
                    }
                } else {
                    ("", String::new(), String::new())
                };
            form.set_text("$IOUTPUTPOWERGUID", power_guid);
            form.set_text("$LBLOUTPUTPOWER_TEXT1", &power_text1);
            form.set_text("$LBLOUTPUTPOWER_TEXT2", &power_text2);
            form.set_image("$BTOUTPUTPOWER", &self.resources, "back_factory.bmp");

            // ---- City institution resolver + services ---------------
            form.set_text(
                "$IRESOLVERCOUNT",
                model.resolver_unit_count.as_deref().unwrap_or("1"),
            );
            self.sync_resolver_radios(model.resolver_kind);
            for index in 0..5 {
                let n = index + 1;
                form.set_text(
                    &format!("$BTSERVICEVALUE{n}"),
                    model.services[index].value.as_deref().unwrap_or(""),
                );
                form.set_text(
                    &format!("$BTSERVICEDISTANCE{n}"),
                    model.services[index].distance.as_deref().unwrap_or(""),
                );
            }
            form.set_checked("$CWAREHOUSE3", model.overlap_none);
            form.set_checked(
                "$CNEEDSPOWER",
                model.mandatory_industrialization.unwrap_or(false),
            );

            // ---- Effect list + build-menu list -----------------------
            form.listview_clear("$LTARGETLIST");
            for row in &state.effect_rows {
                form.listview_add_row("$LTARGETLIST", row);
            }
            form.listview_clear("$LBUILDMENULIST");
            for row in &model.build_menu {
                let cells = build_menu_cells(row, &self.texts, self.lang);
                form.listview_add_row("$LBUILDMENULIST", &cells);
            }

            // ---- Costs / maintenance / warehouse / trigger / yard ----
            self.sync_costs_and_maintenance(&state);
            self.sync_warehouse_refs(&state);
            self.sync_trigger_values(&state.trigger);
            self.apply_trigger_mode_visuals(state.trigger.mode);
            self.draw_shipyard(&state);
        }
        self.apply_build_mode_controls(state.build_mode);
        self.render_menu_preview();
        let _ = drain_events();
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
            if accepted {
                self.finish_prompt(action, value);
            }
        }
    }

    fn finish_prompt(&mut self, action: Option<PromptAction>, value: String) {
        match action {
            Some(PromptAction::CloneObject) => self.finish_clone(value),
            Some(PromptAction::InfluenceCostType) => {
                let text = value.trim().to_owned();
                if let Some(state) = self.state.as_mut() {
                    state.editor.model.influence_cost_type = opt_trimmed(&text);
                }
                self.form.set_text("$BTCHOOSEINFLUENCECOSTTYPE", &text);
                let _ = drain_events();
            }
            Some(PromptAction::HostMenuGuid) => {
                let guid = value.trim().to_owned();
                self.load_preview_for_menu(&guid, None);
            }
            Some(PromptAction::FallbackPosition) => {
                let Some(row) = self.form.listview_selected("$LBUILDMENULIST") else {
                    return;
                };
                let trimmed = value.trim();
                let parsed = trimmed.parse::<i64>().unwrap_or(0);
                if let Some(state) = self.state.as_mut()
                    && let Some(entry) = state.editor.model.build_menu.get_mut(row)
                {
                    entry.emergency_position = parsed;
                }
                self.form
                    .listview_set_cell("$LBUILDMENULIST", row, 6, trimmed);
            }
            None => {}
        }
    }

    fn dispatch_main(&mut self, event: UiEvent) {
        match event {
            UiEvent::Close { window } if window == self.form.hwnd as isize => self.quit = true,
            UiEvent::Destroyed { window } if window == self.form.hwnd as isize => {
                self.quit = true;
            }
            UiEvent::Command { window, id, code } if window == self.form.hwnd as isize => {
                self.handle_command(id, code);
            }
            UiEvent::MenuCommand { window, id } if window == self.form.hwnd as isize => {
                self.handle_menu_command(id);
            }
            UiEvent::Notify { window, id, code } if window == self.form.hwnd as isize => {
                self.handle_notify(id, code);
            }
            UiEvent::ContextMenu { window, target } if window == self.form.hwnd as isize => {
                self.handle_context_menu(target);
            }
            UiEvent::Key { vk, ctrl, .. } => self.handle_key(vk, ctrl),
            _ => {}
        }
    }

    fn handle_key(&mut self, vk: u32, ctrl: bool) {
        // CHECKKEYBOARD 52123-52187.
        match vk {
            0x70 /* F1 */ => self.request_editor(EditorKind::Product),
            0x71 /* F2 */ => self.request_editor(EditorKind::Farm),
            0x72 /* F3 */ => self.request_editor(EditorKind::Factory),
            0x73 /* F4 */ => self.request_editor(EditorKind::Item),
            0x74 /* F5 */ => self.request_editor(EditorKind::Vehicle),
            0x75 /* F6 */ => self.request_editor(EditorKind::Public),
            0x76 /* F7 */ => self.switch_language(),
            0x77 /* F8 */ => self.open_xml_search_dialog(),
            0x78 /* F9 */ => self.import_object(),
            0x79 /* F10 */ => self.export(),
            0x4F /* O */ if ctrl => self.import_object(),
            0x53 /* S */ if ctrl => self.export(),
            _ => {}
        }
    }

    fn handle_notify(&mut self, id: u32, code: u32) {
        let Some(var) = self.form.var_by_control_id(id) else {
            return;
        };
        let code = code as i32;
        const NM_CLICK: i32 = -2;
        const NM_DBLCLK: i32 = -3;
        if var == "$LBUILDMENULIST" {
            if code == NM_DBLCLK {
                self.open_fallback_position_prompt();
            } else if code == NM_CLICK {
                self.on_build_menu_row_clicked();
            }
        }
    }

    fn handle_context_menu(&mut self, target: isize) {
        if target == 0 {
            return;
        }
        let Some(hwnd) = self.form.var_by_hwnd(target as HWND) else {
            return;
        };
        if hwnd == "$IRESOLVERCOUNT" {
            self.step_resolver_count(-1);
            return;
        }
        let template = self
            .state
            .as_ref()
            .map(|state| state.editor.model.template.clone())
            .unwrap_or_default();
        let command = if hwnd == "$BTFINDERCUR" {
            self.form.show_menu_at("$BTFINDERCUR", true)
        } else if hwnd == "$DEFTOOLS" {
            self.form.show_menu_at("$DEFTOOLS", true)
        } else if hwnd == "$LTARGETLIST"
            || hwnd == "$LBUILDMENULIST"
            || hwnd.starts_with("$MENUARR[")
            || hwnd == "$BTBUILDMENU"
        {
            self.form.show_menu_var("$MBUILDMENUCONTEXT", true)
        } else if hwnd.starts_with("$SHIPYARD[") && template.contains("Shipyard") {
            self.form.show_menu_var("$MPUBLICYARDCONTEXT", true)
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
    /// `<sorter>zzzTrigger` mod is written to the writable sandbox
    /// `<settings-app-root>/mod-tools/anno/mods` (deviation: the original
    /// wrote into `$GGANNOPATH\\mods`; the shipped tree and the user's game
    /// folder stay untouched).
    fn open_emergency_dialog(&mut self) {
        let mods_dir = self
            .tool_sandbox_root()
            .join("mod-tools")
            .join("anno")
            .join("mods");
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

    /// Pick one product from `#_pProducts` (QUICKLOAD mode 1).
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

    /// `$BTOBJID` over `res/cache/public_ids.cache` (`QUICKCHOICE("ID",
    /// GT("Choose"), $ARRPUBLICIDS, …)`; the public asset model has no
    /// ObjectId field, so the choice is kept in `PublicState::object_id` and
    /// the `$BTOBJID` control).
    fn pick_object_id_cache(&mut self) {
        let title1 = translate(self.lang, "Choose");
        let Some(value) = pick_id_cache(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "ID",
            &title1,
            "public_ids.cache",
            400,
            300,
        ) else {
            return;
        };
        self.form.set_text("$BTOBJID", &value);
        if let Some(state) = self.state.as_mut() {
            state.object_id = value;
        }
    }

    /// `$BTSOUND` (74282–74287): `#_tFarms;#_tFactories` → `$BTSOUND` label
    /// and `$ISOUNDGUID` (kept in `PublicState::sound_guid`).
    fn pick_sound(&mut self) {
        let title = translate(self.lang, "Choose");
        let Some(res) = pick_filter(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "",
            &title,
            "#_tFarms;#_tFactories",
            400,
            300,
        ) else {
            return;
        };
        let label = self.text_fallback(&res);
        self.form.set_text("$BTSOUND", &label);
        self.form.set_text("$ISOUNDGUID", &res);
        if let Some(state) = self.state.as_mut() {
            state.sound_guid = res;
        }
    }

    /// `$BTOUTPUT` (74256–74261): `#_pProducts` → `$IOUTPUTGUID` (committed by
    /// family through `commit_value`, like the input edit).
    fn pick_output_product(&mut self) {
        let Some(res) = self.pick_product() else {
            return;
        };
        self.form.set_text("$IOUTPUTGUID", &res);
        self.commit_value("$IOUTPUTGUID", &res, None);
    }

    /// `$BTOUTPUTPOWER` (74262–74269): `#_pProducts` →
    /// `$IOUTPUTPOWERGUID` (`PublicServiceOutputs/Item/Product`).
    fn pick_output_power_product(&mut self) {
        let Some(res) = self.pick_product() else {
            return;
        };
        self.form.set_text("$IOUTPUTPOWERGUID", &res);
        self.commit_value("$IOUTPUTPOWERGUID", &res, None);
    }

    /// `$IPICKINGASSET` (74097–74102): `_tPublicWarehouse;_tPublicMODs` →
    /// `$IPICKINGASSETGUID` and the `TEXTFORID` button label/tooltip.
    fn pick_picking_asset(&mut self) {
        let title = translate(self.lang, "Choose");
        let Some(res) = pick_filter(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "",
            &title,
            "_tPublicWarehouse;_tPublicMODs",
            400,
            300,
        ) else {
            return;
        };
        self.form.set_text("$IPICKINGASSETGUID", &res);
        self.commit_value("$IPICKINGASSETGUID", &res, None);
    }

    /// `$IWAREHOUSEUPGRADE` (74108–74113): `_tPublicWarehouse;_tPublicMODs`
    /// → `$IWAREHOUSEUPGRADEGUID` and the next-tier button label/tooltip.
    fn pick_warehouse_upgrade(&mut self) {
        let title = translate(self.lang, "Choose");
        let Some(res) = pick_filter(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "",
            &title,
            "_tPublicWarehouse;_tPublicMODs",
            400,
            300,
        ) else {
            return;
        };
        self.form.set_text("$IWAREHOUSEUPGRADEGUID", &res);
        self.commit_value("$IWAREHOUSEUPGRADEGUID", &res, None);
    }

    /// `CHECKINGREDIENTS` 66826–66874: `$BTINGREDIENT1..6` (`#_pProducts`,
    /// default amount `10`).
    fn pick_ingredient(&mut self, index: usize) {
        let Some(guid) = self.pick_product() else {
            return;
        };
        let n = index + 1;
        let amount_var = format!("$IAMOUNT{n}");
        let default_amount =
            modtool_features::editors_objects::autoit_int(&self.form.text(&amount_var)) == 0;
        self.form.set_text(&format!("$IINGREDIENTGUID{n}"), &guid);
        if default_amount {
            self.form.set_text(&amount_var, "10");
        }
        self.commit_value(&format!("$IINGREDIENTGUID{n}"), &guid, None);
        if default_amount {
            self.commit_value(&amount_var, "10", None);
        }
    }

    /// `CHECKINGREDIENTS` 66806–66825: `$BTMAINTENANCE1/2` (`#_pProducts`,
    /// default amounts `25` / `250`).
    fn pick_maintenance(&mut self, index: usize) {
        let Some(guid) = self.pick_product() else {
            return;
        };
        let guid = guid.trim().to_owned();
        let n = index + 1;
        let amount_var = format!("$IMAINTENANCEAMOUNT{n}");
        let default_amount =
            modtool_features::editors_objects::autoit_int(&self.form.text(&amount_var)) == 0;
        let fallback = if index == 0 { "25" } else { "250" };
        self.form.set_text(&format!("$IMAINTENANCEGUID{n}"), &guid);
        if default_amount {
            self.form.set_text(&amount_var, fallback);
        }
        self.commit_value(&format!("$IMAINTENANCEGUID{n}"), &guid, None);
        if default_amount {
            self.commit_value(&amount_var, fallback, None);
        }
    }

    /// `$BTADDTARGETGROUP` (74231–74238): `QUICKLOAD("", "#_lEffects", -1, 0)`
    /// appends `TEXTFORID | GUID` rows to `$LTARGETLIST`.
    fn add_target_group(&mut self) {
        let title = translate(self.lang, "Choose");
        let Some(res) = pick_filter(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "",
            &title,
            "#_lEffects",
            400,
            300,
        ) else {
            return;
        };
        let label = self.text_fallback(&res);
        self.form
            .listview_add_row("$LTARGETLIST", &[label.clone(), res.clone()]);
        if let Some(state) = self.state.as_mut() {
            state.editor.model.effect_lists.push(res.clone());
            state.effect_rows.push([label, res]);
        }
    }

    /// `$BTMODEL` (74270–74276): choose a model GUID and update `$BTMODEL`,
    /// `$IMODELGUID`, the tooltip and `PublicState`/model `model_guid`.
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
        let label = self.text_fallback(&res);
        self.form.set_text("$BTMODEL", &label);
        self.form.set_text("$IMODELGUID", &res);
        self.form.update_tip("$BTMODEL", &res);
        if let Some(state) = self.state.as_mut() {
            state.model_guid = res.clone();
            state.model_label = label;
            state.editor.model.model_guid = opt_trimmed(&res);
        }
    }

    /// `$BTMODELVIEW` (74277–74278): toggle the in-process model viewer.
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
        self.apply_trigger_mode_visuals(next.mode);
        let _ = drain_events();
    }

    /// `$BTSHOWMYITEMS` (`SHOWRELATEDITEMS`, 43780–43793): related items via
    /// `catalog_query::find_related_items` → native picker → `LOADOBJECT`.
    fn show_related_items(&mut self) {
        let Some(guid) = self
            .state
            .as_ref()
            .map(|state| state.editor.model.guid.clone())
        else {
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

    /// Tools menu `$M_IGNOREMODS` / `$BTSHOWIGNORE`: native `CREATEIGNOREGUI`
    /// (F27, 58370–58471; 67592–67593). On OK the caller refreshes the build
    /// menu (`UPDATEMENUPREVIEW`, 58463).
    fn open_ignore_mods_dialog(&mut self) {
        let options = crate::ignore_ui::IgnoreModsOptions::sandbox(
            self.form.hwnd,
            self.lang,
            &self.resources,
        );
        if crate::ignore_ui::create_ignore_gui(options, &self.resources) {
            self.refresh_after_build_menu_change();
        }
    }

    fn build_menu_writable_context(&self) -> crate::buildmenu_ui::BuildMenuContext {
        // Writable work root `target/tmp/buildmenu-ui` from `from_resources`;
        // reads use the shipped EditorFiles read-only.
        crate::buildmenu_ui::BuildMenuContext::from_resources(&self.resources, self.lang)
    }

    fn build_menu_current_guid(&self) -> String {
        self.form.text("$IGUID").trim().to_owned()
    }

    fn build_menu_current_name(&self) -> String {
        self.form.text("$INAME").trim().to_owned()
    }

    /// `$IBUILDMENUGUID`, `$MENUARR[$LASTBUTTONPRESSED]` (`$HLASTBUTTON`) and
    /// `_ISCHECKED($CMENUPOSITION)` (`0` before, `1` after, `2` replace).
    fn build_menu_host_state(&self) -> (String, String, modtool_features::buildmenu::InsertMode) {
        let host_menu = self.form.text("$IBUILDMENUGUID").trim().to_owned();
        let host_item = self.form.text("$HLASTBUTTON").trim().to_owned();
        let insert_mode = modtool_features::buildmenu::InsertMode::from_flag(i64::from(
            self.form.check_state("$CMENUPOSITION"),
        ));
        (host_menu, host_item, insert_mode)
    }

    fn refresh_after_build_menu_change(&mut self) {
        // UPDATEBUILDMENUS + UPDATEMENUPREVIEW: reload the previewed menu like
        // `$BTREFRESHMENU` does.
        let menu = self.preview_menu.clone();
        let search = self
            .preview_selected
            .and_then(|index| self.preview_entries.get(index).cloned());
        if !menu.is_empty() {
            self.load_preview_for_menu(&menu, search.as_deref());
        }
    }

    fn after_new_menu(&mut self, outcome: crate::buildmenu_ui::NewMenuOutcome) {
        // The blocking wrapper does not expose `$HASCHANGED`; refresh unless
        // the dialog refused to load the object (`NoGuid`).
        if outcome.needs_refresh(true) {
            self.refresh_after_build_menu_change();
        }
    }

    fn after_new_prod_chain(&mut self, outcome: crate::buildmenu_ui::NewProdChainOutcome) {
        if outcome.needs_refresh(true) {
            self.refresh_after_build_menu_change();
        }
    }

    /// Tools menu `$M_DEFBUILDMENU`: native `CREATEBUILDMENUGUI` (F63,
    /// 78249–78546; 52250–52251).
    fn open_build_menu_pager(&mut self) {
        let options = crate::buildmenu_ui::BuildMenuPagerOptions {
            parent: Some(self.form.hwnd),
            current_guid: self.build_menu_current_guid(),
            ..Default::default()
        };
        let _ = crate::buildmenu_ui::create_build_menu_gui(
            &self.resources,
            self.lang,
            self.build_menu_writable_context(),
            options,
        );
    }

    /// Tools menu `$M_BM_ADDSUBMENU`: `CREATENEWMENU(parent, hostMenu,
    /// hostItem, currentGuid, 0)` (71769–71770).
    fn open_build_menu_add_submenu(&mut self) {
        let (host_menu, host_item, insert_mode) = self.build_menu_host_state();
        let current_guid = self.build_menu_current_guid();
        let options = crate::buildmenu_ui::NewMenuOptions {
            parent: Some(self.form.hwnd),
            host_menu,
            host_item,
            force_guid: (!current_guid.is_empty()).then(|| current_guid.clone()),
            exclusive: false,
            new: false,
            current_guid,
            current_name: self.build_menu_current_name(),
            insert_mode,
            ..Default::default()
        };
        let outcome = crate::buildmenu_ui::create_new_menu(
            &self.resources,
            self.lang,
            self.build_menu_writable_context(),
            options,
        );
        self.after_new_menu(outcome);
    }

    /// Tools menu `$M_BM_ADDPRODCHAIN`: `CREATENEWPRODCHAIN(parent, hostMenu,
    /// hostItem, currentGuid, 0)` (71771–71772).
    fn open_build_menu_add_prod_chain(&mut self) {
        let (host_menu, host_item, insert_mode) = self.build_menu_host_state();
        let current_guid = self.build_menu_current_guid();
        let options = crate::buildmenu_ui::NewProdChainOptions {
            parent: Some(self.form.hwnd),
            host_menu,
            host_item,
            force_guid: (!current_guid.is_empty()).then(|| current_guid.clone()),
            exclusive: false,
            new: false,
            current_guid,
            current_name: self.build_menu_current_name(),
            insert_mode,
            ..Default::default()
        };
        let outcome = crate::buildmenu_ui::create_new_prod_chain(
            &self.resources,
            self.lang,
            self.build_menu_writable_context(),
            options,
        );
        self.after_new_prod_chain(outcome);
    }

    /// Tools menu `$M_BM_EDITMENU`: "Clone this menu object..." (71773–71780)
    /// → `CREATENEWPRODCHAIN(parent, host, sel, sel, 0)` for a `ProductionChain`
    /// or `CREATENEWMENU(parent, host, sel, sel, 0)` for a
    /// `ConstructionCategory` selected in the build-menu preview.
    fn open_build_menu_edit_menu(&mut self) {
        let (host_menu, host_item, insert_mode) = self.build_menu_host_state();
        if host_item.is_empty() {
            message_box(
                self.form.hwnd,
                "Select a custom menu or production-chain entry first.",
                APP_TITLE,
                0x40,
            );
            return;
        }
        let context = self.build_menu_writable_context();
        let template = context
            .assets
            .template(&host_item)
            .ok()
            .flatten()
            .unwrap_or_default();
        let current_guid = self.build_menu_current_guid();
        let current_name = self.build_menu_current_name();
        match template.as_str() {
            "ProductionChain" => {
                let options = crate::buildmenu_ui::NewProdChainOptions {
                    parent: Some(self.form.hwnd),
                    host_menu,
                    host_item: host_item.clone(),
                    force_guid: Some(host_item.clone()),
                    exclusive: false,
                    new: false,
                    current_guid,
                    current_name,
                    insert_mode,
                    ..Default::default()
                };
                let outcome = crate::buildmenu_ui::create_new_prod_chain(
                    &self.resources,
                    self.lang,
                    context,
                    options,
                );
                self.after_new_prod_chain(outcome);
            }
            "ConstructionCategory" => {
                let options = crate::buildmenu_ui::NewMenuOptions {
                    parent: Some(self.form.hwnd),
                    host_menu,
                    host_item: host_item.clone(),
                    force_guid: Some(host_item.clone()),
                    exclusive: false,
                    new: false,
                    current_guid,
                    current_name,
                    insert_mode,
                    ..Default::default()
                };
                let outcome = crate::buildmenu_ui::create_new_menu(
                    &self.resources,
                    self.lang,
                    context,
                    options,
                );
                self.after_new_menu(outcome);
            }
            _ => {}
        }
    }

    /// Tools menu `$M_BM_SUBMENUS`: `CREATENEWMENU(..., NEW = 0)` when custom
    /// menus exist, else `NEW = 1` (71781–71786; `NEWMENU_GETMODS(..., 1)`).
    fn open_build_menu_custom_submenus(&mut self) {
        let context = self.build_menu_writable_context();
        let has_custom = modtool_features::buildmenu::new_menu_get_mods(
            &context.layout,
            &context.names,
            None,
            true,
        )
        .map(|list| list.count() > 0)
        .unwrap_or(false);
        let (host_menu, host_item, insert_mode) = self.build_menu_host_state();
        let current_guid = self.build_menu_current_guid();
        let options = crate::buildmenu_ui::NewMenuOptions {
            parent: Some(self.form.hwnd),
            host_menu,
            host_item,
            force_guid: None,
            exclusive: false,
            new: !has_custom,
            current_guid,
            current_name: self.build_menu_current_name(),
            insert_mode,
            ..Default::default()
        };
        let outcome =
            crate::buildmenu_ui::create_new_menu(&self.resources, self.lang, context, options);
        self.after_new_menu(outcome);
    }

    /// Tools menu `$M_BM_PRODCHAINS`: `CREATENEWPRODCHAIN(..., NEW = 0)` when
    /// custom chains exist, else `NEW = 1` (71787–71792).
    fn open_build_menu_custom_prod_chains(&mut self) {
        let context = self.build_menu_writable_context();
        let has_custom = modtool_features::buildmenu::new_prodchains_get_mods(
            &context.layout,
            &context.names,
            None,
            true,
        )
        .map(|list| list.count() > 0)
        .unwrap_or(false);
        let (host_menu, host_item, insert_mode) = self.build_menu_host_state();
        let current_guid = self.build_menu_current_guid();
        let options = crate::buildmenu_ui::NewProdChainOptions {
            parent: Some(self.form.hwnd),
            host_menu,
            host_item,
            force_guid: None,
            exclusive: false,
            new: !has_custom,
            current_guid,
            current_name: self.build_menu_current_name(),
            insert_mode,
            ..Default::default()
        };
        let outcome = crate::buildmenu_ui::create_new_prod_chain(
            &self.resources,
            self.lang,
            context,
            options,
        );
        self.after_new_prod_chain(outcome);
    }

    /// Tools menu `$M_BM_DELCUSTOMMENU`: `DELCUSTOMMENU($ID)` (52340–52362,
    /// 71767–71768) removes the selected entry from the custom host menus.
    fn open_build_menu_delete_custom(&mut self) {
        let (host_menu, host_item, _) = self.build_menu_host_state();
        if host_item.is_empty() {
            message_box(
                self.form.hwnd,
                "Select a custom menu entry first.",
                APP_TITLE,
                0x40,
            );
            return;
        }
        let context = self.build_menu_writable_context();
        match modtool_features::buildmenu::delete_custom_menu(
            &context.layout,
            &host_menu,
            &host_item,
        ) {
            Ok(report) => {
                if report.chains_updated || report.menus_updated {
                    self.refresh_after_build_menu_change();
                }
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not remove the custom menu entry: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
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
    /// this editor's quick files and load the Public record.
    fn load_search_result_guid(&mut self, guid: &str) {
        let guid = guid.trim();
        if guid.is_empty() {
            return;
        }
        if let Some(kind) = crate::app::cross_editor_kind_for_guid(
            self.loaded.as_ref(),
            self.resources.editor_files.as_deref(),
            guid,
            EditorKind::Public,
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
        let _ = crate::app::clear_quick_kind(&workspace, crate::quicksave::QuickSaveKind::Public);
        let index = self.loaded.as_ref().and_then(|loaded| {
            loaded
                .catalog
                .assets
                .iter()
                .position(|asset| asset.guid == guid)
        });
        match index {
            Some(index) => {
                let _ = self.load_record(index);
            }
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
        let state = self.state.as_ref()?;
        let icon = state.icon_filename.trim();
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
            self.form.update_tip("$BTICON", &icon);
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
            .map(|state| state.editor.model.guid.clone())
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
            "$M_DEFBUILDMENU" => self.open_build_menu_pager(),
            "$M_BM_ADDSUBMENU" => self.open_build_menu_add_submenu(),
            "$M_BM_ADDPRODCHAIN" => self.open_build_menu_add_prod_chain(),
            "$M_BM_EDITMENU" => self.open_build_menu_edit_menu(),
            "$M_BM_SUBMENUS" => self.open_build_menu_custom_submenus(),
            "$M_BM_PRODCHAINS" => self.open_build_menu_custom_prod_chains(),
            "$M_BM_DELCUSTOMMENU" => self.open_build_menu_delete_custom(),
            "$YARDMENULEFT" | "$YARDMENURIGHT" | "$YARDMENUADD" | "$YARDMENUREMOVE"
            | "$YARDMENURESET" => self.handle_yard_menu(var),
            _ => {}
        }
    }

    fn handle_yard_menu(&mut self, var: &str) {
        // The legacy loop only handled the yard menu when `$BTTEMPLATE`
        // equalled "Shipyard"; the port accepts any Shipyard-family template.
        let is_shipyard = self
            .state
            .as_ref()
            .is_some_and(|state| state.editor.model.template.contains("Shipyard"));
        if !is_shipyard {
            return;
        }
        match var {
            "$YARDMENULEFT" => self.move_yard_vehicle(-1),
            "$YARDMENURIGHT" => self.move_yard_vehicle(1),
            "$YARDMENUADD" => self.add_yard_vehicle(),
            "$YARDMENUREMOVE" => self.remove_yard_vehicle(),
            "$YARDMENURESET" => self.reset_yard(),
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
                self.commit_value(var, &value, None);
            }
            1 => {
                // CBN_SELCHANGE
                self.handle_combo(var);
            }
            0 => self.handle_click(var),
            _ => {}
        }
    }

    fn handle_combo(&mut self, var: &str) {
        if var == "$CBTERRAINTYPE" {
            let select = self.form.combo_selected("$CBTERRAINTYPE").unwrap_or(0);
            let terrain = TerrainType::from_combo_index(select as i64);
            if let Some(state) = self.state.as_mut() {
                state.editor.model.terrain = Some(terrain);
            }
            // UPDATEDECALOPTION 67449-67456: only the enabled state changes.
            self.form.set_enabled_var("$CADDDECAL", terrain.is_water());
        }
    }

    fn handle_click(&mut self, var: &str) {
        if var.starts_with("$MENUARR[") {
            let index = var
                .trim_start_matches("$MENUARR[")
                .trim_end_matches(']')
                .parse::<usize>()
                .unwrap_or(0);
            if (1..=15).contains(&index) {
                self.select_preview_entry(index - 1);
            }
            return;
        }
        if var.starts_with("$SHIPYARD[") {
            let slot = var
                .trim_start_matches("$SHIPYARD[")
                .trim_end_matches(']')
                .parse::<usize>()
                .unwrap_or(usize::MAX);
            if slot < 9 {
                self.select_shipyard_cell(slot);
            }
            return;
        }
        match var {
            "$DEFEXPORT" => self.export(),
            "$DEFCANCEL" => {
                self.save_quick_state();
                self.quit = true;
            }
            "$BTMINIMIZE" => self.form.minimize(),
            "$BTSWITCHLANG" => self.switch_language(),
            "$BTRELOAD" => self.reload(),
            "$BTHELP" => self.open_help("#publiceditor"),
            "$BTHELPTRIGGER" => self.open_help("#trigger"),
            "$BTHELPTARGETLIST" => self.open_help("#targets"),
            "$BTHELPBUILDMENU" => self.open_help("#buildmenu"),
            "$BTINFOREGION" => self.open_help("#Region"),
            "$BTONLINEHELPBUILDMENU" => self.open_url(ONLINE_BUILD_MENU_URL),
            "$DEFPRODUCT" => self.request_editor(EditorKind::Product),
            "$DEFFARM" => self.request_editor(EditorKind::Farm),
            "$DEFFACTORY" => self.request_editor(EditorKind::Factory),
            "$DEFITEM" => self.request_editor(EditorKind::Item),
            "$DEFVEHICLE" => self.request_editor(EditorKind::Vehicle),
            "$DEFPUBLIC" => {}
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
            "$BTEXTRAS" | "$MAINFACTORYCHECK" | "$CBTERRAINTYPE" | "$CBREGION" | "$IGUID" => {}
            "$BTGETFRESHGUID" => self.open_clone_prompt(),
            "$BTICON" => self.open_icon_chooser_dialog(),
            "$BTOBJID" => self.pick_object_id_cache(),
            "$BTSHOWMYITEMS" => self.show_related_items(),
            "$BTMODEL" => self.pick_model_dialog(),
            "$BTMODELVIEW" => self.toggle_model_viewer(),
            "$BTMODELDEF" => self.reset_model_guid(),
            "$BTSOUND" => self.pick_sound(),
            "$BTSOUNDDEF" => self.reset_sound_guid(),
            "$BTOUTPUT" => self.pick_output_product(),
            "$BTOUTPUTPOWER" => self.pick_output_power_product(),
            "$IPICKINGASSET" => self.pick_picking_asset(),
            "$IPICKINGASSETLOAD" => self.load_referenced_asset("$IPICKINGASSETGUID"),
            "$IWAREHOUSEUPGRADE" => self.pick_warehouse_upgrade(),
            "$IWAREHOUSENEXT" => self.load_referenced_asset("$IWAREHOUSEUPGRADEGUID"),
            "$BTCHOOSEINFLUENCECOSTTYPE" => {
                let default = self.form.text("$BTCHOOSEINFLUENCECOSTTYPE");
                let message = translate(self.lang, "Influence Cost Type");
                self.open_prompt(&message, &default, PromptAction::InfluenceCostType);
            }
            "$BTINGREDIENT1" | "$BTINGREDIENT2" | "$BTINGREDIENT3" | "$BTINGREDIENT4"
            | "$BTINGREDIENT5" | "$BTINGREDIENT6" => {
                if let Some(index) = var
                    .trim_start_matches("$BTINGREDIENT")
                    .parse::<usize>()
                    .ok()
                    .filter(|index| (1..=6).contains(index))
                {
                    self.pick_ingredient(index - 1);
                }
            }
            "$BTMAINTENANCE1" | "$BTMAINTENANCE2" => {
                if let Some(index) = var
                    .trim_start_matches("$BTMAINTENANCE")
                    .parse::<usize>()
                    .ok()
                    .filter(|index| (1..=2).contains(index))
                {
                    self.pick_maintenance(index - 1);
                }
            }
            "$BTADDTARGETGROUP" => self.add_target_group(),
            "$BTTARGETCLEAR" => {
                self.form.listview_clear("$LTARGETLIST");
                if let Some(state) = self.state.as_mut() {
                    state.effect_rows.clear();
                    state.editor.model.effect_lists.clear();
                }
            }
            "$BTTARGETDEL" => {
                if self.form.listview_selected("$LTARGETLIST").is_some() {
                    self.form.listview_delete_selected("$LTARGETLIST");
                    let count = self.form.listview_count("$LTARGETLIST");
                    let mut rows = Vec::with_capacity(count);
                    for row in 0..count {
                        rows.push([
                            self.form.listview_cell("$LTARGETLIST", row, 0),
                            self.form.listview_cell("$LTARGETLIST", row, 1),
                        ]);
                    }
                    if let Some(state) = self.state.as_mut() {
                        state.editor.model.effect_lists =
                            rows.iter().map(|row| row[1].clone()).collect();
                        state.effect_rows = rows;
                    }
                }
            }
            "$BTTARGETDEF" => self.refresh_effect_rows(),
            "$BTPEEK" => self.peek_target_list(),
            "$BTREMOVEBUILDMENU" => self.build_menu_remove_selected(),
            "$BTREMOVEALLBUILDMENU" => self.build_menu_clear(),
            "$BTADDBUILDMENU" => self.build_menu_add_selected(),
            "$BTBUILDMENU" => {
                let default = self.preview_menu.clone();
                let message = "Host menu GUID".to_owned();
                self.open_prompt(&message, &default, PromptAction::HostMenuGuid);
            }
            "$PICMENUMODE" => {
                let Some(state) = self.state.as_ref() else {
                    return;
                };
                let mode = state.build_mode.next();
                self.set_build_mode(mode);
            }
            "$CMENUPOSITION" => {
                // The 3-state style in the generated spec is normalized to
                // BS_GROUPBOX by NativeForm's forced checkbox bits, so the
                // mode is tracked in the state and cycled here (the caption
                // and PICMENUMODE image still update like SETBUILDMENUPOS).
                if let Some(state) = self.state.as_ref() {
                    let mode = state.build_mode.next();
                    self.set_build_mode(mode);
                }
            }
            "$CBUILDMENUMODE" => {
                self.preview_enabled = self.form.is_checked("$CBUILDMENUMODE");
                self.form
                    .set_bk_color_var("$CBUILDMENUMODE", Some(COLOR_BACKCOLOR));
                self.render_menu_preview();
            }
            "$BTPREVMENU" => {
                if self.preview_scroll > 0 {
                    self.preview_scroll -= 1;
                    self.render_menu_preview();
                }
            }
            "$BTNEXTMENU" => {
                if self.preview_scroll + 15 < self.preview_entries.len() {
                    self.preview_scroll += 1;
                    self.render_menu_preview();
                }
            }
            "$BTREFRESHMENU" => {
                // UPDATEBUILDMENUS + UPDATEMENUPREVIEW: re-read BuildMenus.xml.
                let menu = self.preview_menu.clone();
                let search = self
                    .preview_selected
                    .and_then(|index| self.preview_entries.get(index).cloned());
                self.load_preview_for_menu(&menu, search.as_deref());
            }
            "$BTSHOWIGNORE" => self.open_ignore_mods_dialog(),
            "$BTTRIGGERBIND" => {
                if let Some(state) = self.state.as_mut() {
                    state.trigger.bind = !state.trigger.bind;
                    let file = if state.trigger.bind {
                        "bt_trigger_bind.bmp"
                    } else {
                        "bt_trigger_bind_d.bmp"
                    };
                    self.form.set_image("$BTTRIGGERBIND", &self.resources, file);
                }
            }
            "$BTIMPORTTRIGGER" => self.import_trigger(),
            "$BTFINDTRIGGER" => self.find_triggers(),
            "$BTTRIGGERUNHIDEPOPULATION"
            | "$BTTRIGGERUNLOCKPOPULATION"
            | "$BTTRIGGERUNHIDEOBJECT"
            | "$BTTRIGGERUNLOCKOBJECT" => self.pick_trigger_target_into(var),
            "$CTRIGGERTRUE" | "$CTRIGGERPOPULATION" | "$CTRIGGEROBJECT" | "$CTRIGGERUNLOCK" => {
                self.handle_trigger_radio(var);
            }
            "$CHOSPITAL" | "$CFIRE" | "$CPOLICE" | "$CPOLAR" => self.handle_resolver_radio(var),
            "$CADDDECAL" | "$CWAREHOUSE3" | "$CNEEDSPOWER" => {
                self.commit_value(var, "", None);
            }
            "$CMODERATE" | "$CCOLONY01" | "$CARCTIC" | "$CAFRICA" => {
                self.commit_value(var, "", None);
                self.convert_region();
            }
            "$BTRESTOREYARD" => self.reset_yard(),
            "$BTSHIPYARDUP" => self.scroll_shipyard(-1),
            "$BTSHIPYARDDOWN" => self.scroll_shipyard(1),
            "$IRESOLVERCOUNT" => self.step_resolver_count(1),
            _ => {}
        }
    }

    fn handle_trigger_radio(&mut self, var: &str) {
        if !self.form.is_checked(var) {
            return;
        }
        let mode = match var {
            "$CTRIGGERPOPULATION" => TriggerMode::Population,
            "$CTRIGGEROBJECT" => TriggerMode::Objects,
            "$CTRIGGERUNLOCK" => TriggerMode::Unlock,
            _ => TriggerMode::Always,
        };
        let resolver_kind = if let Some(state) = self.state.as_mut() {
            state.trigger.mode = mode;
            state.editor.model.resolver_kind
        } else {
            ResolverKind::None
        };
        self.set_trigger_radio_checked(mode);
        self.apply_trigger_mode_visuals(mode);
        // Radios share no WS_GROUP in the generated spec; restore the
        // resolver group selection that Win32 may have cleared.
        self.sync_resolver_radios(resolver_kind);
    }

    fn handle_resolver_radio(&mut self, var: &str) {
        if !self.form.is_checked(var) {
            return;
        }
        let kind = match var {
            "$CHOSPITAL" => ResolverKind::Hospital,
            "$CFIRE" => ResolverKind::Fire,
            "$CPOLICE" => ResolverKind::Police,
            "$CPOLAR" => ResolverKind::Arctic,
            _ => return,
        };
        let trigger_mode = if let Some(state) = self.state.as_mut() {
            state.editor.model.resolver_kind = kind;
            state.editor.model.resolver_unit = kind.resolver_unit().map(str::to_owned);
            state.trigger.mode
        } else {
            TriggerMode::Always
        };
        self.sync_resolver_radios(kind);
        self.set_trigger_radio_checked(trigger_mode);
    }

    fn step_resolver_count(&mut self, delta: i64) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        let current = autoit_int(&self.form.text("$IRESOLVERCOUNT"));
        let value = (current + delta).clamp(1, 5).to_string();
        state.editor.model.resolver_unit_count = Some(value.clone());
        self.form.set_text("$IRESOLVERCOUNT", &value);
        let _ = drain_events();
    }

    fn commit_value(&mut self, var: &str, value: &str, checked: Option<bool>) {
        let Some(mut state) = self.state.clone() else {
            return;
        };
        let checked = checked.unwrap_or_else(|| self.form.is_checked(var));
        let mut post = PostCommit::None;
        {
            let text = value.trim();
            match var {
                "$INAME" => {
                    state.name = value.to_owned();
                    state.editor.model.standard.name = opt_trimmed(value);
                }
                "$IDESC" => state.description = value.to_owned(),
                "$IGUID_D" => {
                    state.description_guid = text.to_owned();
                    state.editor.model.standard.info_description = opt_trimmed(value);
                }
                "$IRESOLVERCOUNT" => state.editor.model.resolver_unit_count = opt_trimmed(value),
                "$IFULLSATISFACTIONDISTANCE" => {
                    state.editor.model.full_satisfaction_distance = opt_trimmed(value);
                }
                "$INOSATISFACTIONDISTANCE" => {
                    let parsed = opt_trimmed(value);
                    state.editor.model.no_satisfaction_distance = parsed.clone();
                    if state.editor.model.family() == PublicFamily::Powerplant {
                        state.editor.model.industrialization_distance = parsed;
                    }
                }
                "$BTINPUT1" => state.editor.model.factory_input_amount = opt_trimmed(value),
                "$BTSTORAGE1" => state.editor.model.factory_input_storage = opt_trimmed(value),
                "$IOUTPUTGUID" => match state.editor.model.family() {
                    PublicFamily::Powerplant | PublicFamily::HeaterArctic => {
                        state.editor.model.factory_input_product = opt_trimmed(value);
                    }
                    PublicFamily::PublicService | PublicFamily::Market => {
                        state.editor.model.public_service_output_product = opt_trimmed(value);
                    }
                    _ => {}
                },
                "$IOUTPUTPOWERGUID" => {
                    state.editor.model.public_service_output_product = opt_trimmed(value);
                }
                "$IINFLUENCECOSTPOINTS" => {
                    state.editor.model.influence_cost_points = opt_trimmed(value)
                }
                "$IWAREHOUSE1" => match state.editor.model.family() {
                    PublicFamily::LandingPier => {
                        state.editor.model.loading_speed = opt_trimmed(value)
                    }
                    PublicFamily::Warehouse => state.editor.model.storage_max = opt_trimmed(value),
                    _ => {}
                },
                "$IWAREHOUSE2" => match state.editor.model.family() {
                    PublicFamily::LandingPier => {
                        state.editor.model.num_of_piers = opt_trimmed(value)
                    }
                    PublicFamily::Warehouse => {
                        state.editor.model.processing_queue_parallel = opt_trimmed(value);
                    }
                    _ => {}
                },
                "$IWAREHOUSE3" => {
                    if state.editor.model.family().is_warehouse_family() {
                        state.editor.model.current_tier = opt_trimmed(value);
                    }
                }
                "$IPICKINGASSETGUID" => {
                    state.editor.model.picking_asset =
                        opt_trimmed(value).filter(|entry| autoit_int(entry) > 0);
                    post = PostCommit::Picking;
                }
                "$IWAREHOUSEUPGRADEGUID" => {
                    let is_warehouse = state.editor.model.family().is_warehouse_family();
                    state.editor.model.upgrade_guid =
                        opt_trimmed(value).filter(|entry| autoit_int(entry) > 0 && is_warehouse);
                    post = PostCommit::Upgrade;
                }
                "$IWAREHOUSE4" | "$IWAREHOUSE6" => {}
                "$IAMOUNT1" | "$IAMOUNT2" | "$IAMOUNT3" | "$IAMOUNT4" | "$IAMOUNT5"
                | "$IAMOUNT6" => {
                    let index = var
                        .trim_start_matches("$IAMOUNT")
                        .parse::<usize>()
                        .unwrap_or(1)
                        - 1;
                    commit_cost_amount(&mut state.editor.model, index, value);
                    post = PostCommit::Costs;
                }
                "$IINGREDIENTGUID1" | "$IINGREDIENTGUID2" | "$IINGREDIENTGUID3"
                | "$IINGREDIENTGUID4" | "$IINGREDIENTGUID5" | "$IINGREDIENTGUID6" => {
                    let index = var
                        .trim_start_matches("$IINGREDIENTGUID")
                        .parse::<usize>()
                        .unwrap_or(1)
                        - 1;
                    if state.editor.model.costs.len() <= index {
                        state
                            .editor
                            .model
                            .costs
                            .resize(index + 1, CostItem::default());
                    }
                    state.editor.model.costs[index].ingredient = opt_trimmed(value);
                    post = PostCommit::Costs;
                }
                "$IMAINTENANCEAMOUNT1" | "$IMAINTENANCEAMOUNT2" => {
                    let index = var
                        .trim_start_matches("$IMAINTENANCEAMOUNT")
                        .parse::<usize>()
                        .unwrap_or(1)
                        - 1;
                    commit_maintenance_amount(&mut state.editor.model, index, value);
                    post = PostCommit::Maintenance;
                }
                "$IMAINTENANCEGUID1" | "$IMAINTENANCEGUID2" => {
                    let index = var
                        .trim_start_matches("$IMAINTENANCEGUID")
                        .parse::<usize>()
                        .unwrap_or(1)
                        - 1;
                    commit_maintenance_guid(&mut state.editor.model, index, value);
                    post = PostCommit::Maintenance;
                }
                "$IMODELGUID" => {
                    state.model_guid = text.to_owned();
                    state.editor.model.model_guid = opt_trimmed(value);
                    post = PostCommit::ModelLabel;
                }
                "$IBUILDMENUGUID" => {
                    self.preview_menu = text.to_owned();
                    post = PostCommit::PreviewMenu;
                }
                // ---- Trigger target inputs ---------------------------
                "$ITRIGGERUNHIDEPOPULATION" => {
                    state.trigger.unhide_population.amount = text.to_owned();
                }
                "$ITRIGGERUNLOCKPOPULATION" => {
                    state.trigger.unlock_population.amount = text.to_owned();
                }
                "$ITRIGGERUNHIDEOBJECT" => {
                    state.trigger.unhide_object.amount = text.to_owned();
                }
                "$ITRIGGERUNLOCKOBJECT" => {
                    state.trigger.unlock_object.amount = text.to_owned();
                }
                "$ITRIGGERUNHIDEPOPULATIONGUID" => {
                    state.trigger.unhide_population.guid = text.to_owned();
                }
                "$ITRIGGERUNLOCKPOPULATIONGUID" => {
                    state.trigger.unlock_population.guid = text.to_owned();
                }
                "$ITRIGGERUNHIDEOBJECTGUID" => {
                    state.trigger.unhide_object.guid = text.to_owned();
                }
                "$ITRIGGERUNLOCKOBJECTGUID" => {
                    state.trigger.unlock_object.guid = text.to_owned();
                }
                // ---- Region / flag checkboxes ------------------------
                "$CMODERATE" => state.editor.model.region.moderate = checked,
                "$CCOLONY01" => state.editor.model.region.colony01 = checked,
                "$CARCTIC" => state.editor.model.region.arctic = checked,
                "$CAFRICA" => state.editor.model.region.africa = checked,
                "$CADDDECAL" => state.editor.model.add_decal = checked,
                "$CWAREHOUSE3" => state.editor.model.overlap_none = checked,
                "$CNEEDSPOWER" => state.editor.model.mandatory_industrialization = Some(checked),
                _ => {}
            }
        }
        if var == "$IPICKINGASSETGUID" {
            state.picking_guid = state.editor.model.picking_asset.clone().unwrap_or_default();
        }
        if var == "$IWAREHOUSEUPGRADEGUID" {
            state.upgrade_guid = state.editor.model.upgrade_guid.clone().unwrap_or_default();
        }
        self.state = Some(state);
        match post {
            PostCommit::None => {}
            PostCommit::Costs | PostCommit::Maintenance => {
                if let Some(state) = self.state.as_ref() {
                    self.refresh_cost_visuals(state);
                }
            }
            PostCommit::Picking => self.refresh_picking_ui(),
            PostCommit::Upgrade => self.refresh_upgrade_ui(),
            PostCommit::ModelLabel => {
                if let Some(state) = self.state.as_ref() {
                    self.form.set_text("$IMODELGUID", &state.model_guid);
                    self.form.set_text("$BTMODEL", &state.model_label);
                    self.form.update_tip("$BTMODEL", &state.model_guid);
                }
                let _ = drain_events();
            }
            PostCommit::PreviewMenu => {
                let menu = self.preview_menu.clone();
                self.load_preview_for_menu(&menu, None);
            }
        }
    }

    fn refresh_picking_ui(&mut self) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let guid = state.picking_guid.clone();
        let label = if guid.is_empty() {
            "---".to_owned()
        } else {
            self.text_fallback(&guid)
        };
        self.form.set_text("$IPICKINGASSET", &label);
        let tip = if guid.is_empty() {
            String::new()
        } else {
            format!("{} ({})", self.text_fallback(&guid), guid)
        };
        self.form.update_tip("$IPICKINGASSET", &tip);
    }

    fn refresh_upgrade_ui(&mut self) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let guid = state.upgrade_guid.clone();
        let label = if guid.is_empty() {
            "---".to_owned()
        } else {
            self.text_fallback(&guid)
        };
        self.form.set_text("$IWAREHOUSEUPGRADE", &label);
        let tip = if guid.is_empty() {
            String::new()
        } else {
            format!("{} ({})", self.text_fallback(&guid), guid)
        };
        self.form.update_tip("$IWAREHOUSEUPGRADE", &tip);
    }

    /// `CONVERTREGION` 57765-57886: region checkbox conversion of workforce
    /// maintenance products and Timber/Bricks material swaps.
    fn convert_region(&mut self) {
        let Some(mut state) = self.state.clone() else {
            return;
        };
        let workforce = workforce_guids(self.resources.editor_files.as_deref());
        let region = state.editor.model.region.to_legacy();
        let maintenance_len = state.editor.model.maintenances.len().min(2);
        for index in 0..maintenance_len {
            let Some(old) = state.editor.model.maintenances[index]
                .product
                .clone()
                .filter(|value| !value.trim().is_empty())
            else {
                continue;
            };
            match convert_guid_for_region(&old, &region, &workforce) {
                Some(new) if new != old => {
                    state.editor.model.maintenances[index].product = Some(new);
                    state.editor.model.maintenances[index].inactive_amount = None;
                }
                None => {
                    state.editor.model.maintenances[index] = MaintenanceItem::default();
                }
                _ => {}
            }
        }
        while state.editor.model.maintenances.last().is_some_and(|item| {
            item.product.is_none() && item.amount.is_none() && item.inactive_amount.is_none()
        }) {
            state.editor.model.maintenances.pop();
        }
        let africa = state.editor.model.region.africa;
        let cost_len = state.editor.model.costs.len().min(6);
        for index in 0..cost_len {
            let Some(old) = state.editor.model.costs[index].ingredient.clone() else {
                continue;
            };
            let new = match old.trim() {
                "114356" if !africa => Some("1010196"),
                "1010196" if africa => Some("114356"),
                "114402" if !africa => Some("1010205"),
                "1010205" if africa => Some("114402"),
                _ => None,
            };
            if let Some(new) = new {
                state.editor.model.costs[index].ingredient = Some(new.to_owned());
            }
        }
        self.state = Some(state);
        self.sync_form_from_model();
    }

    // -----------------------------------------------------------------
    // Build-menu preview interactions
    // -----------------------------------------------------------------

    fn on_build_menu_row_clicked(&mut self) {
        let Some(row) = self.form.listview_selected("$LBUILDMENULIST") else {
            return;
        };
        let Some(entry) = self
            .state
            .as_ref()
            .and_then(|state| state.editor.model.build_menu.get(row).cloned())
        else {
            return;
        };
        self.load_preview_for_menu(&entry.menu_guid, Some(&entry.position_guid));
    }

    fn open_fallback_position_prompt(&mut self) {
        let Some(row) = self.form.listview_selected("$LBUILDMENULIST") else {
            return;
        };
        let default = self.form.listview_cell("$LBUILDMENULIST", row, 6);
        if default.is_empty() {
            return;
        }
        let message = "Enter fallback position".to_owned();
        self.open_prompt(&message, &default, PromptAction::FallbackPosition);
    }

    fn build_menu_add_selected(&mut self) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let menu_guid = self.preview_menu.trim().to_owned();
        if menu_guid.is_empty() {
            return;
        }
        let index = self.preview_selected.unwrap_or(0);
        let Some(building_guid) = self.preview_entries.get(index).cloned() else {
            return;
        };
        // CHECKBUILDMENU 67626: `TEXTFORID(BMPOS) <> BMPOS` skips entries
        // without a localized name.
        if !self.texts.contains(&building_guid) {
            return;
        }
        let row = PublicBuildMenuRow {
            menu_guid: menu_guid.clone(),
            position_guid: building_guid,
            mode: state.build_mode,
            emergency_position: (index + 1) as i64,
        };
        if let Some(state) = self.state.as_mut() {
            if let Some(position) = state
                .editor
                .model
                .build_menu
                .iter()
                .position(|existing| existing.menu_guid == menu_guid)
            {
                state.editor.model.build_menu.remove(position);
            }
            state.editor.model.build_menu.push(row);
        }
        self.refresh_build_menu_listview();
        self.render_menu_preview();
    }

    fn build_menu_remove_selected(&mut self) {
        let Some(selected) = self.form.listview_selected("$LBUILDMENULIST") else {
            return;
        };
        if let Some(state) = self.state.as_mut()
            && selected < state.editor.model.build_menu.len()
        {
            state.editor.model.build_menu.remove(selected);
        }
        self.refresh_build_menu_listview();
        if self.form.listview_count("$LBUILDMENULIST") > 0 {
            self.form.listview_select("$LBUILDMENULIST", 0);
        }
        self.render_menu_preview();
    }

    fn build_menu_clear(&mut self) {
        if let Some(state) = self.state.as_mut() {
            state.editor.model.build_menu.clear();
        }
        self.form.listview_clear("$LBUILDMENULIST");
        self.render_menu_preview();
    }

    fn select_preview_entry(&mut self, button_index: usize) {
        let var = format!("$MENUARR[{}]", button_index + 1);
        let clicked = self.form.text(&var);
        if clicked.is_empty() {
            return;
        }
        if let Some(position) = self
            .preview_entries
            .iter()
            .position(|guid| guid == &clicked)
        {
            self.preview_selected = Some(position);
            self.form.set_text("$HLASTBUTTON", &clicked);
            self.render_menu_preview();
            let _ = drain_events();
        }
    }

    // -----------------------------------------------------------------
    // Shipyard assembly grid
    // -----------------------------------------------------------------

    fn select_shipyard_cell(&mut self, slot: usize) {
        let selected = {
            let Some(state) = self.state.as_mut() else {
                return;
            };
            let count = state
                .editor
                .model
                .shipyard
                .as_ref()
                .map(|shipyard| shipyard.vehicles.len())
                .unwrap_or(0);
            let index = state.ship_start + slot;
            if index < count {
                state.ship_selected = Some(index);
                true
            } else {
                false
            }
        };
        if selected {
            if let Some(state) = self.state.as_ref() {
                self.draw_shipyard(state);
            }
        } else {
            // PUBLIC_EDITOR 73939–73995: an empty `$SHIPYARD[$T]` cell opens
            // `QUICKLOAD("", "#_sShips", 1, 0, …)` and inserts the chosen ship.
            let title = translate(self.lang, "Choose");
            let Some(res) = pick_filter(
                &mut self.picker_seam,
                self.form.hwnd,
                self.lang,
                &self.resources,
                &self.texts,
                "",
                &title,
                "#_sShips",
                400,
                300,
            ) else {
                return;
            };
            let Some(state) = self.state.as_mut() else {
                return;
            };
            let Some(shipyard) = state.editor.model.shipyard.as_mut() else {
                return;
            };
            let index = (state.ship_start + slot).min(shipyard.vehicles.len());
            shipyard.vehicles.insert(index, res);
            state.ship_selected = Some(index);
            if let Some(state) = self.state.as_ref() {
                self.draw_shipyard(state);
            }
        }
    }

    /// `$YARDMENUADD` (PUBLIC_EDITOR 73955–73960): choose a ship from
    /// `#_sShips` and insert it after the selected yard slot.
    fn add_yard_vehicle(&mut self) {
        let title = translate(self.lang, "Choose");
        let Some(res) = pick_filter(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "",
            &title,
            "#_sShips",
            400,
            300,
        ) else {
            return;
        };
        let Some(state) = self.state.as_mut() else {
            return;
        };
        let Some(shipyard) = state.editor.model.shipyard.as_mut() else {
            return;
        };
        let index = state
            .ship_selected
            .map(|selected| (selected + 1).min(shipyard.vehicles.len()))
            .unwrap_or(shipyard.vehicles.len());
        shipyard.vehicles.insert(index, res);
        state.ship_selected = Some(index);
        if let Some(state) = self.state.as_ref() {
            self.draw_shipyard(state);
        }
    }

    fn scroll_shipyard(&mut self, direction: i32) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        let total = state
            .editor
            .model
            .shipyard
            .as_ref()
            .map(|shipyard| shipyard.vehicles.len())
            .unwrap_or(0);
        if direction < 0 {
            if state.ship_start >= 3 {
                state.ship_start -= 3;
                if let Some(selected) = state.ship_selected.as_mut() {
                    *selected = selected.saturating_sub(3);
                }
            }
        } else if state.ship_start + 9 < total {
            state.ship_start += 3;
            if let Some(selected) = state.ship_selected.as_mut() {
                *selected = (*selected + 3).min(total.saturating_sub(1));
            }
        }
        if let Some(state) = self.state.as_ref() {
            self.draw_shipyard(state);
        }
    }

    fn move_yard_vehicle(&mut self, direction: i32) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        let Some(selected) = state.ship_selected else {
            return;
        };
        let Some(shipyard) = state.editor.model.shipyard.as_mut() else {
            return;
        };
        let len = shipyard.vehicles.len();
        if len < 2 || selected >= len {
            return;
        }
        let target = if direction < 0 {
            if selected == 0 {
                return;
            }
            selected - 1
        } else {
            if selected + 1 >= len {
                return;
            }
            selected + 1
        };
        shipyard.vehicles.swap(selected, target);
        state.ship_selected = Some(target);
        if let Some(state) = self.state.as_ref() {
            self.draw_shipyard(state);
        }
    }

    fn remove_yard_vehicle(&mut self) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        let Some(selected) = state.ship_selected else {
            return;
        };
        if let Some(shipyard) = state.editor.model.shipyard.as_mut()
            && selected < shipyard.vehicles.len()
        {
            shipyard.vehicles.remove(selected);
            let len = shipyard.vehicles.len();
            state.ship_selected = if selected < len { Some(selected) } else { None };
        }
        if let Some(state) = self.state.as_ref() {
            self.draw_shipyard(state);
        }
    }

    fn reset_yard(&mut self) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        state.editor.model.shipyard = state.source_baseline.shipyard.clone();
        state.ship_start = 0;
        state.ship_selected = None;
        if let Some(state) = self.state.as_ref() {
            self.draw_shipyard(state);
        }
    }

    // -----------------------------------------------------------------
    // Misc actions
    // -----------------------------------------------------------------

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
    /// `Temp/public.quick` (+ ListView sidecars).
    fn save_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        let icon = self.current_icon.clone().unwrap_or_default();
        if let Err(error) = crate::app::save_form_quick_compat(
            &self.form,
            &workspace,
            crate::quicksave::QuickSaveKind::Public,
            icon,
        ) {
            eprintln!("warning: DEFSAVE failed: {error}");
        }
    }

    /// `DEFLOAD()` (72073–72089) into the freshly loaded Public form.
    fn load_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        match crate::app::load_startup_quick(
            &self.form,
            &workspace,
            crate::quicksave::QuickSaveKind::Public,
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
            6,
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

    /// `$BTPEEK` (CHECKINGREDIENTS 66897–66899): trace the selected (else all)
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
        if editor == EditorKind::Public {
            // CHECKGLOBALSWITCH 52055 / CHECKDEFBUTTONS 72238: active editor
            // selection is a no-op.
            return;
        }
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

    fn open_url(&self, url: &str) {
        shell_open(url);
    }

    fn open_prompt(&mut self, message: &str, default: &str, action: PromptAction) {
        match build_prompt(&self.resources, self.lang, self.form.hwnd, message, default) {
            Ok(prompt) => {
                self.form.enable(false);
                self.prompt = Some(prompt);
                self.prompt_action = Some(action);
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not open the input prompt: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    fn open_clone_prompt(&mut self) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let default = state.name.clone();
        // GT("New object:") in PUBLIC_EDITOR 74245.
        let message = translate(self.lang, "New object:");
        self.open_prompt(&message, &default, PromptAction::CloneObject);
    }

    /// `BTGETFRESHGUID` 74244-74255: new object name, new object GUID, new
    /// description GUID and `SETBUILDMENUENTRIES(0)`/`SETBUILDMENUPOS(0)`.
    fn finish_clone(&mut self, value: String) {
        if value.is_empty() {
            return;
        }
        let Some(mut state) = self.state.clone() else {
            return;
        };
        let mut used = std::mem::take(&mut self.used_new_guids);
        let new_guid = next_free_guid(self.loaded.as_ref(), self.allocator.as_ref(), &mut used);
        let desc_guid = next_free_guid(self.loaded.as_ref(), self.allocator.as_ref(), &mut used);
        self.used_new_guids = used;
        let (Some(new_guid), Some(desc_guid)) = (new_guid, desc_guid) else {
            return;
        };
        state.editor.is_new = true;
        state.editor.model.guid = new_guid.clone();
        state.editor.model.standard.name = opt_trimmed(&value);
        state.editor.model.standard.icon_filename = Some(mod_icon_filename(&value));
        state.editor.model.standard.info_description = Some(desc_guid.clone());
        let _ = apply_build_menu_mode(
            &mut state.editor.model.build_menu,
            MenuMode::Before,
            AppMode::Public,
        );
        state.build_mode = MenuMode::Before;
        state.name = value.clone();
        state.description_guid = desc_guid.clone();
        state.baseline_description = state.description.clone();
        self.state = Some(state);
        self.form.set_text("$INAME", &value);
        self.form.set_text("$IGUID", &new_guid);
        self.form.set_bk_color_var("$IGUID", Some(COLOR_YELLOW));
        self.form.set_text("$IGUID_D", &desc_guid);
        self.update_build_menu_mode_cells(MenuMode::Before);
        self.apply_build_mode_controls(MenuMode::Before);
        self.render_menu_preview();
        let _ = drain_events();
    }

    fn reset_model_guid(&mut self) {
        let Some(last) = self.state.as_ref().map(|state| state.last_guid.clone()) else {
            return;
        };
        let model_label = self.text_fallback(&last);
        if let Some(state) = self.state.as_mut() {
            state.model_guid = last.clone();
            state.model_label = model_label.clone();
            state.editor.model.model_guid = opt_trimmed(&last);
        }
        self.form.set_text("$IMODELGUID", &last);
        self.form.set_text("$BTMODEL", &model_label);
        self.form.update_tip("$BTMODEL", &last);
        let _ = drain_events();
    }

    fn reset_sound_guid(&mut self) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let last = state.last_guid.clone();
        // `If $G_LASTGUID < $G_BASEGUID` (74289).
        if last.parse::<u64>().is_ok_and(|value| value < MOD_GUID_BASE) {
            let label = self.text_fallback(&last);
            if let Some(state) = self.state.as_mut() {
                state.sound_guid = last.clone();
            }
            self.form.set_text("$BTSOUND", &label);
            self.form.set_text("$ISOUNDGUID", &last);
            let _ = drain_events();
        } else {
            self.notice_status("Not available with exported objects");
        }
    }

    fn load_referenced_asset(&mut self, guid_var: &str) {
        let guid = self.form.text(guid_var).trim().to_owned();
        if guid.is_empty() {
            return;
        }
        let Some(index) = self.loaded.as_ref().and_then(|loaded| {
            loaded
                .catalog
                .assets
                .iter()
                .position(|asset| asset.guid == guid)
        }) else {
            self.notice_status(&format!("Asset {guid} is not in the catalog."));
            return;
        };
        self.load_record(index);
    }

    fn refresh_effect_rows(&mut self) {
        let Some(mut state) = self.state.clone() else {
            return;
        };
        let ids = get_effect_lists(self.resources.editor_files.as_deref(), &state.last_guid);
        state.editor.model.effect_lists = ids.clone();
        state.effect_rows = ids
            .iter()
            .map(|id| [self.text_fallback(id), id.clone()])
            .collect();
        self.state = Some(state);
        self.form.listview_clear("$LTARGETLIST");
        if let Some(state) = self.state.as_ref() {
            for row in &state.effect_rows {
                self.form.listview_add_row("$LTARGETLIST", row);
            }
        }
    }

    /// Current object GUID + trigger panel state for `FINDTRIGGERS` /
    /// `IMPORTTRIGGERS`.
    fn trigger_current(&self) -> Option<(String, crate::product::TriggerState)> {
        let state = self.state.as_ref()?;
        Some((state.editor.model.guid.clone(), state.trigger.clone()))
    }

    /// Apply a `FINDTRIGGERS` / `IMPORTTRIGGERS` state to the trigger panel
    /// (`HANDLETRIGGERRADIO`, 57322–57387).
    fn apply_output_trigger_state(&mut self, output: crate::trigger_output::TriggerState) {
        let Some(mut state) = self.state.clone() else {
            return;
        };
        let mut converted = trigger_state_from_output(&output, &self.texts);
        converted.bind = state.trigger.bind;
        let mode = converted.mode;
        state.trigger = converted.clone();
        let resolver_kind = state.editor.model.resolver_kind;
        self.state = Some(state);
        self.sync_trigger_values(&converted);
        self.apply_trigger_mode_visuals(mode);
        self.sync_resolver_radios(resolver_kind);
        let _ = drain_events();
    }

    fn trigger_source(&self) -> crate::trigger_output::EditorTriggerSource {
        crate::trigger_output::EditorTriggerSource::Public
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

    /// `BTRELOAD` (CHECKDEFBUTTONS 72197-72201): reload the current asset
    /// from the working DOM, discarding unsaved edits.
    fn reload(&mut self) {
        clear_quick_sandbox(&self.resources);
        let Some(index) = self.state.as_ref().and_then(|state| state.record_index) else {
            return;
        };
        if self.load_record(index) {
            self.notice_status("Object reloaded from assets.xml (unsaved edits discarded).");
        }
    }

    // -----------------------------------------------------------------
    // Language switch
    // -----------------------------------------------------------------

    fn switch_language(&mut self) {
        // The help panel holds translated chrome/content; close it so the
        // next `INFOBOX` reopens it in the new language (source SETLANG).
        if let Some(panel) = self.help_panel.take() {
            panel.close();
        }
        // GUISWITCHLANG: the original saves the quick state, rebuilds the GUI
        // in the other language and reloads.  Edits are preserved in state.
        let new_lang = match self.lang {
            Lang::English => Lang::German,
            Lang::German => Lang::English,
        };
        let new_texts = self.resources.load_texts(new_lang).unwrap_or_default();
        let mut window = PUBLIC_WINDOW;
        window.title = APP_TITLE;
        let new_form = match NativeForm::create(
            &window,
            PUBLIC_CONTROLS,
            app_menus(),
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
        // Refresh localized trigger labels from their GUIDs.
        if let Some(state) = self.state.as_mut() {
            for target in [
                &mut state.trigger.unhide_population,
                &mut state.trigger.unlock_population,
                &mut state.trigger.unhide_object,
                &mut state.trigger.unlock_object,
            ] {
                if !target.guid.is_empty() {
                    target.label = self.texts.text_for_id(&target.guid);
                }
            }
        }
        let preview_enabled = self.preview_enabled;
        self.initialise_controls();
        if self.model_viewer.is_some() {
            self.form.set_image(
                "$BTMODELVIEW",
                &self.resources,
                model_viewer_button_image(true),
            );
        }
        // `$G_MENUMODE` is global in the original and survives the rebuild.
        self.preview_enabled = preview_enabled;
        self.form.set_checked("$CBUILDMENUMODE", preview_enabled);
        if self.state.is_some() {
            self.sync_form_from_model();
        }
    }

    // -----------------------------------------------------------------
    // Export (SAVEPUBLIC XML part)
    // -----------------------------------------------------------------

    fn export(&mut self) {
        let bundle = match self.build_export_bundle() {
            Ok(bundle) => bundle,
            Err(message) => {
                self.export_status = Some(format!("export_ok: false\nexport_error: {message}\n"));
                if self.opts.auto_save.is_none() {
                    message_box(self.form.hwnd, &message, APP_TITLE, 0x30);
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
        if let Some(path) = self.opts.auto_save.clone() {
            let _ = self.write_public_xml_file(&path, &bundle, true);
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

    /// `SAVEPUBLIC` 60688–61082 XML assembly + `<ModTool>` block (no file).
    fn build_export_bundle(&mut self) -> Result<PublicExportBundle, String> {
        let Some(mut state) = self.state.clone() else {
            return Err("no public building loaded".to_owned());
        };
        if self.loaded.is_none() {
            return Err("assets.xml is not loaded".to_owned());
        }
        // SAVEPUBLIC 60699-60703: a changed description gets a new text GUID.
        let mut desc_note: Option<String> = None;
        if state.description != state.baseline_description {
            let mut used = std::mem::take(&mut self.used_new_guids);
            let new_guid = next_free_guid(self.loaded.as_ref(), self.allocator.as_ref(), &mut used);
            self.used_new_guids = used;
            if let Some(new_guid) = new_guid {
                state.description_guid = new_guid.clone();
                state.baseline_description = state.description.clone();
                state.editor.model.standard.info_description = Some(new_guid.clone());
                self.form.set_text("$IGUID_D", &new_guid);
                desc_note = Some(format!(
                    "description text GUID {new_guid} allocated; language files (SAVELANGUAGES/ADDTHISTEXT) are not written"
                ));
                let _ = drain_events();
            }
        }
        // SAVEPUBLIC 60757-60765: resolve the model filename for a changed
        // model GUID from the `_tAll` cache.
        let options = PublicSaveOptions {
            cursor_position: 1,
            base_guid_lowest: 1_400_000_000,
            model_filename_for_guid: model_filename_for_guid(
                self.resources.editor_files.as_deref(),
                &state.model_guid,
            ),
        };
        let is_new = state.editor.is_new;
        let outcome: Result<ExportOutcome, String> = if is_new {
            self.export_clone(&mut state, &options)
        } else {
            self.export_existing(&mut state, &options)
        };
        let ExportOutcome {
            asset_xml,
            build_menu_xml,
            menu_string,
            companion,
            warnings,
            changed,
        } = match outcome {
            Ok(result) => result,
            Err(message) => {
                self.state = Some(state);
                return Err(message);
            }
        };
        let mut output = modops_wrapper(
            &state.editor.model.guid,
            &asset_xml,
            &build_menu_xml,
            &companion,
        );
        // 60734: OUTPUTTRIGGERS($TMPFILE, $GUID, ""), gated on mod-range GUIDs
        // like the other editors (the source called it unconditionally).
        let mut trigger_lint: Vec<String> = Vec::new();
        let mut trigger_collector = String::new();
        match append_export_triggers(
            &output,
            &state.editor.model.guid,
            &[state.description_guid.as_str()],
            &state.trigger,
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
        // 61058: SAVEMODTOOLDATA($OUTFILE, $MENUSTRING): insert the <ModTool>
        // block (fields from the editor state; ModToolMenu = OUTPUTBUILDMENU's
        // menu string when non-empty).
        let author = modtool_author(&self.resources);
        let mut modtool_lint: Vec<String> = Vec::new();
        let modtool_data = modtool_features::export::ModToolData {
            menu_string: if menu_string.is_empty() {
                None
            } else {
                Some(menu_string.clone())
            },
            regions: Some(modtool_features::export::region_string(
                state.editor.model.region.moderate,
                state.editor.model.region.colony01,
                state.editor.model.region.arctic,
                state.editor.model.region.africa,
            )),
            effect_lists: state
                .editor
                .model
                .effect_lists
                .iter()
                .map(|id| id.trim().to_owned())
                .filter(|id| !id.is_empty())
                .collect(),
            ..base_modtool_data(&author, trigger_output_state_from_ui(&state.trigger))
        };
        apply_export_modtool_block(
            &mut output,
            modtool_mods::compiler::LegacyEditor::Public,
            &modtool_data,
            &author,
            &mut modtool_lint,
        );
        // Self-check the generated ModOps XML before anything is written:
        // fatal ModOps/lint errors abort the export, lint notes join `notes`.
        let lint_notes = match crate::packaging::validate_export_modops(&output) {
            Ok(notes) => notes,
            Err(error) => {
                self.state = Some(state);
                return Err(error);
            }
        };
        let mut notes: Vec<String> = Vec::new();
        if let Some(note) = desc_note {
            notes.push(note);
        }
        if is_new {
            notes.push(format!(
                "new object: deep copy of the source asset with new GUID {}; wrapper anchor {PUBLIC_ANCHOR_GUID} addNextSibling",
                state.editor.model.guid
            ));
        }
        notes.push(
            "mod folder (CREATEMOD), modtool.tag, language files (SAVELANGUAGES), MAKEJSON and auto-install are not written"
                .to_owned(),
        );
        let build_menu_modops = build_menu_xml.matches("<ModOp ").count();
        if !build_menu_xml.trim().is_empty() {
            notes.push(format!(
                "build-menu ModOps included ({build_menu_modops} entries rendered)"
            ));
        }
        notes.extend(lint_notes);
        notes.extend(trigger_lint);
        notes.extend(modtool_lint);
        if !trigger_collector.is_empty() {
            notes.push(format!("trigger collector: {trigger_collector}"));
        }
        let companion_modops = companion.len();
        self.state = Some(state.clone());
        Ok(PublicExportBundle {
            state,
            output,
            modtool_data,
            author,
            is_new,
            changed,
            warnings,
            notes,
            build_menu_modops,
            companion_modops,
            menu_string,
            trigger_collector,
        })
    }

    fn write_public_xml_file(
        &mut self,
        path: &Path,
        bundle: &PublicExportBundle,
        auto_save: bool,
    ) -> Result<(), String> {
        let mut status = String::new();
        status.push_str(&format!("export_path: {}\n", path.display()));
        status.push_str("export_ok: true\n");
        status.push_str(&format!("export_is_new: {}\n", bundle.is_new));
        status.push_str(&format!("export_changed: {}\n", bundle.changed));
        status.push_str(&format!(
            "export_wrapper: {}\n",
            if is_mod_guid(&bundle.state.editor.model.guid) {
                format!("addNextSibling anchor {PUBLIC_ANCHOR_GUID}")
            } else {
                "Replace Path=/".to_owned()
            }
        ));
        status.push_str(&format!(
            "export_build_menu_modops: {}\n",
            bundle.build_menu_modops
        ));
        status.push_str(&format!(
            "export_companion_modops: {}\n",
            bundle.companion_modops
        ));
        status.push_str(&format!("export_menu_string: {}\n", bundle.menu_string));
        status.push_str(&format!("export_warnings: {:?}\n", bundle.warnings));
        status.push_str(&format!("export_notes: {:?}\n", bundle.notes));
        let _ = &bundle.trigger_collector;
        match fs::write(path, bundle.output.as_bytes()) {
            Ok(()) => {
                self.export_status = Some(status);
                if auto_save {
                    return Ok(());
                }
                let mut message = format!("Saved ModOps XML:\n{}\n", path.display());
                if !bundle.warnings.is_empty() {
                    message.push_str("\nWarnings:\n");
                    for warning in &bundle.warnings {
                        message.push_str(&format!("- {warning}\n"));
                    }
                }
                message.push_str("\nNot written by this XML export:\n");
                for note in &bundle.notes {
                    message.push_str(&format!("- {note}\n"));
                }
                message_box(self.form.hwnd, &message, APP_TITLE, 0x40);
                Ok(())
            }
            Err(error) => {
                self.export_status = Some(format!(
                    "export_path: {}\nexport_ok: false\nexport_error: {error}\n",
                    path.display()
                ));
                if !auto_save {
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

    fn create_mod_request_from_bundle(
        &self,
        bundle: &PublicExportBundle,
    ) -> Result<crate::createmod_ui::CreateModRequest, String> {
        let app_root =
            crate::app::export_app_root(&self.resources, self.export_root_override.as_deref());
        crate::app::ensure_export_resources(&self.resources, &app_root)?;
        let state = &bundle.state;
        let guid = state.editor.model.guid.clone();
        let object_name = if state.name.trim().is_empty() {
            guid.clone()
        } else {
            state.name.clone()
        };
        let region = modtool_features::export::region_string(
            state.editor.model.region.moderate,
            state.editor.model.region.colony01,
            state.editor.model.region.arctic,
            state.editor.model.region.africa,
        );
        let layout = crate::app::export_layout(&app_root, &bundle.author);
        let mut export = modtool_features::export::ExportRequest::new(
            layout,
            modtool_mods::compiler::LegacyEditor::Public,
            object_name,
            guid,
        )
        .with_description(state.description.clone(), state.description_guid.clone())
        .with_region(region)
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
        let _ = bundle.is_new;
        crate::app::apply_create_mod_install_defaults(&mut request, &self.resources, &app_root);
        Ok(request)
    }

    /// F14 `CREATEMOD` request built from the current Public model (test seam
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
    /// Existing asset: `PublicEditor::save_node` on the fresh catalog node of
    /// `loaded.document` (SAVEPUBLIC 60744-61082).
    fn export_existing(
        &mut self,
        state: &mut PublicState,
        options: &PublicSaveOptions,
    ) -> Result<ExportOutcome, String> {
        let Some(record_index) = state.record_index else {
            return Err("the bound asset has no catalog record".to_owned());
        };
        let loaded = self
            .loaded
            .as_mut()
            .ok_or_else(|| "assets.xml is not loaded".to_owned())?;
        let Some(record) = loaded.catalog.assets.get(record_index) else {
            return Err(format!("catalog record #{record_index} is missing"));
        };
        let Some(node) = loaded.index.node_for_record(record_index, record) else {
            return Err(format!(
                "no <Asset> node found for catalog record #{record_index}"
            ));
        };
        let report = state
            .editor
            .save_node(&mut loaded.document, node, options)
            .map_err(|error| format!("Export failed while updating the asset XML: {error}"))?;
        let asset_xml = modtool_anno::splitter::serialize_asset_xml(&loaded.document, node)
            .map_err(|error| format!("Export failed while serializing the asset: {error}"))?;
        Ok(ExportOutcome {
            asset_xml,
            build_menu_xml: report.build_menu_xml,
            menu_string: report.menu_string,
            companion: report.companion_modops,
            warnings: report.warnings,
            changed: report.changed,
        })
    }

    /// Cloned / new asset: deep-copy the loaded `<Asset>` XML (legacy
    /// SAVEPUBLIC rewrites the loaded working copy) and run the backend
    /// `save_node` patch against the original load baseline.
    fn export_clone(
        &mut self,
        state: &mut PublicState,
        options: &PublicSaveOptions,
    ) -> Result<ExportOutcome, String> {
        let source_xml = {
            let Some(record_index) = state.record_index else {
                return Err("the cloned asset has no source record".to_owned());
            };
            let loaded = self
                .loaded
                .as_ref()
                .ok_or_else(|| "assets.xml is not loaded".to_owned())?;
            let Some(record) = loaded.catalog.assets.get(record_index) else {
                return Err(format!("catalog record #{record_index} is missing"));
            };
            let Some(node) = loaded.index.node_for_record(record_index, record) else {
                return Err(format!(
                    "no <Asset> node found for catalog record #{record_index}"
                ));
            };
            modtool_anno::splitter::serialize_asset_xml(&loaded.document, node)
                .map_err(|error| format!("Export failed while serializing the asset: {error}"))?
        };
        let mut clone_doc = Document::parse(&source_xml)
            .map_err(|error| format!("Export failed while copying the asset XML: {error}"))?;
        let root = clone_doc
            .root_element()
            .ok_or_else(|| "Export failed: empty cloned asset document".to_owned())?;
        let mut editor = state.editor.clone();
        editor.is_new = false;
        editor.baseline = state.source_baseline.clone();
        // SAVEPUBLIC 60748-60752 always rewrites the icon from the name.
        let icon_name = state.name.clone();
        editor.model.standard.icon_filename = Some(mod_icon_filename(&icon_name));
        editor.model.standard.name = opt_trimmed(&state.name);
        let report = editor
            .save_node(&mut clone_doc, root, options)
            .map_err(|error| {
                format!("Export failed while updating the cloned asset XML: {error}")
            })?;
        let asset_xml = modtool_anno::splitter::serialize_asset_xml(&clone_doc, root)
            .map_err(|error| format!("Export failed while serializing the asset: {error}"))?;
        let changed = editor.model != state.source_baseline;
        state.editor.model = editor.model;
        state.editor.baseline = editor.baseline;
        state.editor.is_new = true;
        Ok(ExportOutcome {
            asset_xml,
            build_menu_xml: report.build_menu_xml,
            menu_string: report.menu_string,
            companion: report.companion_modops,
            warnings: report.warnings,
            changed,
        })
    }

    // -----------------------------------------------------------------
    // Native inspection report (evidence for `--dump-report`)
    // -----------------------------------------------------------------

    fn build_report(&self) -> String {
        let mut out = String::new();
        out.push_str("ModTool native Win32 GUI inspection report\n");
        out.push_str("runtime: Rust + windows-sys (Win32 FFI), no AutoIt/.NET/egui\n");
        out.push_str("editor: Public (Public)\n");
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
        } else {
            out.push_str(&format!("assets_candidate: {:?}\n", self.resources.assets));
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

        out.push_str("\n# public editor gui state\n");
        out.push_str(&format!(
            "build_mode: {:?}\n",
            self.state
                .as_ref()
                .map(|state| state.build_mode)
                .unwrap_or(MenuMode::After)
        ));
        let cm_position_state = self
            .state
            .as_ref()
            .map(|state| state.build_mode)
            .unwrap_or(MenuMode::After)
            .flag() as usize;
        out.push_str(&format!("cm_position_state: {cm_position_state}\n"));
        out.push_str(&format!(
            "cm_position_text: {}\n",
            form.text("$CMENUPOSITION")
        ));
        out.push_str(&format!(
            "build_preview_enabled: {}\n",
            self.preview_enabled
        ));
        out.push_str(&format!("build_preview_menu: {}\n", self.preview_menu));
        out.push_str(&format!(
            "build_preview_entries: {}\n",
            self.preview_entries.len()
        ));
        out.push_str(&format!("build_preview_scroll: {}\n", self.preview_scroll));
        out.push_str(&format!(
            "build_preview_selected: {:?}\n",
            self.preview_selected
        ));
        out.push_str(&format!(
            "trigger_bind: {}\n",
            self.state.as_ref().is_some_and(|state| state.trigger.bind)
        ));
        for (name, button, amount, guid) in [
            (
                "unhide_population",
                "$BTTRIGGERUNHIDEPOPULATION",
                "$ITRIGGERUNHIDEPOPULATION",
                "$ITRIGGERUNHIDEPOPULATIONGUID",
            ),
            (
                "unlock_population",
                "$BTTRIGGERUNLOCKPOPULATION",
                "$ITRIGGERUNLOCKPOPULATION",
                "$ITRIGGERUNLOCKPOPULATIONGUID",
            ),
            (
                "unhide_object",
                "$BTTRIGGERUNHIDEOBJECT",
                "$ITRIGGERUNHIDEOBJECT",
                "$ITRIGGERUNHIDEOBJECTGUID",
            ),
            (
                "unlock_object",
                "$BTTRIGGERUNLOCKOBJECT",
                "$ITRIGGERUNLOCKOBJECT",
                "$ITRIGGERUNLOCKOBJECTGUID",
            ),
        ] {
            out.push_str(&format!(
                "trigger_target[{name}]: label={:?} amount={:?} guid={:?}\n",
                form.text(button),
                form.text(amount),
                form.text(guid)
            ));
        }
        out.push_str(&format!(
            "radios: trigger_true={} trigger_population={} trigger_object={} trigger_unlock={} hospital={} fire={} police={} polar={}\n",
            check_state(form, "$CTRIGGERTRUE"),
            check_state(form, "$CTRIGGERPOPULATION"),
            check_state(form, "$CTRIGGEROBJECT"),
            check_state(form, "$CTRIGGERUNLOCK"),
            check_state(form, "$CHOSPITAL"),
            check_state(form, "$CFIRE"),
            check_state(form, "$CPOLICE"),
            check_state(form, "$CPOLAR")
        ));
        let b01 = |value: bool| u8::from(value);
        out.push_str(&format!(
            "checkboxes: moderate={} colony01={} arctic={} africa={} add_decal={} overlap={} needs_power={} decal_enabled={}\n",
            b01(form.is_checked("$CMODERATE")),
            b01(form.is_checked("$CCOLONY01")),
            b01(form.is_checked("$CARCTIC")),
            b01(form.is_checked("$CAFRICA")),
            b01(form.is_checked("$CADDDECAL")),
            b01(form.is_checked("$CWAREHOUSE3")),
            b01(form.is_checked("$CNEEDSPOWER")),
            b01(form.is_enabled_var("$CADDDECAL"))
        ));
        out.push_str(&format!(
            "warehouse2_enabled: label={} input={}\n",
            b01(form.is_enabled_var("$LBLWAREHOUSE2")),
            b01(form.is_enabled_var("$IWAREHOUSE2"))
        ));
        out.push_str(&format!(
            "terrain_combo_selected: {:?}\n",
            form.combo_selected("$CBTERRAINTYPE")
        ));
        out.push_str(&format!(
            "target_list_rows: {}\n",
            form.listview_count("$LTARGETLIST")
        ));
        out.push_str(&format!(
            "build_menu_list_rows: {}\n",
            form.listview_count("$LBUILDMENULIST")
        ));
        for row in 0..form.listview_count("$LBUILDMENULIST") {
            let cells = form.listview_cells("$LBUILDMENULIST", row, 7);
            out.push_str(&format!("build_menu_list_row[{row}]: {cells:?}\n"));
        }

        if let Some(state) = &self.state {
            let model = &state.editor.model;
            out.push_str("\n# bound editor model\n");
            out.push_str(&format!("guid: {}\n", model.guid));
            out.push_str(&format!("name: {}\n", state.name));
            out.push_str(&format!("description: {}\n", state.description));
            out.push_str(&format!("description_guid: {}\n", state.description_guid));
            out.push_str(&format!("template: {}\n", model.template));
            out.push_str(&format!("family: {:?}\n", model.family()));
            out.push_str(&format!(
                "icon_filename: {:?}\n",
                model.standard.icon_filename
            ));
            out.push_str(&format!("region: {}\n", model.region.to_legacy()));
            out.push_str(&format!("regions: {:?}\n", model.region));
            out.push_str(&format!(
                "terrain: {:?} (combo {})\n",
                model.terrain,
                model.terrain.unwrap_or(TerrainType::Terrain).combo_index()
            ));
            out.push_str(&format!("add_decal: {}\n", model.add_decal));
            out.push_str(&format!(
                "influence_cost_type: {:?}\n",
                model.influence_cost_type
            ));
            out.push_str(&format!(
                "influence_cost_points: {:?}\n",
                model.influence_cost_points
            ));
            out.push_str(&format!("costs: {}\n", model.costs.len()));
            for (index, item) in model.costs.iter().enumerate() {
                out.push_str(&format!(
                    "cost[{index}]: ingredient={:?} amount={:?}\n",
                    item.ingredient, item.amount
                ));
            }
            out.push_str(&format!("maintenances: {}\n", model.maintenances.len()));
            for (index, item) in model.maintenances.iter().enumerate() {
                out.push_str(&format!(
                    "maintenance[{index}]: product={:?} amount={:?} inactive_amount={:?}\n",
                    item.product, item.amount, item.inactive_amount
                ));
            }
            out.push_str(&format!("storage_max: {:?}\n", model.storage_max));
            out.push_str(&format!(
                "processing_queue_parallel: {:?}\n",
                model.processing_queue_parallel
            ));
            out.push_str(&format!("loading_speed: {:?}\n", model.loading_speed));
            out.push_str(&format!("num_of_piers: {:?}\n", model.num_of_piers));
            out.push_str(&format!("current_tier: {:?}\n", model.current_tier));
            out.push_str(&format!("picking_asset: {:?}\n", model.picking_asset));
            out.push_str(&format!("upgrade_guid: {:?}\n", model.upgrade_guid));
            out.push_str(&format!(
                "full_satisfaction_distance: {:?}\n",
                model.full_satisfaction_distance
            ));
            out.push_str(&format!(
                "no_satisfaction_distance: {:?}\n",
                model.no_satisfaction_distance
            ));
            out.push_str(&format!(
                "factory_input_product: {:?}\n",
                model.factory_input_product
            ));
            out.push_str(&format!(
                "factory_input_amount: {:?}\n",
                model.factory_input_amount
            ));
            out.push_str(&format!(
                "factory_input_storage: {:?}\n",
                model.factory_input_storage
            ));
            out.push_str(&format!(
                "public_service_output_product: {:?}\n",
                model.public_service_output_product
            ));
            out.push_str(&format!(
                "industrialization_distance: {:?}\n",
                model.industrialization_distance
            ));
            out.push_str(&format!(
                "electricity_distance: {:?}\n",
                model.electricity_distance
            ));
            out.push_str(&format!("heat_range: {:?}\n", model.heat_range));
            out.push_str(&format!(
                "resolver_unit_count: {:?}\n",
                model.resolver_unit_count
            ));
            out.push_str(&format!("resolver_unit: {:?}\n", model.resolver_unit));
            out.push_str(&format!("resolver_kind: {:?}\n", model.resolver_kind));
            out.push_str("services: 5\n");
            for (index, tag) in SERVICE_TAGS.iter().enumerate() {
                out.push_str(&format!(
                    "service[{tag}]: value={:?} distance={:?}\n",
                    model.services[index].value, model.services[index].distance
                ));
            }
            out.push_str(&format!(
                "resolvable_incidents: {:?}\n",
                model.resolvable_incidents
            ));
            out.push_str(&format!("culture_kind: {:?}\n", model.culture_kind));
            out.push_str(&format!("overlap_none: {}\n", model.overlap_none));
            out.push_str(&format!(
                "mandatory_industrialization: {:?}\n",
                model.mandatory_industrialization
            ));
            out.push_str(&format!("model_guid_control: {}\n", state.model_guid));
            out.push_str(&format!("model_label: {}\n", state.model_label));
            out.push_str(&format!("model_guid: {:?}\n", model.model_guid));
            out.push_str(&format!("model_filename: {:?}\n", model.model_filename));
            out.push_str(&format!("pick_asset_label: {:?}\n", state.picking_guid));
            out.push_str(&format!("upgrade_guid_control: {:?}\n", state.upgrade_guid));
            out.push_str(&format!("last_guid: {}\n", state.last_guid));
            out.push_str(&format!("build_menu_rows: {}\n", model.build_menu.len()));
            for row in &model.build_menu {
                out.push_str(&format!("build_menu_row: {row:?}\n"));
            }
            out.push_str(&format!("effect_lists: {:?}\n", model.effect_lists));
            for row in &state.effect_rows {
                out.push_str(&format!("effect_row: {row:?}\n"));
            }
            out.push_str(&format!("trigger_mode: {:?}\n", state.trigger.mode));
            out.push_str(&format!(
                "trigger_targets: unhide_population={:?} unlock_population={:?} unhide_object={:?} unlock_object={:?}\n",
                state.trigger.unhide_population,
                state.trigger.unlock_population,
                state.trigger.unhide_object,
                state.trigger.unlock_object
            ));
            out.push_str(&format!("shipyard: {:?}\n", model.shipyard));
            out.push_str(&format!("shipyard_start: {}\n", state.ship_start));
            out.push_str(&format!("shipyard_selected: {:?}\n", state.ship_selected));
            for index in 0..9 {
                let var = format!("$SHIPYARD[{index}]");
                out.push_str(&format!(
                    "shipyard_cell[{index}]: text={:?} visible={}\n",
                    form.text(&var),
                    form.is_visible_var(&var)
                ));
            }
            out.push_str(&format!("is_new: {}\n", state.editor.is_new));
            out.push_str(&format!(
                "cloned: {}\n",
                is_mod_guid(&model.guid) || state.editor.is_new
            ));
        }
        let settings = modtool_features::editors_objects::PublicSettingsReset::defaults();
        out.push_str("\n# public range settings (dead controls in 5.5; data only)\n");
        out.push_str(&format!("settings: {settings:?}\n"));
        if let Some(status) = &self.export_status {
            out.push_str("\n# export (test helper)\n");
            out.push_str(status);
        }
        out
    }

    fn write_report(&mut self) {
        if self.report_written {
            return;
        }
        let Some(path) = self.opts.dump_report.clone() else {
            self.report_written = true;
            return;
        };
        self.report_written = true;
        let report = self.build_report();
        let _ = fs::write(&path, report);
    }

    // -----------------------------------------------------------------
    // Public test helpers (integration tests use these directly)
    // -----------------------------------------------------------------

    /// The live native form (for reading controls / simulating clicks).
    pub fn test_form(&self) -> &NativeForm {
        &self.form
    }

    /// The bound backend model, when an asset is loaded.
    pub fn test_model(&self) -> Option<&PublicModel> {
        self.state.as_ref().map(|state| &state.editor.model)
    }

    /// The same inspection report `--dump-report` writes.
    pub fn test_report(&self) -> String {
        self.build_report()
    }

    /// Bind another catalog asset by GUID using the already loaded catalog.
    pub fn test_bind_guid(&mut self, guid: &str) -> bool {
        let Some(index) = self.loaded.as_ref().and_then(|loaded| {
            loaded
                .catalog
                .assets
                .iter()
                .position(|asset| asset.guid == guid)
        }) else {
            return false;
        };
        self.load_record(index)
    }

    /// Set an input's text and run the EN_CHANGE commit for it.
    pub fn test_commit_text(&mut self, var: &str, value: &str) {
        self.form.set_text(var, value);
        let _ = drain_events();
        self.commit_value(var, value, None);
    }

    /// Run the click handler for `var` (set checkbox/radio state first when
    /// simulating a toggle).
    pub fn test_click(&mut self, var: &str) {
        self.handle_click(var);
    }

    /// Invoke a shipyard context-menu command (`$YARDMENUADD`, ...) directly.
    #[doc(hidden)]
    pub fn test_yard_menu(&mut self, var: &str) {
        self.handle_yard_menu(var);
    }

    /// Simulate an accepted Clone prompt with `name`.
    pub fn test_clone(&mut self, name: &str) {
        self.finish_clone(name.to_owned());
    }

    /// Export to `path` bypassing the Save-As dialog; returns `export_status`.
    pub fn test_export_to(&mut self, path: &Path) -> Option<String> {
        let previous = self.opts.auto_save.replace(path.to_path_buf());
        self.export();
        self.opts.auto_save = previous;
        self.export_status.clone()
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

    /// Test/evidence instrumentation: open model viewer state.
    #[doc(hidden)]
    pub fn test_model_viewer(&self) -> Option<&ModelViewer> {
        self.model_viewer.as_ref()
    }

    /// Test/evidence instrumentation: `PublicState::object_id`.
    #[doc(hidden)]
    pub fn test_object_id(&self) -> Option<&str> {
        self.state.as_ref().map(|state| state.object_id.as_str())
    }

    /// Test/evidence instrumentation: `PublicState::sound_guid`.
    #[doc(hidden)]
    pub fn test_sound_guid(&self) -> Option<&str> {
        self.state.as_ref().map(|state| state.sound_guid.as_str())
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

/// `commit_value` cost amount edit (XMLSETCOSTS 59836-59876 / model patch).
fn commit_cost_amount(model: &mut PublicModel, index: usize, value: &str) {
    if index >= 6 {
        return;
    }
    if model.costs.len() <= index {
        model.costs.resize(index + 1, CostItem::default());
    }
    model.costs[index].amount = opt_trimmed(value);
}

/// `commit_value` maintenance amount edit.
fn commit_maintenance_amount(model: &mut PublicModel, index: usize, value: &str) {
    if index >= 2 {
        return;
    }
    if model.maintenances.len() <= index {
        model
            .maintenances
            .resize(index + 1, MaintenanceItem::default());
    }
    model.maintenances[index].amount = opt_trimmed(value);
    // Legacy XMLSETCOSTS 59885-59888 derives InactiveAmount = Amount / 2
    // for product 1010017; clear the stored value so the backend recomputes
    // it when the amount is actually edited.
    if model.maintenances[index].product.as_deref() == Some("1010017") {
        model.maintenances[index].inactive_amount = None;
    }
}

/// `commit_value` maintenance product edit.
fn commit_maintenance_guid(model: &mut PublicModel, index: usize, value: &str) {
    if index >= 2 {
        return;
    }
    if model.maintenances.len() <= index {
        model
            .maintenances
            .resize(index + 1, MaintenanceItem::default());
    }
    match opt_trimmed(value) {
        Some(product) => {
            if model.maintenances[index].product.as_deref() != Some(product.as_str()) {
                model.maintenances[index].product = Some(product);
                model.maintenances[index].inactive_amount = None;
            }
        }
        None => {
            model.maintenances[index] = MaintenanceItem::default();
            while model
                .maintenances
                .last()
                .is_some_and(MaintenanceItem::is_empty)
            {
                model.maintenances.pop();
            }
        }
    }
}

/// `ShellExecuteW("open", target)` for help pages and the online build-menu
/// help URL.
fn shell_open(target: &str) {
    let operation: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
    let file: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
    let _ = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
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
    let anno = root.join("anno");
    let language = match lang {
        Lang::English => "english",
        Lang::German => "german",
    };
    modtool_features::modmanager::ModManager::new(&root, &anno).with_language(language)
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
    options.layout.new_mods_dir = root.join("new_mods");
    options.layout.game_mods_dir = Some(root.join("anno").join("mods"));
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
