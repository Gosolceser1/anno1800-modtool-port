//! Native Research (GODLIKE) editor application (`F52`, `CREATERESEARCHGUI`).
//!
//! Mirrors `CREATERESEARCHGUI` (AutoIt 69989–70245) and its helpers:
//! `RESTORERESEARCH` (69928–69942), `_GETRESEARCHSOURCEFILE` (69943–69949),
//! `REFRESHGODLIKES` (69950–69988), `SAVEONERESEARCH` (70432–70468),
//! `UPDATEONERESEARCH` (70469–70508), `UPDATERESEARCH` (70332–70431),
//! `SAVERESEARCH` (70246–70331), `LOADRESEARCH`/`SEPMODLOAD` (69535–69547,
//! 58796–58808), `PACKMOD`/`CREATEMODTAG` (69462–69493, 69447–69461),
//! `CHECKCOSTS`/`XML_GETCOSTS`/`XML_SAVECOSTS` (68826–68910),
//! `CHECKTRIGGERRADIO`/`HANDLETRIGGERRADIO` (52188+, 57322–57387) and
//! `CHECKKEYBOARD` (52123–52187).  The data/controller logic lives in
//! `modtool_features::research::ResearchEditor`; this module creates the F52
//! native form, binds the controller to the controls, dispatches events and
//! writes the Research MOD package.
//!
//! # Working directory (never writes into the supplied distribution)
//!
//! The AutoIt editor works inside `@ScriptDir` (`EditorFiles/Godlike*`,
//! `EditorFiles/ProgressBalancing`, `EditorFiles/ResearchFeature`,
//! `Temp/Research`, `new_mods`).  The port uses a writable app root:
//!
//! * `--modtool-dir <dir>` given: that directory is the app root (the layout
//!   is `ResearchLayout::from_app_root(dir)`; explicit `--editor-files` are
//!   mirrored into `<dir>/EditorFiles` when they differ).
//! * otherwise: `<workspace>/target/tmp/research-app` (or the system temp dir
//!   when no workspace root is known).  The bundled read-only
//!   `EditorFiles/{Godlike,GodlikeBonus,ProgressBalancing,ResearchFeature}`
//!   and `_tTriggers/118940.xml` are mirrored into its `EditorFiles` once per
//!   start; `Temp/Research` and `new_mods` are created there.
//!
//! The original `ModTool_5.5/ModTool` tree is only ever read.  The retail
//! `assets.xml` catalog is not used by this editor, so no `CatalogLoader` is
//! started; `--no-load` skips `ResearchEditor::open` (the form shows the
//! initial defaults and no working files are touched).
//!
//! # Deliberate deviations from the AutoIt original (old defects fixed)
//!
//! 1. **Backend fixes inherited**: localized file names (`118940*` /
//!    `120244*`), preserved sub-second workforce times (`TimeValue`), clearing
//!    an `AbsoluteLimit` that was explicitly emptied, stale rows cleared on
//!    reload, typed targets, validated package import — see the module doc of
//!    `modtool_features::research`.
//! 2. **Auto-save defaults**: `$G_BONUS_MOD_RESEARCH = 1` (Bonus Mods checked)
//!    and `$G_RESEARCH_AUTOSAVE = 0` (Autosave unchecked) follow the AutoIt
//!    globals (38567/38571) and the F52 form spec.  The backend controller
//!    defaults `autosave` to `true`; the GUI overrides it with the AutoIt
//!    default and keeps `editor.autosave` in sync with `$CBAUTOSAVE`.
//! 3. **`$BTTRIGGERBIND` is inert for Research**: `CHECKTRIGGERRADIO` only
//!    handles the bind toggle when the parent is neither `$RESEARCHGUI` nor
//!    `$DOCKLANDSGUI`; the research button therefore stays a no-op (its
//!    `bt_trigger_bind_d.bmp` image is shown unchanged).
//! 4. **Population/workforce, cost-ingredient and trigger-target pickers**
//!    use the shared `picker_support` F07 picker (`pick_from_filter`, title
//!    `""` / `GT("Choose")`) and `trigger_ui::pick_trigger_target` +
//!    `trigger_target_label` (`trigger_output::TriggerTargetKind`) instead of
//!    `QUICKLOAD`: `$BTRESEARCHPOPULATION` → `_lPopulation` (70171),
//!    `$BTCRAFTINGPOPULATION` → `_pProductsWorkforce` (70181),
//!    `$COST_INGREDIENTS[i]` → `#_pProducts` (CHECKCOSTS 68832), population
//!    trigger targets → `_lPopulation` (52299/52311) and object targets →
//!    the merged `_tFarmsAll;_tFactoriesAll;_tPublicAll;_bMonument;`
//!    `_sShipsAll;_tFarmsMods;_tFactoriesMods;_sShipsMods;_tPublicMods` filter
//!    (52263/52281).  Picking an object target mirrors it to the other object
//!    target when that target has no GUID yet (legacy `CHECKTRIGGERRADIO`);
//!    picking a target sets the amount to `1` (legacy).  A cancelled picker
//!    is ignored (the legacy object handler cleared the counterpart on an
//!    empty `$RES`; the port keeps the existing target).  The small list
//!    caches (`_lPopulation`, every `_pProducts*`, the object target lists)
//!    are mirrored non-destructively from the configured `EditorFiles` into
//!    the writable sandbox `<work_root>/EditorFiles` by `prepare_workspace`;
//!    the pickers read the sandbox copy (falling back to the configured
//!    root) and simply cancel when the caches have no entries.
//!    `$BTIMPORTTRIGGER` and `$BTFINDTRIGGER` are wired to `trigger_ui`
//!    (`pick_trigger_import` / `resolve_triggers_with_picker`) with a
//!    writable sandbox `EditorFiles` root (`<settings_app_root>/trigger-work`);
//!    the cached trigger state (`_tTriggers/118940.xml`) is still restored on
//!    load.
//! 5. **Hidden input commits**: `$ITRIGGER*`, `$ITRIGGER*GUID`,
//!    `$COST_AMOUNTS[i]` and `$COST_INGREDIENTSGUID[i]` commit on `EN_CHANGE`
//!    (the legacy read them at save time).  The population inputs
//!    `$IRESEARCHPOPULATION` / `$ICRAFTINGPOPULATION` are state displays; the
//!    `ResearchFeature` file is only written through the population pickers
//!    (`set_research_population` / `set_crafting_population`).
//! 6. **Confirmations and info overlays**: the custom `YESNO` dialog is
//!    replaced by a native `MessageBoxW(MB_YESNO)` for "Really restore all
//!    settings?", "Mod exists. Overwrite?" and "Install MOD?". `SHOWINFOMSG`
//!    toasts are wired through the native F17 overlay (`infomsg_ui`):
//!    "Saving..." (0 ms `$COL_BLUE` `$FORGET = 1`, or 250 ms `$COL_GREEN`
//!    `$FORGET = 1` for "Save to selected"), "Restoring..." (`$COL_BLUE`,
//!    `$FORGET = 1`), "exporting..." / "loading..." (`$COL_BLUE`,
//!    `$FORGET = 1`), "Success." (800 ms `$COL_GREEN`), "No mods found."
//!    (800 ms `$COL_BLUE`), "MOD installed." (1000 ms `$COL_BLUE`) and
//!    "Error installing MOD!" (1600 ms `$COL_RED`). The overlay slot replaces
//!    the previous window on every call (`HIDEINFOMSG`), auto-hides via
//!    `tick_at` in the loop, routes OK/Esc/right-click/close events and is
//!    destroyed on close, language switch or loop exit (non-blocking, no
//!    lingering topmost window). Results still go to `export_status`/report
//!    and error paths show native message boxes.
//! 7. **ListView details**: rows carry the F52 `Name|GUID` columns and
//!    checkboxes; double-click toggles the whole 4-row colour group (rows
//!    0–4 = the quality headers, then 4-row Godlike groups) exactly like the
//!    `GUIListViewEx` handler (45067–45090). Per-row background colours
//!    (`GUICtrlSetBkColor($NEWITEM, $COLORS[...])`, 70068/70088) are painted
//!    through `NativeForm::listview_set_row_color` (`NM_CUSTOMDRAW`) using the
//!    backend `GodlikeListRow::background` (`GODLIKE_COLORS`: headers colour
//!    0, item groups cycling 1, 2, 3, 0). Selecting a
//!    row refreshes the five fields only when the selected row actually
//!    changes (the legacy refreshed on every `LVN_ITEMCHANGED`, discarding
//!    unsaved field edits whenever a checkbox was ticked).  Single-row
//!    selection uses local `LVM_SETITEMSTATE` calls (`select_listview_row`):
//!    `NativeForm::listview_select` clears with `LVM_SETITEMSTATE(-1, NULL)`,
//!    which Windows ignores, so a second call only added another selected row
//!    and `listview_selected` kept returning the first one.
//! 8. **Re-selection after reload**: Bonus Mods toggle, Restore Research and
//!    Import MOD reload the controller (`selected = None`, form reset); the
//!    GUI re-selects the previously selected row (or row 0 = Common) so the
//!    form fields stay in sync with the reloaded model.
//! 9. **Cost panel**: `$COST_BT_RESTORE` reads the Research Center template
//!    from `EditorFiles/_tAll/118940*` (seeded non-destructively from the
//!    configured `EditorFiles/_tAll` cache by `mirror_research_t_all`, like
//!    `$G_APPDIR\_tAll\<118940>*` 68828–68831); when no `_tAll` cache exists
//!    (the shipped distribution has none until startup `MAKEASSETS` runs) the
//!    bundled `EditorFiles/Godlike/118940 …xml` is the documented fallback
//!    (`CostEditor::restore_defaults`). Product icons are blended over
//!    `back_common.bmp` at 28×28 through `icon_ui::decode_image` +
//!    `NativeForm::set_image_rgba` (`GUICTRLSETPNG` in `XML_GET_COSTS`/
//!    `SETCOST`/`CHECKCOSTS`); without an `ICONFORID` icon the backdrop alone
//!    is shown. Tooltips are set. `$COST_INGREDIENTS[i]` opens the shared F07
//!    picker (`picker_support::pick_from_filter`) over the `#_pProducts*`
//!    `xml.list` caches (sandbox copies seeded from the configured
//!    `EditorFiles`) instead of `QUICKLOAD`.
//! 10. **`$PICICON`**: the `_GDIBLENDIMAGES` / `GUICTRLSETPNG` blend
//!     (70586/70596) is reproduced: the icon (`res/icon_item.png` for the
//!     five quality rows, `ICONFORID(GUID)` for Godlike items) is resized to
//!     72×72 (bicubic), alpha-blended over the backdrop (`back_<quality>.bmp`
//!     or `back_common.bmp`) and uploaded via `NativeForm::set_image_rgba`.
//!     `ICONFORID` uses the icon cache (`Temp/icons.cache` +
//!     `modgraphics` placeholders through `IconLibrary::load_modtool_caches`);
//!     the shipped `Temp/` is empty, so item rows without a resolvable icon
//!     file show the backdrop alone exactly like the legacy
//!     `$PNG_FILE = $BACKFILE` fallback.
//! 11. **Export MOD**: `GETUSERVALUE("New MOD Name", "Research")` is the
//!     native prompt; `research_export_name` cleans/prefixes `res_`; the MOD
//!     folder is `<new_mods>/<sorter>res_<name>`; `SAVERESEARCH` runs first;
//!     `PACKMOD` is reproduced by wrapping every top-level `*.xml` of the
//!     working directory in `<!-- START/END name -->` markers inside one
//!     `<ModOps>` document (`pack_work_xml`), written together with
//!     `modtool.tag` ("Research settings" + GUIDs used) through
//!     `packaging::package_mod`, then `work_dir/data` is copied next to it
//!     (except the copied `assets.xml`, which is the packaged one). The
//!     interactive flow shows the `exporting...`/`Success.` overlays, asks
//!     `Install MOD?` (`MB_YESNO`) and runs `AUTOINSTALL` through
//!     `modtool_mods::ModStore` (`CollisionPolicy::Replace`, `$G_BACKUPMODS`
//!     default 0) into the writable sandbox game mods folder
//!     `<settings-app-root>/mod-tools/anno/mods` (deviation: the original
//!     copies into `$GGANNOPATH\mods`; the user's game folder stays
//!     untouched), with the `MOD installed.` / `Error installing MOD!`
//!     overlays. The `export_research_action` test/auto-save helper skips the
//!     prompt and install (reported in the export status).
//! 12. **Language switch** rebuilds the native form in the other language,
//!     rebuilds the `TEXTFORID` name table (game texts + research mod texts
//!     from `Temp/Research/data/config/gui/texts_<lang>.xml`), re-selects the
//!     current row and preserves pending (unsaved) field values and the
//!     `$CBCRAFT` checkbox states.
//! 13. **Keyboard / tools**: Enter in the research window triggers "Save to
//!     selected" (legacy loop 70121–70123); F10/Ctrl+S open the Export MOD
//!     prompt (`CHECKKEYBOARD`); F8 opens the native `FILTERXML` search
//!     (`search_ui`, presets under `<settings-app-root>/filterxml/`), a
//!     searched asset GUID whose `_tAll` template belongs to one of the five
//!     main editors is handed off through `app::request_load_guid` + editor
//!     switch, otherwise it is reported honestly (Research has no catalog
//!     loader); F9/Ctrl+O/`$DEFIMPORT` run the blocking `IMPORTOBJECT` picker
//!     (`quickload::pick_import_object`, `QUICKLOAD("", "*", 2, 0, ...)`) and
//!     the chosen GUID runs the same `load_search_result_guid` path,
//!     as does `FilterXmlResult::ImportObject` (`$BTQUICK`). `$BTFINDER` opens
//!     the native `GLOBALFINDER` (`finder_ui`, entries from the Research rows
//!     plus the `EditorFiles` `xml.list` catalog; a chosen row selects it);
//!     `$BTFINDERCUR` (`CHECKHISTORY`) is a no-op for `$RESEARCHGUI`.
//! 14. **Help viewer (`INFOBOX`)**: `$BTHELPRESEARCH` (`#research`) and
//!     `$BTHELPTRIGGER` (`#trigger`) open the in-process native `HtmlPanel`
//!     (`html_ui.rs`, F49) instead of launching the external browser; the
//!     missing-file fallback is the panel's plain-text notice, the panel is
//!     closed on language switch/editor close and `Esc` closes it.
//! 15. **`GENICONLIB` (`$M_DEFICONLIB`)**: the tools-menu handler builds the
//!     `IconLibrary` from the discovered ModTool caches (`modtool_dir`, or
//!     the parent of `editor_files`/`res_dir`, or the workspace ModTool tree;
//!     `IconLibrary::new` as last resort) and runs
//!     `icon_ui::select_and_generate_icon_library(self.form.hwnd, ...)`
//!     (`FileSelectFolder` over `<app>/Icons` + `GENICONLIB`). The editor
//!     window handle is passed as `parent`, so the F38 `ProgressOverlay`
//!     ("Creating icon library..." / "in .\Icons") is created owned by the
//!     editor, driven by the generation progress and closed on both success
//!     and error by `icon_ui`.
//!
//! # F52 inventory notes
//!
//! `spec.inventory_total == 105` = 93 native controls + 12 skipped instances
//! (`EXTRA_F52_SKIPPED`): the 2 `Group` boxes (F52-I0035 "Costs"/"Baukosten"
//! and F52-I0070 "Crafting cost config"/"Herstellungskosten") are real
//! `Kind::Group` controls (`BUTTON` + `BS_GROUPBOX`); the 12 skipped rows are
//! runtime `ListViewItem` rows (F52-I0064..I0069, F52-I0100..I0105 — the
//! Godlike list rows are created by `refresh_godlikes`, not as static
//! controls). The only secondary window is `SHOWINFOMSG` (0×0 info overlay,
//! line 55457), now shown through the shared native F17 overlay
//! (`infomsg_ui`). `CREATERESEARCHGUI` is a standalone
//! window: the F52 inventory has **no** sidebar `$DEF*` buttons, no
//! `$BTSWITCHLANG`/`$BTMINIMIZE`/`$DEFCANCEL`/tools buttons and no menus
//! (`CREATEBACKGROUND(..., 2)` skips them); keyboard F1–F7 still switch
//! editors/language.
//!
//! # Not ported / honest gaps
//!
//! Trigger list bind (`$BTTRIGGERBIND`, inert in the source for Research:
//! `CHECKTRIGGERRADIO` skips the bind toggle for `$RESEARCHGUI`), and
//! `LOADOBJECT` of searched/imported catalog assets (the Research editor has
//! no catalog loader: GUIDs whose `_tAll` template maps to a main editor are
//! handed off through `app::request_load_guid` + editor switch; any other GUID
//! is reported honestly).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Controls::{LVN_ITEMCHANGED, NM_CLICK, NM_DBLCLK};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetClientRect, GetWindowLongPtrW, GetWindowRect,
};

use modtool_features::buildmenu::{IconTable, NameTable};
use modtool_features::research::{
    BONUS_ONLY_GODLIKE, GODLIKE_GUIDS, GodlikeChecks, GodlikeForm, GodlikeListRow, GodlikeTarget,
    RESEARCH_CENTER_GUID, RESEARCH_POPULATION_GUID, RESEARCH_TRIGGER_UNHIDE_AMOUNT,
    RESEARCH_TRIGGER_UNLOCK_AMOUNT, ResearchEditor, ResearchLayout, SaveReport,
    list_research_packages, research_export_name, resolve_research_file,
};
use modtool_features::triggers::{
    TriggerCreateOptions, TriggerMode, TriggerNames, TriggerRadioControl, TriggerRadioLayout,
    TriggerTarget, handle_trigger_radio,
};
use modtool_mods::{Guid, GuidRegistry};

