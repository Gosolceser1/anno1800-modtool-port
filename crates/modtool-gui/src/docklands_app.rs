//! Native Docklands editor application (form `F51`, `CREATEDOCKLANDSGUI`).
//!
//! Mirrors `CREATEDOCKLANDSGUI` + its `While 1` loop (AutoIt 68911–69253),
//! `DELETETRADER`/`ADDTRADER`/`CHECKGOODSBUTTONS`/`SAVENEWTRADETRIGGER`/
//! `SAVETRADETRIGGER`/`SAVETRADETRADER`/`UPDATESELECTOR`/`UPDATEDOCKLANDS`/
//! `UPDATETRIGGERLIST`/`UPDATETRIGGERBUTTONS`/`RESTORETRADERS`/
//! `RESTORETRIGGERS`/`DELETETRIGGER`/`RESTOREDOCKLANDS` (69254–69927), the
//! shared goods-slot popup menu handlers (`WM_COMMAND` 5.5 45125–45251) and
//! the shared cost editor (`CREATECOSTGUI`/`CHECKCOSTS`/`XML_GETCOSTS`/
//! `XML_SAVECOSTS` 68798–68910) plus `CREATETRIGGERGUI` (layout 0).
//!
//! The data layer is the tested backend `modtool_features::docklands`
//! (`DocklandsController`, `DocklandsState`, `GoodsGrid`, ...): the form drives
//! `controller.state_mut()` / the controller actions; persistence, validation,
//! ModOps packing, `modtool.tag` and the `0Global` trade-route mod all go
//! through the backend.
//!
//! # Binding / loading
//!
//! The AutoIt editor works on a scratch workspace (`Temp\Docklands`) seeded
//! from `EditorFiles\TradeContractFeature`; it does **not** read the 289 MB
//! `assets.xml` catalog (trader/good names come from the game text dictionary
//! `texts_<lang>.xml` plus the workspace mod language file). The native port
//! therefore opens the workspace synchronously in `DocklandsApp::new` (unless
//! `--no-load`), keeping the original ModTool distribution read-only:
//!
//! * `source_dir` = `<ModTool>\EditorFiles\TradeContractFeature` (shipped,
//!   read-only);
//! * `workspace_dir` = `$MODTOOL_DOCKLANDS_WORKSPACE` or
//!   `<workspace_root>/target/tmp/docklands_workspace` (fallback:
//!   `%TEMP%\modtool_docklands_workspace`);
//! * `editor_files_dir` (only used for the `_tTriggers\601470.xml` trigger
//!   cache written by `SAVETRIGGERS`) = `<workspace_dir>\EditorFiles`, so the
//!   original `EditorFiles\_tTriggers` is never modified;
//! * `graphics_dir` = `<workspace_dir>\modgraphics` (trader icon copies of
//!   `ADDTRADER`; cleared with the workspace);
//! * `mods_root` = writable sandbox `<workspace>\new_mods` (or `opts.auto_save` when given, see
//!   below), `bonus_mod_docklands` = `$G_BONUS_MOD_DOCKLANDS = 1`,
//!   `game_language` = `german` (`$G_GAME_LANGUAGE` default), trigger cache /
//!   `0Global` trade-route mod relative to `mods_root`.
//!
//! `controller.open()` performs the `RESTOREDOCKLANDS`/`RESTORETRADERS`/
//! `RESTORETRIGGERS` bootstrap when needed, `UPDATEDOCKLANDS` (`refresh`) and
//! the `FINDTRIGGERS("601470")` cache branch. The trade-route settings
//! (`LOADTRADEROUTE` → `new_mods\...\0Global`) are loaded into app state and
//! saved through `DocklandsController::save_trade_route` (the `0Global` widget
//! panel itself lives in the Vehicle editor's global settings; the F51 form
//! has no trade-route controls).
//!
//! # Ported behaviour
//!
//! * All 216 native controls of `F51` are driven from `DocklandsState`: module
//!   grid `$ADDMODULES[6][5]` (30 Inputs + 30 Updowns), trade upgrades
//!   `$TRADELEVELS[5][2]`, `$IWAITTIME`, trader list `$LTRADERLIST` (rows
//!   `Name | GUID | Desc`), trigger list `$LTRIGGERLIST` (`Name | GUID`),
//!   trigger editor (`$IPLAYERCOUNTER`, `$ICOUNTERAMOUNT`, `$ICONTEXT`,
//!   `$ICONTEXTTEXT` + `UPDATETRIGGERBUTTONS` enable states), trader header
//!   (`$LBTRADER`, `$PICTRADER` tooltip), 4×5 goods grid
//!   (`$BTDOCKLANDTRADERGOODS[0..19]` images/tooltips/captions + the 20
//!   selector strips `$BTDOCKLANDTRADERGOODSSELECTED`), cost editor
//!   (`$COST_INGREDIENTS`, `$COST_AMOUNTS`, `$COST_INGREDIENTSGUID`), the
//!   dock trigger panel (`CREATETRIGGERGUI` radios/targets/bind).
//! * Edits commit on `EN_CHANGE`/`BN_CLICKED`/`CBN_SELCHANGE` (and
//!   `CBN_EDITCHANGE` for the editable trigger-type combo) into the backend
//!   state; Updown spins commit their buddy `$ADDMODULES[m][r]` through the
//!   `WM_NOTIFY` notification.
//! * List clicks (`NM_CLICK`/`NM_DBLCLK` on `$LTRADERLIST`/`$LTRIGGERLIST`)
//!   run `$BTTRADEUPDATE`/`$BTTRIGGERUPDATE` (`select_trader` /
//!   `select_trigger(guid, true)`), like the shared notify handler setting
//!   `$IDDBLCLK = 14/15`.
//! * Goods slot click → `CHECKGOODSBUTTONS` (`check_goods_buttons`).
//! * Goods slot right-click → native popup menu with the original command ids:
//!   `Choose...` (`10000+slot`, QuickLoad `#_pProducts`), `Insert...`
//!   (`10100+slot`, QuickLoad `_pProductsAll`), `Move left` (`13000+slot`),
//!   `Move right` (`14000+slot`), `Set level` submenu (`12100..12500+slot`),
//!   `Remove` (`14200+slot`) or `Add...` (`10000+slot`) for an empty slot;
//!   the data effects use `choose_goods`/`insert_goods`/`move_goods_left`/
//!   `move_goods_right`/`set_goods_level`/`remove_goods` (save + reload).
//! * `QUICKLOAD` pickers are wired to the existing native [`QuickLoad`] dialog:
//!   cost ingredients (`#_pProducts`, mode 0 like AutoIt's single select),
//!   trigger context product (`_pProductsAll;_pProductsMODs`), goods
//!   choose/insert, trigger target pickers (`_lPopulation`,
//!   `_tFarmsAll;...;_tPublicMODs`). `LOADDOCKLANDS` uses the existing native
//!   [`QuickChoice`] dialog (`SEPMODLOAD("dock", ...)`).
//! * Buttons: `$BTHELPDOCKLANDS` (`INFOBOX("#docklands")`), `$COST_BT_RESTORE`
//!   / `$COST_BT_SAVE`, `$BTADDNEWTRADER` (GETUSERVALUE prompt
//!   `Name|Description`), `$BTDELETETRADER` (confirm), `$BTTRIGGERSAVE`,
//!   `$BTTRIGGERSAVEAS` (prompt), `$BTTRIGGERREMOVE`, `$BTTRIGGERRESTORE`,
//!   `$BTTRIGGERRESTOREALL` (confirm), `$BTTRADERSAVE` (`save_all`),
//!   `$BTTRADERLOAD` (import mod), `$BTEXPORT` (prompt/overwrite/export),
//!   `$BTCLOSE` (autosave when `$CBAUTOSAVE`), `$BTTRADERRESTORE` (confirm,
//!   `restore_all_settings`), `$CBBONUSMODS` (`set_bonus_mode`),
//!   `$CBAUTOSAVE`, trigger panel (`HANDLETRIGGERRADIO`, `$BTTRIGGERBIND`,
//!   `$BTFINDTRIGGER` trigger cache, target pickers, `$BTHELPTRIGGER`).
//! * Keyboard (port convention, see deviations): F1–F6 editor switches, F7
//!   language switch, F8 native `FILTERXML` search (`search_ui`; result GUIDs
//!   select a matching trader/trigger, hand a GUID whose template belongs to
//!   one of the five main editors over via `app::request_load_guid` + editor
//!   switch, or report an honest notice), F9/Ctrl+O
//!   and `$DEFIMPORT` run the blocking `IMPORTOBJECT` picker
//!   (`quickload::pick_import_object`, `QUICKLOAD("", "*", 2, 0, ...)`), whose
//!   GUID selects a matching trader/trigger, hands off cross-editor GUIDs or
//!   reports an honest notice,
//!   F10 / Ctrl+S export. Help anchors
//!   `#docklands`, `#trigger` open the in-process native `HtmlPanel`.
//! * Export: `BTEXPORT` → `controller.export_mod(name, overwrite)` (calls
//!   `save_all` first, packs `<mods_root>/<sorter>dock_<name>` with combined
//!   `assets.xml`, `modtool.tag` + data tree); `$BTTRADERSAVE` →
//!   `controller.save_all()` (`SAVEDOCKLANDS` + `SAVETRADETRADER`);
//!   `$BTTRIGGERSAVE` → `SAVETRADETRIGGER`; `$BTEXPORT` prompt, overwrite
//!   question and confirmation are native; `opts.auto_save` (directory)
//!   becomes `mods_root` and makes `$BTEXPORT` export `dock_docklands` with
//!   overwrite and no prompts (test/evidence helper).
//!
//! # Skipped F51 inventory instances (no fake controls)
//!
//! `spec.skipped` has 12 rows (all reported in `--dump-report`), all runtime
//! `ListViewItem` rows:
//! * `F51-I0217`..`F51-I0228` — the 12 runtime `ListViewItem` rows created by
//!   the simulated first loop pass; real rows are created at runtime from the
//!   workspace (8 traders / 37 trigger definitions on the shipped data).
//!
//! `F51-I0012` — `GUICtrlCreateGroup(GUI_TRANSLATE("Costs"), 16, 330, 212,
//! 164)` (68802) — is a real native `Kind::Group` control (`BUTTON` +
//! `BS_GROUPBOX`, text `Costs`/`Baukosten`); the six cost rows inside it are
//! native inputs/buttons. F51 therefore reconciles as 216 controls + 12
//! skipped rows = 228 inventory instances.
//!
//! `EXTRA_F51_MENUS` is empty: the goods context menu is created at runtime by
//! `_GUICtrlMenu_CreatePopup` in the original, so the port builds it with
//! `CreatePopupMenu`/`TrackPopupMenu` directly. `EXTRA_F51_SECONDARY_WINDOWS`
//! only lists the toast window (`SHOWINFOMSG`), which is not ported.
//!
//! # Deliberate deviations / fixed defects
//!
//! 1. **Updown buddies**: the generated F51 specs carry `parent: ""` for the
//!    30 `$BTADDMODULES_INC[m][r]` Updowns (AutoIt passed the buddy control
//!    handle directly), so `native.rs` creates them without a buddy. The app
//!    attaches each Updown to `$ADDMODULES[m][r]` at construction with
//!    `UDM_SETBUDDY`/`UDM_SETRANGE32` (and again after a language rebuild).
//! 2. **Trader icon** (`$PICTRADER`): the original blends the trader's PNG
//!    icon over `backbig_factory.bmp`; `NativeForm::set_image` only resolves
//!    `res/` bitmaps, so the button keeps `bt_res_deselected.bmp` and shows
//!    the icon path in its tooltip. All other grid images (rarity backdrops,
//!    `dock_empty_btn.bmp`, selector strips) are real `res/` bitmaps.
//! 3. **`$LBTRADER`** shows the trader name whenever a trader is selected
//!    (backend defect fix #6 clears stale header state); the original only set
//!    it when a `TraderIcon` element existed.
//! 4. **Transient toasts** (`SHOWINFOMSG` "Saving...", "Success.", "No mods
//!    found.") are not ported as windows: the message is stored in the app
//!    status (`test_status`, export status) instead of a timed toast. Error
//!    paths show a native message box.
//! 5. **`$COST_BT_RESTORE`**: the original reads the cost backup from
//!    `EditorFiles\_tAll\<GUID>*` (absent from the recovered distribution) and
//!    rewrites `Cost/Costs`; the port reloads `DocklandsCosts` from the
//!    pristine source `601470 [Speicherstadt].xml` and saves through
//!    `save_docklands`.
//! 6. **`$COST_BT_SAVE`** writes the whole Docklands state through
//!    `save_docklands` (costs + module limits + trade upgrades + trigger file
//!    + trigger cache), which is a superset of the original `XML_SAVECOSTS`.
//! 7. **`$BTDELETETRADER` / `DELETETRIGGER` / `RESTORETRIGGERS` /
//!    `SAVETRADETRIGGER` / `SAVETRADETRADER`** use the explicit GUIDs from the
//!    list rows and the backend's exact-GUID file resolution (defects #2, #3,
//!    #5, #6, #12, #13 in the backend docs).
//! 8. **`ADDTRADER` / `GETUSERVALUES`** ("Name|Description"): the native
//!    `GETUSERVALUE` prompt takes `Name|Description` in one input line
//!    (default `Ye olde Shoppe`); the part after `|` is the description.
//! 9. **Trigger context product**: QuickLoad's ported dialog returns a GUID
//!    only in mode 0 (mode != 0 returns `name->guid`); the pickers pass mode 0
//!    (or 1 where the original used it) and parse the GUID after `->` — the
//!    AutoIt "single select" mode 2 is therefore opened as mode 0.
//! 10. **Keyboard**: the original Docklands loop has no `CHECKKEYBOARD` call;
//!     F1–F6/F7/F8/F9/F10/Ctrl+O/Ctrl+S are implemented per the port
//!     convention. F8 opens the native `FILTERXML` search (presets under
//!     `<settings-app-root>/filterxml/`); `FilterXmlResult::OpenAsset` selects
//!     a matching Docklands trader/trigger row, hands a GUID whose `_tAll`
//!     template belongs to Product/Farm/Factory/Item/Ship/Public over through
//!     `app::request_load_guid` + editor switch, or reports an honest notice
//!     (Docklands has no retail catalog loader), `ImportObject` runs the
//!     blocking `IMPORTOBJECT` picker (`quickload::pick_import_object`,
//!     `QUICKLOAD("", "*", 2, 0, ...)`) and applies the chosen GUID through
//!     the same `load_search_result_guid` path, and cancel is a no-op. F9 /
//!     Ctrl+O / `$DEFIMPORT` use the same import picker.
//! 11. **`$BTCLOSE` / close**: the original returned to the previously active
//!     editor; the port's editor switching is run-loop based (`app::run`), so
//!     closing the Docklands editor ends the run (after autosave when
//!     `$CBAUTOSAVE` is checked).
//! 12. **Goods drag-and-drop** from the trigger list (`LVN_BEGINDRAG` +
//!     `$DRAGOBJ` + primary-up on a slot) is not ported: the native event layer
//!     has no drag notifications. Selecting a goods slot (`CHECKGOODSBUTTONS`)
//!     still jumps to the slot's unlock trigger.
//! 13. **5.55 additions**: move-up/down trader buttons (`$BTMOVEUP`/
//!     `$BTMOVEDOWN`), `SORTTRADERS` and the 5.55 tooltip layout are not part
//!     of the 5.5-derived F51 inventory; the 5.55 tooltip (`name`, translated
//!     level, unlock GUID) is used because it is informational only.
//! 14. **`$BTHELPDOCKLANDS` / `$BTHELPTRIGGER`** (`INFOBOX("#docklands")` /
//!     `INFOBOX("#trigger")`) open the in-process native `HtmlPanel`
//!     (`html_ui.rs`, F49) instead of launching the external browser; the
//!     panel renders the shipped help file as plain text (only German help
//!     ships) with its own missing-file fallback, closes on `Esc`/close and
//!     is dropped on language switch/editor close. `$BTTRADERLOAD` keeps the
//!     `SEPMODLOAD` folder filter `<sorter>dock_*`; the `$DEFTOOLS` arm is a
//!     no-op because F51 has no tools button or menu spec (`EXTRA_F51_MENUS`
//!     is empty).
//! 15. **Trade-route settings** are loaded into app state and exposed through
//!     test helpers (`test_trade_route`/`test_save_trade_route`/
//!     `test_load_trade_route`); no F51 widgets exist for them and
//!     `$BTTRADERSAVE`/`$BTEXPORT` do not silently create `0Global`.
//! 16. **`$BTEXPORT`**: "Install MOD?" / `AUTOINSTALL` and `modinfo.json` are
//!     not ported (notes in the export status/confirmation); `modtool.tag`,
//!     the combined `assets.xml` and the data tree are written by
//!     `DocklandsController::export_mod`.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::UI::Controls::{UDM_SETBUDDY, UDM_SETRANGE32};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GWL_STYLE, GetClientRect, GetCursorPos,
    GetWindowLongPtrW, GetWindowRect, MF_POPUP, MF_SEPARATOR, MF_STRING, SendMessageW,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
};