use crate::app::{APP_TITLE, EditorKind, LaunchOptions, Prompt, build_prompt};
use crate::choice::{QuickChoice, QuickChoiceParams};
use crate::finder_ui::{FinderCatalog, FinderEntry, FinderOptions};
use crate::form::{Lang, translate};
use crate::form_data_extra::{ExtraFormSpec, form as extra_form};
use crate::html_ui::{HtmlCommand, HtmlPanel, HtmlPanelOptions};
use crate::infomsg_ui::{COL_BLUE, COL_RED, InfoMsgOptions, InfoOverlay};
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages};
use crate::packaging::{ModPackageRequest, package_mod};
use crate::picker_support;
use crate::resources::Resources;
use crate::texts::GameTexts;
use crate::trigger_output::TriggerTargetKind;
use crate::trigger_ui::{pick_trigger_target, trigger_target_filter, trigger_target_label};

/// Form id in `form_data_extra`.
const FORM_ID: &str = "F52";
/// `$COL_BACKCOLOR` / `$C_BACKCOLOR` (14340007).
const COL_BACK: u32 = 14_340_007;
/// `$COL_GREEN` (10547360): `$BTSAVEGODLIKEAUTO` active background.
const COL_GREEN: u32 = 10_547_360;
/// `IDYES` result of `MessageBoxW(MB_YESNO)`.
const IDYES: i32 = 6;
/// `MB_YESNO | MB_ICONQUESTION`.
const MB_YES_NO_QUESTION: u32 = 0x24;
/// `VK_RETURN`.
const VK_RETURN: u32 = 0x0D;
/// `CBMODS` content type written by `CREATEMODTAG(..., "Research settings")`.
const RESEARCH_MOD_TYPE: &str = "Research settings";
/// `$COST_XML_FILE` default/restore object (`CHECKCOSTS($NMSG, $PARENT, "118940")`).
const COST_DEFAULT_GUID: &str = RESEARCH_CENTER_GUID;
/// Folder caches read by the object trigger target picker
/// (`CHECKTRIGGERRADIO` `$BTTRIGGERUNHIDEOBJECT` / `$BTTRIGGERUNLOCKOBJECT`).
const OBJECT_TARGET_LISTS: [&str; 9] = [
    "_tFarmsAll",
    "_tFactoriesAll",
    "_tPublicAll",
    "_bMonument",
    "_sShipsAll",
    "_tFarmsMODs",
    "_tFactoriesMODs",
    "_sShipsMODs",
    "_tPublicMODs",
];
/// Folder caches merged for `QUICKLOAD("", "#_pProducts", ...)`.
const PRODUCT_LIST_PREFIX: &str = "_pProducts";
/// Control size of `$PICICON` (`GUICtrlCreateButton(..., 72, 72)`, 70045).
const PICICON_SIZE: u32 = 72;
/// Control size of `$COST_INGREDIENTS[i]` (`28x28`, CREATECOSTGUI 68808).
const COST_ICON_SIZE: u32 = 28;

/// Record of one `SHOWINFOMSG` overlay request (tests/evidence). The live
/// window is owned by [`InfoOverlay`]; this keeps the requested text/colour/
/// timer even after auto-hide or replacement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoMsgRecord {
    pub text: String,
    pub close_ms: u32,
    pub color: u32,
    pub forget: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PromptAction {
    ExportMod,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChoiceKind {
    ResearchPopulation,
    CraftingPopulation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChoiceAction {
    LoadPackage,
}

pub struct ResearchApp {
    opts: LaunchOptions,
    resources: Resources,
    lang: Lang,
    form: NativeForm,
    texts: GameTexts,
    /// Writable app root (`@ScriptDir` in the original, or `--modtool-dir`).
    work_root: PathBuf,
    /// Layout of the open working set (valid once `editor` is `Some`).
    layout: ResearchLayout,
    editor: Option<ResearchEditor>,
    /// Current `$LGODLIKELIST` rows (`refresh_godlikes`).
    rows: Vec<GodlikeListRow>,
    /// `$G_BONUS_MOD_RESEARCH` (AutoIt global default 1).
    bonus_mods: bool,
    /// `$G_RESEARCH_AUTOSAVE` / `$CBAUTOSAVE` (AutoIt global default 0).
    autosave: bool,
    /// `$BTSAVEGODLIKEAUTO_VAL`.
    auto_save_selected: bool,
    /// Last programmatically/gui-selected row (avoids legacy re-select churn).
    last_selected_row: Option<usize>,
    prompt: Option<Prompt>,
    prompt_action: Option<PromptAction>,
    choice: Option<QuickChoice>,
    choice_action: Option<ChoiceAction>,
    /// Test/automation seam: canned result for the next picker call.
    picker_pick: Option<String>,
    /// Test/automation seam: canned result for the next import picker call.
    import_pick: Option<String>,
    /// Test/automation seam: canned answer for the next `YESNO("", "Install
    /// MOD?")` prompt after `$BTEXPORTRESEARCH` (`Some(true)` installs).
    install_pick: Option<bool>,
    /// Last informational notice (suppressed native box in test mode).
    last_notice: Option<String>,
    /// Native F17 `SHOWINFOMSG` overlay slot (replaces the previous overlay
    /// on every call; auto-hidden via `tick_at` in the loop).
    info: InfoOverlay,
    /// Every `SHOWINFOMSG` overlay requested by the editor (tests/evidence).
    info_history: Vec<InfoMsgRecord>,
    /// Whether the last `$PICICON` paint composited an icon over the backdrop.
    icon_painted: bool,
    /// Last RGBA image uploaded to `$PICICON` (tests/evidence).
    pic_icon_image: Option<image::RgbaImage>,
    /// Destination of the last successful `AUTOINSTALL` copy.
    last_install: Option<PathBuf>,
    /// In-process native help panel (`INFOBOX` → `HtmlPanel`, F49).
    html: Option<HtmlPanel>,
    quit: bool,
    next_editor: Option<EditorKind>,
    started: Instant,
    bound_once: bool,
    report_written: bool,
    last_save: Option<SaveReport>,
    last_notes: Vec<String>,
    export_status: Option<String>,
}

fn parse_amount(text: &str) -> Option<u32> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        trimmed.parse::<u32>().ok()
    }
}

fn parse_guid(text: &str) -> Option<Guid> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Guid::parse(trimmed).ok()
    }
}

fn guid_text(guid: Option<Guid>) -> String {
    guid.map(|value| value.to_string()).unwrap_or_default()
}

fn amount_text(amount: Option<u32>) -> String {
    amount.map(|value| value.to_string()).unwrap_or_default()
}

/// Recursive directory copy (overwrites; missing source directory is a no-op).
fn mirror_dir(source: &Path, destination: &Path) -> io::Result<()> {
    if !source.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let from = entry.path();
        let to = destination.join(entry.file_name());
        if from.is_dir() {
            mirror_dir(&from, &to)?;
        } else {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// Small `EditorFiles` list caches copied (non-destructively) into the
/// writable research sandbox `EditorFiles`: `_lPopulation`, every
/// `_pProducts*` folder and the object trigger-target lists. They feed the
/// population/workforce, cost-ingredient and trigger-target `QUICKCHOICE`
/// pickers without touching the read-only shipped tree.
fn mirror_picker_list_caches(source: &Path, target: &Path) -> io::Result<()> {
    let mut names: Vec<String> = vec!["_lPopulation".to_owned()];
    names.extend(OBJECT_TARGET_LISTS.iter().map(|name| (*name).to_owned()));
    if let Ok(entries) = fs::read_dir(source) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.path().is_dir()
                && name.starts_with(PRODUCT_LIST_PREFIX)
                && !names.contains(&name)
            {
                names.push(name);
            }
        }
    }
    for name in names {
        let from = source.join(&name);
        if !from.is_dir() {
            continue;
        }
        let to = target.join(&name);
        fs::create_dir_all(&to)?;
        for entry in fs::read_dir(&from)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() {
                let destination = to.join(entry.file_name());
                if !destination.exists() {
                    fs::copy(&path, &destination)?;
                }
            }
        }
    }
    Ok(())
}

/// Whether `editor_files` contains any of the list caches used by the
/// `picker_support` pickers (`_lPopulation`, `_pProducts*`, object targets).
fn has_picker_lists(editor_files: &Path) -> bool {
    editor_files.join("_lPopulation").is_dir()
        || OBJECT_TARGET_LISTS
            .iter()
            .any(|name| editor_files.join(name).is_dir())
        || fs::read_dir(editor_files)
            .map(|entries| {
                entries.flatten().any(|entry| {
                    entry.path().is_dir()
                        && entry
                            .file_name()
                            .to_string_lossy()
                            .starts_with(PRODUCT_LIST_PREFIX)
                })
            })
            .unwrap_or(false)
}

/// `IconLibrary` constructor for `$M_DEFICONLIB` (`GENICONLIB`): loads the
/// ModTool `Temp` caches and `modgraphics` placeholder paths from the
/// discovered app directory, falling back to its parent (`EditorFiles`/`res`)
/// or `IconLibrary::new` when no app directory is known.
fn icon_library_from_resources(resources: &Resources) -> modtool_features::icons::IconLibrary {
    let compatibility = modtool_features::modmanager::CompatibilityList::default();
    let app_dir = resources
        .modtool_dir
        .clone()
        .or_else(|| {
            resources
                .editor_files
                .as_ref()
                .and_then(|path| path.parent().map(Path::to_path_buf))
        })
        .or_else(|| {
            resources
                .res_dir
                .as_ref()
                .and_then(|path| path.parent().map(Path::to_path_buf))
        })
        .or_else(|| {
            resources
                .workspace_root
                .as_ref()
                .map(|root| root.join("ModTool_5.5").join("ModTool"))
        });
    match app_dir {
        Some(dir) => {
            modtool_features::icons::IconLibrary::load_modtool_caches(&dir, &compatibility)
        }
        None => modtool_features::icons::IconLibrary::new(),
    }
}

/// `$ODICTICONS` (`ICONFORID`) for the Research editor: builds the icon
/// table from the discovered ModTool caches (`Temp/icons.cache` +
/// `modgraphics` placeholders via `IconLibrary::load_modtool_caches`). Only
/// mappings whose file exists are kept; an absent cache gives an empty table
/// (the shipped distribution has an empty `Temp/`, so `ICONFORID` returns the
/// GUID itself and `GUICTRLSETPNG` falls back to the backdrop bitmap).
fn research_icon_table(resources: &Resources) -> IconTable {
    let library = icon_library_from_resources(resources);
    IconTable::from_pairs(
        library
            .icons()
            .filter(|(_, path)| path.is_file())
            .map(|(id, path)| (id.to_owned(), path.to_string_lossy().into_owned())),
    )
}

/// Existing file at `path`, or the `.dds` sibling when `path` names a
/// missing `.png` (packed DDS icons next to their PNG names).
fn existing_icon_file(path: PathBuf) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path);
    }
    if path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
    {
        let dds = path.with_extension("dds");
        if dds.is_file() {
            return Some(dds);
        }
    }
    None
}

/// Resolve an `ICONFORID` result to an existing file: direct path,
/// `<modtool_dir>/modgraphics/<icon>` (`$APPGFX`), `<modtool_dir>/<icon>`,
/// `<editor_files>/<icon>`, `<res_dir>/<icon>`, then `Resources::res_file`
/// for bare `res/` names (`icon_item.png`).
fn resolve_research_icon_path(resources: &Resources, icon: &str) -> Option<PathBuf> {
    let raw = icon.trim();
    if raw.is_empty() {
        return None;
    }
    if let Some(found) = existing_icon_file(PathBuf::from(raw)) {
        return Some(found);
    }
    if let Some(relative) = modtool_features::icons::safe_icon_relative(raw) {
        if let Some(modtool_dir) = &resources.modtool_dir {
            for base in [modtool_dir.join("modgraphics"), modtool_dir.clone()] {
                if let Some(found) = existing_icon_file(base.join(&relative)) {
                    return Some(found);
                }
            }
        }
        if let Some(editor_files) = &resources.editor_files
            && let Some(found) = existing_icon_file(editor_files.join(&relative))
        {
            return Some(found);
        }
        if let Some(res_dir) = &resources.res_dir
            && let Some(found) = existing_icon_file(res_dir.join(&relative))
        {
            return Some(found);
        }
    }
    resources.res_file(raw)
}

/// High-quality bicubic resize (`_GDIPlus_ImageResize` default
/// `$GDIP_INTERPOLATIONMODE_HIGHQUALITYBICUBIC`, 43667–43673).
fn resize_bicubic_rgba(image: &image::RgbaImage, width: u32, height: u32) -> image::RgbaImage {
    if image.width() == width && image.height() == height {
        return image.clone();
    }
    image::imageops::resize(
        image,
        width,
        height,
        image::imageops::FilterType::CatmullRom,
    )
}

/// GDI+ `DrawImageRect` SourceOver composite of `src` over `dst` in place
/// (43675); opaque backdrops yield an opaque result.
fn alpha_blend_over_rgba(dst: &mut image::RgbaImage, src: &image::RgbaImage) {
    let (width, height) = dst.dimensions();
    for y in 0..height.min(src.height()) {
        for x in 0..width.min(src.width()) {
            let top = src.get_pixel(x, y).0;
            let sa = u32::from(top[3]);
            if sa == 0 {
                continue;
            }
            let bottom = dst.get_pixel(x, y).0;
            if sa == 255 {
                dst.put_pixel(x, y, image::Rgba([top[0], top[1], top[2], 255]));
                continue;
            }
            let da = u32::from(bottom[3]);
            let out_a = sa + (da * (255 - sa) + 127) / 255;
            let blend = |s: u8, d: u8| -> u8 {
                let value = (u32::from(s) * sa + u32::from(d) * da * (255 - sa) / 255 + out_a / 2)
                    / out_a.max(1);
                value.min(255) as u8
            };
            dst.put_pixel(
                x,
                y,
                image::Rgba([
                    blend(top[0], bottom[0]),
                    blend(top[1], bottom[1]),
                    blend(top[2], bottom[2]),
                    out_a.min(255) as u8,
                ]),
            );
        }
    }
}

/// Copy `<source>/_tAll/<118940>*` (the Research Center template used by
/// `$COST_BT_RESTORE`: `$G_APPDIR & "\_tAll\" & $DEFOBJECT & "*"`, 68828–68831)
/// into the writable sandbox `_tAll` when the configured `EditorFiles` has a
/// generated `_tAll` cache (startup `MAKEASSETS`). Only the Research Center
/// template is needed by this editor; the other ~11k wrapper files are not
/// copied.
fn mirror_research_t_all(source: &Path, target: &Path) -> io::Result<()> {
    let from = source.join("_tAll");
    if !from.is_dir() {
        return Ok(());
    }
    let to = target.join("_tAll");
    for entry in fs::read_dir(&from)? {
        let entry = entry?;
        if !entry
            .file_name()
            .to_string_lossy()
            .starts_with(COST_DEFAULT_GUID)
        {
            continue;
        }
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let destination = to.join(entry.file_name());
        if !destination.exists() {
            fs::create_dir_all(&to)?;
            fs::copy(&path, &destination)?;
        }
    }
    Ok(())
}

/// Parse a research mod text file (`Temp/Research/data/config/gui/texts_*.xml`,
/// the `SAVELANGUAGES` ModOps format: `<ModOp><Text><GUID>..</GUID>
/// <Text>..</Text></Text></ModOp>`).
fn read_mod_texts(path: &Path) -> Vec<(String, String)> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    let mut reader = quick_xml::Reader::from_reader(bytes.as_slice());
    reader.config_mut().trim_text(false);
    let mut buffer = Vec::new();
    let mut stack: Vec<Vec<u8>> = Vec::new();
    let mut guid = String::new();
    let mut text = String::new();
    let mut entries = Vec::new();
    loop {
        buffer.clear();
        match reader.read_event_into(&mut buffer) {
            Ok(quick_xml::events::Event::Start(element)) => {
                let name = element.name().as_ref().to_vec();
                stack.push(name);
                if stack.len() == 3 && stack[2] == b"Text" && stack[1] == b"ModOp" {
                    guid.clear();
                    text.clear();
                } else if stack.len() == 4
                    && stack[3] == b"Text"
                    && stack[2] == b"Text"
                    && stack[1] == b"ModOp"
                {
                    // inner <Text> value
                }
            }
            Ok(quick_xml::events::Event::End(element)) => {
                let name = element.name().as_ref().to_vec();
                if stack.len() == 3 && name == b"Text" && stack[1] == b"ModOp" {
                    let g = guid.trim().to_owned();
                    if !g.is_empty() {
                        entries.push((g, text.clone()));
                    }
                }
                stack.pop();
            }
            Ok(quick_xml::events::Event::Text(value)) => {
                let depth = stack.len();
                let unescape = |value: &quick_xml::events::BytesText<'_>| {
                    value
                        .unescape()
                        .map(|cow| cow.into_owned())
                        .unwrap_or_default()
                };
                if depth >= 2 && stack[depth - 1] == b"GUID" && stack[depth - 2] == b"Text" {
                    guid.push_str(&unescape(&value));
                } else if depth >= 2 && stack[depth - 1] == b"Text" && stack[depth - 2] == b"Text" {
                    text.push_str(&unescape(&value));
                }
            }
            Ok(quick_xml::events::Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
    }
    entries
}

/// `PACKMOD` 69462–69491: concatenate every top-level `*.xml` of the working
/// directory into one `<ModOps>` document with `<!-- START name -->` /
/// `<!-- END name -->` markers, dropping `<ModOps>`, `</ModOps>` and
/// `<?xml version` lines.
fn pack_work_xml(work_dir: &Path) -> Result<String, String> {
    let entries = fs::read_dir(work_dir)
        .map_err(|error| format!("cannot list {}: {error}", work_dir.display()))?;
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"))
        })
        .collect();
    files.sort_by_key(|path| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_ascii_lowercase())
    });
    let mut output = String::new();
    output.push_str("<?xml version=\"1.0\"?>\n<ModOps>\n");
    for path in files {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Ok(contents) = fs::read_to_string(&path) else {
            continue;
        };
        output.push_str(&format!("<!-- START {name} -->\n"));
        for line in contents.lines() {
            if !line.contains("<ModOps>")
                && !line.contains("</ModOps>")
                && !line.contains("<?xml version")
            {
                output.push_str(line);
                output.push('\n');
            }
        }
        output.push_str(&format!("<!-- END {name} -->\n"));
    }
    output.push_str("</ModOps>\n");
    Ok(output)
}

/// `PACKMOD`'s `DirCopy(FOLDER & "\data", PACKAGE & "\data", 1)` followed by
/// `FileDelete(...\data\config\export\main\asset\assets.xml)`: copy the
/// working `data/` tree next to the packaged `assets.xml`, keeping the
/// packaged file.
fn copy_research_data(source_data: &Path, destination_data: &Path) -> Result<(), String> {
    if !source_data.is_dir() {
        return Ok(());
    }
    fn walk(
        source: &Path,
        destination: &Path,
        relative: &Path,
        copied: &mut usize,
    ) -> Result<(), String> {
        fs::create_dir_all(destination)
            .map_err(|error| format!("cannot create {}: {error}", destination.display()))?;
        let entries = fs::read_dir(source)
            .map_err(|error| format!("cannot list {}: {error}", source.display()))?;
        for entry in entries.flatten() {
            let from = entry.path();
            let name = entry.file_name();
            let rel = relative.join(&name);
            let to = destination.join(&name);
            if from.is_dir() {
                walk(&from, &to, &rel, copied)?;
            } else {
                if rel
                    .to_string_lossy()
                    .replace('\\', "/")
                    .eq_ignore_ascii_case("config/export/main/asset/assets.xml")
                {
                    continue;
                }
                fs::copy(&from, &to)
                    .map_err(|error| format!("cannot copy {}: {error}", to.display()))?;
                *copied += 1;
            }
        }
        Ok(())
    }
    let mut copied = 0usize;
    walk(source_data, destination_data, Path::new(""), &mut copied)
}

/// Select exactly one ListView row.
///
/// `NativeForm::listview_select` clears the previous selection with
/// `LVM_SETITEMSTATE(-1, NULL)`, which Windows ignores, so a second call only
/// adds another selected row and `listview_selected` keeps returning the first
/// one.  This helper clears every row explicitly before selecting `index`.
fn select_listview_row(form: &NativeForm, var: &str, index: usize) {
    use windows_sys::Win32::UI::Controls::{
        LVIS_FOCUSED, LVIS_SELECTED, LVITEMW, LVM_ENSUREVISIBLE, LVM_SETITEMSTATE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;
    let Some(hwnd) = form.hwnd_by_var(var) else {
        return;
    };
    let count = form.listview_count(var);
    unsafe {
        let mut item: LVITEMW = std::mem::zeroed();
        item.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
        item.state = 0;
        for row in 0..count {
            SendMessageW(
                hwnd,
                LVM_SETITEMSTATE,
                row,
                &item as *const LVITEMW as isize,
            );
        }
        item.state = LVIS_SELECTED | LVIS_FOCUSED;
        SendMessageW(
            hwnd,
            LVM_SETITEMSTATE,
            index,
            &item as *const LVITEMW as isize,
        );
        SendMessageW(hwnd, LVM_ENSUREVISIBLE, index, 0);
    }
}

fn trigger_control_var(control: TriggerRadioControl) -> &'static str {
    match control {
        TriggerRadioControl::Label1 => "$LBLTRIG1",
        TriggerRadioControl::Label2 => "$LBLTRIG2",
        TriggerRadioControl::UnhideObjectButton => "$BTTRIGGERUNHIDEOBJECT",
        TriggerRadioControl::UnlockObjectButton => "$BTTRIGGERUNLOCKOBJECT",
        TriggerRadioControl::UnhideObjectAmount => "$ITRIGGERUNHIDEOBJECT",
        TriggerRadioControl::UnlockObjectAmount => "$ITRIGGERUNLOCKOBJECT",
        TriggerRadioControl::UnhidePopulationButton => "$BTTRIGGERUNHIDEPOPULATION",
        TriggerRadioControl::UnlockPopulationButton => "$BTTRIGGERUNLOCKPOPULATION",
        TriggerRadioControl::UnhidePopulationAmount => "$ITRIGGERUNHIDEPOPULATION",
        TriggerRadioControl::UnlockPopulationAmount => "$ITRIGGERUNLOCKPOPULATION",
    }
}

fn bracket_index(var: &str, prefix: &str) -> Option<usize> {
    let rest = var.strip_prefix(prefix)?.strip_suffix(']')?;
    rest.parse::<usize>().ok()
}

fn trigger_pick_from_name(name: &str) -> Option<TriggerTargetKind> {
    match name {
        "unhide_population" => Some(TriggerTargetKind::UnhidePopulation),
        "unlock_population" => Some(TriggerTargetKind::UnlockPopulation),
        "unhide_object" => Some(TriggerTargetKind::UnhideObject),
        "unlock_object" => Some(TriggerTargetKind::UnlockObject),
        _ => None,
    }
}

impl ResearchApp {
    pub fn new(opts: LaunchOptions) -> Result<Self, String> {
        let spec =
            extra_form(FORM_ID).ok_or_else(|| format!("native form spec {FORM_ID} is missing"))?;
        let resources = Resources::discover(
            opts.assets.as_deref(),
            opts.res.as_deref(),
            opts.editor_files.as_deref(),
            opts.texts.as_deref(),
            opts.modtool_dir.as_deref(),
        );
        let lang = opts.lang;
        let texts = resources.load_texts(lang).unwrap_or_default();
        let work_root = match &opts.modtool_dir {
            Some(dir) => dir.clone(),
            None => resources
                .workspace_root
                .clone()
                .unwrap_or_else(|| std::env::temp_dir().join("modtool-research"))
                .join("target")
                .join("tmp")
                .join("research-app"),
        };
        let layout = ResearchLayout::from_app_root(&work_root);
        let form = Self::create_form(spec, &resources, lang, &opts)?;
        let mut app = Self {
            work_root,
            layout,
            editor: None,
            rows: Vec::new(),
            // `$G_BONUS_MOD_RESEARCH = 1`, `$G_RESEARCH_AUTOSAVE = 0` (AutoIt 38567/38571).
            bonus_mods: true,
            autosave: false,
            auto_save_selected: false,
            last_selected_row: None,
            prompt: None,
            prompt_action: None,
            choice: None,
            choice_action: None,
            picker_pick: None,
            import_pick: None,
            install_pick: None,
            last_notice: None,
            info: InfoOverlay::new(),
            info_history: Vec::new(),
            icon_painted: false,
            pic_icon_image: None,
            last_install: None,
            html: None,
            quit: false,
            next_editor: None,
            started: Instant::now(),
            bound_once: false,
            report_written: false,
            last_save: None,
            last_notes: Vec::new(),
            export_status: None,
            opts,
            resources,
            lang,
            form,
            texts,
        };
        app.initialise_controls();
        app.form.show();
        if !app.opts.no_load {
            app.open_research(true);
        }
        Ok(app)
    }