use modtool_core::asset_xml::Document;
use modtool_features::docklands::{
    COST_SLOTS, DEFAULT_BACK_BUTTON_IMAGE, DOCK_EMPTY_BUTTON_IMAGE, DOCKLAND_MAIN_FILE,
    DOCKLAND_MAIN_GUID, DOCKLANDS_MOD_TYPE, DocklandsConfig, DocklandsController, DocklandsCosts,
    DocklandsError, DocklandsState, GOODS_SLOTS, MODULE_COUNT, MODULE_EXPORT_LEVELS, MODULE_NAMES,
    MODULE_ROWS, ModExportOutcome, ModImportOutcome, TRADE_TRIGGER_TYPES, TRADE_UPGRADE_ROWS,
    TradeLevel, TradeRarity, TradeRouteSaveOutcome, TradeRouteSettings, TradeTraderSave,
    TriggerListRow, available_docklands_mods,
};
use modtool_features::translation::{GameTextDictionary, sort_prefix};
use modtool_features::triggers::{
    TriggerCacheStore, TriggerMode as DockTriggerMode, TriggerState as DockTriggerState,
    TriggerTarget as DockTriggerTarget,
};
use modtool_mods::Guid;

use crate::app::{APP_TITLE, EditorKind, LaunchOptions, Prompt, build_prompt};
use crate::choice::{QuickChoice, QuickChoiceParams};
use crate::form::{Kind, Lang, translate};
use crate::form_data_extra;
use crate::html_ui::{HtmlCommand, HtmlPanel, HtmlPanelOptions};
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages};
use crate::quickload::{QuickLoad, QuickLoadEnv};
use crate::resources::Resources;
use crate::texts::GameTexts;

/// The 30 Updowns (`$BTADDMODULES_INC[m][r]`) have no parent in the generated
/// F51 spec; this attaches each of them to its `$ADDMODULES[m][r]` input.
fn attach_updown_buddies(form: &NativeForm) {
    for module in 0..MODULE_COUNT {
        for row in 0..MODULE_ROWS {
            let updown_var = format!("$BTADDMODULES_INC[{module}][{row}]");
            let buddy_var = format!("$ADDMODULES[{module}][{row}]");
            if let (Some(updown), Some(buddy)) =
                (form.hwnd_by_var(&updown_var), form.hwnd_by_var(&buddy_var))
            {
                unsafe {
                    SendMessageW(updown, UDM_SETBUDDY, buddy as usize, 0);
                    SendMessageW(updown, UDM_SETRANGE32, 0, 0);
                }
            }
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn opt(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// `$PREFIX[n]` → `n`.
fn indexed(var: &str, prefix: &str) -> Option<usize> {
    let rest = var
        .strip_prefix(prefix)?
        .strip_prefix('[')?
        .strip_suffix(']')?;
    rest.parse::<usize>().ok()
}

/// `$PREFIX[n][m]` → `(n, m)`.
fn matrix(var: &str, prefix: &str) -> Option<(usize, usize)> {
    let rest = var.strip_prefix(prefix)?.strip_prefix('[')?;
    let (first, second) = rest.split_once("][")?;
    let second = second.strip_suffix(']')?;
    Some((first.parse::<usize>().ok()?, second.parse::<usize>().ok()?))
}

fn goods_slot_from_var(var: &str) -> Option<usize> {
    indexed(var, "$BTDOCKLANDTRADERGOODS")
}

/// Extract the GUID from a QuickLoad result (`"guid"` in mode 0,
/// `"name->guid"` in other modes, `"name->guid;..."` for multi-select).
fn parse_quickload_guid(text: &str) -> Option<Guid> {
    let tail = text.rsplit("->").next().unwrap_or(text);
    let tail = tail.rsplit(';').next().unwrap_or(tail);
    Guid::parse(tail.trim())
        .ok()
        .filter(|guid| guid.value() > 0)
}

fn trigger_target_mut<'a>(
    state: &'a mut DockTriggerState,
    var: &str,
) -> Option<&'a mut DockTriggerTarget> {
    let base = var.strip_suffix("GUID").unwrap_or(var);
    Some(match base {
        "$ITRIGGERUNHIDEPOPULATION" => &mut state.unhide_population,
        "$ITRIGGERUNLOCKPOPULATION" => &mut state.unlock_population,
        "$ITRIGGERUNHIDEOBJECT" => &mut state.unhide_object,
        "$ITRIGGERUNLOCKOBJECT" => &mut state.unlock_object,
        _ => return None,
    })
}

fn trigger_button_for_guid_var(var: &str) -> Option<String> {
    let base = var.strip_suffix("GUID")?;
    let rest = base.strip_prefix("$ITRIGGER")?;
    Some(format!("$BTTRIGGER{rest}"))
}

/// Pending action of the shared prompt / QuickLoad / QuickChoice dialogs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DockAction {
    AddTrader,
    NewTrigger,
    ExportMod,
    ImportMod,
    CostIngredient(usize),
    ContextProduct,
    GoodsChoose(usize),
    GoodsInsert(usize),
    TriggerPopulation { unlock: bool },
    TriggerObject { unlock: bool },
    ImportTrigger,
}

/// `QUICKLOAD` filter of `$BTTRIGGERUNHIDEOBJECT` / `$BTTRIGGERUNLOCKOBJECT`
/// (52263: `$FLTALLBUILDINGS` = `_tPublicAll;_bMonument`).
const OBJECT_TRIGGER_FILTER: &str = "_tFarmsAll;_tFactoriesAll;_tPublicAll;_bMonument;_sShipsAll;_tFarmsMods;_tFactoriesMods;_sShipsMods;_tPublicMods";
/// `QUICKLOAD` filter of `$BTIMPORTTRIGGER`.
const IMPORT_TRIGGER_FILTER: &str = "_tFarmsAll;_tFactoriesAll;_iItemsAll;_pProductsAll;_sShipsAll";

pub struct DocklandsApp {
    opts: LaunchOptions,
    resources: Resources,
    lang: Lang,
    form: NativeForm,
    texts: GameTexts,
    controller: DocklandsController,
    opened: bool,
    open_error: Option<String>,
    autosave: bool,
    trigger_bind: bool,
    trade_route: TradeRouteSettings,
    /// `opts.auto_save` was given: `$BTEXPORT` writes `dock_docklands` to the
    /// override `mods_root` without prompts.
    auto_export: bool,
    /// Test helper: modal message boxes are suppressed and yes/no questions
    /// answer "yes" (the text is recorded for `test_last_message`).
    auto_confirm: Cell<bool>,
    last_message: RefCell<Option<String>>,
    status: Option<String>,
    export_status: Option<String>,
    /// `0Global` trade-route test helper status (`test_save_trade_route`).
    route_status: Option<String>,
    prompt: Option<Prompt>,
    prompt_action: Option<DockAction>,
    quickload: Option<QuickLoad>,
    quick_action: Option<DockAction>,
    quickchoice: Option<QuickChoice>,
    quickchoice_action: Option<DockAction>,
    /// Test/automation seam: canned result for the next import picker call.
    import_pick: Option<String>,
    /// In-process native help panel (`INFOBOX` → `HtmlPanel`, F49).
    html: Option<HtmlPanel>,
    quit: bool,
    next_editor: Option<EditorKind>,
    started: Instant,
    report_written: bool,
}

impl DocklandsApp {
    pub fn new(opts: LaunchOptions) -> Result<Self, String> {
        let resources = Resources::discover(
            opts.assets.as_deref(),
            opts.res.as_deref(),
            opts.editor_files.as_deref(),
            opts.texts.as_deref(),
            opts.modtool_dir.as_deref(),
        );
        let config = default_config(&resources, &opts);
        Self::new_with_config(opts, resources, config)
    }

    fn new_with_config(
        opts: LaunchOptions,
        resources: Resources,
        mut config: DocklandsConfig,
    ) -> Result<Self, String> {
        let lang = opts.lang;
        let texts = resources.load_texts(lang).unwrap_or_default();
        let auto_export = opts.auto_save.is_some();
        if let Some(dir) = &opts.auto_save {
            config.mods_root = dir.clone();
        }
        let names = load_names(&resources, lang);
        let controller = DocklandsController::with_names(config, names);
        let form = create_form(&resources, lang, &opts)?;
        attach_updown_buddies(&form);
        let mut app = Self {
            opts,
            resources,
            lang,
            form,
            texts,
            controller,
            opened: false,
            open_error: None,
            autosave: false,
            trigger_bind: false,
            trade_route: TradeRouteSettings::default(),
            auto_export,
            auto_confirm: Cell::new(false),
            last_message: RefCell::new(None),
            status: None,
            export_status: None,
            route_status: None,
            prompt: None,
            prompt_action: None,
            quickload: None,
            quick_action: None,
            quickchoice: None,
            quickchoice_action: None,
            import_pick: None,
            html: None,
            quit: false,
            next_editor: None,
            started: Instant::now(),
            report_written: false,
        };
        app.initialise_controls();
        app.sync_form_from_state();
        app.form.show();
        if !app.opts.no_load {
            app.open_workspace();
        }
        Ok(app)
    }

    /// `TEXTFORID` with the `"0"` → `""` quirk of the AutoIt helper.
    fn text_for(&self, guid: &str) -> String {
        let guid = guid.trim();
        if guid.is_empty() {
            return String::new();
        }
        if guid == "0" && !self.controller.names().contains_key("0") {
            return String::new();
        }
        self.controller.names().text_for_id(guid)
    }

    fn show_message_box(&self, text: &str, flags: u32) -> i32 {
        self.last_message.replace(Some(text.to_owned()));
        if self.auto_confirm.get() {
            return 1;
        }
        message_box(self.form.hwnd, text, APP_TITLE, flags)
    }

    fn confirm_yes_no(&self, text: &str) -> bool {
        self.last_message.replace(Some(text.to_owned()));
        if self.auto_confirm.get() {
            return true;
        }
        message_box(self.form.hwnd, text, APP_TITLE, 0x24) == 6
    }

    fn error_box(&mut self, text: &str) {
        self.show_message_box(text, 0x30);
    }

    fn set_status(&mut self, text: impl Into<String>) {
        self.status = Some(text.into());
    }

    /// Docklands setup (`CREATEDOCKLANDSGUI` 68911–69069): trigger type combo,
    /// bonus/autosave checkboxes, trigger editor button states and trigger
    /// radio panel defaults.
    fn initialise_controls(&mut self) {
        let types: Vec<String> = TRADE_TRIGGER_TYPES
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        self.form
            .combo_set_items("$IPLAYERCOUNTER", &types, Some(0));
        let bonus = self.controller.config().bonus_mod_docklands;
        self.form.set_checked("$CBBONUSMODS", bonus);
        self.form.set_checked("$CBAUTOSAVE", self.autosave);
        self.form
            .set_image("$BTTRIGGERBIND", &self.resources, "bt_trigger_bind_d.bmp");
        self.apply_trigger_button_state();
        let trigger = self.controller.state().trigger_state;
        let bind = self.trigger_bind;
        self.sync_trigger_panel(&trigger, bind);
    }

    fn open_workspace(&mut self) {
        match self.controller.open() {
            Ok(outcome) => {
                self.opened = true;
                self.open_error = None;
                self.trade_route = self
                    .controller
                    .load_trade_route()
                    .ok()
                    .flatten()
                    .unwrap_or_default();
                self.status = Some(format!(
                    "workspace opened: {} trader(s), {} trigger(s), {} good(s){}",
                    outcome.refresh.trader_count,
                    outcome.refresh.trigger_count,
                    outcome.refresh.goods_count,
                    if outcome.restored_workspace {
                        ", restored from source"
                    } else {
                        ""
                    }
                ));
                self.sync_form_from_state();
            }
            Err(error) => {
                self.opened = false;
                self.open_error = Some(error.to_string());
                self.error_box(&format!("Could not open the Docklands workspace: {error}"));
                self.sync_form_from_state();
            }
        }
    }

    pub fn run_loop(&mut self) -> Option<EditorKind> {
        let deadline = self
            .opts
            .auto_close_ms
            .map(|ms| self.started + Duration::from_millis(ms));
        loop {
            if self.opts.exit_after_bind && (self.opened || self.opts.no_load) {
                self.write_report();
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
        if let Some(quickload) = self.quickload.take() {
            drop(quickload);
        }
        if let Some(choice) = self.quickchoice.take() {
            drop(choice);
        }
        if let Some(panel) = self.html.take() {
            panel.close();
        }
        self.write_report();
        self.next_editor
    }

    // -----------------------------------------------------------------
    // State -> form
    // -----------------------------------------------------------------

    fn apply_trigger_mode(&self, mode: DockTriggerMode) {
        let radios = [
            ("$CTRIGGERTRUE", DockTriggerMode::AlwaysTrue),
            ("$CTRIGGERPOPULATION", DockTriggerMode::Population),
            ("$CTRIGGEROBJECT", DockTriggerMode::Objects),
            ("$CTRIGGERUNLOCK", DockTriggerMode::Unlock),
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
            DockTriggerMode::AlwaysTrue => {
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
            DockTriggerMode::Objects => {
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
            DockTriggerMode::Population => {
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
            DockTriggerMode::Unlock => {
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

    /// `UPDATETRIGGERBUTTONS` (69854–69880) from the backend enable flags.
    fn apply_trigger_button_state(&self) {
        let editor = self.controller.state().trigger_editor.clone();
        self.form
            .set_enabled_var("$ICOUNTERAMOUNT", editor.amount_enabled);
        self.form
            .set_enabled_var("$LBLAMOUNT", editor.amount_enabled);
        self.form
            .set_enabled_var("$ICONTEXTTEXT", editor.context_enabled);
        self.form
            .set_enabled_var("$LBLGOOD", editor.good_label_enabled);
    }

    /// Docklands unlock trigger panel (`CREATETRIGGERGUI` layout 0).
    fn sync_trigger_panel(&self, trigger: &DockTriggerState, bind: bool) {
        self.apply_trigger_mode(trigger.mode);
        let pairs: [(&str, &str, &str, &DockTriggerTarget); 4] = [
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
        for (button, amount_var, guid_var, target) in pairs {
            let guid_text = target.guid.map(|guid| guid.to_string()).unwrap_or_default();
            let label = if guid_text.is_empty() {
                String::new()
            } else {
                self.text_for(&guid_text)
            };
            self.form.set_text(button, &label);
            self.form.set_text(
                amount_var,
                &target
                    .amount
                    .map(|amount| amount.to_string())
                    .unwrap_or_default(),
            );
            self.form.set_text(guid_var, &guid_text);
        }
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

    fn update_cost_button(&self, slot: usize) {
        let ingredient = self
            .controller
            .state()
            .costs
            .slots
            .get(slot)
            .and_then(|cost| cost.ingredient);
        let var = format!("$COST_INGREDIENTS[{slot}]");
        match ingredient {
            Some(guid) => {
                self.form
                    .set_image(&var, &self.resources, DEFAULT_BACK_BUTTON_IMAGE);
                self.form
                    .update_tip(&var, &self.text_for(&guid.to_string()));
            }
            None => {
                self.form.set_image(&var, &self.resources, "icon_empty.bmp");
                self.form.update_tip(&var, "");
            }
        }
    }

    fn sync_form_from_state(&mut self) {
        let state = self.controller.state().clone();
        let bonus = self.controller.config().bonus_mod_docklands;

        self.form.set_checked("$CBBONUSMODS", bonus);
        self.form.set_checked("$CBAUTOSAVE", self.autosave);

        // ---- Module grid (ADDMODULES[module][row]) -------------------
        for module in 0..MODULE_COUNT {
            for row in 0..MODULE_ROWS {
                self.form.set_text(
                    &format!("$ADDMODULES[{module}][{row}]"),
                    &state.modules.values[module][row].to_string(),
                );
            }
        }

        // ---- Trade upgrades (TRADELEVELS[row][Factor/NeededAmount]) --
        for (row, upgrade) in state.trade_upgrades.rows.iter().enumerate() {
            self.form.set_text(
                &format!("$TRADELEVELS[{row}][0]"),
                upgrade.factor.as_deref().unwrap_or(""),
            );
            self.form.set_text(
                &format!("$TRADELEVELS[{row}][1]"),
                upgrade.needed_amount.as_deref().unwrap_or(""),
            );
        }

        // ---- Waiting time --------------------------------------------
        self.form.set_text("$IWAITTIME", &state.transfer_time_text);

        // ---- Trader list ---------------------------------------------
        self.form.listview_clear("$LTRADERLIST");
        for row in &state.traders {
            self.form.listview_add_row(
                "$LTRADERLIST",
                &[row.name.clone(), row.guid.to_string(), row.desc.clone()],
            );
        }
        if let Some(index) = state.selected_trader
            && index < state.traders.len()
        {
            self.form.listview_select("$LTRADERLIST", index);
        }

        // ---- Trigger definition list ---------------------------------
        self.form.listview_clear("$LTRIGGERLIST");
        for row in &state.triggers {
            self.form
                .listview_add_row("$LTRIGGERLIST", &[row.name.clone(), row.guid.to_string()]);
        }
        if let Some(index) = state.selected_trigger
            && index < state.triggers.len()
        {
            self.form.listview_select("$LTRIGGERLIST", index);
        }

        // ---- Trigger editor ($IPLAYERCOUNTER/... ) -------------------
        let editor = &state.trigger_editor;
        match TRADE_TRIGGER_TYPES
            .iter()
            .position(|type_name| *type_name == editor.type_name)
        {
            Some(index) => self.form.combo_select("$IPLAYERCOUNTER", index),
            None => self.form.set_text("$IPLAYERCOUNTER", &editor.type_name),
        }
        self.form.set_text("$ICOUNTERAMOUNT", &editor.amount);
        self.form.set_text("$ICONTEXT", &editor.context);
        self.form.set_text("$ICONTEXTTEXT", &editor.context_text);
        self.apply_trigger_button_state();

        // ---- Trader header -------------------------------------------
        let (trader_name, trader_tip) = match &state.trader_display {
            Some(display) => (
                display.name.clone(),
                match &display.icon {
                    Some(icon) => format!("{} [{icon}]", display.name),
                    None => display.name.clone(),
                },
            ),
            None => (String::new(), String::new()),
        };
        self.form.set_text("$LBTRADER", &trader_name);
        self.form.update_tip("$PICTRADER", &trader_tip);
        self.form.set_visible_var("$SHADERTRADE", false);

        // ---- Goods grid (4 x 5) --------------------------------------
        for slot in 0..GOODS_SLOTS {
            let button_var = format!("$BTDOCKLANDTRADERGOODS[{slot}]");
            let flag_var = format!("$BTDOCKLANDTRADERGOODSSELECTED[{slot}]");
            match state.goods.get(slot) {
                Some(entry) => {
                    let level = entry.level.as_str();
                    let mut backdrop = format!("back_{}.bmp", level.to_lowercase());
                    if self.resources.res_file(&backdrop).is_none() {
                        backdrop = DEFAULT_BACK_BUTTON_IMAGE.to_owned();
                    }
                    self.form.set_image(&button_var, &self.resources, &backdrop);
                    let good_name = self.text_for(&entry.good.to_string());
                    let tip = format!(
                        "{good_name}\r\n{}\r\n{}",
                        translate(self.lang, level),
                        entry.unlock
                    );
                    self.form.update_tip(&button_var, &tip);
                    self.form.set_text(
                        &button_var,
                        &format!("{}|{}|{}", entry.good, level, entry.unlock),
                    );
                }
                None => {
                    self.form
                        .set_image(&button_var, &self.resources, DOCK_EMPTY_BUTTON_IMAGE);
                    self.form.update_tip(&button_var, "");
                    self.form.set_text(&button_var, "");
                }
            }
            let selected = state.selector.get(slot).copied().unwrap_or(false);
            self.form.set_image(
                &flag_var,
                &self.resources,
                if selected {
                    "bt_res_selected.bmp"
                } else {
                    "bt_res_deselected.bmp"
                },
            );
        }

        // ---- Cost editor ---------------------------------------------
        for slot in 0..COST_SLOTS {
            let cost = state.costs.slots.get(slot).cloned().unwrap_or_default();
            self.form.set_text(
                &format!("$COST_AMOUNTS[{slot}]"),
                &cost
                    .amount
                    .map(|amount| amount.to_string())
                    .unwrap_or_default(),
            );
            self.form.set_text(
                &format!("$COST_INGREDIENTSGUID[{slot}]"),
                &cost
                    .ingredient
                    .map(|guid| guid.to_string())
                    .unwrap_or_default(),
            );
            self.update_cost_button(slot);
        }

        // ---- Dock trigger panel --------------------------------------
        let bind = self.trigger_bind;
        self.sync_trigger_panel(&state.trigger_state, bind);
    }

    /// Update localized names after a language switch without discarding
    /// unsaved state (`refresh()` would reset selections/goods).
    fn relocalize_state(&mut self) {
        let mut names = load_names(&self.resources, self.lang);
        let text_path = self.controller.config().workspace_texts_path();
        if text_path.is_file() {
            let _ = names.read_mod_lang_text_file(&text_path);
        }
        self.controller.set_names(names);
        let names = self.controller.names().clone();
        let state = self.controller.state_mut();
        for row in &mut state.traders {
            row.name = names.text_for_id(&row.guid.to_string());
            row.desc_text = names.text_for_id(&row.desc);
        }
        if let Some(display) = state.trader_display.as_mut() {
            display.name = names.text_for_id(&display.guid.to_string());
            display.desc_text = names.text_for_id(&display.desc);
        }
        let editor = &mut state.trigger_editor;
        editor.context_text =
            if modtool_features::docklands::TradeTriggerKind::parse(&editor.type_name)
                .uses_context()
            {
                names.text_for_id(&editor.context)
            } else {
                String::new()
            };
    }

    // -----------------------------------------------------------------
    // Form -> state (editing)
    // -----------------------------------------------------------------

    fn commit_value(&mut self, var: &str, value: &str) {
        if let Some((module, row)) = matrix(var, "$ADDMODULES") {
            if module < MODULE_COUNT && row < MODULE_ROWS {
                let parsed = value.trim().parse::<u32>().unwrap_or(0);
                let modules = &mut self.controller.state_mut().modules;
                if row < MODULE_EXPORT_LEVELS {
                    modules.set_additional(module, row, parsed);
                } else {
                    modules.set_base_limit(module, parsed);
                }
            }
            return;
        }
        if let Some((row, column)) = matrix(var, "$TRADELEVELS") {
            if row < TRADE_UPGRADE_ROWS && column < 2 {
                let rarity = TradeRarity::UI_ORDER[row];
                let upgrade = self.controller.state_mut().trade_upgrades.get_mut(rarity);
                if column == 0 {
                    upgrade.factor = opt(value);
                } else {
                    upgrade.needed_amount = opt(value);
                }
            }
            return;
        }
        if let Some(slot) = indexed(var, "$COST_AMOUNTS") {
            if slot < COST_SLOTS {
                self.controller.state_mut().costs.slots[slot].amount =
                    opt(value).and_then(|text| text.parse::<u32>().ok());
            }
            return;
        }
        if let Some(slot) = indexed(var, "$COST_INGREDIENTSGUID") {
            if slot < COST_SLOTS {
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    self.controller.state_mut().costs.slots[slot].ingredient = None;
                } else if let Ok(guid) = Guid::parse(trimmed) {
                    let ingredient = if guid.value() > 0 { Some(guid) } else { None };
                    self.controller.state_mut().costs.slots[slot].ingredient = ingredient;
                }
                self.update_cost_button(slot);
            }
            return;
        }
        match var {
            "$IWAITTIME" => {
                self.controller.state_mut().transfer_time_text = value.to_owned();
            }
            "$ICOUNTERAMOUNT" => {
                self.controller.state_mut().trigger_editor.amount = value.to_owned();
            }
            "$ICONTEXT" => {
                let context = value.trim().to_owned();
                let context_text = if context.is_empty() {
                    String::new()
                } else {
                    self.text_for(&context)
                };
                let editor = &mut self.controller.state_mut().trigger_editor;
                editor.context = context;
                editor.context_text = context_text.clone();
                self.form.set_text("$ICONTEXTTEXT", &context_text);
            }
            other => {
                let is_guid = other.ends_with("GUID");
                let mut handled = false;
                if let Some(target) =
                    trigger_target_mut(&mut self.controller.state_mut().trigger_state, other)
                {
                    let trimmed = value.trim();
                    if is_guid {
                        target.guid = if trimmed.is_empty() {
                            None
                        } else {
                            Guid::parse(trimmed).ok().filter(|guid| guid.value() > 0)
                        };
                    } else {
                        target.amount = if trimmed.is_empty() {
                            None
                        } else {
                            trimmed.parse::<u32>().ok()
                        };
                    }
                    handled = true;
                }
                if handled && is_guid {
                    let trigger_state = self.controller.state().trigger_state;
                    let target = trigger_target_value(&trigger_state, other);
                    let label = target
                        .guid
                        .map(|guid| self.text_for(&guid.to_string()))
                        .unwrap_or_default();
                    if let Some(button) = trigger_button_for_guid_var(other) {
                        self.form.set_text(&button, &label);
                    }
                }
            }
        }
    }

    fn commit_check(&mut self, var: &str, checked: bool) {
        match var {
            "$CBBONUSMODS" => {
                if checked == self.controller.config().bonus_mod_docklands {
                    return;
                }
                match self.controller.set_bonus_mode(checked) {
                    Ok(outcome) => {
                        self.set_status(outcome.note);
                        self.sync_form_from_state();
                    }
                    Err(error) => {
                        self.form.set_checked("$CBBONUSMODS", !checked);
                        self.error_box(&format!("Could not switch the trader source: {error}"));
                    }
                }
            }
            "$CBAUTOSAVE" => {
                self.autosave = checked;
            }
            _ => {}
        }
    }

    fn handle_combo_change(&mut self, var: &str) {
        if var != "$IPLAYERCOUNTER" {
            return;
        }
        let type_name = match self.form.combo_selected("$IPLAYERCOUNTER") {
            Some(index) => TRADE_TRIGGER_TYPES
                .get(index)
                .map(|value| (*value).to_owned())
                .unwrap_or_else(|| self.form.text("$IPLAYERCOUNTER")),
            None => self.form.text("$IPLAYERCOUNTER"),
        };
        self.controller.set_trade_trigger_type(type_name.trim());
        let editor = self.controller.state().trigger_editor.clone();
        self.form.set_text("$ICONTEXTTEXT", &editor.context_text);
        self.apply_trigger_button_state();
    }

    // -----------------------------------------------------------------
    // Event dispatch
    // -----------------------------------------------------------------

    fn dispatch(&mut self, event: UiEvent) {
        if self.prompt.is_some() {
            self.dispatch_prompt(event);
            return;
        }
        if self.quickload.is_some() {
            self.dispatch_quickload(event);
            return;
        }
        if self.quickchoice.is_some() {
            self.dispatch_quickchoice(event);
            return;
        }
        if self.dispatch_html(event) {
            return;
        }
        self.dispatch_main(event);
    }

    /// Route events for the in-process help panel (`INFOBOX` → `HtmlPanel`):
    /// panel button clicks/close go through `HtmlPanel::handle_event`; `Esc`
    /// while the panel is visible closes it; the panel is dropped when hidden.
    /// Returns `true` when the event was consumed by the panel.
    fn dispatch_html(&mut self, event: UiEvent) -> bool {
        let Some(panel) = self.html.as_mut() else {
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
            if hide && let Some(panel) = self.html.take() {
                panel.close();
            }
            return true;
        }
        if panel.is_visible() && matches!(event, UiEvent::Key { vk, .. } if vk == 0x1B) {
            if let Some(panel) = self.html.take() {
                panel.close();
            }
            return true;
        }
        false
    }

    fn dispatch_main(&mut self, event: UiEvent) {
        match event {
            UiEvent::Close { window } if window == self.form.hwnd as isize => self.quit = true,
            UiEvent::Destroyed { window } if window == self.form.hwnd as isize => self.quit = true,
            UiEvent::Command { window, id, code } if window == self.form.hwnd as isize => {
                self.handle_command(id, code);
            }
            UiEvent::MenuCommand { window, .. } if window == self.form.hwnd as isize => {}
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

    fn dispatch_prompt(&mut self, event: UiEvent) {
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
            let action = self.prompt_action.take();
            drop(prompt);
            self.form.enable(true);
            self.form.foreground();
            if main_close {
                self.quit = true;
                return;
            }
            if accepted {
                self.finish_prompt(action, value);
            }
        }
    }

    fn dispatch_quickload(&mut self, event: UiEvent) {
        let Some(quickload) = self.quickload.as_mut() else {
            return;
        };
        let main_close = matches!(
            event,
            UiEvent::Close { window } if window == self.form.hwnd as isize
        );
        let finished = {
            let env = QuickLoadEnv {
                resources: &self.resources,
                loaded: None,
                texts: &self.texts,
            };
            quickload.handle_event(event, &env)
        };
        if finished || main_close {
            let quickload = self.quickload.take().expect("quickload");
            let accepted = quickload.accepted;
            let result = quickload.result.clone();
            let action = self.quick_action.take();
            drop(quickload);
            self.form.enable(true);
            self.form.foreground();
            if main_close {
                self.quit = true;
                return;
            }
            if accepted {
                if let Some(result) = result {
                    self.finish_quick_action(action, result.text);
                }
            }
        }
    }

    fn dispatch_quickchoice(&mut self, event: UiEvent) {
        let Some(choice) = self.quickchoice.as_mut() else {
            return;
        };
        let main_close = matches!(
            event,
            UiEvent::Close { window } if window == self.form.hwnd as isize
        );
        let finished = choice.handle_event(event);
        if finished || main_close {
            let choice = self.quickchoice.take().expect("quickchoice");
            let accepted = choice.accepted;
            let result = choice.result.clone();
            let action = self.quickchoice_action.take();
            drop(choice);
            self.form.enable(true);
            self.form.foreground();
            if main_close {
                self.quit = true;
                return;
            }
            if accepted {
                if let Some(result) = result {
                    self.finish_quick_action(action, result);
                }
            }
        }
    }

    /// `CHECKKEYBOARD` (52123–52187) + `CHECKDEFBUTTONS` (port convention).
    fn handle_key(&mut self, vk: u32, ctrl: bool) {
        match vk {
            0x70 /* F1 */ => self.request_editor(EditorKind::Product),
            0x71 /* F2 */ => self.request_editor(EditorKind::Farm),
            0x72 /* F3 */ => self.request_editor(EditorKind::Factory),
            0x73 /* F4 */ => self.request_editor(EditorKind::Item),
            0x74 /* F5 */ => self.request_editor(EditorKind::Vehicle),
            0x75 /* F6 */ => self.request_editor(EditorKind::Public),
            0x76 /* F7 */ => self.switch_language(),
            0x77 /* F8 */ => self.open_xml_search_dialog(),
            0x78 /* F9 */ => self.import_object_action(),
            0x79 /* F10 */ => self.start_export(),
            0x4F /* O */ if ctrl => {
                self.import_object_action();
            }
            0x53 /* S */ if ctrl => self.start_export(),
            _ => {}
        }
    }

    fn handle_notify(&mut self, id: u32, code: u32) {
        let kind = self.form.kind_by_control_id(id);
        let var = self.form.var_by_control_id(id).unwrap_or("");
        match kind {
            Some(Kind::ListView) => {
                let code = code as i32;
                // Shared notify handler: NM_CLICK / NM_DBLCLK on the trader or
                // trigger list sets $IDDBLCLK = 14/15 → $BTTRADEUPDATE /
                // $BTTRIGGERUPDATE.
                if matches!(code, -2 | -3) {
                    match var {
                        "$LTRADERLIST" => self.trader_update(),
                        "$LTRIGGERLIST" => self.trigger_update(),
                        _ => {}
                    }
                }
            }
            Some(Kind::Updown) => {
                // $BTADDMODULES_INC[m][r] spin changed its buddy.
                if let Some((module, row)) = matrix(var, "$BTADDMODULES_INC")
                    && module < MODULE_COUNT
                    && row < MODULE_ROWS
                {
                    let buddy = format!("$ADDMODULES[{module}][{row}]");
                    let value = self.form.text(&buddy);
                    self.commit_value(&buddy, &value);
                }
            }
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
        if let Some(slot) = goods_slot_from_var(hwnd) {
            self.show_goods_context_menu(slot);
        }
    }

    fn handle_command(&mut self, id: u32, code: u16) {
        let Some(var) = self.form.var_by_control_id(id) else {
            return;
        };
        let kind = self.form.kind_by_control_id(id);
        match code {
            0x0300 => {
                // EN_CHANGE
                let value = self.form.text(var);
                self.commit_value(var, &value);
            }
            1 | 5 => {
                // CBN_SELCHANGE / CBN_EDITCHANGE
                self.handle_combo_change(var);
            }
            0 => match kind {
                Some(Kind::Checkbox) => {
                    let checked = self.form.is_checked(var);
                    self.commit_check(var, checked);
                }
                Some(Kind::Radio) => {
                    if self.form.is_checked(var) {
                        let mode = match var {
                            "$CTRIGGERPOPULATION" => DockTriggerMode::Population,
                            "$CTRIGGEROBJECT" => DockTriggerMode::Objects,
                            "$CTRIGGERUNLOCK" => DockTriggerMode::Unlock,
                            _ => DockTriggerMode::AlwaysTrue,
                        };
                        self.controller.state_mut().trigger_state.mode = mode;
                        self.apply_trigger_mode(mode);
                    }
                }
                _ => self.handle_click(var),
            },
            _ => {}
        }
    }

    fn handle_click(&mut self, var: &str) {
        // Goods slots, cost rows (checked before the fixed match).
        if let Some(slot) = goods_slot_from_var(var) {
            if slot < GOODS_SLOTS {
                self.goods_button_click(slot);
            }
            return;
        }
        if let Some(slot) = indexed(var, "$COST_INGREDIENTS") {
            if slot < COST_SLOTS {
                // CHECKCOSTS: QUICKLOAD("", "#_pProducts", 2, 0, $PARENT).
                self.open_quickload("#_pProducts", 0, 0, DockAction::CostIngredient(slot));
            }
            return;
        }
        match var {
            "$BTHELPDOCKLANDS" => self.open_help("#docklands"),
            "$BTHELPTRIGGER" => self.open_help("#trigger"),
            "$COST_BT_RESTORE" => self.restore_costs(),
            "$COST_BT_SAVE" => self.save_docklands_action(),
            "$BTTRADEUPDATE" => self.trader_update(),
            "$BTTRIGGERUPDATE" => self.trigger_update(),
            "$BTADDNEWTRADER" => {
                let message = translate(self.lang, "New Trader Name");
                self.open_prompt(&message, "Ye olde Shoppe", DockAction::AddTrader);
            }
            "$BTDELETETRADER" => self.delete_trader_action(),
            "$BTTRIGGERSAVEAS" => {
                let message = translate(self.lang, "New Trigger Name:");
                self.open_prompt(&message, "Trigger", DockAction::NewTrigger);
            }
            "$BTTRIGGERSAVE" => self.save_trigger_action(),
            "$BTTRIGGERREMOVE" => self.delete_trigger_action(),
            "$BTTRIGGERRESTORE" => self.restore_trigger_action(),
            "$BTTRIGGERRESTOREALL" => self.restore_all_triggers_action(),
            "$BTTRADERRESTORE" => self.restore_all_settings_action(),
            "$BTTRADERLOAD" => self.start_import_mod(),
            "$BTTRADERSAVE" => self.save_all_action(),
            "$BTEXPORT" => self.start_export(),
            "$BTCLOSE" => self.close_action(),
            "$ICONTEXTTEXT" => {
                // QUICKLOAD("", "_pProductsAll;_pProductsMODs", "", 0, $PARENT)
                self.open_quickload(
                    "_pProductsAll;_pProductsMODs",
                    0,
                    0,
                    DockAction::ContextProduct,
                );
            }
            "$BTFINDTRIGGER" => self.find_dock_trigger(),
            "$BTIMPORTTRIGGER" => {
                // QUICKLOAD("", "_tFarmsAll;...;_sShipsAll", 2, 0, $PARENT)
                // then FINDTRIGGERS($RES).
                self.open_quickload(IMPORT_TRIGGER_FILTER, 2, 0, DockAction::ImportTrigger);
            }
            "$BTTRIGGERBIND" => self.toggle_trigger_bind(),
            "$BTTRIGGERUNHIDEPOPULATION" => self.open_trigger_picker(true, false),
            "$BTTRIGGERUNLOCKPOPULATION" => self.open_trigger_picker(true, true),
            "$BTTRIGGERUNHIDEOBJECT" => self.open_trigger_picker(false, false),
            "$BTTRIGGERUNLOCKOBJECT" => self.open_trigger_picker(false, true),
            // Shell/sidebar switches (not part of F51; handled per convention).
            "$BTSWITCHLANG" => self.switch_language(),
            "$DEFEXPORT" => self.start_export(),
            "$DEFCANCEL" => self.close_action(),
            "$DEFPRODUCT" => self.request_editor(EditorKind::Product),
            "$DEFFARM" => self.request_editor(EditorKind::Farm),
            "$DEFFACTORY" => self.request_editor(EditorKind::Factory),
            "$DEFITEM" => self.request_editor(EditorKind::Item),
            "$DEFVEHICLE" => self.request_editor(EditorKind::Vehicle),
            "$DEFPUBLIC" => self.request_editor(EditorKind::Public),
            "$DEFDOCKLANDS" => {}
            "$DEFRESEARCH" => self.request_editor(EditorKind::Research),
            "$DEFXMLSEARCH" => self.open_xml_search_dialog(),
            "$DEFIMPORT" => self.import_object_action(),
            "$BTMINIMIZE" => self.form.minimize(),
            // F51 (`CREATEDOCKLANDSGUI`) has no `$DEFTOOLS` button and no
            // `$MTOOLSCONTEXT` menu spec (`EXTRA_F51_MENUS` is empty), so the
            // shared tools popup cannot be shown here; kept as a no-op.
            "$DEFTOOLS" => {}
            _ => {}
        }
    }

    fn toggle_trigger_bind(&mut self) {
        self.trigger_bind = !self.trigger_bind;
        self.form.set_image(
            "$BTTRIGGERBIND",
            &self.resources,
            if self.trigger_bind {
                "bt_trigger_bind.bmp"
            } else {
                "bt_trigger_bind_d.bmp"
            },
        );
    }

    fn request_editor(&mut self, editor: EditorKind) {
        self.next_editor = Some(editor);
        self.quit = true;
    }

    /// `INFOBOX($TAG)` (68268–68274): in-process native `HtmlPanel` (F49
    /// `html_ui`), opened lazily and reused for later anchors. The panel
    /// renders the shipped `html/<lang>/modtool.htm` (German fallback) as
    /// plain text and keeps its own honest fallback message when the file is
    /// missing; no external browser is launched.
    fn open_help(&mut self, anchor: &str) {
        if self.html.is_none() {
            let options = HtmlPanelOptions {
                lang: self.lang,
                ..HtmlPanelOptions::default()
            };
            match HtmlPanel::open(options, &self.resources) {
                Ok(panel) => self.html = Some(panel),
                Err(error) => {
                    self.show_message_box(
                        &format!("Could not open the help viewer (INFOBOX): {error}"),
                        0x30,
                    );
                    return;
                }
            }
        }
        if let Some(panel) = self.html.as_mut() {
            panel.info_box(anchor);
        }
    }

    /// Tools menu `$DEFXMLSEARCH` / F8: native `FILTERXML` (F54, 70818–71286).
    /// Preset files are writable copies under `<settings-app-root>/filterxml/`
    /// seeded from the shipped `res/filter_all.txt` / `filter_all.Backup`.
    fn open_xml_search_dialog(&mut self) {
        let dir = crate::settings_ui::settings_app_root(&self.resources).join("filterxml");
        let presets = dir.join("filter_all.txt");
        let backup = dir.join("filter_all.Backup");
        let result = {
            let options =
                crate::search_ui::FilterXmlOptions::new(&presets, &backup, None, &self.texts);
            crate::search_ui::filter_xml(self.form.hwnd, self.lang, &self.resources, &options)
        };
        match result {
            crate::search_ui::FilterXmlResult::OpenAsset(guid) => {
                self.load_search_result_guid(&guid);
            }
            crate::search_ui::FilterXmlResult::ImportObject => {
                self.import_object_action();
            }
            crate::search_ui::FilterXmlResult::Cancelled => {}
        }
    }

    /// `IMPORTOBJECT()` (49386–49394): `QUICKLOAD("", "*", 2, 0, $PARENT)`
    /// through the shared blocking picker; the chosen GUID runs
    /// [`Self::load_search_result_guid`] (selects a matching trader/trigger
    /// row or reports an honest notice).
    fn import_object_action(&mut self) {
        let picked = if let Some(guid) = self.import_pick.take() {
            Some(guid)
        } else {
            match crate::quickload::pick_import_object(
                self.form.hwnd,
                self.lang,
                &self.resources,
                self.resources.editor_files.as_deref(),
                None,
                &self.texts,
            ) {
                Ok(guid) => guid,
                Err(error) => {
                    self.error_box(&format!("Could not open the import picker: {error}"));
                    None
                }
            }
        };
        if let Some(guid) = picked {
            self.load_search_result_guid(&guid);
        }
    }

    /// `LOADOBJECT($RES)` (72105–72174): Docklands has no retail catalog
    /// loader; a searched GUID selects a matching trader or trigger row in the
    /// working set, a GUID whose `_tAll` template belongs to a main editor is
    /// handed off through `app::request_load_guid` + editor switch, otherwise
    /// an honest notice is shown.
    fn load_search_result_guid(&mut self, guid: &str) {
        let trimmed = guid.trim();
        let Ok(parsed) = Guid::parse(trimmed) else {
            self.show_message_box(
                &format!("Asset {trimmed} is not available in the Docklands editor."),
                0x40,
            );
            return;
        };
        let is_trader = self
            .controller
            .state()
            .traders
            .iter()
            .any(|row| row.guid == parsed);
        if is_trader {
            match self.controller.select_trader(parsed) {
                Ok(selection) => {
                    self.set_status(format!(
                        "asset selected: trader {parsed} ({})",
                        selection.display.name
                    ));
                    self.sync_form_from_state();
                    return;
                }
                Err(error) => {
                    self.error_box(&format!("Could not load trader {parsed}: {error}"));
                    self.sync_form_from_state();
                    return;
                }
            }
        }
        let is_trigger = self
            .controller
            .state()
            .triggers
            .iter()
            .any(|row| row.guid == parsed);
        if is_trigger {
            match self.controller.select_trigger(parsed, true) {
                Ok(_) => {
                    self.set_status(format!("asset selected: trigger {parsed}"));
                    self.sync_form_from_state();
                    return;
                }
                Err(error) => {
                    self.error_box(&format!("Could not load trigger {parsed}: {error}"));
                    self.sync_form_from_state();
                    return;
                }
            }
        }
        // Cross-editor `LOADOBJECT` handoff: a GUID whose template belongs to
        // one of the five main editors queues the GUID (`app::run` passes it
        // as the next editor's `--guid`) and switches there.
        if let Some(kind) = crate::app::cross_editor_kind_for_guid(
            None,
            self.resources.editor_files.as_deref(),
            trimmed,
            EditorKind::Docklands,
        ) {
            crate::app::request_load_guid(trimmed);
            self.request_editor(kind);
            return;
        }
        self.show_message_box(
            &format!("Asset {trimmed} is not available in the Docklands editor."),
            0x40,
        );
    }

    // -----------------------------------------------------------------
    // Shared dialogs (prompt / QuickLoad / QuickChoice)
    // -----------------------------------------------------------------

    fn open_prompt(&mut self, message: &str, default: &str, action: DockAction) {
        match build_prompt(&self.resources, self.lang, self.form.hwnd, message, default) {
            Ok(prompt) => {
                self.form.enable(false);
                self.prompt = Some(prompt);
                self.prompt_action = Some(action);
            }
            Err(error) => self.error_box(&format!("Could not open the input dialog: {error}")),
        }
    }

    fn finish_prompt(&mut self, action: Option<DockAction>, value: String) {
        match action {
            Some(DockAction::AddTrader) => {
                let (name, description) = match value.split_once('|') {
                    Some((name, description)) => (name.trim(), description.trim()),
                    None => (value.trim(), ""),
                };
                if !name.is_empty() {
                    self.add_trader_action(name, description);
                }
            }
            Some(DockAction::NewTrigger) => self.new_trigger_action(&value),
            Some(DockAction::ExportMod) => self.perform_export(&value),
            _ => {}
        }
    }

    fn open_quickload(&mut self, filter: &str, mode: i32, tag: i32, action: DockAction) {
        match QuickLoad::open(
            self.form.hwnd,
            self.lang,
            filter,
            tag,
            mode,
            "",
            &self.resources,
            self.resources.editor_files.as_deref(),
            None,
            &self.texts,
        ) {
            Ok(quickload) => {
                self.form.enable(false);
                self.quickload = Some(quickload);
                self.quick_action = Some(action);
            }
            Err(error) => {
                self.error_box(&format!("Could not open the picker ({filter}): {error}"));
            }
        }
    }

    fn finish_quick_action(&mut self, action: Option<DockAction>, text: String) {
        match action {
            Some(DockAction::CostIngredient(slot)) => {
                let Some(guid) = parse_quickload_guid(&text) else {
                    return;
                };
                if slot < COST_SLOTS {
                    self.controller.state_mut().costs.slots[slot].ingredient = Some(guid);
                    self.form
                        .set_text(&format!("$COST_INGREDIENTSGUID[{slot}]"), &guid.to_string());
                    self.update_cost_button(slot);
                }
            }
            Some(DockAction::ContextProduct) => {
                let guid_text = text.trim().to_owned();
                if guid_text.is_empty() {
                    return;
                }
                let label = self.text_for(&guid_text);
                let editor = &mut self.controller.state_mut().trigger_editor;
                editor.context = guid_text.clone();
                editor.context_text = label.clone();
                self.form.set_text("$ICONTEXT", &guid_text);
                self.form.set_text("$ICONTEXTTEXT", &label);
            }
            Some(DockAction::GoodsChoose(slot)) => {
                let Some(guid) = parse_quickload_guid(&text) else {
                    return;
                };
                self.run_goods_edit(slot, move |controller, slot| {
                    controller.choose_goods(slot, guid).map(Some)
                });
            }
            Some(DockAction::GoodsInsert(slot)) => {
                let Some(guid) = parse_quickload_guid(&text) else {
                    return;
                };
                self.run_goods_edit(slot, move |controller, slot| {
                    controller.insert_goods(slot, guid)
                });
            }
            Some(DockAction::TriggerPopulation { unlock }) => {
                let Some(guid) = parse_quickload_guid(&text) else {
                    return;
                };
                let bind = self.trigger_bind;
                {
                    let trigger_state = &mut self.controller.state_mut().trigger_state;
                    if unlock {
                        trigger_state.unlock_population.guid = Some(guid);
                        trigger_state.unlock_population.amount = Some(1);
                    } else {
                        trigger_state.unhide_population.guid = Some(guid);
                        trigger_state.unhide_population.amount = Some(1);
                    }
                    if bind {
                        if unlock {
                            trigger_state.unhide_population.guid = Some(guid);
                            trigger_state.unhide_population.amount = Some(1);
                        } else {
                            trigger_state.unlock_population.guid = Some(guid);
                            trigger_state.unlock_population.amount = Some(1);
                        }
                    }
                }
                let trigger = self.controller.state().trigger_state;
                self.sync_trigger_panel(&trigger, bind);
                self.set_status(format!("trigger target {guid} assigned"));
            }
            Some(DockAction::TriggerObject { unlock }) => {
                let Some(guid) = parse_quickload_guid(&text) else {
                    return;
                };
                let bind = self.trigger_bind;
                {
                    let trigger_state = &mut self.controller.state_mut().trigger_state;
                    let other_guid_empty = if unlock {
                        trigger_state.unhide_object.guid.is_none()
                    } else {
                        trigger_state.unlock_object.guid.is_none()
                    };
                    let mirror = bind || other_guid_empty;
                    if unlock {
                        trigger_state.unlock_object.guid = Some(guid);
                        trigger_state.unlock_object.amount = Some(1);
                    } else {
                        trigger_state.unhide_object.guid = Some(guid);
                        trigger_state.unhide_object.amount = Some(1);
                    }
                    if mirror {
                        if unlock {
                            trigger_state.unhide_object.guid = Some(guid);
                            trigger_state.unhide_object.amount = Some(1);
                        } else {
                            trigger_state.unlock_object.guid = Some(guid);
                            trigger_state.unlock_object.amount = Some(1);
                        }
                    }
                }
                let trigger = self.controller.state().trigger_state;
                self.sync_trigger_panel(&trigger, bind);
                self.set_status(format!("trigger target {guid} assigned"));
            }
            Some(DockAction::ImportTrigger) => {
                let Some(guid) = parse_quickload_guid(&text) else {
                    return;
                };
                self.load_dock_trigger_state(guid);
            }
            Some(DockAction::ImportMod) => {
                let name = text.trim().to_owned();
                if name.is_empty() {
                    return;
                }
                let _ = self.import_mod_inner(&name);
            }
            _ => {}
        }
    }

    fn open_trigger_picker(&mut self, population: bool, unlock: bool) {
        if population {
            // QUICKLOAD("", "_lPopulation", 0, 0, $PARENT)
            self.open_quickload(
                "_lPopulation",
                0,
                0,
                DockAction::TriggerPopulation { unlock },
            );
        } else {
            // QUICKLOAD("", "_tFarmsAll;...;_tPublicMods", 1, 0, $PARENT)
            self.open_quickload(
                OBJECT_TRIGGER_FILTER,
                1,
                0,
                DockAction::TriggerObject { unlock },
            );
        }
    }

    // -----------------------------------------------------------------
    // Goods slot actions
    // -----------------------------------------------------------------

    fn goods_button_click(&mut self, slot: usize) {
        // CHECKGOODSBUTTONS (69312–69329)
        match self.controller.check_goods_buttons(slot) {
            Ok(Some(_)) => self.sync_form_from_state(),
            Ok(None) => {}
            Err(error) => {
                self.error_box(&format!(
                    "Could not select the unlock trigger of goods slot {slot}: {error}"
                ));
            }
        }
    }

    fn show_goods_context_menu(&mut self, slot: usize) {
        let non_empty = self.controller.state().goods.get(slot).is_some();
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            return;
        }
        let lang = self.lang;
        let add_item = |menu: windows_sys::Win32::UI::WindowsAndMessaging::HMENU,
                        flags: u32,
                        id: usize,
                        text: &str| {
            let text = wide(text);
            unsafe {
                AppendMenuW(menu, flags, id, text.as_ptr());
            }
        };
        if non_empty {
            add_item(menu, MF_STRING, 10000 + slot, &translate(lang, "Choose..."));
            add_item(menu, MF_STRING, 10100 + slot, &translate(lang, "Insert..."));
            add_item(menu, MF_SEPARATOR, 0, "");
            add_item(menu, MF_STRING, 13000 + slot, &translate(lang, "Move left"));
            add_item(
                menu,
                MF_STRING,
                14000 + slot,
                &translate(lang, "Move right"),
            );
            add_item(menu, MF_SEPARATOR, 0, "");
            let submenu = unsafe { CreatePopupMenu() };
            if !submenu.is_null() {
                for (index, level) in ["Common", "Uncommon", "Rare", "Epic", "Legendary"]
                    .iter()
                    .enumerate()
                {
                    add_item(
                        submenu,
                        MF_STRING,
                        12100 + index * 100 + slot,
                        &translate(lang, level),
                    );
                }
                let title = wide(&translate(lang, "Set level"));
                unsafe {
                    AppendMenuW(menu, MF_POPUP, submenu as usize, title.as_ptr());
                }
            }
            add_item(menu, MF_SEPARATOR, 0, "");
            add_item(menu, MF_STRING, 14200 + slot, &translate(lang, "Remove"));
        } else {
            add_item(menu, MF_STRING, 10000 + slot, &translate(lang, "Add..."));
        }
        let mut point: POINT = unsafe { std::mem::zeroed() };
        unsafe {
            GetCursorPos(&mut point);
        }
        let command = unsafe {
            TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                point.x,
                point.y,
                0,
                self.form.hwnd,
                std::ptr::null(),
            )
        };
        unsafe {
            DestroyMenu(menu);
        }
        if command != 0 {
            self.handle_goods_menu_command(command as u32);
        }
    }

    /// Goods popup command ids (`WM_COMMAND` 5.5 45125–45251).
    fn handle_goods_menu_command(&mut self, command: u32) {
        let command = command as usize;
        if (12100..12520).contains(&command) {
            let level_index = ((command - 12100) / 100).min(4);
            let slot = (command - 12100) % 100;
            let level = [
                TradeLevel::Common,
                TradeLevel::Uncommon,
                TradeLevel::Rare,
                TradeLevel::Epic,
                TradeLevel::Legendary,
            ][level_index]
                .clone();
            self.run_goods_edit(slot, move |controller, slot| {
                controller.set_goods_level(slot, level)
            });
        } else if (13000..13020).contains(&command) {
            self.run_goods_edit(command - 13000, |controller, slot| {
                controller.move_goods_left(slot)
            });
        } else if (14000..14020).contains(&command) {
            self.run_goods_edit(command - 14000, |controller, slot| {
                controller.move_goods_right(slot)
            });
        } else if (14200..14220).contains(&command) {
            self.run_goods_edit(command - 14200, |controller, slot| {
                controller.remove_goods(slot)
            });
        } else if (10000..10020).contains(&command) {
            let slot = command - 10000;
            // QUICKLOAD("", "#_pProducts", 0, 0, $DOCKLANDSGUI)
            self.open_quickload("#_pProducts", 0, 0, DockAction::GoodsChoose(slot));
        } else if (10100..10120).contains(&command) {
            let slot = command - 10100;
            if slot >= GOODS_SLOTS {
                return;
            }
            if self.controller.state().goods.slots[GOODS_SLOTS - 1].is_some() {
                self.set_status("The goods grid is full (20 goods); nothing inserted.");
                return;
            }
            // QUICKLOAD("", "_pProductsAll", 0, 0, $DOCKLANDSGUI)
            self.open_quickload("_pProductsAll", 0, 0, DockAction::GoodsInsert(slot));
        }
    }

    fn run_goods_edit<F>(&mut self, slot: usize, edit: F)
    where
        F: FnOnce(
            &mut DocklandsController,
            usize,
        ) -> Result<Option<TradeTraderSave>, DocklandsError>,
    {
        match edit(&mut self.controller, slot) {
            Ok(Some(saved)) => {
                self.set_status(format!(
                    "trader {} saved: {} group(s), {} good(s)",
                    saved.trader, saved.groups, saved.goods
                ));
                self.sync_form_from_state();
            }
            Ok(None) => self.sync_form_from_state(),
            Err(error) => {
                self.error_box(&format!("Goods edit failed: {error}"));
                self.sync_form_from_state();
            }
        }
    }

    // -----------------------------------------------------------------
    // Trader / trigger list actions
    // -----------------------------------------------------------------

    fn trader_update(&mut self) {
        let Some(row) = self.form.listview_selected("$LTRADERLIST") else {
            return;
        };
        let guid_text = self.form.listview_cell("$LTRADERLIST", row, 1);
        let Ok(guid) = Guid::parse(guid_text.trim()) else {
            return;
        };
        match self.controller.select_trader(guid) {
            Ok(_) => self.sync_form_from_state(),
            Err(error) => {
                self.error_box(&format!("Could not load trader {guid}: {error}"));
                self.sync_form_from_state();
            }
        }
    }

    fn trigger_update(&mut self) {
        let Some(row) = self.form.listview_selected("$LTRIGGERLIST") else {
            return;
        };
        let guid_text = self.form.listview_cell("$LTRIGGERLIST", row, 1);
        let Ok(guid) = Guid::parse(guid_text.trim()) else {
            return;
        };
        match self.controller.select_trigger(guid, true) {
            Ok(_) => self.sync_form_from_state(),
            Err(error) => {
                self.error_box(&format!("Could not load trigger {guid}: {error}"));
                self.sync_form_from_state();
            }
        }
    }

    fn add_trader_action(&mut self, name: &str, description: &str) {
        match self.controller.add_trader(name, description) {
            Ok(addition) => {
                self.set_status(format!(
                    "trader added: {} ({}) desc {}",
                    addition.guid, addition.name, addition.desc_guid
                ));
                self.sync_form_from_state();
            }
            Err(error) => {
                self.error_box(&format!("Could not add trader: {error}"));
                self.sync_form_from_state();
            }
        }
    }

    fn delete_trader_action(&mut self) {
        let Some(row) = self.form.listview_selected("$LTRADERLIST") else {
            return;
        };
        let guid_text = self.form.listview_cell("$LTRADERLIST", row, 1);
        let Ok(guid) = Guid::parse(guid_text.trim()) else {
            return;
        };
        let question = translate(self.lang, "Really delete this trader?");
        if !self.confirm_yes_no(&question) {
            return;
        }
        match self.controller.delete_trader(guid) {
            Ok(deletion) => {
                self.set_status(format!(
                    "trader deleted: {} ({} record(s), {} text(s))",
                    deletion.guid,
                    deletion.removed_traders,
                    deletion.removed_text_guids.len()
                ));
                self.sync_form_from_state();
            }
            Err(error) => {
                self.error_box(&format!("Could not delete trader {guid}: {error}"));
                self.sync_form_from_state();
            }
        }
    }

    /// Read the trigger editor controls into the backend state
    /// (`SAVETRADETRIGGER` 69348–69350 reads them directly).
    fn read_trigger_editor_from_controls(&mut self) {
        let type_name = match self.form.combo_selected("$IPLAYERCOUNTER") {
            Some(index) => TRADE_TRIGGER_TYPES
                .get(index)
                .map(|value| (*value).to_owned())
                .unwrap_or_else(|| self.form.text("$IPLAYERCOUNTER")),
            None => self.form.text("$IPLAYERCOUNTER"),
        };
        let amount = self.form.text("$ICOUNTERAMOUNT");
        let context = self.form.text("$ICONTEXT");
        let editor = &mut self.controller.state_mut().trigger_editor;
        editor.type_name = type_name.trim().to_owned();
        editor.amount = amount;
        editor.context = context.trim().to_owned();
    }

    fn selected_trigger_guid(&self) -> Option<Guid> {
        let row = self.form.listview_selected("$LTRIGGERLIST")?;
        let text = self.form.listview_cell("$LTRIGGERLIST", row, 1);
        Guid::parse(text.trim()).ok()
    }

    fn save_trigger_action(&mut self) {
        let Some(guid) = self.selected_trigger_guid() else {
            self.show_message_box("Select a trigger definition first.", 0x40);
            return;
        };
        self.read_trigger_editor_from_controls();
        match self.controller.save_trade_trigger(guid) {
            Ok(outcome) => {
                self.set_status(format!(
                    "trigger saved: {} type={} amount={} context={}",
                    outcome.guid, outcome.info.type_name, outcome.info.amount, outcome.info.context
                ));
                self.sync_form_from_state();
            }
            Err(error) => {
                self.error_box(&format!("Could not save trigger {guid}: {error}"));
                self.sync_form_from_state();
            }
        }
    }

    fn new_trigger_action(&mut self, name: &str) {
        match self.controller.new_trade_trigger(name) {
            Ok(created) => {
                self.set_status(format!(
                    "trigger created: {} [{}]",
                    created.guid, created.name
                ));
                self.sync_form_from_state();
            }
            Err(error) => {
                self.sync_form_from_state();
                self.error_box(&format!("Could not create trigger: {error}"));
            }
        }
    }

    fn delete_trigger_action(&mut self) {
        let Some(guid) = self.selected_trigger_guid() else {
            return;
        };
        match self.controller.delete_trigger(guid) {
            Ok(()) => {
                self.set_status(format!("trigger deleted: {guid}"));
                self.sync_form_from_state();
            }
            Err(error) => {
                self.error_box(&format!("Could not delete trigger {guid}: {error}"));
                self.sync_form_from_state();
            }
        }
    }

    fn restore_trigger_action(&mut self) {
        let Some(guid) = self.selected_trigger_guid() else {
            return;
        };
        let trader_guid = self
            .controller
            .state()
            .traders
            .get(
                self.controller
                    .state()
                    .selected_trader
                    .unwrap_or(usize::MAX),
            )
            .map(|row| row.guid);
        match self.controller.restore_trigger(guid) {
            Ok(outcome) => {
                if let Some(index) = self
                    .controller
                    .state()
                    .triggers
                    .iter()
                    .position(|row| row.guid == guid)
                {
                    self.controller.state_mut().selected_trigger = Some(index);
                }
                let _ = self.controller.select_trigger(guid, true);
                if let Some(trader_guid) = trader_guid {
                    let _ = self.controller.select_trader(trader_guid);
                }
                self.set_status(format!("trigger restored: {}", outcome.note));
                self.sync_form_from_state();
            }
            Err(error) => {
                self.error_box(&format!("Could not restore trigger {guid}: {error}"));
                self.sync_form_from_state();
            }
        }
    }

    fn restore_all_triggers_action(&mut self) {
        let question = translate(self.lang, "Really restore all triggers?");
        if !self.confirm_yes_no(&question) {
            return;
        }
        match self.controller.restore_triggers() {
            Ok(outcome) => {
                self.set_status(format!("triggers restored: {}", outcome.note));
                self.sync_form_from_state();
            }
            Err(error) => {
                self.error_box(&format!("Could not restore triggers: {error}"));
                self.sync_form_from_state();
            }
        }
    }

    fn restore_all_settings_action(&mut self) {
        let question = translate(self.lang, "Really restore all settings?");
        if !self.confirm_yes_no(&question) {
            return;
        }
        match self.controller.restore_all_settings() {
            Ok(outcome) => {
                self.set_status(format!("settings restored: {}", outcome.note));
                self.sync_form_from_state();
            }
            Err(error) => {
                self.error_box(&format!("Could not restore settings: {error}"));
                self.sync_form_from_state();
            }
        }
    }

    fn restore_costs(&mut self) {
        let source = self.controller.config().source_dir.join(DOCKLAND_MAIN_FILE);
        let costs = fs::read(&source)
            .ok()
            .and_then(|bytes| Document::parse_bytes(&bytes).ok())
            .map(|document| DocklandsCosts::from_document(&document).0);
        let Some(costs) = costs else {
            self.error_box(&format!(
                "Could not read the source file {} for the cost restore.",
                source.display()
            ));
            return;
        };
        self.controller.state_mut().costs = costs;
        self.save_docklands_action();
    }

    fn save_docklands_action(&mut self) {
        match self.controller.save_docklands() {
            Ok(outcome) => {
                self.set_status(format!(
                    "docklands saved: costs={} modules={} upgrades={} trigger_guids={:?}",
                    outcome.cost_rows,
                    outcome.module_nodes_written,
                    outcome.upgrade_nodes_written,
                    outcome
                        .trigger_guids
                        .iter()
                        .map(|guid| guid.to_string())
                        .collect::<Vec<_>>()
                ));
                self.sync_form_from_state();
            }
            Err(error) => {
                self.set_status(format!("docklands save failed: {error}"));
                self.error_box(&format!("Could not save the Docklands data: {error}"));
            }
        }
    }

    fn save_all_action(&mut self) {
        match self.controller.save_all() {
            Ok(outcome) => {
                let trader_text = match &outcome.trader {
                    Some(saved) => format!(
                        "trader {} saved ({} group(s), {} good(s), wait {})",
                        saved.trader, saved.groups, saved.goods, saved.transfer_time_text
                    ),
                    None => "no trader selected".to_owned(),
                };
                self.set_status(format!(
                    "saved: costs={} modules={} upgrades={} trigger_guids={:?}; {trader_text}",
                    outcome.docklands.cost_rows,
                    outcome.docklands.module_nodes_written,
                    outcome.docklands.upgrade_nodes_written,
                    outcome
                        .docklands
                        .trigger_guids
                        .iter()
                        .map(|guid| guid.to_string())
                        .collect::<Vec<_>>()
                ));
                self.sync_form_from_state();
            }
            Err(error) => {
                self.set_status(format!("save failed: {error}"));
                self.error_box(&format!("Could not save the Docklands data: {error}"));
            }
        }
    }

    fn close_action(&mut self) {
        if self.autosave {
            self.save_all_action();
        }
        self.quit = true;
    }

    fn start_import_mod(&mut self) {
        let mods = match self.controller.available_mods() {
            Ok(mods) => mods,
            Err(error) => {
                self.error_box(&format!("Could not list the Docklands mods: {error}"));
                return;
            }
        };
        if mods.is_empty() {
            // SEPMODLOAD: SHOWINFOMSG("", GUI_TRANSLATE("No mods found."))
            self.set_status(translate(self.lang, "No mods found."));
            return;
        }
        let prefix = format!(
            "{}dock_",
            sort_prefix(self.controller.config().modtool_first)
        );
        let choices: Vec<String> = mods
            .iter()
            .map(|name| name.strip_prefix(&prefix).unwrap_or(name).to_owned())
            .collect();
        let title0 = translate(self.lang, "Import");
        let title1 = translate(self.lang, "Docklands");
        let params = QuickChoiceParams {
            parent: self.form.hwnd,
            lang: self.lang,
            title0: &title0,
            title1: &title1,
            choices: &choices,
            numsel: 1,
            checkboxes: 0,
            width: 400,
            height: 300,
            sort: true,
            single: 0,
            show_regions: false,
            region_of: None,
            texts: &self.texts,
        };
        match QuickChoice::open(params, &self.resources) {
            Ok(choice) => {
                self.form.enable(false);
                self.quickchoice = Some(choice);
                self.quickchoice_action = Some(DockAction::ImportMod);
            }
            Err(error) => self.error_box(&format!("Could not open the mod chooser: {error}")),
        }
    }

    fn import_mod_inner(&mut self, name: &str) -> Result<ModImportOutcome, String> {
        match self.controller.import_mod(name, true) {
            Ok(outcome) => {
                self.opened = true;
                self.open_error = None;
                self.set_status(format!(
                    "mod imported: {} ({} XML file(s), {} data file(s), {} trader(s))",
                    outcome.package_dir.display(),
                    outcome.files.len(),
                    outcome.data_files,
                    outcome.refresh.trader_count
                ));
                self.sync_form_from_state();
                Ok(outcome)
            }
            Err(error) => {
                let text = format!("Could not import the Docklands mod {name}: {error}");
                self.error_box(&text);
                self.sync_form_from_state();
                Err(text)
            }
        }
    }

    fn start_export(&mut self) {
        if self.auto_export {
            self.perform_export("Docklands");
            return;
        }
        let message = translate(self.lang, "New MOD Name");
        self.open_prompt(&message, "Docklands", DockAction::ExportMod);
    }

    /// `$BTEXPORT` handler (69274–69294): prompt → optional overwrite question
    /// → `SAVEDOCKLANDS` + `SAVETRADETRADER` + `PACKMOD` + `CREATEMODTAG` →
    /// success box. `opts.auto_save` exports `Docklands` with overwrite and no
    /// prompts (test/evidence helper).
    fn perform_export(&mut self, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if self.auto_export {
            if let Err(error) = self.export_attempt(name, true) {
                self.error_box(&format!("Export failed: {error}"));
            }
            return;
        }
        let outcome = match self.export_attempt(name, false) {
            Ok(outcome) => outcome,
            Err(DocklandsError::ModExists(_)) => {
                let question = translate(self.lang, "Mod exists. Overwrite?");
                if !self.confirm_yes_no(&question) {
                    self.set_status("export cancelled: the mod already exists");
                    return;
                }
                match self.export_attempt(name, true) {
                    Ok(outcome) => outcome,
                    Err(error) => {
                        self.error_box(&format!("Export failed: {error}"));
                        return;
                    }
                }
            }
            Err(error) => {
                self.error_box(&format!("Export failed: {error}"));
                return;
            }
        };
        let mut message = format!(
            "Exported Docklands mod:\n{}\n\nPacked files: {}\nmodtool.tag GUIDs used: {}\n",
            outcome.package_dir.display(),
            outcome.packed_files.len(),
            outcome.guids_used
        );
        message.push_str(
            "\nNot ported in this export:\n- \"Install MOD?\" prompt / AUTOINSTALL (use the mod store)\n- modinfo.json (updated Anno Mod Loader metadata)\n",
        );
        self.show_message_box(&message, 0x40);
    }

    /// One `DocklandsController::export_mod` attempt. Updates the export
    /// status/fields on success and on non-`ModExists` failures.
    fn export_attempt(
        &mut self,
        name: &str,
        overwrite: bool,
    ) -> Result<ModExportOutcome, DocklandsError> {
        match self.controller.export_mod(name, overwrite) {
            Ok(outcome) => {
                self.export_status = Some(format!(
                    "export_ok: true\nexport_mod: {}\nexport_package: {}\nexport_assets: {}\nexport_tag: {}\nexport_packed_files: {:?}\nexport_guids_used: {}\nexport_tag_type: {DOCKLANDS_MOD_TYPE}\nexport_notes: [\"AUTOINSTALL / Install MOD prompt not ported\", \"modinfo.json not written\"]\n",
                    outcome.mod_name,
                    outcome.package_dir.display(),
                    outcome.assets_path.display(),
                    outcome.tag_path.display(),
                    outcome.packed_files,
                    outcome.guids_used
                ));
                self.set_status(format!(
                    "exported mod {} to {} ({} packed file(s))",
                    outcome.mod_name,
                    outcome.package_dir.display(),
                    outcome.packed_files.len()
                ));
                self.sync_form_from_state();
                Ok(outcome)
            }
            Err(error) => {
                if !matches!(error, DocklandsError::ModExists(_)) {
                    self.export_status = Some(format!("export_ok: false\nexport_error: {error}\n"));
                    self.set_status(format!("export failed: {error}"));
                }
                Err(error)
            }
        }
    }

    fn export_mod_inner(
        &mut self,
        name: &str,
        overwrite: bool,
    ) -> Result<ModExportOutcome, String> {
        self.export_attempt(name, overwrite)
            .map_err(|error| error.to_string())
    }

    // -----------------------------------------------------------------
    // Dock unlock trigger panel
    // -----------------------------------------------------------------

    /// `$BTFINDTRIGGER` for `$DOCKLANDSGUI`: `FINDTRIGGERS("601470", 1)` cache
    /// branch (`EditorFiles/_tTriggers/601470.xml`).
    fn find_dock_trigger(&mut self) {
        self.load_dock_trigger_state(DOCKLAND_MAIN_GUID);
    }

    /// `FINDTRIGGERS(guid, 1)` cache branch: load the shipped/recovered
    /// `_tTriggers/<guid>.xml` trigger state into the dock trigger panel. The
    /// full `FINDTRIGGERS` discovery scan (EditorFiles/Trigger, ProductionChain)
    /// is not ported; a missing cache is reported honestly.
    fn load_dock_trigger_state(&mut self, guid: Guid) {
        let config = self.controller.config().clone();
        let store =
            TriggerCacheStore::new(&config.editor_files_dir).with_base_guid(config.base_guid);
        match store.load_state(guid) {
            Ok(Some(read)) => {
                self.controller.state_mut().trigger_state = read.state;
                self.set_status(format!(
                    "trigger cache loaded: {}",
                    store.cache_path(guid).display()
                ));
                self.sync_form_from_state();
            }
            Ok(None) => {
                self.show_message_box(
                    &format!(
                        "No trigger cache for asset {guid} ({}). Full trigger discovery (FINDTRIGGERS scanning EditorFiles/Trigger and ProductionChain) is not ported yet.",
                        store.cache_path(guid).display()
                    ),
                    0x40,
                );
            }
            Err(error) => {
                self.error_box(&format!("Could not read the trigger cache: {error}"));
            }
        }
    }

    // -----------------------------------------------------------------
    // Language switch
    // -----------------------------------------------------------------

    fn switch_language(&mut self) {
        // The help panel holds translated chrome/content; close it so the
        // next `INFOBOX` reopens it in the new language (source SETLANG).
        if let Some(panel) = self.html.take() {
            panel.close();
        }
        let new_lang = match self.lang {
            Lang::English => Lang::German,
            Lang::German => Lang::English,
        };
        let new_texts = self.resources.load_texts(new_lang).unwrap_or_default();
        let new_form = match create_form(&self.resources, new_lang, &self.opts) {
            Ok(form) => form,
            Err(error) => {
                self.error_box(&format!("Language switch failed: {error}"));
                return;
            }
        };
        let old_form = std::mem::replace(&mut self.form, new_form);
        drop(old_form);
        self.lang = new_lang;
        self.texts = new_texts;
        attach_updown_buddies(&self.form);
        self.form.show();
        self.relocalize_state();
        self.initialise_controls();
        self.sync_form_from_state();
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
        out.push_str("editor: Docklands (Docklands)\n");
        out.push_str(&format!("window_title: {APP_TITLE}\n"));
        out.push_str(&format!("language: {:?}\n", self.lang));
        out.push_str("form_id: F51\n");
        out.push_str("form_function: CREATEDOCKLANDSGUI\n");
        let spec = form_data_extra::form("F51");
        if let Some(spec) = spec {
            out.push_str(&format!(
                "inventory_total: {} controls: {} skipped_instances: {} menus: {} secondary_windows: {}\n",
                spec.inventory_total,
                spec.controls.len(),
                spec.skipped.len(),
                spec.menus.len(),
                spec.secondary_windows.len()
            ));
            let skipped_group = spec
                .skipped
                .iter()
                .filter(|entry| entry.kind == "Group")
                .count();
            let skipped_rows = spec
                .skipped
                .iter()
                .filter(|entry| entry.kind == "ListViewItem")
                .count();
            let group_controls = spec
                .controls
                .iter()
                .filter(|entry| entry.kind == Kind::Group)
                .count();
            out.push_str(&format!(
                "skipped_detail: {skipped_group} Group, {skipped_rows} runtime ListViewItem rows; native Group controls: {group_controls}\n"
            ));
        }
        let config = self.controller.config().clone();
        out.push_str(&format!("workspace_opened: {}\n", self.opened));
        out.push_str(&format!("workspace: {}\n", config.workspace_dir.display()));
        out.push_str(&format!("source_dir: {}\n", config.source_dir.display()));
        out.push_str(&format!("mods_root: {}\n", config.mods_root.display()));
        out.push_str(&format!(
            "editor_files_dir: {}\n",
            config.editor_files_dir.display()
        ));
        out.push_str(&format!(
            "game_language: {}\n",
            config.game_language.as_str()
        ));
        out.push_str(&format!("bonus_mods: {}\n", config.bonus_mod_docklands));
        out.push_str(&format!("autosave: {}\n", self.autosave));
        if let Some(error) = &self.open_error {
            out.push_str(&format!("open_error: {error}\n"));
        }
        out.push_str(&format!("texts_entries: {}\n", self.texts.len()));
        out.push_str(&format!(
            "name_dictionary_entries: {}\n",
            self.controller.names().len()
        ));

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
        let mut by_class: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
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

        // ---- Bound editor state --------------------------------------
        let state = self.controller.state().clone();
        out.push_str("\n# bound editor state\n");
        out.push_str(&format!("traders: {}\n", state.traders.len()));
        for (index, row) in state.traders.iter().enumerate() {
            out.push_str(&format!(
                "trader: idx={index} guid={} name={} desc={}\n",
                row.guid, row.name, row.desc
            ));
        }
        out.push_str(&format!("triggers: {}\n", state.triggers.len()));
        for (index, row) in state.triggers.iter().enumerate() {
            out.push_str(&format!(
                "trigger: idx={index} guid={} name={}\n",
                row.guid, row.name
            ));
        }
        out.push_str(&format!("selected_trader: {:?}\n", state.selected_trader));
        out.push_str(&format!("selected_trigger: {:?}\n", state.selected_trigger));
        if let Some(display) = &state.trader_display {
            out.push_str(&format!(
                "trader_display: guid={} name={} desc={} icon={:?} icon_exists={}\n",
                display.guid, display.name, display.desc, display.icon, display.icon_exists
            ));
        }
        out.push_str(&format!("goods_count: {}\n", state.goods.len()));
        for (slot, entry) in state.goods.slots.iter().enumerate() {
            if let Some(entry) = entry {
                out.push_str(&format!(
                    "goods: slot={slot} good={} level={} unlock={}\n",
                    entry.good, entry.level, entry.unlock
                ));
            }
        }
        out.push_str(&format!("transfer_time: {}\n", state.transfer_time_text));
        for module in 0..MODULE_COUNT {
            out.push_str(&format!(
                "module: m={module} name={} rows={:?}\n",
                MODULE_NAMES[module], state.modules.values[module]
            ));
        }
        for (index, upgrade) in state.trade_upgrades.rows.iter().enumerate() {
            out.push_str(&format!(
                "trade_level: row={index} rarity={} factor={:?} needed_amount={:?} maximum_allowed_goods={:?}\n",
                upgrade.rarity.as_str(),
                upgrade.factor,
                upgrade.needed_amount,
                upgrade.maximum_allowed_goods
            ));
        }
        for (slot, cost) in state.costs.slots.iter().enumerate() {
            out.push_str(&format!(
                "cost: slot={slot} ingredient={} amount={}\n",
                cost.ingredient
                    .map(|guid| guid.to_string())
                    .unwrap_or_else(|| "None".to_owned()),
                cost.amount
                    .map(|amount| amount.to_string())
                    .unwrap_or_else(|| "None".to_owned())
            ));
        }
        let editor = &state.trigger_editor;
        out.push_str(&format!(
            "trigger_editor: type={} amount={:?} context={:?} context_text={:?} amount_enabled={} context_enabled={} good_label_enabled={}\n",
            editor.type_name,
            editor.amount,
            editor.context,
            editor.context_text,
            editor.amount_enabled,
            editor.context_enabled,
            editor.good_label_enabled
        ));
        let target_text = |target: &DockTriggerTarget| {
            format!(
                "(guid={},amount={})",
                target
                    .guid
                    .map(|guid| guid.to_string())
                    .unwrap_or_else(|| "None".to_owned()),
                target
                    .amount
                    .map(|amount| amount.to_string())
                    .unwrap_or_else(|| "None".to_owned())
            )
        };
        let trigger = &state.trigger_state;
        out.push_str(&format!(
            "trigger_state: mode={:?} unhide_population={} unlock_population={} unhide_object={} unlock_object={}\n",
            trigger.mode,
            target_text(&trigger.unhide_population),
            target_text(&trigger.unlock_population),
            target_text(&trigger.unhide_object),
            target_text(&trigger.unlock_object)
        ));
        out.push_str(&format!("selector: {:?}\n", state.selector));
        out.push_str(&format!("warnings: {}\n", state.warnings.len()));
        for warning in &state.warnings {
            out.push_str(&format!("warning: {warning}\n"));
        }
        let route = &self.trade_route;
        out.push_str(&format!(
            "trade_route: max_good_transfer_amount_normal={} max_trade_actions_per_station_normal={} max_good_transfer_amount_oil={} max_trade_actions_per_station_oil={} max_good_transfer_amount_charter={} harbour_construction_area_radius={} trader_item_reroll_cost={} trader_item_reroll_cost_increase={} auto_adjust_ship_cargo={}\n",
            route.max_good_transfer_amount_normal,
            route.max_trade_actions_per_station_normal,
            route.max_good_transfer_amount_oil,
            route.max_trade_actions_per_station_oil,
            route.max_good_transfer_amount_charter,
            route.harbour_construction_area_radius,
            route.trader_item_reroll_cost,
            route.trader_item_reroll_cost_increase,
            route.auto_adjust_ship_cargo
        ));
        let mods = available_docklands_mods(&config).unwrap_or_default();
        out.push_str(&format!("available_mods: {}\n", mods.len()));
        for name in &mods {
            out.push_str(&format!("mod: {name}\n"));
        }
        out.push_str(&format!("trigger_bind: {}\n", self.trigger_bind));
        out.push_str(&format!("auto_export: {}\n", self.auto_export));
        if let Some(status) = &self.status {
            out.push_str(&format!("status: {status}\n"));
        }
        if let Some(status) = &self.export_status {
            out.push_str("\n# export status\n");
            out.push_str(status);
        }
        if let Some(status) = &self.route_status {
            out.push_str("\n# trade route status\n");
            out.push_str(status);
        }
        let _ = fs::write(&path, out);
    }

    // -----------------------------------------------------------------
    // Test / evidence helpers (not used by the UI)
    // -----------------------------------------------------------------

    #[doc(hidden)]
    pub fn test_form(&self) -> &NativeForm {
        &self.form
    }

    /// Test/evidence instrumentation: the in-process help panel, if open.
    #[doc(hidden)]
    pub fn test_help_panel(&self) -> Option<&HtmlPanel> {
        self.html.as_ref()
    }

    /// Test/evidence instrumentation: canned result for the next import
    /// picker call (`quickload::pick_import_object`, without opening the
    /// modal dialog).
    #[doc(hidden)]
    pub fn test_set_import_result(&mut self, guid: &str) {
        self.import_pick = Some(guid.to_owned());
    }

    /// Test/evidence instrumentation: apply a `FILTERXML` searched GUID.
    #[doc(hidden)]
    pub fn test_load_search_result(&mut self, guid: &str) {
        self.load_search_result_guid(guid);
    }

    #[doc(hidden)]
    pub fn test_state(&self) -> &DocklandsState {
        self.controller.state()
    }

    #[doc(hidden)]
    pub fn test_config(&self) -> &DocklandsConfig {
        self.controller.config()
    }

    #[doc(hidden)]
    pub fn test_is_open(&self) -> bool {
        self.opened
    }

    /// Construct with an explicit backend configuration (tests use a temp
    /// workspace/mods root so the shipped distribution stays untouched).
    #[doc(hidden)]
    pub fn test_new_with_config(
        opts: LaunchOptions,
        config: DocklandsConfig,
    ) -> Result<Self, String> {
        let resources = Resources::discover(
            opts.assets.as_deref(),
            opts.res.as_deref(),
            opts.editor_files.as_deref(),
            opts.texts.as_deref(),
            opts.modtool_dir.as_deref(),
        );
        Self::new_with_config(opts, resources, config)
    }

    /// Suppress modal message boxes: yes/no questions answer "yes" and the
    /// text is recorded for `test_last_message` (tests).
    #[doc(hidden)]
    pub fn test_suppress_dialogs(&self) {
        self.auto_confirm.set(true);
    }

    #[doc(hidden)]
    pub fn test_last_message(&self) -> Option<String> {
        self.last_message.borrow().clone()
    }

    #[doc(hidden)]
    pub fn test_status(&self) -> Option<&str> {
        self.status.as_deref()
    }

    #[doc(hidden)]
    pub fn test_export_status(&self) -> Option<&str> {
        self.export_status.as_deref()
    }

    #[doc(hidden)]
    pub fn test_route_status(&self) -> Option<&str> {
        self.route_status.as_deref()
    }

    #[doc(hidden)]
    pub fn test_commit(&mut self, var: &str, value: &str) {
        self.form.set_text(var, value);
        self.commit_value(var, value);
    }

    #[doc(hidden)]
    pub fn test_check(&mut self, var: &str, checked: bool) {
        self.form.set_checked(var, checked);
        self.commit_check(var, checked);
    }

    #[doc(hidden)]
    pub fn test_select_combo(&mut self, var: &str, index: usize) {
        self.form.combo_select(var, index);
        self.handle_combo_change(var);
    }

    #[doc(hidden)]
    pub fn test_click(&mut self, var: &str) {
        self.handle_click(var);
    }

    /// Check a trigger-mode radio button and run the `BN_CLICKED` path
    /// (`HANDLETRIGGERRADIO`).
    #[doc(hidden)]
    pub fn test_radio_click(&mut self, var: &str) {
        self.form.set_checked(var, true);
        let id = self.form.control_id_for_var(var).unwrap_or(0);
        self.handle_command(id, 0);
    }

    #[doc(hidden)]
    pub fn test_goods_menu(&mut self, command: u32) {
        self.handle_goods_menu_command(command);
    }

    #[doc(hidden)]
    pub fn test_dispatch(&mut self, event: UiEvent) {
        self.dispatch(event);
    }

    /// Ask `run_loop` to return (the next `pump_messages` iteration breaks).
    #[doc(hidden)]
    pub fn test_quit(&mut self) {
        self.quit = true;
    }

    /// Requested next editor after `run_loop` returned (`F1`..`F6`, sidebar).
    #[doc(hidden)]
    pub fn test_next_editor(&self) -> Option<EditorKind> {
        self.next_editor
    }

    /// Select row `index` of `$LTRADERLIST` and send `NM_CLICK` (the shared
    /// notify handler turns the click into `$BTTRADEUPDATE`).
    #[doc(hidden)]
    pub fn test_select_trader(&mut self, index: usize) -> bool {
        let form = &self.form;
        if index >= form.listview_count("$LTRADERLIST") {
            return false;
        }
        form.listview_select("$LTRADERLIST", index);
        let Some(id) = form.control_id_for_var("$LTRADERLIST") else {
            return false;
        };
        let window = form.hwnd as isize;
        self.dispatch(UiEvent::Notify {
            window,
            id,
            code: (-2i32) as u32,
        });
        true
    }

    /// Select row `index` of `$LTRIGGERLIST` and send `NM_CLICK` (the shared
    /// notify handler turns the click into `$BTTRIGGERUPDATE`).
    #[doc(hidden)]
    pub fn test_select_trigger(&mut self, index: usize) -> bool {
        let form = &self.form;
        if index >= form.listview_count("$LTRIGGERLIST") {
            return false;
        }
        form.listview_select("$LTRIGGERLIST", index);
        let Some(id) = form.control_id_for_var("$LTRIGGERLIST") else {
            return false;
        };
        let window = form.hwnd as isize;
        self.dispatch(UiEvent::Notify {
            window,
            id,
            code: (-2i32) as u32,
        });
        true
    }

    /// `F7` language toggle (same path as the keyboard handler).
    #[doc(hidden)]
    pub fn test_switch_language(&mut self) {
        self.switch_language();
    }

    #[doc(hidden)]
    pub fn test_workspace_dir(&self) -> PathBuf {
        self.controller.config().workspace_dir.clone()
    }

    #[doc(hidden)]
    pub fn test_autosave(&self) -> bool {
        self.autosave
    }

    #[doc(hidden)]
    pub fn test_trigger_bind(&self) -> bool {
        self.trigger_bind
    }

    #[doc(hidden)]
    pub fn test_names(&self) -> &GameTextDictionary {
        self.controller.names()
    }

    #[doc(hidden)]
    pub fn test_prompt_active(&self) -> bool {
        self.prompt.is_some()
    }

    /// Accept the open GETUSERVALUE prompt with `value`.
    #[doc(hidden)]
    pub fn test_prompt_accept(&mut self, value: &str) -> bool {
        let Some(prompt) = self.prompt.as_mut() else {
            return false;
        };
        prompt.value = value.to_owned();
        prompt.done = true;
        prompt.accepted = true;
        let action = self.prompt_action.take();
        let prompt = self.prompt.take().expect("prompt");
        drop(prompt);
        self.form.enable(true);
        self.form.foreground();
        self.finish_prompt(action, value.to_owned());
        true
    }

    #[doc(hidden)]
    pub fn test_prompt_cancel(&mut self) -> bool {
        let Some(_prompt) = self.prompt.take() else {
            return false;
        };
        self.prompt_action = None;
        self.form.enable(true);
        self.form.foreground();
        true
    }

    #[doc(hidden)]
    pub fn test_quickload_active(&self) -> bool {
        self.quickload.is_some()
    }

    /// Accept the open QuickLoad dialog with `text` (result text as the dialog
    /// would return it).
    #[doc(hidden)]
    pub fn test_quickload_accept(&mut self, text: &str) -> bool {
        let Some(quickload) = self.quickload.take() else {
            return false;
        };
        drop(quickload);
        let action = self.quick_action.take();
        self.form.enable(true);
        self.form.foreground();
        self.finish_quick_action(action, text.to_owned());
        true
    }

    #[doc(hidden)]
    pub fn test_quickload_cancel(&mut self) -> bool {
        let Some(quickload) = self.quickload.take() else {
            return false;
        };
        drop(quickload);
        self.quick_action = None;
        self.form.enable(true);
        self.form.foreground();
        true
    }

    #[doc(hidden)]
    pub fn test_quickchoice_active(&self) -> bool {
        self.quickchoice.is_some()
    }

    /// Select row `index` in the open QuickChoice dialog and press OK.
    #[doc(hidden)]
    pub fn test_quickchoice_choose(&mut self, index: usize) -> bool {
        let Some(choice) = self.quickchoice.as_ref() else {
            return false;
        };
        if index >= choice.form.listview_count("$QPICKLIST2") {
            return false;
        }
        choice.form.listview_select("$QPICKLIST2", index);
        let window = choice.form.hwnd as isize;
        let list_id = choice.form.control_id_for_var("$QPICKLIST2").unwrap_or(0);
        // Row selection notification → refresh OK state.
        self.dispatch(UiEvent::Notify {
            window,
            id: list_id,
            code: (-101i32) as u32,
        });
        let Some(choice) = self.quickchoice.as_ref() else {
            return false;
        };
        let ok_id = choice.form.control_id_for_var("$OK").unwrap_or(0);
        self.dispatch(UiEvent::Command {
            window,
            id: ok_id,
            code: 0,
        });
        true
    }

    #[doc(hidden)]
    pub fn test_quickchoice_cancel(&mut self) -> bool {
        let Some(choice) = self.quickchoice.take() else {
            return false;
        };
        drop(choice);
        self.quickchoice_action = None;
        self.form.enable(true);
        self.form.foreground();
        true
    }

    /// Rewrite the `--dump-report` file from the current state.
    #[doc(hidden)]
    pub fn test_write_report(&mut self) {
        if self.opts.dump_report.is_some() {
            self.report_written = false;
            self.write_report();
        }
    }

    #[doc(hidden)]
    pub fn test_trade_route(&self) -> &TradeRouteSettings {
        &self.trade_route
    }

    #[doc(hidden)]
    pub fn test_set_trade_route(&mut self, settings: TradeRouteSettings) {
        self.trade_route = settings;
    }

    /// `BTSAVETRADE` via the backend: write `<mods_root>/<sorter>0Global`.
    #[doc(hidden)]
    pub fn test_save_trade_route(&mut self) -> Result<TradeRouteSaveOutcome, String> {
        match self.controller.save_trade_route(&self.trade_route, true) {
            Ok(outcome) => {
                self.route_status = Some(format!(
                    "trade_route_ok: true\ntrade_route_package: {}\ntrade_route_assets: {}\ntrade_route_tag: {}\n",
                    outcome.package_dir.display(),
                    outcome.assets_path.display(),
                    outcome.tag_path.display()
                ));
                self.set_status(format!(
                    "trade route saved: {}",
                    outcome.assets_path.display()
                ));
                Ok(outcome)
            }
            Err(error) => {
                self.route_status = Some(format!(
                    "trade_route_ok: false\ntrade_route_error: {error}\n"
                ));
                Err(error.to_string())
            }
        }
    }

    /// `LOADTRADEROUTE` via the backend (`0Global` mod).
    #[doc(hidden)]
    pub fn test_load_trade_route(&mut self) -> Result<Option<TradeRouteSettings>, String> {
        match self.controller.load_trade_route() {
            Ok(settings) => {
                if let Some(settings) = &settings {
                    self.trade_route = settings.clone();
                }
                Ok(settings)
            }
            Err(error) => Err(error.to_string()),
        }
    }

    /// Export a mod (same path as `BTEXPORT` / `$BTEXPORT` without prompts).
    #[doc(hidden)]
    pub fn test_export_mod(
        &mut self,
        name: &str,
        overwrite: bool,
    ) -> Result<ModExportOutcome, String> {
        self.export_mod_inner(name, overwrite)
    }

    /// Import a Docklands mod (same path as `LOADDOCKLANDS`).
    #[doc(hidden)]
    pub fn test_import_mod(&mut self, name: &str) -> Result<ModImportOutcome, String> {
        self.import_mod_inner(name)
    }

    #[doc(hidden)]
    pub fn test_add_trader(&mut self, name: &str, description: &str) {
        self.add_trader_action(name, description);
    }

    #[doc(hidden)]
    pub fn test_new_trigger(&mut self, name: &str) {
        self.new_trigger_action(name);
    }
}

fn trigger_target_value<'a>(state: &'a DockTriggerState, var: &str) -> &'a DockTriggerTarget {
    let base = var.strip_suffix("GUID").unwrap_or(var);
    match base {
        "$ITRIGGERUNHIDEPOPULATION" => &state.unhide_population,
        "$ITRIGGERUNLOCKPOPULATION" => &state.unlock_population,
        "$ITRIGGERUNHIDEOBJECT" => &state.unhide_object,
        _ => &state.unlock_object,
    }
}

/// Game text dictionary for the UI language (`TEXTFORID`), from the game
/// `texts_<language>.xml`.
fn load_names(resources: &Resources, lang: Lang) -> GameTextDictionary {
    let mut dictionary = GameTextDictionary::new();
    if let Some(path) = resources.texts_path(lang)
        && let Ok(loaded) = GameTextDictionary::from_game_texts_xml(&path)
    {
        dictionary = loaded;
    }
    dictionary
}

/// Default backend configuration: shipped `EditorFiles/TradeContractFeature`
/// is read-only input, the scratch workspace and trigger cache live under
/// `target/tmp/docklands_workspace` (or `$MODTOOL_DOCKLANDS_WORKSPACE`), mods
/// are exported to the writable sandbox `<workspace>/new_mods` unless `opts.auto_save` overrides it (the shipped `ModTool_5.5/` tree is never written).
fn default_config(resources: &Resources, opts: &LaunchOptions) -> DocklandsConfig {
    let workspace_dir = std::env::var_os("MODTOOL_DOCKLANDS_WORKSPACE")
        .map(PathBuf::from)
        .or_else(|| {
            resources
                .workspace_root
                .as_ref()
                .map(|root| root.join("target").join("tmp").join("docklands_workspace"))
        })
        .unwrap_or_else(|| std::env::temp_dir().join("modtool_docklands_workspace"));
    if let Some(modtool) = &resources.modtool_dir {
        let editor_files = resources
            .editor_files
            .clone()
            .unwrap_or_else(|| modtool.join("EditorFiles"));
        DocklandsConfig::new(modtool)
            .with_source_dir(editor_files.join("TradeContractFeature"))
            .with_editor_files_dir(workspace_dir.join("EditorFiles"))
            .with_workspace_dir(workspace_dir.clone())
            // Deviation: the legacy default `@ScriptDir\new_mods` would write
            // into the read-only shipped distribution; exports default to the
            // writable sandbox (`--auto-save`/`--modtool-dir` still override).
            .with_mods_root(
                opts.auto_save
                    .clone()
                    .unwrap_or_else(|| workspace_dir.join("new_mods")),
            )
            .with_graphics_dir(workspace_dir.join("modgraphics"))
    } else {
        DocklandsConfig::new(&workspace_dir)
            .with_source_dir(
                workspace_dir
                    .join("EditorFiles")
                    .join("TradeContractFeature"),
            )
            .with_editor_files_dir(workspace_dir.join("EditorFiles"))
            .with_workspace_dir(workspace_dir.clone())
            .with_mods_root(
                opts.auto_save
                    .clone()
                    .unwrap_or_else(|| workspace_dir.join("new_mods")),
            )
            .with_graphics_dir(workspace_dir.join("modgraphics"))
    }
}

fn create_form(
    resources: &Resources,
    lang: Lang,
    opts: &LaunchOptions,
) -> Result<NativeForm, String> {
    let spec = form_data_extra::form("F51")
        .ok_or_else(|| "form spec F51 (CREATEDOCKLANDSGUI) is missing".to_owned())?;
    let mut window = spec.window;
    window.title = APP_TITLE;
    NativeForm::create(
        &window,
        spec.controls,
        spec.menus,
        resources,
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
    )
}

// Keep the imported type names that are only used in signatures/doc links.
const _: fn(&Path) -> bool = Path::is_dir;
const _: Option<TriggerListRow> = None;