    fn create_form(
        spec: &'static ExtraFormSpec,
        resources: &Resources,
        lang: Lang,
        opts: &LaunchOptions,
    ) -> Result<NativeForm, String> {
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

    fn text_for(&self, guid: &str) -> String {
        if guid.is_empty() {
            String::new()
        } else {
            self.texts.text_for_id(guid)
        }
    }

    /// Initial control state from `CREATERESEARCHGUI` 69989–70112 +
    /// `RESTORERESEARCH` 69928–69942: ListView checkboxes/columns, Bonus Mods
    /// checked, Autosave unchecked, `$CBCRAFT[0..4]` checked, population
    /// trigger defaults (114330, unhide 200, unlock 300) and the
    /// `HANDLETRIGGERRADIO($CTRIGGERPOPULATION)` layout.
    fn initialise_controls(&mut self) {
        self.form.listview_enable_checkboxes("$LGODLIKELIST");
        self.form.listview_set_column_width("$LGODLIKELIST", 0, 300);
        self.form.listview_set_column_width("$LGODLIKELIST", 1, 0);
        self.form.set_checked("$CBBONUSMODS", self.bonus_mods);
        self.form.set_checked("$CBAUTOSAVE", self.autosave);
        let checks = self
            .editor
            .as_ref()
            .map(|editor| editor.checks)
            .unwrap_or(GodlikeChecks::ALL);
        for (index, checked) in [
            checks.min_workforce,
            checks.min_time,
            checks.max_workforce,
            checks.max_time,
            checks.max_points_cost,
        ]
        .into_iter()
        .enumerate()
        {
            self.form
                .set_checked(&format!("$CBCRAFT[{index}]"), checked);
        }
        let population = RESEARCH_POPULATION_GUID.to_string();
        let label = self.text_for(&population);
        self.form
            .set_text("$ITRIGGERUNLOCKPOPULATIONGUID", &population);
        self.form
            .set_text("$ITRIGGERUNHIDEPOPULATIONGUID", &population);
        self.form.set_text("$BTTRIGGERUNLOCKPOPULATION", &label);
        self.form.set_text("$BTTRIGGERUNHIDEPOPULATION", &label);
        self.form.set_text(
            "$ITRIGGERUNLOCKPOPULATION",
            &RESEARCH_TRIGGER_UNLOCK_AMOUNT.to_string(),
        );
        self.form.set_text(
            "$ITRIGGERUNHIDEPOPULATION",
            &RESEARCH_TRIGGER_UNHIDE_AMOUNT.to_string(),
        );
        self.form
            .set_text("$SELGODLIKE", &translate(self.lang, "Common"));
        self.apply_trigger_layout(&handle_trigger_radio(TriggerMode::Population));
        self.apply_auto_button_state();
    }

    fn apply_auto_button_state(&self) {
        if self.auto_save_selected {
            self.form.set_enabled_var("$BTSAVEGODLIKE", false);
            self.form
                .set_bk_color_var("$BTSAVEGODLIKEAUTO", Some(COL_GREEN));
        } else {
            self.form.set_enabled_var("$BTSAVEGODLIKE", true);
            self.form
                .set_bk_color_var("$BTSAVEGODLIKEAUTO", Some(COL_BACK));
        }
    }

    /// `SHOWINFOMSG("", $TEXT, $CLOSE, $COLOR, $FORGET)` (55416–55522) via
    /// the native F17 overlay (`infomsg_ui::InfoOverlay`): hides the previous
    /// overlay first (`HIDEINFOMSG`, 55417), opens the new one owned by the
    /// editor window and records the request. Non-blocking: the `$CLOSE`
    /// auto-hide timer is driven by `InfoOverlay::tick_at` in [`Self::run_loop`]
    /// and the overlay is closed on close / language switch / loop exit.
    fn info_msg(&mut self, text: &str, close_ms: u32, color: u32, forget: bool) {
        self.info_history.push(InfoMsgRecord {
            text: text.to_owned(),
            close_ms,
            color,
            forget,
        });
        let options = InfoMsgOptions {
            text: text.to_owned(),
            close_ms,
            color,
            forget,
            parent: Some(self.form.hwnd),
            ..InfoMsgOptions::default()
        };
        if let Err(error) = self.info.show(&options, &self.resources) {
            eprintln!("warning: SHOWINFOMSG overlay could not be created: {error}");
        }
    }

    /// `HIDEINFOMSG` (55398–55404): destroy/close the current overlay.
    fn hide_info(&mut self) {
        self.info.hide();
    }

    /// `GUICTRLSETPNG` / `_GDIBLENDIMAGES` (49186–49291 / 43666–43681):
    /// decode the rarity/backdrop bitmap and an optional icon, resize both to
    /// `width x height` (high-quality bicubic), alpha-blend the icon over the
    /// backdrop and upload the RGBA composite through
    /// `NativeForm::set_image_rgba`. Without a resolvable icon the resized
    /// backdrop alone is shown (legacy `$PNG_FILE = $BACKFILE` fallback).
    /// Returns `(icon_blended, composite)`; `None` when the backdrop bitmap
    /// itself is missing from `res/`.
    fn paint_blended_icon(
        &self,
        var: &str,
        icon_raw: Option<&str>,
        backdrop: &str,
        width: u32,
        height: u32,
    ) -> Option<(bool, image::RgbaImage)> {
        let backdrop_name = if backdrop.is_empty() {
            "back_common.bmp"
        } else {
            backdrop
        };
        let backdrop_path = self.resources.res_file(backdrop_name)?;
        let backdrop_image = crate::icon_ui::decode_image(&backdrop_path).ok()?;
        let mut composite = resize_bicubic_rgba(&backdrop_image, width, height);
        let mut painted = false;
        if let Some(raw) = icon_raw.map(str::trim).filter(|raw| !raw.is_empty())
            && let Some(icon_path) = resolve_research_icon_path(&self.resources, raw)
            && let Ok(icon_image) = crate::icon_ui::decode_image(&icon_path)
        {
            let front = resize_bicubic_rgba(&icon_image, width, height);
            alpha_blend_over_rgba(&mut composite, &front);
            painted = true;
        }
        self.form.set_image_rgba(var, &composite);
        Some((painted, composite))
    }

    /// Repaint one `$COST_INGREDIENTS[slot]` button (`GUICTRLSETPNG` in
    /// `XML_GET_COSTS`/`CHECKCOSTS`/`SETCOST`: `ICONFORID(ingredient)` over
    /// `back_common.bmp` at 28×28).
    fn paint_cost_icon(&self, slot: usize, ingredient: &str) {
        let ingredient = ingredient.trim();
        let icon_raw = if ingredient.is_empty() {
            String::new()
        } else {
            self.editor
                .as_ref()
                .map(|editor| editor.icons.icon_for_id(ingredient))
                .unwrap_or_default()
        };
        let _ = self.paint_blended_icon(
            &format!("$COST_INGREDIENTS[{slot}]"),
            Some(&icon_raw),
            "back_common.bmp",
            COST_ICON_SIZE,
            COST_ICON_SIZE,
        );
    }

    /// `AUTOINSTALL($MODNAME)` (54376–54407) for Research: copy the exported
    /// `<new_mods>/<folder>` into the writable sandbox game `mods` folder
    /// (`<settings-app-root>/mod-tools/anno/mods`) through `ModStore` with
    /// `CollisionPolicy::Replace` (`$G_BACKUPMODS` defaults to 0, 38479) and
    /// show the outcome overlay: `"MOD installed."` (1000 ms, `$COL_BLUE`) or
    /// `"Error installing MOD!"` (1600 ms, `$COL_RED`) (54400/54404).
    /// Deviation: the original copies into `$GGANNOPATH\mods`; the port keeps
    /// the user's game folder untouched by installing into the sandbox.
    fn auto_install_exported(
        &mut self,
        folder_name: &str,
        folder: &Path,
    ) -> Result<PathBuf, String> {
        let mods = crate::settings_ui::settings_app_root(&self.resources)
            .join("mod-tools")
            .join("anno")
            .join("mods");
        let store = modtool_mods::ModStore::new(&mods);
        let request = modtool_mods::InstallRequest::new(folder)
            .with_name(folder_name)
            .with_collision(modtool_mods::CollisionPolicy::Replace);
        match store.install(&request) {
            Ok(outcome) => {
                self.last_install = Some(outcome.target.clone());
                self.info_msg(
                    &translate(self.lang, "MOD installed."),
                    1000,
                    COL_BLUE,
                    false,
                );
                Ok(outcome.target)
            }
            Err(error) => {
                self.info_msg(
                    &translate(self.lang, "Error installing MOD!"),
                    1600,
                    COL_RED,
                    false,
                );
                Err(format!("MOD NOT installed: {error}"))
            }
        }
    }

    /// `HANDLETRIGGERRADIO` 57322–57387: check the radio of `layout.checked`
    /// and apply every enabled/visible update of the backend layout.
    fn apply_trigger_layout(&self, layout: &TriggerRadioLayout) {
        let radios = [
            ("$CTRIGGERTRUE", TriggerMode::AlwaysTrue),
            ("$CTRIGGERPOPULATION", TriggerMode::Population),
            ("$CTRIGGEROBJECT", TriggerMode::Objects),
            ("$CTRIGGERUNLOCK", TriggerMode::Unlock),
        ];
        for (var, mode) in radios {
            self.form.set_checked(var, mode == layout.checked);
        }
        for update in &layout.updates {
            let var = trigger_control_var(update.control);
            if let Some(enabled) = update.enabled {
                self.form.set_enabled_var(var, enabled);
            }
            if let Some(visible) = update.visible {
                self.form.set_visible_var(var, visible);
            }
        }
    }

    // -----------------------------------------------------------------
    // Working set / open / reload
    // -----------------------------------------------------------------

    /// Mirror the bundled read-only `EditorFiles` research inputs into
    /// `<work_root>/EditorFiles` (skipped when both are the same directory)
    /// and return the working layout rooted at `work_root`.
    fn prepare_workspace(&self) -> Result<ResearchLayout, String> {
        let source = self.resources.editor_files.clone().ok_or_else(|| {
            "EditorFiles directory (Godlike/ProgressBalancing/ResearchFeature) was not found"
                .to_owned()
        })?;
        fs::create_dir_all(&self.work_root)
            .map_err(|error| format!("cannot create {}: {error}", self.work_root.display()))?;
        let target = self.work_root.join("EditorFiles");
        let same = match (fs::canonicalize(&source), fs::canonicalize(&target)) {
            (Ok(left), Ok(right)) => left == right,
            _ => source == target,
        };
        if !same {
            for dir in [
                "Godlike",
                "GodlikeBonus",
                "ProgressBalancing",
                "ResearchFeature",
            ] {
                mirror_dir(&source.join(dir), &target.join(dir)).map_err(|error| {
                    format!("cannot prepare the research working copy ({dir}): {error}")
                })?;
            }
            let cache_name = format!("{RESEARCH_CENTER_GUID}.xml");
            let cache = source.join("_tTriggers").join(&cache_name);
            if cache.is_file() {
                let destination_dir = target.join("_tTriggers");
                fs::create_dir_all(&destination_dir).map_err(|error| {
                    format!("cannot create {}: {error}", destination_dir.display())
                })?;
                fs::copy(&cache, destination_dir.join(&cache_name))
                    .map_err(|error| format!("cannot copy trigger cache {cache_name}: {error}"))?;
            }
            mirror_picker_list_caches(&source, &target)
                .map_err(|error| format!("cannot prepare the research list caches: {error}"))?;
            mirror_research_t_all(&source, &target)
                .map_err(|error| format!("cannot prepare the research _tAll cache: {error}"))?;
        }
        Ok(ResearchLayout::from_app_root(&self.work_root))
    }

    /// `TEXTFORID` dictionary for the Godlike list: game texts (`texts.xml`)
    /// first, then the research mod's own `texts_<lang>.xml` files in the
    /// working `data/config/gui` folder (bonus mod names such as
    /// `2000006004`), then the GUID fallback.
    fn build_names(&self, layout: &ResearchLayout) -> NameTable {
        let gui_dir = layout.work_dir().join("data").join("config").join("gui");
        let localized = read_mod_texts(&gui_dir.join(self.lang.game_text_file()));
        let english = read_mod_texts(&gui_dir.join(Lang::English.game_text_file()));
        let mut names = NameTable::new();
        for guid in GODLIKE_GUIDS {
            let text = if self.texts.contains(guid) {
                self.texts.text_for_id(guid)
            } else if let Some((_, text)) = localized.iter().find(|(id, _)| id == guid) {
                text.clone()
            } else if let Some((_, text)) = english.iter().find(|(id, _)| id == guid) {
                text.clone()
            } else {
                self.texts.text_for_id(guid)
            };
            names.insert(guid.to_owned(), text);
        }
        names
    }

    fn build_trigger_names(&self) -> TriggerNames {
        let mut trigger_names = TriggerNames::new();
        let extra = [
            RESEARCH_CENTER_GUID,
            "114330",
            "118745",
            "1010117",
            "130248",
        ];
        for guid in GODLIKE_GUIDS
            .iter()
            .copied()
            .chain(extra)
            .chain(std::iter::once(BONUS_ONLY_GODLIKE))
        {
            if let Ok(value) = Guid::parse(guid) {
                let text = if self.texts.contains(guid) {
                    self.texts.text_for_id(guid)
                } else {
                    guid.to_owned()
                };
                trigger_names.insert(value, text);
            }
        }
        trigger_names
    }

    fn open_research(&mut self, report_errors: bool) {
        let layout = match self.prepare_workspace() {
            Ok(layout) => layout,
            Err(error) => {
                if report_errors {
                    message_box(
                        self.form.hwnd,
                        &format!("Could not open the research working set:\n{error}"),
                        APP_TITLE,
                        0x30,
                    );
                }
                return;
            }
        };
        let names = self.build_names(&layout);
        let trigger_names = self.build_trigger_names();
        let icon_table = research_icon_table(&self.resources);
        let opened =
            ResearchEditor::open(layout.clone(), names, self.bonus_mods).map(|mut editor| {
                editor.icons = icon_table;
                editor.autosave = self.autosave;
                editor.auto_save_selected = self.auto_save_selected;
                editor.with_trigger_support(
                    GuidRegistry::new(),
                    TriggerCreateOptions::default(),
                    trigger_names,
                )
            });
        match opened {
            Ok(mut editor) => {
                // `open` restored the working set, so the research mod texts
                // in `Temp/Research/data/config/gui` exist now; rebuild the
                // dictionary (bonus names such as 2000006004) before the list
                // rows are produced.
                editor.names = self.build_names(&layout);
                self.layout = layout;
                self.editor = Some(editor);
                self.bound_once = true;
                self.refresh_godlikes_ui();
                // CREATERESEARCHGUI clicks row 0 (Common) and runs UPDATEONERESEARCH(0).
                self.select_row(0);
                self.sync_all_from_editor();
            }
            Err(error) => {
                if report_errors {
                    message_box(
                        self.form.hwnd,
                        &format!("Could not open the research working set:\n{error}"),
                        APP_TITLE,
                        0x30,
                    );
                }
            }
        }
    }

    // -----------------------------------------------------------------
    // Model -> form
    // -----------------------------------------------------------------

    /// Populate `$LGODLIKELIST` from `editor.refresh_godlikes()` with the
    /// quality header labels translated like `GUI_TRANSLATE($SQUALITY[$U])`.
    fn refresh_godlikes_ui(&mut self) {
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        self.rows = editor.refresh_godlikes();
        self.form.listview_clear("$LGODLIKELIST");
        for (index, row) in self.rows.iter().enumerate() {
            let name = if row.is_item() {
                row.name.clone()
            } else {
                translate(self.lang, &row.name)
            };
            self.form
                .listview_add_row("$LGODLIKELIST", &[name, row.guid.clone()]);
            // `GUICtrlSetBkColor($NEWITEM, $COLORS[...])` (70068/70088):
            // header rows use `GODLIKE_COLORS[0]`, item rows cycle through
            // the legacy colour groups 1, 2, 3, 0 (backend `row.background`).
            self.form
                .listview_set_row_color("$LGODLIKELIST", index, row.background);
        }
        self.form.listview_set_column_width("$LGODLIKELIST", 0, 300);
        self.form.listview_set_column_width("$LGODLIKELIST", 1, 0);
        self.last_selected_row = None;
    }

    /// `UPDATEONERESEARCH` 70469–70508: fill the form from the selected list
    /// row and select that row in the ListView.
    fn select_row(&mut self, index: usize) {
        let Some(row) = self.rows.get(index).cloned() else {
            return;
        };
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        match editor.select(&row.target()) {
            Ok(selection) => {
                let label = match selection.quality {
                    Some(quality) => translate(self.lang, quality.label()),
                    None => selection.label.clone(),
                };
                self.form.set_text("$SELGODLIKE", &label);
                self.form
                    .set_text("$IMINWORKFORCE", &selection.form.min_workforce);
                self.form
                    .set_text("$IMINWORKFORCETIME", &selection.form.min_time);
                self.form
                    .set_text("$IMAXWORKFORCE", &selection.form.max_workforce);
                self.form
                    .set_text("$IMAXWORKFORCETIME", &selection.form.max_time);
                self.form
                    .set_text("$IMAXPOINTS", &selection.form.max_points_cost);
                self.form.set_text("$IGUID_TR", &selection.balancing_guid);
                let backdrop = if selection.backdrop.is_empty() {
                    "back_common.bmp"
                } else {
                    selection.backdrop.as_str()
                };
                // `_GDIBLENDIMAGES` / `GUICTRLSETPNG($PICICON, $FICON, $BACKFILE)`
                // (70586/70596): icon (`icon_item.png` for quality rows,
                // `ICONFORID` for items) over the backdrop bitmap at 72×72.
                match self.paint_blended_icon(
                    "$PICICON",
                    Some(&selection.icon),
                    backdrop,
                    PICICON_SIZE,
                    PICICON_SIZE,
                ) {
                    Some((painted, image)) => {
                        self.icon_painted = painted;
                        self.pic_icon_image = Some(image);
                    }
                    None => {
                        self.icon_painted = false;
                        self.pic_icon_image = None;
                        self.form.set_image("$PICICON", &self.resources, backdrop);
                    }
                }
                select_listview_row(&self.form, "$LGODLIKELIST", index);
                self.last_selected_row = Some(index);
            }
            Err(error) => {
                // Fix: unknown targets no longer leave the previous form visible.
                message_box(
                    self.form.hwnd,
                    &format!("Could not select research object: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// Population labels, trigger panel, cost panel, checkboxes.
    fn sync_all_from_editor(&mut self) {
        if let Some(editor) = self.editor.as_ref() {
            let research = editor.data.research_population.clone();
            let crafting = editor.data.item_crafting_workforce.clone();
            let research_label = self.text_for(&research);
            let crafting_label = self.text_for(&crafting);
            self.form.set_text("$IRESEARCHPOPULATION", &research);
            self.form.set_text("$BTRESEARCHPOPULATION", &research_label);
            self.form.set_text("$ICRAFTINGPOPULATION", &crafting);
            self.form.set_text("$BTCRAFTINGPOPULATION", &crafting_label);
            self.form.set_checked("$CBBONUSMODS", editor.bonus_mods);
            self.bonus_mods = editor.bonus_mods;
            self.form.set_checked("$CBAUTOSAVE", self.autosave);
            self.form.set_checked("$BTSAVEGODLIKEAUTO", false);
        }
        self.sync_trigger_panel();
        self.sync_costs_ui();
        self.apply_auto_button_state();
    }

    fn sync_trigger_panel(&mut self) {
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        let state = editor.data.trigger_state;
        let layout = editor.trigger_radio_layout();
        self.apply_trigger_layout(&layout);
        let pairs: [(&str, &str, &str, TriggerTarget); 4] = [
            (
                "$BTTRIGGERUNHIDEPOPULATION",
                "$ITRIGGERUNHIDEPOPULATION",
                "$ITRIGGERUNHIDEPOPULATIONGUID",
                state.unhide_population,
            ),
            (
                "$BTTRIGGERUNLOCKPOPULATION",
                "$ITRIGGERUNLOCKPOPULATION",
                "$ITRIGGERUNLOCKPOPULATIONGUID",
                state.unlock_population,
            ),
            (
                "$BTTRIGGERUNHIDEOBJECT",
                "$ITRIGGERUNHIDEOBJECT",
                "$ITRIGGERUNHIDEOBJECTGUID",
                state.unhide_object,
            ),
            (
                "$BTTRIGGERUNLOCKOBJECT",
                "$ITRIGGERUNLOCKOBJECT",
                "$ITRIGGERUNLOCKOBJECTGUID",
                state.unlock_object,
            ),
        ];
        for (button, amount, guid, target) in pairs {
            let guid_string = guid_text(target.guid);
            let label = trigger_target_label(&self.texts, &guid_string);
            self.form.set_text(button, &label);
            self.form.set_text(amount, &amount_text(target.amount));
            self.form.set_text(guid, &guid_string);
        }
    }

    /// `XML_GET_COSTS` 68856–68880: six ingredient slots from
    /// `editor.costs.costs` (`CostEditor` loaded through `reload_costs`).
    fn sync_costs_ui(&mut self) {
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        for (slot, cost) in editor.costs.costs.ingredients.iter().enumerate() {
            self.form
                .set_text(&format!("$COST_INGREDIENTSGUID[{slot}]"), &cost.ingredient);
            self.form
                .set_text(&format!("$COST_AMOUNTS[{slot}]"), &cost.amount);
            let tip = self.text_for(&cost.ingredient);
            self.form
                .update_tip(&format!("$COST_INGREDIENTS[{slot}]"), &tip);
            // `XML_GET_COSTS` 68869: `GUICTRLSETPNG($COST_INGREDIENTS[$T],
            // ICONFORID($LINE), $BACKFILE)`.
            let icon_raw = if cost.ingredient.trim().is_empty() {
                String::new()
            } else {
                editor.icons.icon_for_id(cost.ingredient.trim())
            };
            let _ = self.paint_blended_icon(
                &format!("$COST_INGREDIENTS[{slot}]"),
                Some(&icon_raw),
                "back_common.bmp",
                COST_ICON_SIZE,
                COST_ICON_SIZE,
            );
        }
    }

    // -----------------------------------------------------------------
    // Event dispatch
    // -----------------------------------------------------------------

    fn dispatch(&mut self, event: UiEvent) {
        // Route events aimed at the F17 `SHOWINFOMSG` overlay (OK button, Esc
        // / right-click on a modal box, close/destroy) through the overlay
        // slot first so closed overlays are dropped immediately.
        self.info.handle_event(event);
        if self.prompt.is_some() {
            self.dispatch_prompt(event);
            return;
        }
        if self.choice.is_some() {
            self.dispatch_choice(event);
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
                if let Some(PromptAction::ExportMod) = action {
                    self.export_research_interactive(&value);
                }
            }
        }
    }

    fn dispatch_choice(&mut self, event: UiEvent) {
        let Some(choice) = self.choice.as_mut() else {
            return;
        };
        let finished = choice.handle_event(event);
        if !finished {
            return;
        }
        let choice = self.choice.take().expect("choice");
        self.form.enable(true);
        self.form.foreground();
        if !choice.accepted {
            return;
        }
        let value = choice.result.clone().unwrap_or_default();
        if value.is_empty() {
            return;
        }
        if let Some(action) = self.choice_action.take() {
            self.apply_choice(action, &value);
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
            UiEvent::Notify { window, id, code } if window == self.form.hwnd as isize => {
                self.handle_notify(id, code);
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

    /// `CHECKKEYBOARD` 52123–52187 (editor switch F1–F6, F7 language),
    /// F8/F9/Ctrl+O notices, F10/Ctrl+S Export MOD, Enter = "Save to
    /// selected" (70121–70123).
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
            0x79 /* F10 */ => self.open_export_prompt(),
            VK_RETURN => self.save_selected_rows(false),
            0x4F /* O */ if ctrl => {
                self.import_object_action();
            }
            0x53 /* S */ if ctrl => self.open_export_prompt(),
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
        if let Err(error) = crate::settings_ui::open_about(options) {
            message_box(
                self.form.hwnd,
                &format!("Could not open the configuration: {error}"),
                APP_TITLE,
                0x30,
            );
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

    /// Tools menu `$M_DEFICONLIB`: native `GENICONLIB` (52234-52237).
    fn open_icon_library_dialog(&mut self) {
        let library = icon_library_from_resources(&self.resources);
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
            self.show_notice(&message);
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
    /// through the shared blocking picker; the chosen GUID runs the
    /// Product-style `LOADOBJECT` path ([`Self::load_search_result_guid`]).
    fn import_object_action(&mut self) {
        let picked = if let Some(guid) = self.import_pick.take() {
            Some(guid)
        } else {
            let editor_files = self.picker_editor_files();
            match crate::quickload::pick_import_object(
                self.form.hwnd,
                self.lang,
                &self.resources,
                editor_files.as_deref(),
                None,
                &self.texts,
            ) {
                Ok(guid) => guid,
                Err(error) => {
                    message_box(
                        self.form.hwnd,
                        &format!("Could not open the import picker: {error}"),
                        APP_TITLE,
                        0x30,
                    );
                    None
                }
            }
        };
        if let Some(guid) = picked {
            self.load_search_result_guid(&guid);
        }
    }

    /// `LOADOBJECT($RES)` (72105–72174): the Research editor edits the
    /// ResearchFeature working set and has no catalog GUID loader. A GUID
    /// whose template belongs to one of the five main editors is handed off
    /// through `app::request_load_guid` + editor switch (`app::run` passes it
    /// as the next editor's `--guid`); anything else is reported honestly
    /// instead of silently dropped.
    fn load_search_result_guid(&mut self, guid: &str) {
        let trimmed = guid.trim();
        if let Some(kind) = crate::app::cross_editor_kind_for_guid(
            None,
            self.resources.editor_files.as_deref(),
            trimmed,
            EditorKind::Research,
        ) {
            crate::app::request_load_guid(trimmed);
            self.request_editor(kind);
            return;
        }
        self.show_notice(&format!(
            "Asset {trimmed}: the Research editor cannot load catalog assets by GUID."
        ));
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

    fn trigger_current(&self) -> crate::trigger_output::TriggerState {
        self.editor
            .as_ref()
            .map(|editor| editor.data.trigger_state)
            .unwrap_or_default()
    }

    /// Apply a `FINDTRIGGERS` / `IMPORTTRIGGERS` state to the trigger panel
    /// (`HANDLETRIGGERRADIO`, 57322–57387).
    fn apply_output_trigger_state(&mut self, state: crate::trigger_output::TriggerState) {
        if let Some(editor) = self.editor.as_mut() {
            editor.data.trigger_state = state;
        }
        self.sync_trigger_panel();
    }

    /// `$BTFINDTRIGGER`: `FINDTRIGGERS("118940", 1)` (52201–52202,
    /// 63313–63482).
    fn find_triggers(&mut self) {
        let Some(root) = trigger_editor_files(&self.resources) else {
            message_box(
                self.form.hwnd,
                "EditorFiles directory was not found.",
                APP_TITLE,
                0x30,
            );
            return;
        };
        let Some(target) =
            crate::trigger_output::EditorTriggerSource::Research.find_target_guid(None)
        else {
            return;
        };
        let initial = self.trigger_current();
        let store = crate::trigger_output::TriggerCacheStore::new(&root)
            .with_base_guid(modtool_features::export::BASE_GUID_LOWEST);
        let (pools, mut warnings) = trigger_asset_pools(
            &self.resources,
            crate::trigger_output::AssetPoolScope::Default,
        );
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
    /// 52255–52257, 63483–63519).
    fn import_trigger(&mut self) {
        let Some(root) = trigger_editor_files(&self.resources) else {
            message_box(
                self.form.hwnd,
                "EditorFiles directory was not found.",
                APP_TITLE,
                0x30,
            );
            return;
        };
        let initial = self.trigger_current();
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

    fn handle_menu_command(&mut self, id: u32) {
        let Some(var) = self.form.menu_var_by_id(id) else {
            return;
        };
        match var {
            // `CHECKHISTORY` (58473) returns immediately for `$RESEARCHGUI`: no
            // history panel in the Research editor.
            "$M_HIST_DEL" | "$M_HIST_SHOW" => {}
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
                let value = self.form.text(var);
                self.commit_value(var, &value);
            }
            1 => {
                // No combo boxes in F52; nothing to commit.
            }
            0 => self.handle_click(var),
            _ => {}
        }
    }

    /// `LVN_ITEMCHANGED` / `NM_CLICK` / `NM_DBLCLK` on `$LGODLIKELIST`
    /// (GUIListViewEx 45014–45090, 70050–70056).
    fn handle_notify(&mut self, id: u32, code: u32) {
        let Some(var) = self.form.var_by_control_id(id) else {
            return;
        };
        if var != "$LGODLIKELIST" {
            return;
        }
        if code == NM_DBLCLK {
            self.toggle_godlike_group();
            return;
        }
        if code == LVN_ITEMCHANGED || code == NM_CLICK {
            let selected = self.form.listview_selected("$LGODLIKELIST");
            if let Some(row) = selected {
                if self.last_selected_row != Some(row) {
                    self.select_row(row);
                }
            }
        }
    }

    /// Double-click on a Godlike row toggles the checked state of its whole
    /// group: rows 0–4 (quality headers) or a 4-row Godlike group
    /// (5–8, 9–12, 13–16; GUIListViewEx 45067–45090).
    fn toggle_godlike_group(&mut self) {
        let Some(row) = self.form.listview_selected("$LGODLIKELIST") else {
            return;
        };
        let count = self.form.listview_count("$LGODLIKELIST");
        let (start, end) = if row <= 4 {
            (0usize, count.min(5))
        } else if row >= 5 {
            let start = 5 + ((row - 5) / 4) * 4;
            (start, count.min(start + 4))
        } else {
            return;
        };
        if start >= end {
            return;
        }
        let target_state = !self.form.listview_is_checked("$LGODLIKELIST", row);
        for index in start..end {
            self.form
                .listview_set_checked("$LGODLIKELIST", index, target_state);
        }
    }

    /// Commit one `EN_CHANGE` edit into the controller (`editor.form`,
    /// `editor.costs`, `editor.data.trigger_state`).
    fn commit_value(&mut self, var: &str, value: &str) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        match var {
            "$IMINWORKFORCE" => editor.form.min_workforce = value.to_owned(),
            "$IMINWORKFORCETIME" => editor.form.min_time = value.to_owned(),
            "$IMAXWORKFORCE" => editor.form.max_workforce = value.to_owned(),
            "$IMAXWORKFORCETIME" => editor.form.max_time = value.to_owned(),
            "$IMAXPOINTS" => editor.form.max_points_cost = value.to_owned(),
            "$ITRIGGERUNHIDEPOPULATION" => {
                editor.data.trigger_state.unhide_population.amount = parse_amount(value);
            }
            "$ITRIGGERUNLOCKPOPULATION" => {
                editor.data.trigger_state.unlock_population.amount = parse_amount(value);
            }
            "$ITRIGGERUNHIDEOBJECT" => {
                editor.data.trigger_state.unhide_object.amount = parse_amount(value);
            }
            "$ITRIGGERUNLOCKOBJECT" => {
                editor.data.trigger_state.unlock_object.amount = parse_amount(value);
            }
            "$ITRIGGERUNHIDEPOPULATIONGUID" => {
                editor.data.trigger_state.unhide_population.guid = parse_guid(value);
            }
            "$ITRIGGERUNLOCKPOPULATIONGUID" => {
                editor.data.trigger_state.unlock_population.guid = parse_guid(value);
            }
            "$ITRIGGERUNHIDEOBJECTGUID" => {
                editor.data.trigger_state.unhide_object.guid = parse_guid(value);
            }
            "$ITRIGGERUNLOCKOBJECTGUID" => {
                editor.data.trigger_state.unlock_object.guid = parse_guid(value);
            }
            other => {
                if let Some(slot) = bracket_index(other, "$COST_AMOUNTS[") {
                    let ingredient = editor
                        .costs
                        .costs
                        .ingredients
                        .get(slot)
                        .map(|cost| cost.ingredient.clone())
                        .unwrap_or_default();
                    if editor.costs.set_cost(slot, &ingredient, value) {
                        let tip = self.text_for(&ingredient);
                        self.form
                            .update_tip(&format!("$COST_INGREDIENTS[{slot}]"), &tip);
                    }
                } else if let Some(slot) = bracket_index(other, "$COST_INGREDIENTSGUID[") {
                    let amount = editor
                        .costs
                        .costs
                        .ingredients
                        .get(slot)
                        .map(|cost| cost.amount.clone())
                        .unwrap_or_default();
                    if editor.costs.set_cost(slot, value, &amount) {
                        let tip = self.text_for(value.trim());
                        self.form
                            .update_tip(&format!("$COST_INGREDIENTS[{slot}]"), &tip);
                    }
                }
            }
        }
    }

    /// Checkbox/radio state change (`BN_CLICKED` and the test helper).
    fn commit_checked(&mut self, var: &str) {
        let checked = self.form.is_checked(var);
        if let Some(index) = bracket_index(var, "$CBCRAFT[") {
            if let Some(editor) = self.editor.as_mut() {
                match index {
                    0 => editor.checks.min_workforce = checked,
                    1 => editor.checks.min_time = checked,
                    2 => editor.checks.max_workforce = checked,
                    3 => editor.checks.max_time = checked,
                    4 => editor.checks.max_points_cost = checked,
                    _ => {}
                }
            }
            return;
        }
        match var {
            "$CBBONUSMODS" => self.toggle_bonus_mods(checked),
            "$CBAUTOSAVE" => {
                self.autosave = checked;
                if let Some(editor) = self.editor.as_mut() {
                    editor.autosave = checked;
                }
            }
            "$CTRIGGEROBJECT" | "$CTRIGGERPOPULATION" | "$CTRIGGERTRUE" | "$CTRIGGERUNLOCK" => {
                if !checked {
                    return;
                }
                let mode = match var {
                    "$CTRIGGERPOPULATION" => TriggerMode::Population,
                    "$CTRIGGEROBJECT" => TriggerMode::Objects,
                    "$CTRIGGERUNLOCK" => TriggerMode::Unlock,
                    _ => TriggerMode::AlwaysTrue,
                };
                if let Some(editor) = self.editor.as_mut() {
                    editor.data.trigger_state.mode = mode;
                }
                self.apply_trigger_layout(&handle_trigger_radio(mode));
            }
            _ => {}
        }
    }

    fn handle_click(&mut self, var: &str) {
        if bracket_index(var, "$CBCRAFT[").is_some() {
            self.commit_checked(var);
            return;
        }
        if let Some(slot) = bracket_index(var, "$COST_INGREDIENTS[") {
            self.open_cost_ingredient_picker(slot);
            return;
        }
        match var {
            "$BTSAVEGODLIKEAUTO" => {
                self.auto_save_selected = !self.auto_save_selected;
                if let Some(editor) = self.editor.as_mut() {
                    editor.auto_save_selected = self.auto_save_selected;
                }
                self.apply_auto_button_state();
            }
            "$BTSAVEGODLIKE" => self.save_selected_rows(false),
            "$CBBONUSMODS"
            | "$CBAUTOSAVE"
            | "$CTRIGGEROBJECT"
            | "$CTRIGGERPOPULATION"
            | "$CTRIGGERTRUE"
            | "$CTRIGGERUNLOCK" => self.commit_checked(var),
            "$BTHELPRESEARCH" => self.open_help("#research"),
            "$BTHELPTRIGGER" => self.open_help("#trigger"),
            "$BTRESEARCHPOPULATION" => self.open_population_picker(ChoiceKind::ResearchPopulation),
            "$BTCRAFTINGPOPULATION" => self.open_population_picker(ChoiceKind::CraftingPopulation),
            "$BTRESTORERESEARCH" => self.confirm_restore_research(),
            "$BTLOADRESEARCH" => self.open_load_package_choice(),
            "$BTCLOSERESEARCH" => self.close_research(),
            "$BTSAVERESEARCH" => {
                // 70316/70324: `SHOWINFOMSG("", "Saving...", 0, $COL_BLUE, 1)`
                // → SAVERESEARCH → `SHOWINFOMSG("", "Success.", 800, $COL_GREEN)`.
                self.info_msg(&translate(self.lang, "Saving..."), 0, COL_BLUE, true);
                if let Err(error) = self.save_research_action() {
                    self.hide_info();
                    message_box(
                        self.form.hwnd,
                        &format!("Save Research failed: {error}"),
                        APP_TITLE,
                        0x30,
                    );
                } else {
                    self.info_msg(&translate(self.lang, "Success."), 800, COL_GREEN, false);
                }
            }
            "$BTEXPORTRESEARCH" => self.open_export_prompt(),
            "$COST_BT_SAVE" => {
                if let Err(error) = self.cost_save_action() {
                    message_box(
                        self.form.hwnd,
                        &format!("Saving the cost settings failed: {error}"),
                        APP_TITLE,
                        0x30,
                    );
                }
            }
            "$COST_BT_RESTORE" => {
                if let Err(error) = self.cost_restore_action() {
                    message_box(
                        self.form.hwnd,
                        &format!("Restoring the cost settings failed: {error}"),
                        APP_TITLE,
                        0x30,
                    );
                }
            }
            "$BTTRIGGERUNHIDEPOPULATION" => {
                self.open_trigger_picker(TriggerTargetKind::UnhidePopulation)
            }
            "$BTTRIGGERUNLOCKPOPULATION" => {
                self.open_trigger_picker(TriggerTargetKind::UnlockPopulation)
            }
            "$BTTRIGGERUNHIDEOBJECT" => self.open_trigger_picker(TriggerTargetKind::UnhideObject),
            "$BTTRIGGERUNLOCKOBJECT" => self.open_trigger_picker(TriggerTargetKind::UnlockObject),
            // `$BTTRIGGERBIND` is inert for the Research editor in the source
            // (CHECKTRIGGERRADIO skips it when `$PARENT = $RESEARCHGUI`).
            "$BTTRIGGERBIND" => {}
            "$BTIMPORTTRIGGER" => self.import_trigger(),
            "$BTFINDTRIGGER" => self.find_triggers(),
            // Standalone window: F52 has no sidebar buttons, but the handler
            // stays complete for completeness / future shells.
            "$DEFPRODUCT" => self.request_editor(EditorKind::Product),
            "$DEFFARM" => self.request_editor(EditorKind::Farm),
            "$DEFFACTORY" => self.request_editor(EditorKind::Factory),
            "$DEFITEM" => self.request_editor(EditorKind::Item),
            "$DEFVEHICLE" => self.request_editor(EditorKind::Vehicle),
            "$DEFPUBLIC" => self.request_editor(EditorKind::Public),
            "$DEFRESEARCH" => {}
            "$DEFDOCKLANDS" => self.request_editor(EditorKind::Docklands),
            "$DEFTOOLS" => {
                if let Some(command) = self.form.show_menu_at("$DEFTOOLS", false) {
                    self.handle_menu_command(command);
                }
            }
            "$DEFXMLSEARCH" => self.open_xml_search_dialog(),
            "$DEFIMPORT" => self.import_object_action(),
            "$BTSWITCHLANG" => self.switch_language(),
            "$BTMINIMIZE" => self.form.minimize(),
            "$DEFCANCEL" => self.close_research(),
            "$BTTRANS" => self.open_translator_dialog(),
            "$BTFINDER" => self.open_global_finder(),
            // `CHECKHISTORY` returns immediately for `$RESEARCHGUI` (no history
            // panel in the Research editor).
            "$BTFINDERCUR" => {}
            "$BTDONATE" => self.open_about_dialog(),
            _ => {}
        }
    }

    /// Whether interactive modal message boxes are suppressed (test options
    /// `--auto-close-ms`, `--exit-after-bind` or `--auto-save`).
    fn dialog_suppressed(&self) -> bool {
        self.opts.exit_after_bind
            || self.opts.auto_close_ms.is_some()
            || self.opts.auto_save.is_some()
    }

    /// Informational notice: recorded for `test_last_notice` and shown as a
    /// native message box unless the app runs in test/auto mode
    /// (`--exit-after-bind` / `--auto-close-ms` / `--auto-save`).
    fn show_notice(&mut self, message: &str) {
        self.last_notice = Some(message.to_owned());
        if self.dialog_suppressed() {
            return;
        }
        message_box(self.form.hwnd, message, APP_TITLE, 0x40);
    }

    fn request_editor(&mut self, editor: EditorKind) {
        self.next_editor = Some(editor);
        self.quit = true;
    }

    /// `INFOBOX($TAG, $_X, $_Y)` (68268–68274): in-process native `HtmlPanel`
    /// (F49 `html_ui`), opened lazily and reused for later anchors. The panel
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
        if let Some(panel) = self.html.as_mut() {
            panel.info_box(anchor);
        }
    }

    /// Catalog entries for `GLOBALFINDER`: the Research list rows (Godlike
    /// names + GUIDs) merged with the `EditorFiles` `xml.list` catalog.
    fn finder_catalog(&self) -> FinderCatalog {
        let mut entries: Vec<FinderEntry> = self
            .rows
            .iter()
            .filter(|row| row.is_item())
            .map(|row| FinderEntry {
                guid: row.guid.clone(),
                text: row.name.clone(),
                template: None,
            })
            .collect();
        let resources = FinderCatalog::from_resources(&self.resources, self.lang, true);
        entries.extend(resources.entries().iter().cloned());
        FinderCatalog::from_entries(entries, true)
    }

    /// `$BTFINDER` (GLOBALFINDER, 71287–71504): native `F55` finder
    /// (`finder_ui::global_finder`). A chosen GUID selects the matching
    /// Research row or reports an honest notice.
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
            self.load_finder_result_guid(&guid);
        }
    }

    /// Result of `GLOBALFINDER`: select a matching Research/Godlike row, else
    /// report the searched asset honestly.
    fn load_finder_result_guid(&mut self, guid: &str) {
        let trimmed = guid.trim();
        if let Some(index) = self
            .rows
            .iter()
            .position(|row| row.is_item() && row.guid == trimmed)
        {
            self.select_row(index);
            return;
        }
        // Cross-editor LOADOBJECT handoff for GUIDs owned by a main editor.
        if let Some(kind) = crate::app::cross_editor_kind_for_guid(
            None,
            self.resources.editor_files.as_deref(),
            trimmed,
            EditorKind::Research,
        ) {
            crate::app::request_load_guid(trimmed);
            self.request_editor(kind);
            return;
        }
        self.show_notice(&format!(
            "Asset {trimmed}: the Research editor cannot load catalog assets by GUID."
        ));
    }

    // -----------------------------------------------------------------
    // Actions
    // -----------------------------------------------------------------

    /// `$BTSAVEGODLIKE` / `$ISSAVEGODLIKEAUTO` (70138–70154): apply the form
    /// to every ticked list row (`save_selected`), normalising time inputs
    /// unless the Auto button is active.
    fn save_selected_rows(&mut self, auto_mode: bool) {
        let count = self.form.listview_count("$LGODLIKELIST");
        let mut targets = Vec::new();
        for row in 0..count {
            if self.form.listview_is_checked("$LGODLIKELIST", row) {
                if let Some(entry) = self.rows.get(row) {
                    targets.push(entry.target());
                }
            }
        }
        if targets.is_empty() {
            return;
        }
        // 70252: `If $BTSAVEGODLIKEAUTO_VAL = 0 Then SHOWINFOMSG("",
        // GUI_TRANSLATE("Saving..."), 250, $COL_GREEN, 1)`.
        let toast = !auto_mode && !self.auto_save_selected;
        if toast {
            self.info_msg(&translate(self.lang, "Saving..."), 250, COL_GREEN, true);
        }
        let Some(editor) = self.editor.as_mut() else {
            if toast {
                self.hide_info();
            }
            return;
        };
        match editor.save_selected(&targets, auto_mode) {
            Ok(saved) => {
                if !auto_mode {
                    let min = editor.form.min_time.clone();
                    let max = editor.form.max_time.clone();
                    self.form.set_text("$IMINWORKFORCETIME", &min);
                    self.form.set_text("$IMAXWORKFORCETIME", &max);
                }
                let count = saved.len();
                self.export_status = Some(format!(
                    "save_selected_ok: true\nsave_selected_auto: {auto_mode}\nsave_selected_rows: {count}\nsave_selected_targets: {:?}\n",
                    targets
                        .iter()
                        .map(|target| target.key())
                        .collect::<Vec<_>>()
                ));
                // 70261: `HIDEINFOMSG()`.
                if toast {
                    self.hide_info();
                }
            }
            Err(error) => {
                if toast {
                    self.hide_info();
                }
                message_box(
                    self.form.hwnd,
                    &format!("Saving the selected research objects failed: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// `SAVERESEARCH` (70246–70331) through `ResearchEditor::save_research`
    /// (data files + trigger XML + trigger cache).
    fn save_research_action(&mut self) -> Result<SaveReport, String> {
        let Some(editor) = self.editor.as_mut() else {
            return Err("the research working set is not loaded (--no-load)".to_owned());
        };
        editor.autosave = self.autosave;
        let report = editor.save_research().map_err(|error| error.to_string())?;
        self.last_save = Some(report.clone());
        self.export_status = Some(format!(
            "save_ok: true\nsave_feature_file: {}\nsave_center_file: {:?}\nsave_fields_written: {}\nsave_godlike_files: {}\nsave_balance_files: {}\nsave_trigger_file: {:?}\nsave_trigger_cache: {:?}\nsave_warnings: {:?}\n",
            report.feature_file.display(),
            report.center_file.as_ref().map(|p| p.display().to_string()),
            report.fields_written,
            report.updated_godlike_files.len(),
            report.updated_balance_files.len(),
            report
                .trigger_file
                .as_ref()
                .map(|p| p.display().to_string()),
            report
                .trigger_cache_file
                .as_ref()
                .map(|p| p.display().to_string()),
            report.warnings
        ));
        Ok(report)
    }

    /// `$BTRESTORERESEARCH` (70190–70200): force-restore the working set,
    /// reset the trigger defaults, reload and re-select row 0 (Common).
    fn restore_research_action(&mut self) -> Result<(), String> {
        let Some(editor) = self.editor.as_mut() else {
            return Err("the research working set is not loaded (--no-load)".to_owned());
        };
        editor.bonus_mods = self.bonus_mods;
        let (restore, update) = editor.restore().map_err(|error| error.to_string())?;
        let layout = editor.layout.clone();
        let names = self.build_names(&layout);
        if let Some(editor) = self.editor.as_mut() {
            editor.names = names;
            editor.bonus_mods = self.bonus_mods;
            editor.autosave = self.autosave;
        }
        self.refresh_godlikes_ui();
        self.select_row(0);
        self.sync_all_from_editor();
        self.export_status = Some(format!(
            "restore_ok: true\nrestore_copied_files: {}\nrestore_skipped_existing: {}\nrestore_updated_godlikes: {}\nrestore_missing_godlikes: {:?}\nrestore_warnings: {:?}\n",
            restore.copied_files.len(),
            restore.skipped_existing.len(),
            update.loaded_godlikes.len(),
            update.missing_godlikes,
            restore
                .warnings
                .into_iter()
                .chain(update.warnings)
                .collect::<Vec<_>>()
        ));
        Ok(())
    }

    fn confirm_restore_research(&mut self) {
        if !self.dialog_suppressed() {
            let answer = message_box(
                self.form.hwnd,
                &translate(self.lang, "Really restore all settings?"),
                APP_TITLE,
                MB_YES_NO_QUESTION,
            );
            if answer != IDYES {
                return;
            }
        }
        // 70299/70303: `SHOWINFOMSG("", "Restoring...", 0, $COL_BLUE, 1)` →
        // RESTORERESEARCH/UPDATERESEARCH → `SHOWINFOMSG("", "Success.", 800,
        // $COL_GREEN, 0)`.
        self.info_msg(&translate(self.lang, "Restoring..."), 0, COL_BLUE, true);
        if let Err(error) = self.restore_research_action() {
            self.hide_info();
            message_box(
                self.form.hwnd,
                &format!("Restore Research failed: {error}"),
                APP_TITLE,
                0x30,
            );
        } else {
            self.info_msg(&translate(self.lang, "Success."), 800, COL_GREEN, false);
        }
    }

    /// `$CBBONUSMODS` (70158–70167): toggle the bonus working files, reload
    /// and refresh the Godlike list.
    fn toggle_bonus_mods(&mut self, enabled: bool) {
        let previous_target = self
            .editor
            .as_ref()
            .and_then(|editor| editor.selected.clone());
        let result = match self.editor.as_mut() {
            Some(editor) => {
                editor.bonus_mods = enabled;
                editor.toggle_bonus_mods(enabled).map_err(|e| e.to_string())
            }
            None => Err("the research working set is not loaded (--no-load)".to_owned()),
        };
        match result {
            Ok(report) => {
                self.bonus_mods = enabled;
                let layout = self.layout.clone();
                let names = self.build_names(&layout);
                if let Some(editor) = self.editor.as_mut() {
                    editor.names = names;
                    editor.bonus_mods = enabled;
                    editor.autosave = self.autosave;
                }
                self.refresh_godlikes_ui();
                let row = previous_target
                    .as_ref()
                    .and_then(|target| self.row_index_for(target))
                    .unwrap_or(0);
                self.select_row(row);
                self.sync_all_from_editor();
                self.export_status = Some(format!(
                    "bonus_toggle_ok: true\nbonus_enabled: {}\nbonus_copied_files: {}\nbonus_removed_files: {}\nbonus_list_rows: {}\nbonus_warnings: {:?}\n",
                    report.enabled,
                    report.copied_files.len(),
                    report.removed_files.len(),
                    report.list_rows,
                    report.warnings
                ));
            }
            Err(error) => {
                self.form.set_checked("$CBBONUSMODS", !enabled);
                message_box(
                    self.form.hwnd,
                    &format!("Switching Bonus Mods failed: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    fn row_index_for(&self, target: &GodlikeTarget) -> Option<usize> {
        let key = target.list_guid();
        self.rows.iter().position(|row| row.guid == key)
    }

    /// `LOADRESEARCH` data part: import a `res_` package into the working
    /// directory and reload.
    fn apply_load_package(&mut self, package: &str) -> Result<(), String> {
        let previous_target = self
            .editor
            .as_ref()
            .and_then(|editor| editor.selected.clone());
        let Some(editor) = self.editor.as_mut() else {
            return Err("the research working set is not loaded (--no-load)".to_owned());
        };
        editor.bonus_mods = self.bonus_mods;
        let (import, update) = editor
            .load_mod(package)
            .map_err(|error| error.to_string())?;
        let layout = editor.layout.clone();
        let names = self.build_names(&layout);
        if let Some(editor) = self.editor.as_mut() {
            editor.names = names;
            editor.autosave = self.autosave;
        }
        self.refresh_godlikes_ui();
        let row = previous_target
            .as_ref()
            .and_then(|target| self.row_index_for(target))
            .unwrap_or(0);
        self.select_row(row);
        self.sync_all_from_editor();
        self.export_status = Some(format!(
            "load_mod_ok: true\nload_mod_package: {}\nload_mod_extracted: {:?}\nload_mod_loaded_godlikes: {}\nload_mod_missing_godlikes: {:?}\nload_mod_warnings: {:?}\n",
            import.package,
            import.extracted_files,
            update.loaded_godlikes.len(),
            update.missing_godlikes,
            import
                .warnings
                .into_iter()
                .chain(update.warnings)
                .collect::<Vec<_>>()
        ));
        Ok(())
    }

    /// `$BTLOADRESEARCH` → `SEPMODLOAD("res", GT("Research"), parent)`: list
    /// `new_mods/<sorter>res_*` packages and pick one with `QUICKCHOICE`.
    fn open_load_package_choice(&mut self) {
        let packages = match list_research_packages(&self.layout) {
            Ok(packages) => packages,
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not list the research mods:\n{error}"),
                    APP_TITLE,
                    0x30,
                );
                return;
            }
        };
        if packages.is_empty() {
            // SEPMODLOAD 58785: `SHOWINFOMSG("", GUI_TRANSLATE("No mods
            // found."), 800, $COL_BLUE)`.
            let message = translate(self.lang, "No mods found.");
            self.last_notice = Some(message.clone());
            self.info_msg(&message, 800, COL_BLUE, false);
            return;
        }
        self.open_choice(
            ChoiceAction::LoadPackage,
            translate(self.lang, "Import"),
            &translate(self.lang, "Research"),
            packages,
            360,
            300,
        );
    }

    /// `EditorFiles` root for the import picker list caches: the writable
    /// sandbox `<work_root>/EditorFiles` seeded by `prepare_workspace`,
    /// falling back to the configured resources root when the sandbox has no
    /// caches yet.
    fn picker_editor_files(&self) -> Option<PathBuf> {
        let sandbox = self.work_root.join("EditorFiles");
        if has_picker_lists(&sandbox) {
            return Some(sandbox);
        }
        self.resources.editor_files.clone()
    }

    /// Resources for a picker filter: prefer the writable sandbox copy of the
    /// list caches when it actually has entries for `filter`, otherwise fall
    /// back to the configured `EditorFiles` root.
    fn picker_resources_for_filter(&self, filter: &str) -> Resources {
        let mut sandbox = self.resources.clone();
        sandbox.editor_files = Some(self.work_root.join("EditorFiles"));
        if !picker_support::list_filter_entries(&sandbox, filter).is_empty() {
            return sandbox;
        }
        self.resources.clone()
    }

    /// Filter-backed picker (`picker_support::pick_from_filter`). The test
    /// seam returns the canned GUID without opening the modal F07 dialog.
    fn pick_with_filter(
        &mut self,
        title0: &str,
        title1: &str,
        filter: &str,
        width: i32,
        height: i32,
    ) -> Option<String> {
        if let Some(guid) = self.picker_pick.take() {
            return Some(guid);
        }
        let resources = self.picker_resources_for_filter(filter);
        picker_support::pick_from_filter(
            self.form.hwnd,
            self.lang,
            &resources,
            &self.texts,
            title0,
            title1,
            filter,
            width,
            height,
        )
    }

    /// `$BTRESEARCHPOPULATION` / `$BTCRAFTINGPOPULATION` pickers
    /// (70170–70189): `QUICKLOAD("", "_lPopulation" /
    /// "_pProductsWorkforce", 2, 0, $RESEARCHGUI)`.
    fn open_population_picker(&mut self, kind: ChoiceKind) {
        let filter = match kind {
            ChoiceKind::ResearchPopulation => "_lPopulation",
            ChoiceKind::CraftingPopulation => "_pProductsWorkforce",
        };
        let title = translate(self.lang, "Choose");
        let chosen = self.pick_with_filter("", &title, filter, 400, 300);
        // AutoIt 70179/70189: ControlFocus("", "", $BTSAVEGODLIKE) after the
        // picker (also when it was cancelled).
        self.form.set_focus_var("$BTSAVEGODLIKE");
        let Some(guid) = chosen else {
            return;
        };
        if let Err(error) = self.apply_population(kind, &guid) {
            message_box(self.form.hwnd, &error, APP_TITLE, 0x30);
        }
    }

    /// `$COST_INGREDIENTS[i]` (CHECKCOSTS 68830–68838): `QUICKLOAD("",
    /// "#_pProducts", 2, 0, $PARENT)`.
    fn open_cost_ingredient_picker(&mut self, slot: usize) {
        let title = translate(self.lang, "Choose");
        let Some(guid) = self.pick_with_filter("", &title, "#_pProducts", 400, 300) else {
            return;
        };
        self.apply_cost_ingredient(slot, &guid);
    }

    /// Trigger target button (`CHECKTRIGGERRADIO` 52262–52321): population
    /// targets list `_lPopulation`, object targets merge the building/ship
    /// list caches through `trigger_ui::pick_trigger_target`.
    fn open_trigger_picker(&mut self, kind: TriggerTargetKind) {
        let initial = match kind {
            TriggerTargetKind::UnhidePopulation => self.form.text("$ITRIGGERUNHIDEPOPULATIONGUID"),
            TriggerTargetKind::UnlockPopulation => self.form.text("$ITRIGGERUNLOCKPOPULATIONGUID"),
            TriggerTargetKind::UnhideObject => self.form.text("$ITRIGGERUNHIDEOBJECTGUID"),
            TriggerTargetKind::UnlockObject => self.form.text("$ITRIGGERUNLOCKOBJECTGUID"),
        };
        let guid = if let Some(guid) = self.picker_pick.take() {
            Some(guid)
        } else {
            let resources = self.picker_resources_for_filter(trigger_target_filter(kind));
            pick_trigger_target(
                self.form.hwnd,
                self.lang,
                &resources,
                &self.texts,
                kind,
                initial.trim(),
            )
        };
        if let Some(guid) = guid {
            self.apply_trigger_pick(kind, &guid);
        }
    }

    /// `$BTLOADRESEARCH` package chooser (`QUICKCHOICE` over `res_*` packages).
    fn open_choice(
        &mut self,
        action: ChoiceAction,
        title0: String,
        title1: &str,
        choices: Vec<String>,
        width: i32,
        height: i32,
    ) {
        let params = QuickChoiceParams {
            parent: self.form.hwnd,
            lang: self.lang,
            title0: &title0,
            title1,
            choices: &choices,
            numsel: 1,
            checkboxes: 0,
            width,
            height,
            sort: false,
            single: 0,
            show_regions: false,
            region_of: None,
            texts: &self.texts,
        };
        match QuickChoice::open(params, &self.resources) {
            Ok(choice) => {
                self.form.enable(false);
                self.choice = Some(choice);
                self.choice_action = Some(action);
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not open the selection dialog: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    fn apply_choice(&mut self, action: ChoiceAction, value: &str) {
        match action {
            ChoiceAction::LoadPackage => {
                // SEPMODLOAD 58800 (`$VERBOSE = 1`): `SHOWINFOMSG("",
                // "loading...", 0, $COL_BLUE, 1)`; LOADRESEARCH 69644–69645:
                // `HIDEINFOMSG()` + `SHOWINFOMSG("", "Success.", 800,
                // $COL_GREEN)`.
                self.info_msg(&translate(self.lang, "loading..."), 0, COL_BLUE, true);
                match self.apply_load_package(value) {
                    Ok(()) => {
                        self.info_msg(&translate(self.lang, "Success."), 800, COL_GREEN, false);
                    }
                    Err(error) => {
                        self.hide_info();
                        message_box(self.form.hwnd, &error, APP_TITLE, 0x30);
                    }
                }
            }
        }
    }

    fn apply_population(&mut self, kind: ChoiceKind, guid: &str) -> Result<(), String> {
        let applied = {
            let Some(editor) = self.editor.as_mut() else {
                return Err("the research working set is not loaded (--no-load)".to_owned());
            };
            match kind {
                ChoiceKind::ResearchPopulation => editor
                    .set_research_population(guid)
                    .map_err(|error| error.to_string())?,
                ChoiceKind::CraftingPopulation => editor
                    .set_crafting_population(guid)
                    .map_err(|error| error.to_string())?,
            }
        };
        if applied {
            let label = self.text_for(guid);
            match kind {
                ChoiceKind::ResearchPopulation => {
                    self.form.set_text("$IRESEARCHPOPULATION", guid);
                    self.form.set_text("$BTRESEARCHPOPULATION", &label);
                }
                ChoiceKind::CraftingPopulation => {
                    self.form.set_text("$ICRAFTINGPOPULATION", guid);
                    self.form.set_text("$BTCRAFTINGPOPULATION", &label);
                }
            }
        }
        Ok(())
    }

    fn apply_cost_ingredient(&mut self, slot: usize, guid: &str) {
        let changed = {
            let Some(editor) = self.editor.as_mut() else {
                return;
            };
            editor.costs.set_ingredient(slot, guid)
        };
        if changed {
            self.form
                .set_text(&format!("$COST_INGREDIENTSGUID[{slot}]"), guid.trim());
            let tip = self.text_for(guid.trim());
            self.form
                .update_tip(&format!("$COST_INGREDIENTS[{slot}]"), &tip);
            // `SETCOST` 68889: `GUICTRLSETPNG($COST_INGREDIENTS[$POS],
            // ICONFORID($INGREDIENT), $BACKFILE)`.
            self.paint_cost_icon(slot, guid);
        }
    }

    /// CHECKTRIGGERRADIO target button result (52188–52290): set the label,
    /// hidden GUID and amount `"1"`; picking an object target mirrors to the
    /// other object target when that one has no GUID yet.
    fn apply_trigger_pick(&mut self, pick: TriggerTargetKind, guid: &str) {
        let Some(parsed) = parse_guid(guid) else {
            return;
        };
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let state = &mut editor.data.trigger_state;
        match pick {
            TriggerTargetKind::UnhidePopulation => {
                state.unhide_population = TriggerTarget::with_amount(parsed, 1);
            }
            TriggerTargetKind::UnlockPopulation => {
                state.unlock_population = TriggerTarget::with_amount(parsed, 1);
            }
            TriggerTargetKind::UnhideObject => {
                state.unhide_object = TriggerTarget::with_amount(parsed, 1);
                if state
                    .unlock_object
                    .guid
                    .map(|g| g.value() == 0)
                    .unwrap_or(true)
                {
                    state.unlock_object = TriggerTarget::with_amount(parsed, 1);
                }
            }
            TriggerTargetKind::UnlockObject => {
                state.unlock_object = TriggerTarget::with_amount(parsed, 1);
                if state
                    .unhide_object
                    .guid
                    .map(|g| g.value() == 0)
                    .unwrap_or(true)
                {
                    state.unhide_object = TriggerTarget::with_amount(parsed, 1);
                }
            }
        }
        self.sync_trigger_panel();
    }

    /// `$COST_BT_SAVE` → `XML_SAVECOSTS($COST_XML_FILE)` (68893–68910).
    fn cost_save_action(&mut self) -> Result<(), String> {
        let Some(editor) = self.editor.as_mut() else {
            return Err("the research working set is not loaded (--no-load)".to_owned());
        };
        let report = editor.costs.save(true).map_err(|error| error.to_string())?;
        let _ = editor.reload_costs();
        self.sync_costs_ui();
        self.export_status = Some(format!(
            "cost_save_ok: true\ncost_file: {:?}\ncost_items_written: {}\ncost_skipped_slots: {:?}\ncost_warnings: {:?}\n",
            self.editor
                .as_ref()
                .and_then(|editor| editor.costs.file.as_ref())
                .map(|path| path.display().to_string()),
            report.items_written,
            report.skipped_slots,
            report.warnings
        ));
        // XML_SAVECOSTS($COST_XML_FILE) with default `$VERBOSE = 1` (68876,
        // 68908): `SHOWINFOMSG("", "Success.", 800, $COL_GREEN, 0)`.
        self.info_msg(&translate(self.lang, "Success."), 800, COL_GREEN, false);
        Ok(())
    }

    /// `$COST_BT_RESTORE` → `XML_GET_COSTS(default)` + `XML_SAVECOSTS(target)`.
    ///
    /// `CHECKCOSTS` 68825–68832 reads the template from
    /// `<editor_files>/_tAll/118940*` (seeded non-destructively from the
    /// configured `EditorFiles/_tAll` cache by [`mirror_research_t_all`]).
    /// When no `_tAll` cache exists (the shipped distribution has none until
    /// startup `MAKEASSETS` runs), the bundled `Godlike/118940 …xml` (the same
    /// Research Center asset) is used as the documented fallback.
    fn cost_restore_action(&mut self) -> Result<(), String> {
        let (report, default_file) = {
            let Some(editor) = self.editor.as_mut() else {
                return Err("the research working set is not loaded (--no-load)".to_owned());
            };
            let editor_files = editor.layout.editor_files().to_path_buf();
            let templates_dir = editor_files.join("_tAll");
            let mut default_file = resolve_research_file(&templates_dir, COST_DEFAULT_GUID)
                .map_err(|error| error.to_string())?;
            if default_file.is_none()
                && let Some(configured) = self
                    .resources
                    .editor_files
                    .as_ref()
                    .map(|dir| dir.join("_tAll"))
            {
                default_file = resolve_research_file(&configured, COST_DEFAULT_GUID)
                    .map_err(|error| error.to_string())?;
            }
            let default_file = match default_file {
                Some(path) => path,
                None => {
                    match resolve_research_file(&editor_files.join("Godlike"), COST_DEFAULT_GUID)
                        .map_err(|error| error.to_string())?
                    {
                        Some(path) => path,
                        None => {
                            return Err(format!(
                                "default cost template for {COST_DEFAULT_GUID} was not found in {}",
                                editor_files.display()
                            ));
                        }
                    }
                }
            };
            let report = editor
                .costs
                .restore_defaults(&default_file.to_string_lossy(), &templates_dir)
                .map_err(|error| error.to_string())?;
            let _ = editor.reload_costs();
            (report, default_file)
        };
        self.sync_costs_ui();
        self.export_status = Some(format!(
            "cost_restore_ok: true\ncost_restore_template: {}\ncost_items_written: {}\ncost_warnings: {:?}\n",
            default_file.display(),
            report.items_written,
            report.warnings
        ));
        // CHECKCOSTS 68831: `XML_SAVECOSTS($COST_XML_FILE)` (verbose default)
        // → `SHOWINFOMSG("", "Success.", 800, $COL_GREEN, 0)`.
        self.info_msg(&translate(self.lang, "Success."), 800, COL_GREEN, false);
        Ok(())
    }

    /// `$BTCLOSERESEARCH` (70207–70214): save when `$CBAUTOSAVE` is checked,
    /// then leave the editor.
    fn close_research(&mut self) {
        let autosave = self.form.is_checked("$CBAUTOSAVE");
        self.autosave = autosave;
        if let Some(editor) = self.editor.as_mut() {
            editor.autosave = autosave;
        }
        if autosave {
            // 70322–70324: `SHOWINFOMSG("", "Saving...", 0, $COL_BLUE, 1)` →
            // SAVERESEARCH → window closed.
            self.info_msg(&translate(self.lang, "Saving..."), 0, COL_BLUE, true);
            if let Err(error) = self.save_research_action() {
                self.hide_info();
                message_box(
                    self.form.hwnd,
                    &format!("Save Research failed: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
        // The window is closing: never leave the topmost overlay behind.
        self.hide_info();
        self.quit = true;
    }

    /// `$BTEXPORTRESEARCH` → `GETUSERVALUE("New MOD Name", "Research")`.
    ///
    /// `--auto-save <path>` bypasses the prompt and the confirmation boxes for
    /// tests: the file stem of the path is used as the MOD name.
    fn open_export_prompt(&mut self) {
        if let Some(auto_path) = self.opts.auto_save.clone() {
            let raw = auto_path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Research".to_owned());
            let _ = self.export_research_action(&raw, true);
            return;
        }
        let message = translate(self.lang, "New MOD Name");
        match build_prompt(
            &self.resources,
            self.lang,
            self.form.hwnd,
            &message,
            "Research",
        ) {
            Ok(prompt) => {
                self.form.enable(false);
                self.prompt = Some(prompt);
                self.prompt_action = Some(PromptAction::ExportMod);
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not open the export name prompt: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// Interactive `$BTEXPORTRESEARCH` continuation: overwrite confirmation
    /// (`Mod exists. Overwrite?`, 70329), then the export sequence.
    fn export_research_interactive(&mut self, raw_name: &str) {
        let Some(export_name) = research_export_name(raw_name) else {
            return;
        };
        let folder_name = format!("{}{}", self.layout.sorter_prefix(), export_name);
        let folder = self.layout.new_mods_dir().join(&folder_name);
        if folder.exists() && !self.dialog_suppressed() {
            let answer = message_box(
                self.form.hwnd,
                &translate(self.lang, "Mod exists. Overwrite?"),
                APP_TITLE,
                MB_YES_NO_QUESTION,
            );
            if answer != IDYES {
                return;
            }
        }
        self.export_research_confirmed(raw_name);
    }

    /// `$BTEXPORTRESEARCH` after the name prompt / overwrite confirmation
    /// (70330–70348): `SHOWINFOMSG("", "exporting...", 0, $COL_BLUE, 1)` →
    /// `SAVERESEARCH` + `PACKMOD` + `CREATEMODTAG` → `SHOWINFOMSG("",
    /// "Success.", 800, $COL_GREEN, 0)` → `If YESNO("", GT("Install MOD?")) =
    /// 1 Then $GINSTALLFLAG = 1` → `AUTOINSTALL($NAME)`.
    ///
    /// The `Install MOD?` question is the native `MB_YESNO` box (the source
    /// `YESNO` dialog); it is skipped when dialogs are suppressed (`--auto-*`)
    /// unless the `install_pick` test seam supplies the answer.
    fn export_research_confirmed(&mut self, raw_name: &str) {
        self.info_msg(&translate(self.lang, "exporting..."), 0, COL_BLUE, true);
        match self.export_research_action(raw_name, true) {
            Ok(()) => {
                // 70343: `SHOWINFOMSG("", "Success.", 800, $COL_GREEN, 0)`.
                self.info_msg(&translate(self.lang, "Success."), 800, COL_GREEN, false);
                let folder_name = self
                    .export_status
                    .as_deref()
                    .and_then(|status| {
                        status
                            .lines()
                            .find_map(|line| line.strip_prefix("export_research_name: "))
                    })
                    .unwrap_or_default()
                    .to_owned();
                let folder = self.layout.new_mods_dir().join(&folder_name);
                // 70344–70345: `If YESNO("", GT("Install MOD?")) = 1 Then
                // $GINSTALLFLAG = 1`; `AUTOINSTALL($NAME)`.
                let install = match self.install_pick.take() {
                    Some(choice) => choice,
                    None if self.dialog_suppressed() => false,
                    None => {
                        message_box(
                            self.form.hwnd,
                            &translate(self.lang, "Install MOD?"),
                            APP_TITLE,
                            MB_YES_NO_QUESTION,
                        ) == IDYES
                    }
                };
                let mut install_status = String::from("export_autoinstall_prompt: true\n");
                if install && !folder_name.is_empty() && folder.is_dir() {
                    match self.auto_install_exported(&folder_name, &folder) {
                        Ok(target) => install_status
                            .push_str(&format!("export_installed: {}\n", target.display())),
                        Err(error) => {
                            install_status.push_str(&format!("export_install_error: {error}\n"));
                            if !self.last_notes.contains(&error) {
                                self.last_notes.push(error);
                            }
                        }
                    }
                } else {
                    install_status.push_str("export_installed: none\n");
                }
                if let Some(status) = self.export_status.as_mut() {
                    status.push_str(&install_status);
                }
            }
            Err(error) => {
                self.hide_info();
                if self.dialog_suppressed() {
                    self.last_notice = Some(format!("Export MOD failed: {error}"));
                } else {
                    message_box(
                        self.form.hwnd,
                        &format!("Export MOD failed: {error}"),
                        APP_TITLE,
                        0x30,
                    );
                }
            }
        }
    }

    /// `$BTEXPORTRESEARCH` data part: `SAVERESEARCH` → `PACKMOD` →
    /// `CREATEMODTAG` into `<new_mods>/<sorter>res_<name>` without any prompt.
    fn export_research_action(&mut self, raw_name: &str, overwrite: bool) -> Result<(), String> {
        let result = self.export_research_action_inner(raw_name, overwrite);
        if let Err(error) = &result {
            self.export_status = Some(format!("export_ok: false\nexport_error: {error}\n"));
        }
        result
    }

    fn export_research_action_inner(
        &mut self,
        raw_name: &str,
        overwrite: bool,
    ) -> Result<(), String> {
        let Some(export_name) = research_export_name(raw_name) else {
            return Err("the cleaned MOD name is empty".to_owned());
        };
        let folder_name = format!("{}{}", self.layout.sorter_prefix(), export_name);
        let target_root = self.layout.new_mods_dir().to_path_buf();
        let folder = target_root.join(&folder_name);
        if folder.exists() && !overwrite {
            return Err(format!(
                "mod folder already exists: {} (overwrite not confirmed)",
                folder.display()
            ));
        }
        if self.editor.is_none() {
            return Err("the research working set is not loaded (--no-load)".to_owned());
        }
        let save = self.save_research_action()?;
        let work_dir = self.layout.work_dir().to_path_buf();
        let result = (|| -> Result<crate::packaging::PackagedMod, String> {
            let assets_xml = pack_work_xml(&work_dir)?;
            crate::packaging::validate_export_modops(&assets_xml)?;
            let packaged = package_mod(&ModPackageRequest {
                target_root: &target_root,
                folder_name: &folder_name,
                content_type: RESEARCH_MOD_TYPE,
                description: None,
                assets_xml: &assets_xml,
                texts: &[],
                modinfo: None,
                overwrite,
            })?;
            let data_dir = work_dir.join("data");
            copy_research_data(&data_dir, &packaged.folder.join("data"))?;
            // Re-validate the packaged file after the data copy (the copy
            // never overwrites `assets.xml`, but keep the check explicit).
            let written = fs::read_to_string(
                packaged
                    .folder
                    .join("data/config/export/main/asset/assets.xml"),
            )
            .map_err(|error| format!("cannot read the packaged assets.xml: {error}"))?;
            let _ = crate::packaging::validate_export_modops(&written)?;
            Ok(packaged)
        })();
        match result {
            Ok(packaged) => {
                let mut notes = packaged.notes.clone();
                let written = fs::read_to_string(
                    packaged
                        .folder
                        .join("data/config/export/main/asset/assets.xml"),
                )
                .unwrap_or_default();
                if let Ok(lint) = crate::packaging::validate_export_modops(&written) {
                    notes.extend(lint);
                }
                notes.push(
                    "Install MOD? / AUTOINSTALL runs in the interactive $BTEXPORTRESEARCH flow; this export helper skipped the prompt/install"
                        .to_owned(),
                );
                self.last_notes = notes.clone();
                self.export_status = Some(format!(
                    "export_ok: true\nexport_research_name: {folder_name}\nexport_research_folder: {}\nexport_files: {:?}\nexport_notes: {notes:?}\nexport_save_fields_written: {}\nexport_save_godlike_files: {}\nexport_save_balance_files: {}\nexport_trigger_file: {:?}\nexport_trigger_cache: {:?}\nexport_save_warnings: {:?}\n",
                    packaged.folder.display(),
                    packaged.files,
                    save.fields_written,
                    save.updated_godlike_files.len(),
                    save.updated_balance_files.len(),
                    save.trigger_file.as_ref().map(|p| p.display().to_string()),
                    save.trigger_cache_file
                        .as_ref()
                        .map(|p| p.display().to_string()),
                    save.warnings
                ));
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    // -----------------------------------------------------------------
    // Language switch
    // -----------------------------------------------------------------

    /// Rebuild the F52 form in the other language; the working state,
    /// pending field values and checkbox states are preserved.
    fn switch_language(&mut self) {
        // The help panel holds translated chrome/content; close it so the
        // next `INFOBOX` reopens it in the new language (source SETLANG).
        if let Some(panel) = self.html.take() {
            panel.close();
        }
        // The F17 overlay is owned by the old form: close it before the form
        // is rebuilt in the other language.
        self.hide_info();
        let new_lang = match self.lang {
            Lang::English => Lang::German,
            Lang::German => Lang::English,
        };
        let new_texts = self.resources.load_texts(new_lang).unwrap_or_default();
        let Some(spec) = extra_form(FORM_ID) else {
            return;
        };
        let new_form = match Self::create_form(spec, &self.resources, new_lang, &self.opts) {
            Ok(form) => form,
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Language switch failed: {error}"),
                    APP_TITLE,
                    0x30,
                );
                return;
            }
        };
        let old_form = std::mem::replace(&mut self.form, new_form);
        drop(old_form);
        self.lang = new_lang;
        self.texts = new_texts;
        self.form.show();
        // Pending edits and selection survive the rebuild.
        let pending_form: Option<GodlikeForm> = self.editor.as_ref().map(|e| e.form.clone());
        let pending_checks = self
            .editor
            .as_ref()
            .map(|e| e.checks)
            .unwrap_or(GodlikeChecks::ALL);
        let pending_target = self.editor.as_ref().and_then(|e| e.selected.clone());
        self.initialise_controls();
        let layout = self.layout.clone();
        let names = self.build_names(&layout);
        let trigger_names = self.build_trigger_names();
        let icon_table = research_icon_table(&self.resources);
        if let Some(editor) = self.editor.as_mut() {
            editor.names = names;
            editor.trigger_names = trigger_names;
            editor.icons = icon_table;
            editor.autosave = self.autosave;
            editor.auto_save_selected = self.auto_save_selected;
            editor.checks = pending_checks;
        }
        self.refresh_godlikes_ui();
        let row = pending_target
            .as_ref()
            .and_then(|target| self.row_index_for(target))
            .unwrap_or(0);
        self.select_row(row);
        // `select_row` reloads `editor.form` from the model; re-apply the
        // pending (unsaved) field values.
        if let (Some(form), Some(editor)) = (pending_form, self.editor.as_mut()) {
            editor.form = form;
            let values = editor.form.clone();
            self.form.set_text("$IMINWORKFORCE", &values.min_workforce);
            self.form.set_text("$IMINWORKFORCETIME", &values.min_time);
            self.form.set_text("$IMAXWORKFORCE", &values.max_workforce);
            self.form.set_text("$IMAXWORKFORCETIME", &values.max_time);
            self.form.set_text("$IMAXPOINTS", &values.max_points_cost);
        }
        self.sync_all_from_editor();
    }

    pub fn run_loop(&mut self) -> Option<EditorKind> {
        let deadline = self
            .opts
            .auto_close_ms
            .map(|ms| self.started + Duration::from_millis(ms));
        loop {
            // Auto-hide expired `SHOWINFOMSG` overlays (`$CLOSE` timer,
            // 55496–55497) so no topmost toast lingers over the editor.
            self.info.tick_at(Instant::now());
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
        if let Some(choice) = self.choice.take() {
            drop(choice);
        }
        if let Some(panel) = self.html.take() {
            panel.close();
        }
        self.hide_info();
        self.write_report();
        self.next_editor
    }

    // -----------------------------------------------------------------
    // Test / evidence instrumentation
    // -----------------------------------------------------------------

    /// Test/evidence instrumentation: the live native form.
    pub fn test_form(&self) -> &NativeForm {
        &self.form
    }

    /// Test/evidence instrumentation: the in-process help panel, if open.
    #[doc(hidden)]
    pub fn test_help_panel(&self) -> Option<&HtmlPanel> {
        self.html.as_ref()
    }

    /// Test/evidence instrumentation: dispatch one UI event through the app.
    #[doc(hidden)]
    pub fn test_dispatch(&mut self, event: UiEvent) {
        self.dispatch(event);
    }

    /// Test/evidence instrumentation: whether a `QUICKCHOICE` picker is open.
    #[doc(hidden)]
    pub fn test_choice_active(&self) -> bool {
        self.choice.is_some()
    }

    /// Test/evidence instrumentation: cancel the open `QUICKCHOICE` picker.
    #[doc(hidden)]
    pub fn test_choice_cancel(&mut self) -> bool {
        let Some(choice) = self.choice.take() else {
            return false;
        };
        drop(choice);
        self.choice_action = None;
        self.form.enable(true);
        self.form.foreground();
        true
    }

    /// Test/evidence instrumentation: canned result for the next picker call
    /// (`picker_support` / `trigger_ui`, without opening the modal dialog).
    #[doc(hidden)]
    pub fn test_set_picker_result(&mut self, guid: &str) {
        self.picker_pick = Some(guid.to_owned());
    }

    /// Test/evidence instrumentation: canned result for the next import picker
    /// call (`quickload::pick_import_object`, without opening the modal dialog).
    #[doc(hidden)]
    pub fn test_set_import_result(&mut self, guid: &str) {
        self.import_pick = Some(guid.to_owned());
    }

    /// Test/evidence instrumentation: last informational notice.
    #[doc(hidden)]
    pub fn test_last_notice(&self) -> Option<&str> {
        self.last_notice.as_deref()
    }

    /// Test/evidence instrumentation: number of entries the picker filter
    /// resolves through `picker_support` (prefers the sandbox cache copy).
    #[doc(hidden)]
    pub fn test_filter_entry_count(&self, filter: &str) -> usize {
        let resources = self.picker_resources_for_filter(filter);
        picker_support::list_filter_entries(&resources, filter).len()
    }

    /// Test/evidence instrumentation: the `GLOBALFINDER` catalog built from
    /// the Research rows and `EditorFiles` `xml.list` caches.
    #[doc(hidden)]
    pub fn test_finder_catalog(&self) -> FinderCatalog {
        self.finder_catalog()
    }

    /// Test/evidence instrumentation: apply a `GLOBALFINDER` result GUID.
    #[doc(hidden)]
    pub fn test_load_finder_result(&mut self, guid: &str) {
        self.load_finder_result_guid(guid);
    }

    /// Test/evidence instrumentation: the open research controller.
    pub fn test_editor(&self) -> Option<&ResearchEditor> {
        self.editor.as_ref()
    }

    /// Test/evidence instrumentation: current `$LGODLIKELIST` rows.
    pub fn test_rows(&self) -> &[GodlikeListRow] {
        &self.rows
    }

    /// Test/evidence instrumentation: the active working layout.
    pub fn test_layout(&self) -> &ResearchLayout {
        &self.layout
    }

    /// Test/evidence instrumentation: last export/save/restore/load status.
    pub fn test_status(&self) -> Option<&str> {
        self.export_status.as_deref()
    }

    /// Test/evidence instrumentation: last `SAVERESEARCH` report.
    pub fn test_last_save(&self) -> Option<&SaveReport> {
        self.last_save.as_ref()
    }

    /// Test/evidence instrumentation: `$BTSAVEGODLIKEAUTO_VAL`.
    pub fn test_auto_mode(&self) -> bool {
        self.auto_save_selected
    }

    /// Test/evidence instrumentation: select a Godlike list row (same as
    /// clicking it).
    pub fn test_select_row(&mut self, index: usize) {
        self.select_row(index);
    }

    /// Test/evidence instrumentation: write `value` into `var` and run the
    /// same `EN_CHANGE` commit path as a real edit.
    pub fn test_edit_text(&mut self, var: &str, value: &str) {
        self.form.set_text(var, value);
        self.commit_value(var, value);
    }

    /// Test/evidence instrumentation: run the `BN_CLICKED` handler for `var`
    /// (non-modal handlers only).
    pub fn test_click(&mut self, var: &str) {
        self.handle_click(var);
    }

    /// Test/evidence instrumentation: set a checkbox/radio and run the same
    /// state commit as a real click.
    pub fn test_set_checked(&mut self, var: &str, checked: bool) {
        self.form.set_checked(var, checked);
        self.commit_checked(var);
    }

    /// Test/evidence instrumentation: toggle the `$LGODLIKELIST` check state
    /// of a row group like a double click.
    pub fn test_toggle_group(&mut self, row: usize) {
        select_listview_row(&self.form, "$LGODLIKELIST", row);
        self.last_selected_row = Some(row);
        self.toggle_godlike_group();
    }

    /// Test/evidence instrumentation: run the keyboard handler.
    pub fn test_key(&mut self, vk: u32, ctrl: bool) {
        self.handle_key(vk, ctrl);
    }

    /// Test/evidence instrumentation: `$BTSAVEGODLIKE` (or automatic mode
    /// when `auto_mode` is true) without any overlay.
    pub fn test_save_selected(&mut self, auto_mode: bool) {
        self.save_selected_rows(auto_mode);
    }

    /// Test/evidence instrumentation: `SAVERESEARCH` without dialogs.
    pub fn test_save_research(&mut self) -> Result<SaveReport, String> {
        self.save_research_action()
    }

    /// Test/evidence instrumentation: `$BTRESTORERESEARCH` without the YESNO
    /// confirmation.
    pub fn test_restore(&mut self) -> Result<(), String> {
        self.restore_research_action()
    }

    /// Test/evidence instrumentation: `LOADRESEARCH` package import without
    /// the package chooser.
    pub fn test_load_package(&mut self, package: &str) -> Result<(), String> {
        self.apply_load_package(package)
    }

    /// Test/evidence instrumentation: `$BTEXPORTRESEARCH` without prompts or
    /// message boxes.
    pub fn test_export_research(&mut self, raw_name: &str, overwrite: bool) -> Result<(), String> {
        self.export_research_action(raw_name, overwrite)
    }

    /// Test/evidence instrumentation: interactive `$BTEXPORTRESEARCH`
    /// continuation (`exporting...` → export → `Success.` → canned
    /// `"Install MOD?"` answer → `AUTOINSTALL`); no modal boxes are shown.
    pub fn test_export_research_interactive(&mut self, raw_name: &str, install: bool) {
        self.install_pick = Some(install);
        self.export_research_interactive(raw_name);
    }

    /// Test/evidence instrumentation: every `SHOWINFOMSG` request recorded by
    /// the editor (text, `$CLOSE`, `$COLOR`, `$FORGET`).
    pub fn test_info_history(&self) -> &[InfoMsgRecord] {
        &self.info_history
    }

    /// Test/evidence instrumentation: whether an F17 overlay is currently
    /// alive and visible.
    pub fn test_info_visible(&self) -> bool {
        self.info.current().is_some_and(|msg| msg.is_visible())
    }

    /// Test/evidence instrumentation: HWND of the live F17 overlay.
    pub fn test_info_hwnd(&self) -> Option<HWND> {
        self.info.current().map(|msg| msg.hwnd())
    }

    /// Test/evidence instrumentation: displayed text / colour of the live F17
    /// overlay.
    pub fn test_info_state(&self) -> Option<(String, u32, bool)> {
        self.info
            .current()
            .map(|msg| (msg.layout.text.clone(), msg.color(), msg.is_visible()))
    }

    /// Test/evidence instrumentation: run the overlay auto-hide timer as if
    /// `seconds` had elapsed (`$CLOSE` in ms); returns `true` when the overlay
    /// was closed/destroyed.
    pub fn test_tick_info(&mut self, seconds: u64) -> bool {
        self.info
            .tick_at(Instant::now() + Duration::from_secs(seconds))
    }

    /// Test/evidence instrumentation: whether the current `$PICICON` bitmap
    /// composited an icon over the backdrop.
    pub fn test_icon_painted(&self) -> bool {
        self.icon_painted
    }

    /// Test/evidence instrumentation: last RGBA composite uploaded to
    /// `$PICICON`.
    pub fn test_pic_icon_image(&self) -> Option<&image::RgbaImage> {
        self.pic_icon_image.as_ref()
    }

    /// Test/evidence instrumentation: destination of the last successful
    /// `AUTOINSTALL` copy.
    pub fn test_last_install(&self) -> Option<&Path> {
        self.last_install.as_deref()
    }

    /// Test/evidence instrumentation: population picker result.
    pub fn test_set_population(&mut self, kind: &str, guid: &str) -> Result<(), String> {
        let kind = match kind {
            "research" => ChoiceKind::ResearchPopulation,
            "crafting" => ChoiceKind::CraftingPopulation,
            other => return Err(format!("unknown population kind {other:?}")),
        };
        self.apply_population(kind, guid)
    }

    /// Test/evidence instrumentation: cost slot product picker result.
    pub fn test_pick_cost_ingredient(&mut self, slot: usize, guid: &str) {
        self.apply_cost_ingredient(slot, guid);
    }

    /// Test/evidence instrumentation: trigger target picker result
    /// (`"unhide_population"`, `"unlock_population"`, `"unhide_object"`,
    /// `"unlock_object"`).
    pub fn test_pick_trigger_target(&mut self, which: &str, guid: &str) -> bool {
        let Some(pick) = trigger_pick_from_name(which) else {
            return false;
        };
        self.apply_trigger_pick(pick, guid);
        true
    }

    /// Test/evidence instrumentation: `$COST_BT_SAVE`.
    pub fn test_cost_save(&mut self) -> Result<(), String> {
        self.cost_save_action()
    }

    /// Test/evidence instrumentation: `$COST_BT_RESTORE`.
    pub fn test_cost_restore(&mut self) -> Result<(), String> {
        self.cost_restore_action()
    }

    /// Test/evidence instrumentation: rebuild the form in the other language.
    pub fn test_switch_language(&mut self) {
        self.switch_language();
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
        let spec = extra_form(FORM_ID);
        let mut out = String::new();
        out.push_str("ModTool native Win32 GUI inspection report\n");
        out.push_str("runtime: Rust + windows-sys (Win32 FFI), no AutoIt/.NET/egui\n");
        out.push_str("editor: Research (Research)\n");
        out.push_str(&format!("window_title: {APP_TITLE}\n"));
        out.push_str(&format!("language: {:?}\n", self.lang));
        out.push_str("assets_loaded: false (the Research editor works on EditorFiles research XML files, not the retail catalog)\n");
        out.push_str(&format!("texts_entries: {}\n", self.texts.len()));
        out.push_str(&format!("form_id: {FORM_ID}\n"));
        if let Some(spec) = spec {
            out.push_str(&format!("form_function: {}\n", spec.function));
            out.push_str(&format!("form_inventory_total: {}\n", spec.inventory_total));
            out.push_str(&format!("form_controls: {}\n", spec.controls.len()));
            out.push_str(&format!("form_menus: {}\n", spec.menus.len()));
            out.push_str(&format!("form_skipped: {}\n", spec.skipped.len()));
            for skipped in spec.skipped {
                out.push_str(&format!(
                    "form_skipped_instance: {} kind={} reason={}\n",
                    skipped.instance, skipped.kind, skipped.reason
                ));
            }
            out.push_str(&format!(
                "form_secondary_windows: {}\n",
                spec.secondary_windows.len()
            ));
            for window in spec.secondary_windows {
                out.push_str(&format!(
                    "form_secondary_window: function={} line={} size={}x{}\n",
                    window.function, window.source_line, window.width, window.height
                ));
            }
        }
        out.push_str(&format!("work_root: {}\n", self.work_root.display()));
        out.push_str(&format!("work_dir: {}\n", self.layout.work_dir().display()));
        out.push_str(&format!(
            "editor_files_work_copy: {}\n",
            self.layout.editor_files().display()
        ));
        out.push_str(&format!(
            "new_mods_dir: {}\n",
            self.layout.new_mods_dir().display()
        ));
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
            let mut by_class: std::collections::BTreeMap<String, usize> =
                std::collections::BTreeMap::new();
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
        out.push_str("\n# bound editor state\n");
        out.push_str(&format!("open: {}\n", self.editor.is_some()));
        out.push_str(&format!("bonus_mods: {}\n", self.bonus_mods));
        out.push_str(&format!("autosave: {}\n", self.autosave));
        out.push_str(&format!(
            "auto_save_selected: {}\n",
            self.auto_save_selected
        ));
        if let Some(editor) = &self.editor {
            out.push_str(&format!(
                "selected: {}\n",
                editor
                    .selected
                    .as_ref()
                    .map(|target| target.key())
                    .unwrap_or_else(|| "none".to_owned())
            ));
            out.push_str(&format!(
                "selected_row: {}\n",
                self.last_selected_row
                    .map(|row| row.to_string())
                    .unwrap_or_else(|| "none".to_owned())
            ));
            out.push_str(&format!("list_rows: {}\n", self.rows.len()));
            for (index, row) in self.rows.iter().enumerate() {
                out.push_str(&format!(
                    "list_row.{index}: name={:?} guid={:?} kind={} group={} background={}\n",
                    row.name,
                    row.guid,
                    if row.is_item() { "item" } else { "header" },
                    row.group,
                    row.background
                ));
            }
            out.push_str(&format!(
                "form_fields: min_workforce={:?} min_time={:?} max_workforce={:?} max_time={:?} max_points_cost={:?}\n",
                editor.form.min_workforce,
                editor.form.min_time,
                editor.form.max_workforce,
                editor.form.max_time,
                editor.form.max_points_cost
            ));
            out.push_str(&format!(
                "checks: min_workforce={} min_time={} max_workforce={} max_time={} max_points_cost={}\n",
                editor.checks.min_workforce,
                editor.checks.min_time,
                editor.checks.max_workforce,
                editor.checks.max_time,
                editor.checks.max_points_cost
            ));
            out.push_str(&format!(
                "research_population: {:?}\n",
                editor.data.research_population
            ));
            out.push_str(&format!(
                "item_crafting_workforce: {:?}\n",
                editor.data.item_crafting_workforce
            ));
            for cost in &editor.data.qualities {
                out.push_str(&format!(
                    "quality: min_workforce={:?} min_time={:?} min_ms={} max_workforce={:?} max_time={:?} max_ms={} balancing={:?} max_points={:?} cleared={}\n",
                    cost.min_workforce,
                    cost.min_time.text(),
                    cost.min_time.millis(),
                    cost.max_workforce,
                    cost.max_time.text(),
                    cost.max_time.millis(),
                    cost.balancing_guid,
                    cost.max_points_cost,
                    cost.max_points_cost_cleared
                ));
            }
            for row in &editor.data.godlikes {
                let cost = &row.cost;
                out.push_str(&format!(
                    "godlike.{}: min_workforce={:?} min_time={:?} min_ms={} max_workforce={:?} max_time={:?} max_ms={} balancing={:?} max_points={:?} cleared={}\n",
                    row.guid,
                    cost.min_workforce,
                    cost.min_time.text(),
                    cost.min_time.millis(),
                    cost.max_workforce,
                    cost.max_time.text(),
                    cost.max_time.millis(),
                    cost.balancing_guid,
                    cost.max_points_cost,
                    cost.max_points_cost_cleared
                ));
            }
            let trigger = editor.data.trigger_state;
            out.push_str(&format!("trigger_mode: {:?}\n", trigger.mode));
            let targets = [
                ("unhide_population", trigger.unhide_population),
                ("unlock_population", trigger.unlock_population),
                ("unhide_object", trigger.unhide_object),
                ("unlock_object", trigger.unlock_object),
            ];
            for (name, target) in targets {
                out.push_str(&format!(
                    "trigger.{name}: guid={:?} amount={:?}\n",
                    guid_text(target.guid),
                    amount_text(target.amount)
                ));
            }
            for (slot, cost) in editor.costs.costs.ingredients.iter().enumerate() {
                out.push_str(&format!(
                    "cost.{slot}: ingredient={:?} amount={:?}\n",
                    cost.ingredient, cost.amount
                ));
            }
            out.push_str(&format!(
                "costs_file: {:?}\n",
                editor.costs.file.as_ref().map(|p| p.display().to_string())
            ));
            if let Some(update) = &editor.last_update {
                out.push_str(&format!(
                    "feature_file: {}\n",
                    update.feature_file.display()
                ));
                out.push_str(&format!(
                    "center_file: {:?}\n",
                    update.center_file.as_ref().map(|p| p.display().to_string())
                ));
                out.push_str(&format!(
                    "trigger_file_read: {:?}\n",
                    update
                        .trigger_file
                        .as_ref()
                        .map(|p| p.display().to_string())
                ));
                out.push_str(&format!(
                    "loaded_godlikes: {}\n",
                    update.loaded_godlikes.len()
                ));
                out.push_str(&format!(
                    "missing_godlikes: {:?}\n",
                    update.missing_godlikes
                ));
                out.push_str(&format!("update_warnings: {:?}\n", update.warnings));
            }
        }
        {
            // Selected GUI state, so tests can prove model -> form sync.
            let form = &self.form;
            out.push_str("\n# bound form controls (selected)\n");
            for var in [
                "$SELGODLIKE",
                "$IMINWORKFORCE",
                "$IMINWORKFORCETIME",
                "$IMAXWORKFORCE",
                "$IMAXWORKFORCETIME",
                "$IMAXPOINTS",
                "$IGUID_TR",
                "$IRESEARCHPOPULATION",
                "$BTRESEARCHPOPULATION",
                "$ICRAFTINGPOPULATION",
                "$BTCRAFTINGPOPULATION",
                "$BTTRIGGERUNHIDEPOPULATION",
                "$BTTRIGGERUNLOCKPOPULATION",
                "$ITRIGGERUNHIDEPOPULATION",
                "$ITRIGGERUNHIDEPOPULATIONGUID",
                "$ITRIGGERUNLOCKPOPULATION",
                "$ITRIGGERUNLOCKPOPULATIONGUID",
                "$BTTRIGGERUNHIDEOBJECT",
                "$ITRIGGERUNHIDEOBJECT",
                "$ITRIGGERUNHIDEOBJECTGUID",
                "$ITRIGGERUNLOCKOBJECT",
                "$ITRIGGERUNLOCKOBJECTGUID",
            ] {
                out.push_str(&format!("form.{var}: {}\n", form.text(var)));
            }
            for var in [
                "$CBBONUSMODS",
                "$CBAUTOSAVE",
                "$CBCRAFT[0]",
                "$CBCRAFT[1]",
                "$CBCRAFT[2]",
                "$CBCRAFT[3]",
                "$CBCRAFT[4]",
                "$CTRIGGERTRUE",
                "$CTRIGGERPOPULATION",
                "$CTRIGGEROBJECT",
                "$CTRIGGERUNLOCK",
            ] {
                out.push_str(&format!("form.{var}: {}\n", form.is_checked(var)));
            }
            out.push_str(&format!(
                "form.$BTSAVEGODLIKE.enabled: {}\n",
                form.is_enabled_var("$BTSAVEGODLIKE")
            ));
            out.push_str(&format!(
                "form.$ITRIGGERUNHIDEPOPULATION.visible: {}\n",
                form.is_visible_var("$ITRIGGERUNHIDEPOPULATION")
            ));
            for var in ["$BTTRIGGERUNHIDEPOPULATION", "$BTTRIGGERUNHIDEOBJECT"] {
                out.push_str(&format!(
                    "form.{var}.visible: {}\n",
                    form.is_visible_var(var)
                ));
            }
            let count = form.listview_count("$LGODLIKELIST");
            out.push_str(&format!("form.$LGODLIKELIST.rows: {count}\n"));
            for row in 0..count {
                let cells = form.listview_cells("$LGODLIKELIST", row, 2);
                out.push_str(&format!(
                    "form.$LGODLIKELIST.row.{row}: cells={cells:?} checked={} selected={}\n",
                    form.listview_is_checked("$LGODLIKELIST", row),
                    form.listview_selected("$LGODLIKELIST") == Some(row)
                ));
                out.push_str(&format!(
                    "form.$LGODLIKELIST.color.{row}: {:?}\n",
                    form.listview_row_color("$LGODLIKELIST", row)
                ));
            }
            for slot in 0..6 {
                out.push_str(&format!(
                    "form.$COST_INGREDIENTSGUID[{slot}]: {}\n",
                    form.text(&format!("$COST_INGREDIENTSGUID[{slot}]"))
                ));
                out.push_str(&format!(
                    "form.$COST_AMOUNTS[{slot}]: {}\n",
                    form.text(&format!("$COST_AMOUNTS[{slot}]"))
                ));
            }
        }
        out.push_str(&format!(
            "pic_icon_painted: {}\npic_icon_composited: {}\n",
            self.icon_painted,
            self.pic_icon_image.is_some()
        ));
        if let Some(target) = &self.last_install {
            out.push_str(&format!("last_install: {}\n", target.display()));
        }
        if !self.info_history.is_empty() {
            out.push_str("\n# SHOWINFOMSG overlay history\n");
            for (index, entry) in self.info_history.iter().enumerate() {
                out.push_str(&format!(
                    "info_msg.{index}: text={:?} close_ms={} color={} forget={}\n",
                    entry.text, entry.close_ms, entry.color, entry.forget
                ));
            }
        }
        if let Some(status) = &self.export_status {
            out.push_str("\n# export / action status (test helper)\n");
            out.push_str(status);
        }
        let _ = std::fs::write(&path, out);
    }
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
