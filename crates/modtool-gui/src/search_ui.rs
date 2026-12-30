//! Native Win32 port of the `FILTERXML` XML search tool (F54).
//!
//! Source of truth: `_research/autoit/AssetEditor.decoded.au3` (ModTool 5.5,
//! unchanged in 5.55). Line ranges below refer to that file.
//!
//! | AutoIt function | Lines | Rust |
//! |---|---|---|
//! | `FILTERXML` | 70818–71286 | [`FilterXmlDialog`], [`FilterXmlOptions`], [`filter_xml`] |
//! | `FILTERXML_FILLCOMBO` | 70711–70776 | [`FilterPresets::entries_for`], [`FilterPresets::command_for`], [`FilterXmlDialog::fill_property_combo`] |
//! | `FILTERXML_GETCHOICEARR` | 70777–70797 | [`get_choice_array`] |
//! | `FINDASSET` | 70669–70710 | [`FilterXmlDialog::refresh_guid_lookup`] (`find_valid_assets`) |
//! | `WATCHDOG` (search execution) | 70798–70817 | [`run_filter_search`] on the loaded Rust catalog DOM |
//! | `IMPORTOBJECT` (`$BTQUICK`) | 49386–49393 | [`FilterXmlResult::ImportObject`] |
//! | preset menu (`$M_DEFFLT*`) | 70919–70923, 71175–71278 | [`FilterXmlDialog::apply_preset_menu`], [`FilterPresets`], [`preset_prompt_payload`] |
//! | `QUICKFILTER` / result list + picker | 46469–46484, 71126–71139, 46918–46928 | [`filter_result_lines`], [`write_filter_result_list`], [`pick_filter_result_with`], [`parse_filter_result_guids`] |
//! | `CREATEWINDOW` / `CREATEFRAME` chrome | 67711–67739 | runtime table in [`filter_xml_specs`] |
//!
//! # Window and controls
//!
//! The dialog is the 632×280 frameless layered popup at the main-shell centre
//! (`(1600-632)/2 = 484`, `(692-280)/2 = 206`): `CREATEWINDOW` chrome, the
//! yellow 20 pt "Filter assets" label, `$BTSEARCHXML` "Search" (170, 220,
//! 120×32, green, 12 pt), `$BTCANCEL` "Cancel" (341, 220, 120×32), the
//! "Import" label + `$BTQUICK` arrow button, the `$CBEDITOR[1..7]` editor
//! radio group (off-screen at y = -200…-144, exactly like the source; see
//! deviation 1), the "Property"/`$VALLABEL`/"Find" labels, the two
//! `ComboBoxEx` controls `$CBPROPERTY` (16, 76, 188×175, `$CBS_SORT |
//! $CBS_DROPDOWNLIST`) and `$CBCOMMAND` (208, 76, 140×250), `$IVALUE`
//! (352, 76, 92×22), the disabled-at-times `$IVALUELABEL` (448, 76, 168×22),
//! `$BTMULTICHOOSE` (552, 52, 64×22), `$VALDESC`, the XML label, the read-only
//! "Asset/Values//" prefix input, `$IVALUEXML` (128, 156, 448×22),
//! `$BTPROPSPOPUP` "..." (580, 156, 32×22) and its four-item `$MFLTCONTEXT`
//! preset menu (generated `F54` menu table).
//!
//! # Behaviour
//!
//! * Presets live in the writable copy of `res/filter_all.txt`
//!   ([`FilterXmlOptions::presets_file`]); sections start with `;Product`,
//!   `;Farm`, `;Factory`, `;Item`, `;Vehicle`, `;Public`, `;Skin`, entries are
//!   `Display name;XML path;type` (`type` = `text`, `int`, `bool`,
//!   `guid`, `guid_product`, `guid_Fertility`, …). `FILTERXML_FILLCOMBO`
//!   fills `$CBPROPERTY` with the entries of the selected editor mode
//!   (`$DISPMODE = 7` "All" = `*` = every non-`;` line, deduplicated; modes
//!   1–6 = `;Product`…`;Public`).
//! * Selecting a property (`CBN_SELCHANGE` → `$IDDBLCLK = -330`) fills
//!   `$VALDESC` with the translated display name, `$IVALUEXML` with the XML
//!   path, and configures `$VALLABEL`, `$CBCOMMAND`, `$IVALUE`,
//!   `$IVALUELABEL`, `$DB` and `$BTMULTICHOOSE` for the property type
//!   (`text` → Text, `int` → Number, `bool` → Boolean, `guid` → GUID).
//! * GUID properties run the live `FINDASSET` lookup against the catalog
//!   (`$ODICTVALIDASSETS`), filling `$IVALUELABEL` / tooltips and
//!   `$BTMULTICHOOSE` (count + red when several candidates, "..." + green for
//!   one, "..." + `$COL_BACKCOLOR` for none).
//! * `$BTSEARCHXML` / Enter executes the WatchDog filter: assets whose direct
//!   `<Template>` is in the mode's template group (`*` = Product + Farm +
//!   Factory + Item + Vehicle + Public + Skin), evaluated with the XPath
//!   `Values//<value_xml>` relative to each `<Asset>` and the WatchDog
//!   comparison (`contains`, `does not contain`, `is equal to`, `is not equal
//!   to`, `lesser than`, `greater than`, `is true`, `is false`; boolean
//!   commands force the value to "1"/"0"). Matching `GUID [Name].xml` results
//!   are offered through [`FilterXmlOptions::select_result`] (default: the
//!   written `_gFilterObjects/xml.list` result list opened in the ported
//!   `QuickLoad` picker, `#_gFilter`, mode 1 `name->guid`); choosing one sets
//!   [`FilterXmlResult::OpenAsset`] and closes the dialog.
//! * `$BTMULTICHOOSE` / Tab: for several GUID candidates opens
//!   `QUICKDICT("Multiple entries", "Choose an object", …)`; otherwise runs
//!   `QUICKLOAD("", FILTERXML_GETCHOICEARR(type), 1, 0, …)`.
//! * `$BTPROPSPOPUP` shows the preset menu: Save preset, Delete preset,
//!   Restore presets (backup copy); Save preset uses the 2-value
//!   `GETUSERVALUE("Name|Type", …, default_name|default_type, 0, 300, -1, 2,
//!   $COMMANDS)` prompt through [`crate::dialogs::get_user_value`] (name +
//!   Type ComboBox of `PROPERTY_TYPES`), writes
//!   `name;xml;lowercase(type)` replacing/inserting in the current section;
//!   `$BTCANCEL` / Esc / close return [`FilterXmlResult::Cancelled`];
//!   `$BTQUICK` returns [`FilterXmlResult::ImportObject`].
//!
//! # Fixed legacy defects / deviations
//!
//! 1. **Off-screen filter selector kept 1:1**: `$DY = -200` (70850) places
//!    the "Filter" label, the group box and the seven `$CBEDITOR` radios at
//!    negative y, so they are invisible and unclickable in the original; the
//!    port creates the same controls at the same coordinates and keeps
//!    `$DISPMODE = 7` ("All"). The cores still accept radio `Command` events
//!    (tests/embedding can switch modes).
//! 2. **ComboBox item-order alignment**: both `ComboBoxEx` controls are
//!    created with `$CBS_SORT` (259). A real native `ComboBoxEx32` keeps the
//!    inserted item order (verified on Windows: items are not reordered), so
//!    the original index-based `$USED`/`$USEDXML`/`$USEDTYPE` and
//!    `$SELECTEDCOMMANDS` lookups line up with the displayed items. The port
//!    does not rely on that assumption: it reads the actual item texts back
//!    from the inner ComboBox (`comboex_item_text` / `CB_GETLBTEXT`),
//!    reorders [`FilterXmlDialog::entries`] to the displayed order and maps
//!    the selected `$CBCOMMAND` item text back to its raw English command
//!    ([`FilterXmlDialog::selected_command`]), falling back to the array
//!    index. Selecting by index therefore always addresses the item the user
//!    sees.
//! 3. **`$BTSEARCHXML` enabled state**: the `$OK_ENABLED` state machine
//!    (70950–70960) never calls `GUICtrlSetState($BTSEARCHXML,
//!    $GUI_DISABLE)`, so Search is always clickable even for GUID properties
//!    with zero candidates; kept 1:1 (Search stays enabled).
//! 4. **Search backend**: the original spawns `WatchDog.exe` (`WD.cmd` /
//!    `WD.result`). The port evaluates the same WatchDog `CreateResult`
//!    semantics directly on the loaded catalog DOM: template groups match
//!    `G_ALL_*` of the WatchDog C# port, `getNodeList` matches direct
//!    `<Template>` children, the XPath evaluator covers the WatchDog subset
//!    used by `filter_all.*` (child/descendant `//`, `..`, `*`, `.`,
//!    `contains()` and comparison predicates) and the comparison rules are
//!    identical (case-insensitive `contains`/`equal`, i32 `lesser`/`greater`,
//!    negative comparisons match assets without violating nodes, empty
//!    values skipped, result line `GUID [translated name].xml` with the
//!    `"name"` fallback). `Bad XML format.` is reported for evaluation
//!    errors.
//! 5. **Result picker**: the original copies `WD.result` into the shipped
//!    `EditorFiles/_gFilterObjects/xml.LIST` and calls `QUICKLOAD("",
//!    "#_gFilter", 1, 0, …)` with preview; `QUICKFILTER` (46469–46484) builds
//!    the same list from `GUID [TEXTFORID].xml` lines filtered by
//!    `EDITORFROMTEMPLATE(MODGETTEMPLATE(guid)) Or ($G_GLOBAL_SEARCH = 1 And
//!    TEXTFORID(guid) <> guid)` and calls `QUICKLOAD("", "#_gFilter", 0, 1,
//!    …)` (mode 1 returns `name->guid`, multi-selection joins entries with
//!    `;`). The port writes the list into the writable sandbox
//!    `<quickload_work_root>/EditorFiles/_gFilterObjects/xml.list`
//!    ([`filter_result_list_path`] / [`write_filter_result_list`]; the shipped
//!    `ModTool_5.5/EditorFiles` tree is never touched), passes that sandbox
//!    `EditorFiles` root to the ported `QuickLoad` so `#_gFilter` expands to
//!    `_gFilterObjects`, and calls it with tag 0, mode 1 and the preview strip
//!    enabled ([`pick_filter_result_with`] → `pick_quickload_preview_with`,
//!    mirroring `$DO_SHOWPREVIEW = 1` / `$G_ITEM_PREVIEW = 1`; in the port the
//!    preview is a separate 360 px popup as documented in `quickload.rs`).
//!    The returned `name->guid` text is parsed to GUID(s)
//!    ([`parse_filter_result_guids`]); mode-1 multi-selections are split on
//!    `;`, and [`FilterXmlResult::OpenAsset`] carries the first GUID (the
//!    source FILTERXML call selects one row). The picker is a blocking nested
//!    modal loop (`pick_quickload_preview_with`: it disables the FILTERXML
//!    window with `EnableWindow` while QuickLoad is open and re-enables it
//!    afterwards); cancelling QuickLoad keeps FILTERXML open. The port's
//!    `QuickLoad` has no `$SHOWICON = 0` argument, so the small icon
//!    placeholder remains as in the other pickers.
//!    [`FilterXmlOptions::select_result`] still overrides the whole default
//!    picker, and [`FilterXmlOptions::quickload`] remains the
//!    `$BTMULTICHOOSE` callback. The editor-template/global filter uses
//!    the port's WatchDog template groups (seven groups including Skin) and
//!    [`FilterXmlOptions::global_search`] (default `false` =
//!    `$G_GLOBAL_SEARCH = 0`); entries without game text keep the `"name"`
//!    fallback of `run_filter_search`. `LOADOBJECT($RES)` is the caller's
//!    job: the blocking helper returns [`FilterXmlResult::OpenAsset`]`(guid)`
//!    (and invokes the optional [`FilterXmlOptions::load_object`] hook).
//! 6. **Preset persistence**: the original reads/writes `res/filter_all.txt`
//!    and restores from `res/filter_all.Backup` inside the shipped (here
//!    read-only) `ModTool_5.5` tree. The port uses explicit writable copies
//!    ([`FilterXmlOptions::presets_file`], [`FilterXmlOptions::presets_backup_file`]),
//!    seeded from the shipped `res/filter_all.txt` / `res/filter_all.Backup`
//!    when absent.
//! 7. **Live GUID lookup timing**: the original waits for `EN_CHANGE`
//!    (`$G_GLOBAL_FINDER = 7801`) and a 1 s `DIFFTIMER()` delay before
//!    `FINDASSET` updates `$IVALUELABEL` / `$BTMULTICHOOSE`; the port runs the
//!    same lookup immediately on `EN_CHANGE` of `$IVALUE` / `$IVALUELABEL`
//!    (no timer in the native runtime). `FINDASSET` uses the asset catalog
//!    (GUID + `TEXTFORID` name, case-insensitive substring) instead of the
//!    `xml.list` cache dictionary.
//! 8. **Save preset prompt**: the original calls the 2-value ComboBox
//!    `GETUSERVALUE(GT("Name") & "|" & GT("Type"), …, $SPLIT[1] & "|" &
//!    $COMMANDS[$CURTYPE], 0, 300, -1, 2, $COMMANDS)` (71219) — Name input +
//!    Type dropdown (`text`, `int`, `bool`, `guid`), `$CLEAN = 0`, width 300,
//!    style -1. The default now calls the full multi-value
//!    [`crate::dialogs::get_user_value`] with [`GetUserValueOptions`]
//!    (`info` = translated `Name|Type`, `default` = first `/` segment of
//!    `$IVALUEXML` + `|` + `$COMMANDS[$CURTYPE]`, `values = 2`,
//!    `combo = Some(PROPERTY_TYPES)`, `clean = false`, `width = 300`,
//!    `style = -1`), built by [`preset_prompt_payload`]. The chosen Type is
//!    lowercased before writing `name;xml;type`; an existing entry with the
//!    same XML path in the current section is replaced (no duplicates) and
//!    otherwise the new entry is inserted at the top of the section (existing
//!    port behaviour; the source scan loop's `$WATCH`/`ContinueLoop` skips
//!    later rows, which would duplicate entries). An accepted empty name
//!    leaves the file untouched and refreshes `$CBPROPERTY`/the property
//!    branch like 71276–71277; a cancelled prompt changes nothing.
//!    [`FilterXmlOptions::preset_prompt`] still replaces the prompt and
//!    receives `(default_name, default_type)` for embedders/tests.
//! 9. **Dynamic colours/tooltips**: `$DB` colour (grey 10526880 / black 0) is
//!    applied to the label with `NativeForm::set_fg_color_var("$DB", …)` and
//!    tracked as [`FilterXmlDialog::db_grey`] / [`FilterXmlDialog::db_color`];
//!    `$IVALUE`/`$IVALUELABEL` tooltips are registered/updated with
//!    `NativeForm::ensure_tip` and tracked as
//!    [`FilterXmlDialog::value_tooltip`] / `label_tooltip`. `SHOWINFOMSG`
//!    overlays ("No matching assets.", "Success.") are exposed through
//!    [`FilterXmlDialog::take_info`] instead of a timed overlay.
//! 10. **Keyboard/close**: Enter = Search, Esc = Cancel, Tab = MultiChoose
//!     (71082–71091) are kept; window close (`$GUI_EVENT_CLOSE`, unhandled in
//!     the source) cancels.
//! 11. **`$G_FLT_*` globals** (38319–38323): initial values come from
//!     [`FilterXmlOptions::initial`] ([`FilterXmlSettings::default`] =
//!     `0, 0, "0", ""`); the final values are exposed through
//!     [`FilterXmlDialog::settings`].
//! 12. **`CURSORWAIT` and the 1 s wait loops** are visual-only and not
//!     ported. **`DESATURATEGUI_ON/OFF`** (70826 / 71102 / 71133 / 71280) is
//!     adopted in the blocking [`FilterXmlDialog::run`] loop through
//!     `dialogs::ModalDesaturation::on(parent, resources)` —
//!     `DESATURATEGUI_ON($PARENT, $G_DESATURATE_VALUE)` (default step `-20`),
//!     gated by the INI `desaturate_value` setting (0 = no-op like 74560).
//!     The guard covers the modal loop and is released on every exit
//!     (`$BTQUICK`/`ImportObject`, search-result `OpenAsset`, Cancel/Esc/close,
//!     `WM_QUIT`, drop) before the parent is explicitly re-enabled; guard-only
//!     fallback when capture fails/blank (`painted() == false`, parent still
//!     disabled/restored). The `$G_SET_NO_DESAT = 1` guards around the nested
//!     `QUICKLOAD` calls at 71129–71131/71153–71156 map to the outer guard
//!     staying held across the nested picker (the nested dialog sees the busy
//!     single slot and only disables its own parent), so the filter dialog's
//!     parent remains desaturated until FILTERXML exits. Non-blocking
//!     [`FilterXmlDialog::open`] creates no guard.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetKeyState, VK_CONTROL};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetWindow, IsWindow, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW,
    QS_ALLINPUT, SendMessageW, SetForegroundWindow, TranslateMessage, WM_KEYDOWN, WM_QUIT,
};

use modtool_core::asset_xml::{Document, NodeId, NodeKind};

use crate::dialogs::{
    GetUserValueOptions, GetUserValueResult, ModalDesaturation, YesNoOptions, YesNoResult,
    get_user_value, yes_no,
};
use crate::form::{
    Condition, ControlSpec, FontSpec, Kind, Lang, MenuSpec, Rect, WindowSpec, translate,
    translation_de,
};
use crate::form_data_extra;
use crate::loader::LoadedCatalog;
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box};
use crate::pickers::{QuickFromDictOptions, quick_from_dict};
use crate::quickload::{QuickLoad, QuickLoadEnv, pick_quickload_preview_with, quickload_work_root};
use crate::resources::Resources;
use crate::texts::GameTexts;

/// `$GUIW` (70827).
pub const FILTER_WIDTH: i32 = 632;
/// `$GUIH` (70828).
pub const FILTER_HEIGHT: i32 = 280;
/// `$GUIW - 120` / 3 column geometry: x of `$BTSEARCHXML` (70840).
const SEARCH_X: i32 = (FILTER_WIDTH - 120) / 3;
/// x of `$BTCANCEL` (`2 * ($GUIW - 120) / 3`, 70843).
const CANCEL_X: i32 = 2 * (FILTER_WIDTH - 120) / 3;
/// `$PROPSIZE = 600 * 8 / 25` (70870).
const PROP_SIZE: i32 = 600 * 8 / 25;
/// `$COMPARESIZE = 600 * 6 / 25` (70871).
const COMPARE_SIZE: i32 = 600 * 6 / 25;
/// `$VALSIZE1 = 600 * 4 / 25` (70872).
const VAL_SIZE1: i32 = 600 * 4 / 25;
/// `$VALSIZE2 = 600 * 7 / 25` (70873).
const VAL_SIZE2: i32 = 600 * 7 / 25;
/// `$RADIOW = 600 / 4` (70849).
const RADIO_W: i32 = 600 / 4;
/// `$G_GUI_W` / `$G_GUI_H` of the 1600×692 main shell.
const MAIN_W: i32 = 1600;
const MAIN_H: i32 = 692;
/// `$COL_BACKCOLOR` (38611).
const COL_BACKCOLOR: i32 = 14_340_007;
/// `$COL_GREEN` (38605).
const COL_GREEN: i32 = 10_547_360;
/// `$COL_YELLOW` (38609).
const COL_YELLOW: i32 = 15_843_084;
/// `$COL_RED` (38603).
const COL_RED: i32 = 15_769_760;
/// Colour applied to `$DB` for text/int/bool types (`GUICtrlSetColor($DB,
/// 10526880)`, 70998/71016).
const DB_GREY: i32 = 10_526_880;
/// Foreground colour for GUID properties (`GUICtrlSetColor($DB, 0)`, 71032).
const DB_BLACK: i32 = 0;
/// `$GUI_WS_EX_PARENTDRAG`.
const PARENTDRAG_EXSTYLE: i32 = 0x0010_0000;
const BOOKMAN: &str = "Bookman Old Style";
const SHELL: &str = "MS Shell Dlg";
const VK_TAB: u32 = 0x09;
const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
/// `CBN_SELCHANGE`.
const CBN_SELCHANGE: u16 = 1;
/// `EN_CHANGE`.
const EN_CHANGE: u16 = 0x0300;
/// `CB_GETCOUNT`, `CB_GETLBTEXT`, `CB_GETLBTEXTLEN` on the inner ComboBox.
const CB_GETCOUNT: u32 = 0x0146;
const CB_GETLBTEXT: u32 = 0x0148;
const CB_GETLBTEXTLEN: u32 = 0x0149;
/// `GW_CHILD`.
const GW_CHILD: u32 = 5;

/// `$AVAILABLECOMMANDS` (70820): every non-bool comparison.
pub const AVAILABLE_COMMANDS: [&str; 8] = [
    "contains",
    "does not contain",
    "is equal to",
    "is not equal to",
    "lesser than",
    "greater than",
    "is true",
    "is false",
];
/// `$BOOLCOMMANDS` (70821).
pub const BOOL_COMMANDS: [&str; 2] = ["is true", "is false"];
/// `$GUIDCOMMANDS` (70822).
pub const GUID_COMMANDS: [&str; 4] = [
    "contains",
    "does not contain",
    "is equal to",
    "is not equal to",
];
/// `$INTCOMMANDS` (70823).
pub const INT_COMMANDS: [&str; 4] = [
    "is equal to",
    "is not equal to",
    "lesser than",
    "greater than",
];
/// `$TEXTCOMMANDS` (70824).
pub const TEXT_COMMANDS: [&str; 4] = [
    "contains",
    "does not contain",
    "is equal to",
    "is not equal to",
];
/// `$COMMANDS` (70825): the type names used by Save preset.
pub const PROPERTY_TYPES: [&str; 4] = ["text", "int", "bool", "guid"];

/// Defaults of the Save-preset `GETUSERVALUE` prompt (71217–71219):
/// `GETUSERVALUE(GT("Name") & "|" & GT("Type"), …, $SPLIT[1] & "|" &
/// $COMMANDS[$CURTYPE], 0, 300, -1, 2, $COMMANDS)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresetPromptPayload {
    /// Translated label string `GT("Name") & "|" & GT("Type")`.
    pub info: String,
    /// `$SPLIT[1]`: first `/` segment of the current `$IVALUEXML`.
    pub default_name: String,
    /// `$COMMANDS[$CURTYPE]` (clamped to 0..=3, fallback `"text"`).
    pub default_type: &'static str,
    /// `$DEF = default_name|default_type`.
    pub default_value: String,
    /// Non-empty `$COMMANDS` entries (`PROPERTY_TYPES`).
    pub combo: Vec<String>,
}

/// Build the Save-preset prompt payload (71217–71219).
pub fn preset_prompt_payload(lang: Lang, xml: &str, cur_type: i32) -> PresetPromptPayload {
    let info = format!("{}|{}", translate(lang, "Name"), translate(lang, "Type"));
    let default_name = xml.split('/').next().unwrap_or("").to_owned();
    let default_type = PROPERTY_TYPES
        .get(cur_type.clamp(0, (PROPERTY_TYPES.len() - 1) as i32) as usize)
        .copied()
        .unwrap_or("text");
    let default_value = format!("{default_name}|{default_type}");
    let combo = PROPERTY_TYPES
        .iter()
        .map(|value| (*value).to_owned())
        .collect();
    PresetPromptPayload {
        info,
        default_name,
        default_type,
        default_value,
        combo,
    }
}

/// `FILTERXML_GETCHOICEARR` default (70778).
pub const DEFAULT_CHOICE_FILTER: &str = "_lPopulation;_tFarmsAll;_tFactoriesAll;_iItemsAll;_tPublicAll;_pProductsAll;_sShipsAll;_lFertilityAll;_tFarmFieldsAll;_tBuffFactory";

fn leak(text: impl Into<String>) -> &'static str {
    Box::leak(text.into().into_boxed_str())
}

/// English / German pair for a literal AutoIt `GT`/`GUI_TRANSLATE` key.
fn pair(key: &str) -> (&'static str, &'static str) {
    let english = leak(key.to_owned());
    let german = translation_de(key).unwrap_or(english);
    (english, german)
}

fn live_parent(parent: HWND) -> Option<HWND> {
    if !parent.is_null() && unsafe { IsWindow(parent) != 0 } {
        Some(parent)
    } else {
        None
    }
}

/// Local modal pump: shortcut keys in `intercept` become [`UiEvent::Key`];
/// every other key is translated/dispatched so the focused EDIT controls
/// (`$IVALUE`, `$IVALUEXML`, search boxes) stay typable.
fn pump_ui(intercept: &[u32], timeout_ms: u32) -> (bool, Vec<UiEvent>) {
    unsafe {
        MsgWaitForMultipleObjects(0, std::ptr::null(), 0, timeout_ms, QS_ALLINPUT);
    }
    let mut keys = Vec::new();
    let mut quit = false;
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            if message.message == WM_QUIT {
                quit = true;
                break;
            }
            let vk = message.wParam as u32;
            if message.message == WM_KEYDOWN && intercept.contains(&vk) {
                let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
                keys.push(UiEvent::Key {
                    vk,
                    ctrl,
                    window: message.hwnd as isize,
                });
                continue;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    let mut events = drain_events();
    events.extend(keys);
    (quit, events)
}

// ---------------------------------------------------------------------------
// Preset table (filter_all.txt)
// ---------------------------------------------------------------------------

/// One `Display name;XML path;type` entry of `filter_all.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterProperty {
    /// Display name (`$USED[$C]`, translated with `GT` in `$CBPROPERTY`).
    pub name: String,
    /// XML path relative to `Values//` (`$USEDXML[$C]`, `$IVALUEXML`).
    pub xml_path: String,
    /// Property type (`$USEDTYPE[$C]`): `text`, `int`, `bool`, `guid`,
    /// `guid_product`, `guid_Fertility`, `guid_PopulationLevel7`, …
    pub kind: String,
}

/// Writable preset file (`filter_all.txt` copy) and its `FILTERXML_FILLCOMBO`
/// / preset-menu operations.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilterPresets {
    /// Raw lines without line terminators.
    pub lines: Vec<String>,
}

/// `$CMDSTRING` for a display mode (70715–70731): `;Product`, `;Farm`,
/// `;Factory`, `;Item`, `;Vehicle`, `;Public`, or `*` for mode 7 ("All").
pub fn mode_command(display_mode: i32) -> &'static str {
    match display_mode {
        1 => ";Product",
        2 => ";Farm",
        3 => ";Factory",
        4 => ";Item",
        5 => ";Vehicle",
        6 => ";Public",
        _ => "*",
    }
}

impl FilterPresets {
    /// Parse file text into lines (`\r\n` / `\n` aware).
    pub fn from_text(text: &str) -> Self {
        Self {
            lines: text
                .lines()
                .map(|line| line.trim_end_matches('\r').to_owned())
                .collect(),
        }
    }

    /// Read a preset file.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        Ok(Self::from_text(&text))
    }

    /// Write the preset file with CRLF line endings (`FileWriteLine`).
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
        let mut text = self.lines.join("\r\n");
        if !text.is_empty() {
            text.push_str("\r\n");
        }
        fs::write(path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
    }

    /// Raw lines collected for `display_mode` (`FILTERXML_FILLCOMBO`
    /// 70732–70757): the lines after the `$CMDSTRING` header up to the next
    /// `;` line, or for `*` every non-`;` line deduplicated in file order.
    fn raw_lines_for(&self, display_mode: i32) -> Vec<String> {
        let command = mode_command(display_mode);
        let mut collected = Vec::new();
        if command != "*" {
            let Some(header) = self.lines.iter().position(|line| line == command) else {
                return collected;
            };
            for line in self.lines.iter().skip(header + 1) {
                if line.starts_with(';') {
                    break;
                }
                collected.push(line.clone());
            }
        } else {
            for line in &self.lines {
                if line.starts_with(';') || line.is_empty() {
                    continue;
                }
                if !collected.contains(line) {
                    collected.push(line.clone());
                }
            }
        }
        collected
    }

    /// `FILTERXML_FILLCOMBO` entry list for a display mode: valid
    /// `name;xml;type` lines in file order (`$USED`/`$USEDXML`/`$USEDTYPE`
    /// after 70758–70767).
    pub fn entries_for(&self, display_mode: i32) -> Vec<FilterProperty> {
        let mut entries = Vec::new();
        for line in self.raw_lines_for(display_mode) {
            let parts: Vec<&str> = line.split(';').collect();
            if parts.len() > 2 {
                entries.push(FilterProperty {
                    name: parts[0].to_owned(),
                    xml_path: parts[1].to_owned(),
                    kind: parts[2].to_owned(),
                });
            }
        }
        entries
    }

    /// Existing entries matching `predicate` within the scope of `command`
    /// (`*` = whole file).
    fn scope_indices(&self, command: &str) -> Vec<usize> {
        if command == "*" {
            return (0..self.lines.len())
                .filter(|&index| {
                    let line = &self.lines[index];
                    !line.starts_with(';') && !line.is_empty()
                })
                .collect();
        }
        let Some(header) = self.lines.iter().position(|line| line == command) else {
            return Vec::new();
        };
        let mut indices = Vec::new();
        for index in header + 1..self.lines.len() {
            if self.lines[index].starts_with(';') {
                break;
            }
            if !self.lines[index].is_empty() {
                indices.push(index);
            }
        }
        indices
    }

    /// `$M_DEFFLTSAVE` (71217–71278): replace the entry with the same XML path
    /// inside the `command` scope, or insert `name;xml;kind` at the top of the
    /// section (after the header; after the first file line for `*`).
    /// Returns `true` when an existing entry was replaced.
    pub fn save_preset(&mut self, command: &str, xml_path: &str, name: &str, kind: &str) -> bool {
        let needle = format!(";{xml_path};");
        let line = format!("{name};{xml_path};{}", kind.to_lowercase());
        for index in self.scope_indices(command) {
            if self.lines[index].contains(&needle) {
                self.lines[index] = line;
                return true;
            }
        }
        let insert_at = if command == "*" {
            1.min(self.lines.len())
        } else {
            match self.lines.iter().position(|existing| existing == command) {
                Some(header) => header + 1,
                None => self.lines.len(),
            }
        };
        self.lines.insert(insert_at, line);
        false
    }

    /// `$M_DEFFLTDELETE` (71182–71216): remove every entry with `xml_path`
    /// inside the `command` scope. Returns the number of removed lines.
    pub fn delete_preset(&mut self, command: &str, xml_path: &str) -> usize {
        let needle = format!(";{xml_path};");
        let remove: HashSet<usize> = self
            .scope_indices(command)
            .into_iter()
            .filter(|&index| self.lines[index].contains(&needle))
            .collect();
        if remove.is_empty() {
            return 0;
        }
        let before = self.lines.len();
        let mut index = 0usize;
        self.lines.retain(|_| {
            let keep = !remove.contains(&index);
            index += 1;
            keep
        });
        before - self.lines.len()
    }
}

/// `FILTERXML_GETCHOICEARR($CTRLTYPE)` (70777–70797): returns the `QUICKLOAD`
/// filter string for a property type (`guid_product`, `guid_Fertility`,
/// `guid_PopulationLevel7`, `guid_target`, …).
pub fn get_choice_array(ctrl_type: &str) -> &'static str {
    let mut parts = ctrl_type.split('_');
    let first = parts.next().unwrap_or("");
    if first.eq_ignore_ascii_case("guid")
        && let Some(second) = parts.next()
    {
        match second.to_ascii_lowercase().as_str() {
            "product" => return "#_pProducts",
            "populationlevel7" => return "_pProductsWorkforce",
            "fertility" => return "#_lFertility",
            "target" => return "_tFarmsAll;_tFactoriesAll;_tPublicAll;_lEffects",
            _ => {}
        }
    }
    DEFAULT_CHOICE_FILTER
}

// ---------------------------------------------------------------------------
// Control table (70832–70923)
// ---------------------------------------------------------------------------

fn base_spec(function: &'static str, font: FontSpec) -> ControlSpec {
    ControlSpec {
        instance: "",
        line: 0,
        function,
        kind: Kind::Label,
        var: "",
        text_key: "",
        text_en: "",
        text_de: "",
        rect: Rect::new(0, 0, 0, 0),
        style_value: -1,
        style_expr: "",
        exstyle_value: -1,
        exstyle_expr: "",
        parent: "",
        image: "",
        images: &[],
        dynamic_image: false,
        tooltip_key: "",
        tooltip_en: "",
        tooltip_de: "",
        font,
        fg: -1,
        bg: -3,
        visible: true,
        enabled: true,
        checked: false,
        condition: Condition::None,
        init_kinds: &[],
        init_lines: &[],
    }
}

#[allow(clippy::too_many_arguments)]
fn label_spec(
    base: ControlSpec,
    instance: &'static str,
    line: u32,
    var: &'static str,
    key: &str,
    rect: Rect,
    style: i32,
    font: FontSpec,
    fg: i32,
    bg: i32,
) -> ControlSpec {
    let text = pair(key);
    ControlSpec {
        instance,
        line,
        kind: Kind::Label,
        var,
        text_key: "",
        text_en: text.0,
        text_de: text.1,
        rect,
        style_value: style,
        font,
        fg,
        bg,
        ..base
    }
}

/// Runtime `FILTERXML` control table (70832–70917) in AutoIt creation order.
///
/// The generated F54 table has unresolved `$DY` positions (the filter label,
/// group box and radios are at y = -200…-144 and the two Group rows are
/// skipped), so the whole table is built from the source formulas here,
/// including both `Kind::Group` boxes (70854 and the `-99,-99,1,1` closing
/// group at 70863).
pub fn filter_xml_specs() -> Vec<ControlSpec> {
    let chrome_base = base_spec("CREATEWINDOW", FontSpec::new(8.5, 400, SHELL));
    let pic = |instance: &'static str, line: u32, image: &'static str, rect: Rect| ControlSpec {
        instance,
        line,
        kind: Kind::Pic,
        rect,
        image,
        exstyle_value: PARENTDRAG_EXSTYLE,
        ..chrome_base
    };
    // GUISetFont(10, 200, 0, $G_LVFONT) at 70838 (default weight 200).
    let base = base_spec("FILTERXML", FontSpec::new(10.0, 200, BOOKMAN));
    let bold10 = FontSpec::new(10.0, 800, BOOKMAN);
    let mut specs = Vec::with_capacity(37);
    // CREATEWINDOW($GUIW, $GUIH) 67712–67720.
    specs.push(pic(
        "FX-01",
        67713,
        "top_clear.bmp",
        Rect::new(0, 0, FILTER_WIDTH, 40),
    ));
    specs.push(pic(
        "FX-02",
        67714,
        "back_w.bmp",
        Rect::new(0, 40, 4, FILTER_HEIGHT - 40),
    ));
    specs.push(pic(
        "FX-03",
        67715,
        "back_e.bmp",
        Rect::new(FILTER_WIDTH - 4, 40, 4, FILTER_HEIGHT - 40),
    ));
    specs.push(pic(
        "FX-04",
        67716,
        "back_s.bmp",
        Rect::new(0, FILTER_HEIGHT - 4, FILTER_WIDTH, 4),
    ));
    specs.push(pic(
        "FX-05",
        67717,
        "back_sw.bmp",
        Rect::new(0, FILTER_HEIGHT - 16, 16, 16),
    ));
    specs.push(pic(
        "FX-05B",
        67718,
        "back_se.bmp",
        Rect::new(FILTER_WIDTH - 16, FILTER_HEIGHT - 16, 16, 16),
    ));
    specs.push(pic("FX-06", 67719, "back_nw.bmp", Rect::new(0, 0, 16, 16)));
    specs.push(pic(
        "FX-07",
        67720,
        "back_ne.bmp",
        Rect::new(FILTER_WIDTH - 16, 0, 16, 16),
    ));
    // Title label (70834–70837).
    specs.push(label_spec(
        base,
        "FX-08",
        70834,
        "",
        "Filter assets",
        Rect::new(16, 4, FILTER_WIDTH - 108, 36),
        -1,
        FontSpec::new(20.0, 800, BOOKMAN),
        COL_YELLOW,
        -2,
    ));
    // $BTSEARCHXML (70840–70842): green, 12 pt.
    {
        let text = pair("Search");
        specs.push(ControlSpec {
            instance: "FX-09",
            line: 70840,
            kind: Kind::Button,
            var: "$BTSEARCHXML",
            text_en: text.0,
            text_de: text.1,
            rect: Rect::new(SEARCH_X, FILTER_HEIGHT - 60, 120, 32),
            font: FontSpec::new(12.0, 200, BOOKMAN),
            bg: COL_GREEN,
            ..base
        });
    }
    // $BTCANCEL (70843–70844): back colour, 10 pt.
    {
        let text = pair("Cancel");
        specs.push(ControlSpec {
            instance: "FX-10",
            line: 70843,
            kind: Kind::Button,
            var: "$BTCANCEL",
            text_en: text.0,
            text_de: text.1,
            rect: Rect::new(CANCEL_X, FILTER_HEIGHT - 60, 120, 32),
            bg: COL_BACKCOLOR,
            ..base
        });
    }
    // "Import" label (70845): SS_RIGHT | SS_CENTERIMAGE = 514.
    specs.push(label_spec(
        base,
        "FX-11",
        70845,
        "",
        "Import",
        Rect::new(FILTER_WIDTH - 92, FILTER_HEIGHT - 60, 60, 32),
        514,
        FontSpec::new(10.0, 200, BOOKMAN),
        -1,
        -3,
    ));
    // $BTQUICK (70846–70847): arrow bitmap 16×32.
    specs.push(ControlSpec {
        instance: "FX-12",
        line: 70846,
        kind: Kind::Button,
        var: "$BTQUICK",
        rect: Rect::new(FILTER_WIDTH - 24, FILTER_HEIGHT - 60, 16, 32),
        style_value: 128, // $BS_BITMAP
        image: "bt_arr_right.png",
        images: &["bt_arr_right.png", "bt_empty.bmp"],
        ..base
    });
    // Off-screen filter selector (70850–70865), kept 1:1 (deviation 1).
    let mut dy: i32 = -200;
    specs.push(label_spec(
        base,
        "FX-13",
        70851,
        "",
        "Filter",
        Rect::new(16, dy, FILTER_WIDTH - 32, 24),
        -1,
        FontSpec::new(12.0, 800, BOOKMAN),
        -1,
        -3,
    ));
    dy += 24; // -176
    specs.push(ControlSpec {
        instance: "FX-14",
        line: 70854,
        kind: Kind::Group,
        rect: Rect::new(16, dy, FILTER_WIDTH - 32, 64),
        style_value: 0x0080_0000, // $WS_BORDER
        ..base
    });
    dy += 8; // -168
    // 70856–70862: x = 48 + column * $RADIOW (150), y = $DY / $DY + 24.
    struct RadioDef {
        instance: &'static str,
        var: &'static str,
        key: &'static str,
        column: i32,
        y_offset: i32,
        width: i32,
        height: i32,
        style: i32,
        checked: bool,
    }
    let radio_rows = [
        RadioDef {
            instance: "FX-15",
            var: "$CBEDITOR[1]",
            key: "Product",
            column: 0,
            y_offset: 0,
            width: RADIO_W,
            height: 24,
            style: -1,
            checked: false,
        },
        RadioDef {
            instance: "FX-16",
            var: "$CBEDITOR[2]",
            key: "Farm",
            column: 0,
            y_offset: 24,
            width: RADIO_W,
            height: 24,
            style: -1,
            checked: false,
        },
        RadioDef {
            instance: "FX-17",
            var: "$CBEDITOR[3]",
            key: "Factory",
            column: 1,
            y_offset: 0,
            width: RADIO_W,
            height: 24,
            style: -1,
            checked: false,
        },
        RadioDef {
            instance: "FX-18",
            var: "$CBEDITOR[4]",
            key: "Item",
            column: 1,
            y_offset: 24,
            width: RADIO_W,
            height: 24,
            style: -1,
            checked: false,
        },
        RadioDef {
            instance: "FX-19",
            var: "$CBEDITOR[5]",
            key: "Vehicle",
            column: 2,
            y_offset: 0,
            width: RADIO_W,
            height: 24,
            style: -1,
            checked: false,
        },
        RadioDef {
            instance: "FX-20",
            var: "$CBEDITOR[6]",
            key: "Public",
            column: 2,
            y_offset: 24,
            width: RADIO_W,
            height: 24,
            style: -1,
            checked: false,
        },
        RadioDef {
            instance: "FX-21",
            var: "$CBEDITOR[7]",
            key: "All",
            column: 3,
            y_offset: 0,
            width: RADIO_W - 48,
            height: 48,
            style: 3072,
            checked: true,
        },
    ];
    let radio_lines = [70856u32, 70857, 70858, 70859, 70860, 70861, 70862];
    for (index, radio) in radio_rows.into_iter().enumerate() {
        let text = pair(radio.key);
        let font = if radio.checked {
            FontSpec::new(12.0, 800, BOOKMAN)
        } else {
            FontSpec::new(10.0, 200, BOOKMAN)
        };
        specs.push(ControlSpec {
            instance: radio.instance,
            line: radio_lines[index],
            kind: Kind::Radio,
            var: radio.var,
            text_en: text.0,
            text_de: text.1,
            rect: Rect::new(
                48 + radio.column * RADIO_W,
                dy + radio.y_offset,
                radio.width,
                radio.height,
            ),
            style_value: radio.style,
            font,
            checked: radio.checked,
            ..base
        });
    }
    // Closing group `GUICtrlCreateGroup("", -99, -99, 1, 1)` (70863).
    specs.push(ControlSpec {
        instance: "FX-22",
        line: 70863,
        kind: Kind::Group,
        rect: Rect::new(-99, -99, 1, 1),
        ..base
    });
    // Property row (70867–70917), `$DY = 52`.
    let dy = 52;
    let dx_value = 16 + PROP_SIZE + COMPARE_SIZE; // 352
    let dx_find = dx_value + VAL_SIZE1; // 448
    specs.push(label_spec(
        base,
        "FX-23",
        70875,
        "",
        "Property",
        Rect::new(16, dy, PROP_SIZE - 36, 24),
        -1,
        bold10,
        -1,
        -3,
    ));
    specs.push(label_spec(
        base,
        "FX-24",
        70879,
        "$VALLABEL",
        "Value",
        Rect::new(dx_value, dy, VAL_SIZE1 - 4, 24),
        -1,
        bold10,
        -1,
        -3,
    ));
    specs.push(label_spec(
        base,
        "FX-25",
        70882,
        "$DB",
        "Find",
        Rect::new(dx_find, dy, VAL_SIZE2 / 2, 24),
        -1,
        bold10,
        -1,
        -3,
    ));
    let row_y = dy + 24; // 76
    // $CBPROPERTY (70887–70888) and $CBCOMMAND (70890–70891).
    specs.push(ControlSpec {
        instance: "FX-26",
        line: 70887,
        kind: Kind::ComboBoxEx,
        var: "$CBPROPERTY",
        rect: Rect::new(16, row_y, PROP_SIZE - 4, 175),
        style_value: 259, // $CBS_SORT | $CBS_DROPDOWNLIST
        ..base
    });
    specs.push(ControlSpec {
        instance: "FX-27",
        line: 70890,
        kind: Kind::ComboBoxEx,
        var: "$CBCOMMAND",
        rect: Rect::new(16 + PROP_SIZE, row_y, COMPARE_SIZE - 4, 250),
        style_value: 259,
        ..base
    });
    // $IVALUE (70893–70894), $IVALUELABEL (70896–70897).
    specs.push(ControlSpec {
        instance: "FX-28",
        line: 70893,
        kind: Kind::Input,
        var: "$IVALUE",
        rect: Rect::new(dx_value, row_y, VAL_SIZE1 - 4, 22),
        ..base
    });
    specs.push(ControlSpec {
        instance: "FX-29",
        line: 70896,
        kind: Kind::Input,
        var: "$IVALUELABEL",
        rect: Rect::new(dx_find, row_y, VAL_SIZE2, 22),
        font: FontSpec::new(9.0, 200, BOOKMAN),
        ..base
    });
    // $BTMULTICHOOSE (70899–70903).
    {
        let text = pair("0");
        specs.push(ControlSpec {
            instance: "FX-30",
            line: 70899,
            kind: Kind::Button,
            var: "$BTMULTICHOOSE",
            text_en: text.0,
            text_de: text.1,
            rect: Rect::new(
                16 + PROP_SIZE + COMPARE_SIZE + VAL_SIZE1 + VAL_SIZE2 - 64,
                row_y - 24,
                64,
                22,
            ),
            bg: COL_BACKCOLOR,
            ..base
        });
    }
    let dy = row_y + 32; // 108
    specs.push(label_spec(
        base,
        "FX-31",
        70905,
        "$VALDESC",
        "",
        Rect::new(16, dy, FILTER_WIDTH - 32, 24),
        -1,
        bold10,
        -1,
        -3,
    ));
    let dy = dy + 24; // 132
    specs.push(label_spec(
        base,
        "FX-32",
        70908,
        "",
        "XML Element to look up",
        Rect::new(16, dy, FILTER_WIDTH - 260, 24),
        -1,
        FontSpec::new(10.0, 200, BOOKMAN),
        -1,
        -3,
    ));
    let dy = dy + 24; // 156
    // Read-only "Asset/Values//" prefix input (70911–70912): no variable.
    specs.push(ControlSpec {
        instance: "FX-33",
        line: 70911,
        kind: Kind::Input,
        text_en: "Asset/Values//",
        text_de: "Asset/Values//",
        rect: Rect::new(16, dy, 112, 22),
        style_value: 2176, // $ES_AUTOHSCROLL | $ES_READONLY
        bg: COL_BACKCOLOR,
        ..base
    });
    let xml_x = 128;
    let xml_w = PROP_SIZE + COMPARE_SIZE + VAL_SIZE1 + VAL_SIZE2 - 112 - 52 + 12; // 448
    specs.push(ControlSpec {
        instance: "FX-34",
        line: 70913,
        kind: Kind::Input,
        var: "$IVALUEXML",
        rect: Rect::new(xml_x, dy, xml_w, 22),
        ..base
    });
    // $BTPROPSPOPUP "..." (70915–70917).
    {
        let text = pair("...");
        specs.push(ControlSpec {
            instance: "FX-35",
            line: 70915,
            kind: Kind::Button,
            var: "$BTPROPSPOPUP",
            text_en: text.0,
            text_de: text.1,
            rect: Rect::new(xml_x + xml_w + 4, dy, 32, 22),
            font: bold10,
            bg: COL_BACKCOLOR,
            ..base
        });
    }
    specs
}

// ---------------------------------------------------------------------------
// Inline WatchDog XPath subset + catalog search
// ---------------------------------------------------------------------------

fn split_arguments(inner: &str) -> Vec<&str> {
    let mut args = Vec::new();
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut start = 0usize;
    for (index, ch) in inner.char_indices() {
        if let Some(active) = quote {
            if ch == active {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                args.push(inner[start..index].trim());
                start = index + 1;
            }
            _ => {}
        }
    }
    args.push(inner[start..].trim());
    args
}

fn string_literal(text: &str) -> Option<String> {
    let text = text.trim();
    let bytes = text.as_bytes();
    if bytes.len() >= 2 {
        let first = bytes[0] as char;
        let last = bytes[bytes.len() - 1] as char;
        if (first == '\'' || first == '"') && first == last {
            return Some(
                text[1..text.len() - 1]
                    .replace("''", "'")
                    .replace("\"\"", "\""),
            );
        }
    }
    None
}

/// `csharp_inner_text`: concatenated descendant text/CDATA, ignoring
/// whitespace-only text nodes (WatchDog `CreateResult` semantics).
fn inner_text(document: &Document, node: NodeId) -> String {
    let mut text = String::new();
    match document.node_kind(node) {
        Some(NodeKind::Text) | Some(NodeKind::CData) => {
            text.push_str(&document.text_content(node).unwrap_or_default());
        }
        Some(NodeKind::Element) => {
            for descendant in document.descendants(node) {
                match document.node_kind(descendant) {
                    Some(NodeKind::Text) => {
                        let value = document.text_content(descendant).unwrap_or_default();
                        if !value.chars().all(|c| matches!(c, ' ' | '\t' | '\r' | '\n')) {
                            text.push_str(&value);
                        }
                    }
                    Some(NodeKind::CData) => {
                        text.push_str(&document.text_content(descendant).unwrap_or_default());
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    text
}

#[derive(Debug, Clone)]
enum StepKind {
    SelfNode,
    Parent,
    Wildcard,
    Name(String),
}

#[derive(Debug, Clone)]
struct Step {
    kind: StepKind,
    predicates: Vec<String>,
}

fn push_unique(out: &mut Vec<NodeId>, seen: &mut HashSet<NodeId>, node: NodeId) {
    if seen.insert(node) {
        out.push(node);
    }
}

fn split_path_segments(body: &str) -> Result<Vec<(bool, String)>, String> {
    let mut segments = Vec::new();
    let mut quote: Option<char> = None;
    let mut brackets = 0usize;
    let mut parens = 0usize;
    let mut pending_desc = false;
    let mut start = 0usize;
    let mut chars = body.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
        if let Some(active) = quote {
            if ch == active {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            '[' => brackets += 1,
            ']' => brackets = brackets.saturating_sub(1),
            '(' => parens += 1,
            ')' => parens = parens.saturating_sub(1),
            '/' if brackets == 0 && parens == 0 => {
                let segment = body[start..index].trim();
                if segment.is_empty() {
                    return Err(format!("empty path step near byte {index}"));
                }
                segments.push((pending_desc, segment.to_owned()));
                if chars.peek().is_some_and(|(_, next)| *next == '/') {
                    chars.next();
                    pending_desc = true;
                    start = index + 2;
                } else {
                    pending_desc = false;
                    start = index + 1;
                }
            }
            _ => {}
        }
    }
    let segment = body[start..].trim();
    if segment.is_empty() {
        return Err("path ends with '/'".to_owned());
    }
    segments.push((pending_desc, segment.to_owned()));
    Ok(segments)
}

fn parse_step(segment: &str) -> Result<Step, String> {
    let mut base_end = segment.len();
    let mut quote: Option<char> = None;
    let mut parens = 0usize;
    for (index, ch) in segment.char_indices() {
        if let Some(active) = quote {
            if ch == active {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            '(' => parens += 1,
            ')' => parens = parens.saturating_sub(1),
            '[' if parens == 0 => {
                base_end = index;
                break;
            }
            _ => {}
        }
    }
    let base = segment[..base_end].trim();
    let kind = match base {
        "." => StepKind::SelfNode,
        ".." => StepKind::Parent,
        "*" => StepKind::Wildcard,
        name if !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':')) =>
        {
            StepKind::Name(name.to_owned())
        }
        other => return Err(format!("unsupported path step {other:?}")),
    };
    let mut predicates = Vec::new();
    let mut rest = segment[base_end..].trim_start();
    while !rest.is_empty() {
        if !rest.starts_with('[') {
            return Err(format!("unexpected text after node test: {rest:?}"));
        }
        let mut depth = 0usize;
        let mut quote: Option<char> = None;
        let mut end = None;
        for (index, ch) in rest.char_indices() {
            if let Some(active) = quote {
                if ch == active {
                    quote = None;
                }
                continue;
            }
            match ch {
                '\'' | '"' => quote = Some(ch),
                '[' => depth += 1,
                ']' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        end = Some(index);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(end) = end else {
            return Err("unterminated predicate '['".to_owned());
        };
        let content = rest[1..end].trim();
        if content.is_empty() {
            return Err("empty predicate".to_owned());
        }
        predicates.push(content.to_owned());
        rest = rest[end + 1..].trim_start();
    }
    Ok(Step { kind, predicates })
}

/// Evaluate a relative/absolute XPath expression in the WatchDog subset used
/// by the filter catalogue (`Values//InputAmountUpgrade/Item//Product`,
/// `*/../../Template`, `../../Asset[./Template[contains(., 'Ship')]]/…`).
fn select_nodes(
    document: &Document,
    context: NodeId,
    expression: &str,
) -> Result<Vec<NodeId>, String> {
    let expr = expression.trim();
    if expr.is_empty() {
        return Err("empty expression".to_owned());
    }
    let (absolute, first_desc, rest) = if let Some(rest) = expr.strip_prefix("//") {
        (true, true, rest)
    } else if let Some(rest) = expr.strip_prefix('/') {
        (true, false, rest)
    } else {
        (false, false, expr)
    };
    let segments = split_path_segments(rest)?;
    if segments.is_empty() {
        return Err("path has no steps".to_owned());
    }
    let mut current: Vec<NodeId> = if absolute {
        vec![document.root()]
    } else {
        vec![context]
    };
    for (index, (segment_desc, segment)) in segments.iter().enumerate() {
        let descendant = if index == 0 {
            first_desc
        } else {
            *segment_desc
        };
        let step = parse_step(segment)?;
        let expanded: Vec<NodeId> = if descendant {
            let mut set = Vec::new();
            let mut seen = HashSet::new();
            for &node in &current {
                push_unique(&mut set, &mut seen, node);
                for child in document.descendants(node) {
                    push_unique(&mut set, &mut seen, child);
                }
            }
            set
        } else {
            current
        };
        let mut candidates: Vec<NodeId> = Vec::new();
        let mut seen = HashSet::new();
        for node in expanded {
            match &step.kind {
                StepKind::SelfNode => push_unique(&mut candidates, &mut seen, node),
                StepKind::Parent => {
                    if let Some(parent) = document.parent(node) {
                        push_unique(&mut candidates, &mut seen, parent);
                    }
                }
                StepKind::Wildcard => {
                    for child in document.child_elements(node) {
                        push_unique(&mut candidates, &mut seen, child);
                    }
                }
                StepKind::Name(name) => {
                    for child in document.children_named(node, name) {
                        push_unique(&mut candidates, &mut seen, child);
                    }
                }
            }
        }
        for predicate in &step.predicates {
            let size = candidates.len();
            let mut kept = Vec::new();
            for (position, &node) in candidates.iter().enumerate() {
                if evaluate_predicate(document, node, position + 1, size, predicate)? {
                    kept.push(node);
                }
            }
            candidates = kept;
        }
        current = candidates;
        if current.is_empty() {
            break;
        }
    }
    Ok(current)
}

fn relative_values(
    document: &Document,
    context: NodeId,
    path: &str,
) -> Result<Vec<String>, String> {
    let path = path.trim();
    if path == "." || path.is_empty() {
        return Ok(vec![inner_text(document, context)]);
    }
    let nodes = select_nodes(document, context, path)?;
    Ok(nodes
        .into_iter()
        .map(|node| inner_text(document, node))
        .collect())
}

/// Predicate evaluator for the catalogue subset: `[1]`, `[last()]`,
/// `[contains(., 'x')]`, `[contains(path, 'x')]`,
/// `[path contains(., 'x')]` (sugar used by `Asset[Template contains(., 'Ship')]`)
/// and `[path = 'x']` / `[path != 'x']`.
fn evaluate_predicate(
    document: &Document,
    node: NodeId,
    position: usize,
    size: usize,
    predicate: &str,
) -> Result<bool, String> {
    let expr = predicate.trim();
    if let Ok(number) = expr.parse::<usize>() {
        return Ok(number == position);
    }
    if expr == "last()" {
        return Ok(position == size);
    }
    // A nested path with predicates (`./Template[contains(., 'Ship')]`,
    // `Template[contains(., 'Ship')]`) is true when it selects any node.
    if has_top_level_bracket(expr) {
        return Ok(!select_nodes(document, node, expr)?.is_empty());
    }
    // `path contains(., 'x')` sugar (70800-style AutoIt/hand-written path).
    if let Some(open) = expr.find("contains(")
        && open > 0
        && expr.ends_with(')')
        && !expr.starts_with("contains(")
    {
        let left_path = expr[..open].trim();
        let call = &expr[open..];
        let inner = &call["contains(".len()..call.len() - 1];
        let args = split_arguments(inner);
        if args.len() == 2 {
            let needle = string_literal(args[1])
                .ok_or_else(|| format!("unsupported contains() argument {:?}", args[1]))?;
            let contexts: Vec<NodeId> = if left_path.is_empty() || left_path == "." {
                vec![node]
            } else {
                select_nodes(document, node, left_path)?
            };
            let subject = args[0].trim();
            for context in contexts {
                for value in relative_values(document, context, subject)? {
                    if value.contains(&needle) {
                        return Ok(true);
                    }
                }
            }
            return Ok(false);
        }
        return Err(format!("unsupported predicate {expr:?}"));
    }
    if let Some(inner) = expr
        .strip_prefix("contains(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let args = split_arguments(inner);
        if args.len() == 2 {
            let needle = string_literal(args[1])
                .ok_or_else(|| format!("unsupported contains() argument {:?}", args[1]))?;
            for value in relative_values(document, node, args[0])? {
                if value.contains(&needle) {
                    return Ok(true);
                }
            }
            return Ok(false);
        }
        return Err(format!("unsupported predicate {expr:?}"));
    }
    // Top-level `=` / `!=` comparison.
    if let Some((left, operator, right)) = split_comparison(expr) {
        let expected = string_literal(right)
            .ok_or_else(|| format!("unsupported comparison operand {:?}", right))?;
        let values = relative_values(document, node, left)?;
        return Ok(match operator {
            "=" => values.iter().any(|value| value.trim() == expected),
            "!=" => values.iter().all(|value| value.trim() != expected),
            _ => false,
        });
    }
    Err(format!("unsupported predicate {expr:?}"))
}

/// Whether `expr` contains a `[` outside quotes and parentheses (a nested
/// path with a predicate).
fn has_top_level_bracket(expr: &str) -> bool {
    let mut quote: Option<char> = None;
    let mut parens = 0usize;
    for ch in expr.chars() {
        if let Some(active) = quote {
            if ch == active {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            '(' => parens += 1,
            ')' => parens = parens.saturating_sub(1),
            '[' if parens == 0 => return true,
            _ => {}
        }
    }
    false
}

fn split_comparison(expr: &str) -> Option<(&str, &str, &str)> {
    let mut quote: Option<char> = None;
    let mut parens = 0usize;
    let bytes = expr.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        let ch = bytes[index] as char;
        if let Some(active) = quote {
            if ch == active {
                quote = None;
            }
            index += 1;
            continue;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            '(' => parens += 1,
            ')' => parens = parens.saturating_sub(1),
            '!' if parens == 0 && bytes.get(index + 1) == Some(&b'=') => {
                return Some((expr[..index].trim(), "!=", expr[index + 2..].trim()));
            }
            '=' if parens == 0 => {
                return Some((expr[..index].trim(), "=", expr[index + 1..].trim()));
            }
            _ => {}
        }
        index += 1;
    }
    None
}

/// WatchDog template groups (`G_ALL_*`, `group_templates`).
fn group_templates(command: &str) -> Option<Vec<&'static str>> {
    const PRODUCTS: &[&str] = &["Product"];
    const FARMS: &[&str] = &[
        "FarmBuilding",
        "FreeAreaBuilding",
        "HeavyFreeAreaBuilding",
        "FreeAreaRecipeBuilding",
        "FarmBuilding_Arctic",
        "HeavyFreeAreaBuilding_Arctic",
        "FreeAreaBuilding_Arctic",
    ];
    const FACTORIES: &[&str] = &[
        "FactoryBuilding7",
        "FactoryBuilding7_Arctic",
        "HeavyFactoryBuilding",
        "SlotFactoryBuilding7",
        "SlotFactoryBuilding7_Arctic",
        "FactoryBuilding7_BuildPermit",
    ];
    const ITEMS: &[&str] = &[
        "GuildhouseItem",
        "HarborOfficeItem",
        "ShipSpecialist",
        "TownhallItem",
        "VehicleItem",
        "CultureItem",
        "QuestItem",
        "ItemSpecialAction",
    ];
    const VEHICLES: &[&str] = &["TradeShip", "AirShip", "TradeShipPermit", "WarShip"];
    const PUBLIC: &[&str] = &[
        "PowerplantBuilding",
        "PublicServiceBuilding",
        "PublicServiceBuildingWithBus",
        "CityInstitutionBuilding",
        "CityInstitutionBuilding_Africa",
        "CultureBuilding",
        "HarborDepot",
        "HarborLandingStage7",
        "HarborLandingStage7_BuildPermit",
        "DocklandStorageModule",
        "HarborWarehouse7",
        "Warehouse",
        "Guildhouse",
        "Heater_Arctic",
        "Market",
    ];
    const SKINS: &[&str] = &["Skin"];
    let mut values: Vec<&'static str> = Vec::new();
    match command {
        "*" => {
            values.extend_from_slice(PRODUCTS);
            values.extend_from_slice(FARMS);
            values.extend_from_slice(FACTORIES);
            values.extend_from_slice(ITEMS);
            values.extend_from_slice(VEHICLES);
            values.extend_from_slice(PUBLIC);
            values.extend_from_slice(SKINS);
        }
        ";Product" => values.extend_from_slice(PRODUCTS),
        ";Farm" => values.extend_from_slice(FARMS),
        ";Factory" => values.extend_from_slice(FACTORIES),
        ";Item" => values.extend_from_slice(ITEMS),
        ";Vehicle" => values.extend_from_slice(VEHICLES),
        ";Public" => values.extend_from_slice(PUBLIC),
        ";Skin" => values.extend_from_slice(SKINS),
        _ => return None,
    }
    Some(values)
}

/// WatchDog `CreateResult` comparison operator (`parse_comparison`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Comparison {
    IsTrue,
    IsFalse,
    Contains,
    DoesNotContain,
    IsEqualTo,
    IsNotEqualTo,
    GreaterThan,
    LesserThan,
}

impl Comparison {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "is true" => Some(Self::IsTrue),
            "is false" => Some(Self::IsFalse),
            "contains" => Some(Self::Contains),
            "does not contain" => Some(Self::DoesNotContain),
            "is equal to" => Some(Self::IsEqualTo),
            "is not equal to" => Some(Self::IsNotEqualTo),
            "greater than" => Some(Self::GreaterThan),
            "lesser than" => Some(Self::LesserThan),
            _ => None,
        }
    }

    fn is_negative(self) -> bool {
        matches!(self, Self::DoesNotContain | Self::IsNotEqualTo)
    }
}

/// One matching asset returned by the search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterHit {
    pub guid: String,
    /// `TEXTFORID(guid)` with the WatchDog `"name"` fallback for the result
    /// line.
    pub name: String,
    /// WatchDog result line `GUID [Name].xml`.
    pub file_name: String,
}

/// Execute the WatchDog `CreateResult` filter on `document`:
/// `command` is `*` or `;Product`…`;Skin`, `xpath` is the `Values//…`
/// expression, `value`/`comparison` the filter value and operator.
pub fn run_filter_search(
    document: &Document,
    texts: &GameTexts,
    command: &str,
    xpath: &str,
    value: &str,
    comparison: &str,
) -> Result<Vec<FilterHit>, String> {
    let templates =
        group_templates(command).ok_or_else(|| format!("unknown filter group {command:?}"))?;
    let comparison = Comparison::parse(comparison)
        .ok_or_else(|| format!("unsupported comparison {comparison:?}"))?;
    let needle = value.to_lowercase();
    let wanted: HashSet<&str> = templates.iter().copied().collect();
    let root = document
        .root_element()
        .ok_or("document has no root element")?;
    let mut assets = Vec::new();
    if document.name(root) == Some("Asset") {
        assets.push(root);
    }
    assets.extend(document.descendants_named(root, "Asset"));
    let mut hits = Vec::new();
    for node in assets {
        let matches_template = document
            .children_named(node, "Template")
            .any(|child| wanted.contains(inner_text(document, child).as_str()));
        if !matches_template {
            continue;
        }
        let guid = document
            .find_path(node, &["Values", "Standard", "GUID"])
            .map(|guid_node| inner_text(document, guid_node))
            .ok_or("asset has no Values/Standard/GUID")?;
        let selected = select_nodes(document, node, xpath)?;
        let mut positive_match = false;
        let mut negative_violation = false;
        for item in selected {
            let inner = inner_text(document, item);
            if inner.is_empty() {
                continue;
            }
            match comparison {
                Comparison::IsTrue => {
                    if inner == "1" {
                        positive_match = true;
                    }
                }
                Comparison::IsFalse => {
                    if inner == "0" {
                        positive_match = true;
                    }
                }
                Comparison::Contains => {
                    if inner.to_lowercase().contains(&needle) {
                        positive_match = true;
                    }
                }
                Comparison::DoesNotContain => {
                    if inner.to_lowercase().contains(&needle) {
                        negative_violation = true;
                    }
                }
                Comparison::IsEqualTo => {
                    if inner.to_lowercase() == needle {
                        positive_match = true;
                    }
                }
                Comparison::IsNotEqualTo => {
                    if inner.to_lowercase() == needle {
                        negative_violation = true;
                    }
                }
                Comparison::GreaterThan => {
                    if let (Ok(left), Ok(right)) =
                        (inner.trim().parse::<i32>(), value.trim().parse::<i32>())
                        && left > right
                    {
                        positive_match = true;
                    }
                }
                Comparison::LesserThan => {
                    if let (Ok(left), Ok(right)) =
                        (inner.trim().parse::<i32>(), value.trim().parse::<i32>())
                        && left < right
                    {
                        positive_match = true;
                    }
                }
            }
        }
        let matched = if comparison.is_negative() {
            !negative_violation
        } else {
            positive_match
        };
        if matched {
            let mut name = texts.text_for_id(&guid);
            if name.is_empty() {
                name = "name".to_owned();
            }
            hits.push(FilterHit {
                file_name: format!("{guid} [{name}].xml"),
                guid,
                name,
            });
        }
    }
    Ok(hits)
}

/// `EDITORFROMTEMPLATE(MODGETTEMPLATE(guid))` over the port's WatchDog
/// template groups (all seven search groups, including Skin), mirroring
/// [`run_filter_search`].
fn is_editor_template(template: &str) -> bool {
    group_templates("*").is_some_and(|templates| templates.contains(&template))
}

/// Build the `_gFilterObjects/xml.list` lines for a search result
/// (QUICKFILTER 46473–46479 / FILTERXML 71127): `GUID [TEXTFORID].xml` for
/// every hit whose asset template belongs to an editor group
/// (`EDITORFROMTEMPLATE(MODGETTEMPLATE(guid))`), plus — when
/// `global_search` mirrors `$G_GLOBAL_SEARCH = 1` — non-editor assets whose
/// `TEXTFORID` differs from the GUID (`TEXTFORID(guid) <> guid`). Entries
/// without text keep the `"name"` fallback used by [`run_filter_search`].
pub fn filter_result_lines(
    loaded: Option<&LoadedCatalog>,
    texts: &GameTexts,
    hits: &[FilterHit],
    global_search: bool,
) -> Vec<String> {
    let mut lines = Vec::with_capacity(hits.len());
    for hit in hits {
        let guid = hit.guid.trim();
        if guid.is_empty() {
            continue;
        }
        let template = loaded
            .and_then(|loaded| {
                loaded
                    .catalog
                    .assets
                    .iter()
                    .find(|asset| asset.guid.trim() == guid)
            })
            .map(|asset| asset.template.as_str())
            .unwrap_or("");
        let editor_template = is_editor_template(template);
        let text = texts.text_for_id(guid);
        let has_custom_text = !text.is_empty() && text != guid;
        if !editor_template && !(global_search && has_custom_text) {
            continue;
        }
        let display = if text.is_empty() {
            if hit.name.is_empty() {
                "name".to_owned()
            } else {
                hit.name.clone()
            }
        } else {
            text
        };
        lines.push(format!("{guid} [{display}].xml"));
    }
    lines
}

/// Writable sandbox path of the FilterXML result cache:
/// `<quickload_work_root>/EditorFiles/_gFilterObjects/xml.list`
/// ([`quickload_work_root`]). The shipped `ModTool_5.5/EditorFiles` tree is
/// never written.
pub fn filter_result_list_path(resources: &Resources) -> PathBuf {
    quickload_work_root(resources)
        .join("EditorFiles")
        .join("_gFilterObjects")
        .join("xml.list")
}

/// Write `lines` to [`filter_result_list_path`] with `FileWriteLine` CRLF
/// line endings (overwriting the file) and return the written path.
pub fn write_filter_result_list(
    resources: &Resources,
    lines: &[String],
) -> Result<PathBuf, String> {
    let path = filter_result_list_path(resources);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    let mut text = lines.join("\r\n");
    if !text.is_empty() {
        text.push_str("\r\n");
    }
    fs::write(&path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    Ok(path)
}

/// Parse a `QUICKLOAD` result string into GUIDs in order: mode 1 returns
/// `name->guid` entries, mode 0 returns bare GUIDs, and multi-selection joins
/// entries with `;` (46918–46956). Empty entries are ignored.
pub fn parse_filter_result_guids(result: &str) -> Vec<String> {
    result
        .split(';')
        .filter_map(|entry| {
            let entry = entry.trim();
            if entry.is_empty() {
                return None;
            }
            let guid = entry
                .rsplit_once("->")
                .map(|(_, guid)| guid)
                .unwrap_or(entry)
                .trim();
            if guid.is_empty() {
                None
            } else {
                Some(guid.to_owned())
            }
        })
        .collect()
}

/// First GUID of a `QUICKLOAD` result string (`$RES`; `None` when empty /
/// cancelled).
pub fn parse_filter_result_guid(result: &str) -> Option<String> {
    parse_filter_result_guids(result).into_iter().next()
}

/// Default search-result picker (FILTERXML 71126–71139 / QUICKFILTER
/// 46469–46484): write the sandbox `_gFilterObjects/xml.list` for `hits`,
/// then open the ported `QuickLoad` on `#_gFilter` (tag 0, mode 1
/// `name->guid`, preview strip enabled like `$DO_SHOWPREVIEW = 1`) with the
/// sandbox `EditorFiles` root and return the chosen GUID. `hook` is the
/// `pick_quickload_preview_with` test/automation seam.
#[allow(clippy::too_many_arguments)]
pub fn pick_filter_result_with<F>(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    loaded: Option<&LoadedCatalog>,
    texts: &GameTexts,
    hits: &[FilterHit],
    global_search: bool,
    hook: F,
) -> Result<Option<String>, String>
where
    F: FnMut(&mut QuickLoad, &QuickLoadEnv<'_>) -> bool,
{
    let lines = filter_result_lines(loaded, texts, hits, global_search);
    write_filter_result_list(resources, &lines)?;
    let editor_files = quickload_work_root(resources).join("EditorFiles");
    let result = pick_quickload_preview_with(
        parent,
        lang,
        resources,
        Some(editor_files.as_path()),
        loaded,
        texts,
        "#_gFilter",
        0,
        1,
        "",
        hook,
    )?;
    Ok(result.and_then(|text| parse_filter_result_guid(&text)))
}

/// Blocking default search-result picker without a test hook; see
/// [`pick_filter_result_with`].
#[allow(clippy::too_many_arguments)]
pub fn pick_filter_result(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    loaded: Option<&LoadedCatalog>,
    texts: &GameTexts,
    hits: &[FilterHit],
    global_search: bool,
) -> Result<Option<String>, String> {
    pick_filter_result_with(
        parent,
        lang,
        resources,
        loaded,
        texts,
        hits,
        global_search,
        |_, _| false,
    )
}

/// `FINDASSET($CURTEXT, $ODICTVALIDASSETS)` (70669–70710) over the loaded
/// catalog: `StringLen($CURTEXT) > 1` and a case-insensitive substring match
/// of the GUID or the `TEXTFORID` name.
fn find_valid_assets(
    loaded: Option<&LoadedCatalog>,
    texts: &GameTexts,
    query: &str,
) -> Vec<(String, String)> {
    let mut results = Vec::new();
    if query.chars().count() <= 1 {
        return results;
    }
    let Some(loaded) = loaded else {
        return results;
    };
    let needle = query.to_lowercase();
    let mut seen = HashSet::new();
    for asset in &loaded.catalog.assets {
        let guid = asset.guid.trim();
        if guid.is_empty() || !seen.insert(guid.to_owned()) {
            continue;
        }
        let name = texts.text_for_id(guid);
        if guid.to_lowercase().contains(&needle) || name.to_lowercase().contains(&needle) {
            results.push((guid.to_owned(), name));
        }
    }
    results
}

// ---------------------------------------------------------------------------
// Options / result types
// ---------------------------------------------------------------------------

/// `$G_FLT_PROPERTY`, `$G_FLT_COMMAND`, `$G_FLT_VALUE`, `$G_FLT_VALUEXML`
/// (38319–38323).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterXmlSettings {
    pub property: i32,
    pub command: i32,
    pub value: String,
    pub value_xml: String,
}

impl Default for FilterXmlSettings {
    fn default() -> Self {
        Self {
            property: 0,
            command: 0,
            // `Global $G_FLT_VALUE = 0` is written into $IVALUE with
            // GUICtrlSetData (70932) -> "0".
            value: "0".to_owned(),
            value_xml: String::new(),
        }
    }
}

/// Return value of [`filter_xml`] / [`FilterXmlDialog::result`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterXmlResult {
    /// `Return 1` (71138): a matching asset was chosen (`$RES`); the caller
    /// should run `LOADOBJECT(guid)`.
    OpenAsset(String),
    /// `Return IMPORTOBJECT()` (71105): the global "Import" button.
    ImportObject,
    /// `Return 0` (71283) / Esc / window close.
    Cancelled,
}

/// `QUICKLOAD("", filter, tag, mode, …)` replacement callback.
pub type QuickLoadFn<'a> = &'a dyn Fn(&str, i32, i32) -> Option<String>;
/// `YESNO("", GT("Are you sure?")) = $ANSYES` replacement callback.
pub type ConfirmFn<'a> = &'a dyn Fn(&str) -> bool;
/// `GETUSERVALUE(Name|Type, …, default_name|default_type, …)` replacement
/// callback for "Save preset": receives the defaults, returns `(name, type)`.
pub type PresetPromptFn<'a> = &'a dyn Fn(&str, &str) -> Option<(String, String)>;
/// `LOADOBJECT($RES)` hook called when a search result is chosen.
pub type LoadObjectFn<'a> = &'a dyn Fn(&str) -> bool;
/// Chooses one GUID from a list of search hits (or GUID candidates for
/// `$BTMULTICHOOSE` with several matches); `None` = cancelled.
pub type SelectResultFn<'a> = &'a dyn Fn(&[FilterHit]) -> Option<String>;
/// `IMPORTOBJECT()` hook for `$BTQUICK`.
pub type ImportObjectFn<'a> = &'a dyn Fn() -> bool;

/// Inputs of [`FilterXmlDialog::open`] / [`filter_xml`].
pub struct FilterXmlOptions<'a> {
    /// Writable copy of `res/filter_all.txt` (created from the shipped
    /// resource when absent).
    pub presets_file: &'a Path,
    /// Writable copy of `res/filter_all.Backup` used by "Restore presets"
    /// (created from the shipped resource when absent).
    pub presets_backup_file: &'a Path,
    /// Loaded catalog DOM for search + live GUID lookup.
    pub loaded: Option<&'a LoadedCatalog>,
    /// `TEXTFORID` dictionary.
    pub texts: &'a GameTexts,
    /// Initial `$G_FLT_*` globals.
    pub initial: FilterXmlSettings,
    /// `QUICKLOAD("", filter, tag, mode, …)` replacement; see [`QuickLoadFn`].
    pub quickload: Option<QuickLoadFn<'a>>,
    /// `$G_GLOBAL_SEARCH` (38319–38323/39581, default `0`): when `true`, the
    /// `_gFilterObjects/xml.list` builder also keeps non-editor-template
    /// assets whose `TEXTFORID` differs from the GUID (46476).
    pub global_search: bool,
    /// Confirm hook; see [`ConfirmFn`].
    pub confirm: Option<ConfirmFn<'a>>,
    /// Save-preset prompt; see [`PresetPromptFn`].
    pub preset_prompt: Option<PresetPromptFn<'a>>,
    /// `LOADOBJECT($RES)` hook; see [`LoadObjectFn`].
    pub load_object: Option<LoadObjectFn<'a>>,
    /// Search-result / multi-candidate chooser; see [`SelectResultFn`].
    pub select_result: Option<SelectResultFn<'a>>,
    /// `IMPORTOBJECT()` hook; see [`ImportObjectFn`].
    pub import_object: Option<ImportObjectFn<'a>>,
}

impl<'a> FilterXmlOptions<'a> {
    /// Options with default `$G_FLT_*` values and no callbacks.
    pub fn new(
        presets_file: &'a Path,
        presets_backup_file: &'a Path,
        loaded: Option<&'a LoadedCatalog>,
        texts: &'a GameTexts,
    ) -> Self {
        Self {
            presets_file,
            presets_backup_file,
            loaded,
            texts,
            initial: FilterXmlSettings::default(),
            quickload: None,
            global_search: false,
            confirm: None,
            preset_prompt: None,
            load_object: None,
            select_result: None,
            import_object: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Small Win32 helpers for the inner ComboBox of a ComboBoxEx
// ---------------------------------------------------------------------------

/// Read an item text from the inner `ComboBox` of a `ComboBoxEx32`
/// (`CB_GETLBTEXT`), used to align metadata/raw commands with the items the
/// combo actually displays (deviation 2).
fn comboex_item_text(form: &NativeForm, var: &str, index: usize) -> Option<String> {
    let hwnd = form.hwnd_by_var(var)?;
    let combo = unsafe { GetWindow(hwnd, GW_CHILD) };
    if combo.is_null() {
        return None;
    }
    let length = unsafe { SendMessageW(combo, CB_GETLBTEXTLEN, index, 0) };
    if length < 0 {
        return None;
    }
    let mut buffer = vec![0u16; length as usize + 1];
    let copied = unsafe { SendMessageW(combo, CB_GETLBTEXT, index, buffer.as_mut_ptr() as isize) };
    if copied < 0 {
        return None;
    }
    Some(String::from_utf16_lossy(
        &buffer[..(copied as usize).min(buffer.len())],
    ))
}

fn comboex_count_inner(form: &NativeForm, var: &str) -> usize {
    let Some(hwnd) = form.hwnd_by_var(var) else {
        return 0;
    };
    let combo = unsafe { GetWindow(hwnd, GW_CHILD) };
    if combo.is_null() {
        return 0;
    }
    let count = unsafe { SendMessageW(combo, CB_GETCOUNT, 0, 0) };
    count.max(0) as usize
}

/// Reorder `entries` into the actual item order displayed by the
/// `ComboBoxEx` (matched by translated display text; falls back to the
/// original position for duplicates).
fn order_entries_like_combo(
    form: &NativeForm,
    var: &str,
    entries: &[FilterProperty],
    lang: Lang,
) -> Vec<FilterProperty> {
    let mut used = vec![false; entries.len()];
    let mut ordered = Vec::with_capacity(entries.len());
    let count = comboex_count_inner(form, var);
    for index in 0..count {
        let Some(text) = comboex_item_text(form, var, index) else {
            continue;
        };
        let mut found = None;
        for (candidate, entry) in entries.iter().enumerate() {
            if !used[candidate] && translate(lang, &entry.name) == text {
                found = Some(candidate);
                break;
            }
        }
        if let Some(candidate) = found {
            used[candidate] = true;
            ordered.push(entries[candidate].clone());
        } else if let Some(entry) = entries.get(index)
            && !used[index]
        {
            used[index] = true;
            ordered.push(entry.clone());
        }
    }
    // Any entries the combo did not report keep their file order.
    for (index, entry) in entries.iter().enumerate() {
        if !used[index] {
            ordered.push(entry.clone());
        }
    }
    ordered
}

// ---------------------------------------------------------------------------
// Dialog
// ---------------------------------------------------------------------------

/// Non-blocking `FILTERXML` dialog core.
pub struct FilterXmlDialog<'a> {
    pub form: NativeForm,
    pub parent: HWND,
    pub lang: Lang,
    resources: &'a Resources,
    options: &'a FilterXmlOptions<'a>,
    presets: FilterPresets,
    /// `$DISPMODE` (70839): initial 7 ("All").
    pub display_mode: i32,
    /// `$USED`/`$USEDXML`/`$USEDTYPE` entries aligned with the displayed
    /// `$CBPROPERTY` items (actual combo order, deviation 2).
    pub entries: Vec<FilterProperty>,
    /// `$CMDSTRING` (`*` or `;Product`…`;Skin`).
    pub command_string: String,
    /// `$CURTYPE`: 0 text, 1 int, 2 bool, 3 guid.
    pub cur_type: i32,
    /// `$CURRENTMODE`: 1 for GUID properties.
    pub current_mode: i32,
    /// `$SELECTEDCOMMANDS` (raw English command names).
    pub commands: &'static [&'static str],
    /// `$G_FLT_*` globals (updated like the source at search/preset time).
    pub settings: FilterXmlSettings,
    /// `$ODICTRESULT` candidate GUIDs and names from the live lookup.
    pub candidates: Vec<String>,
    pub candidate_names: Vec<String>,
    /// `$DB` foreground colour state (grey for text/int/bool, black for GUID),
    /// applied through `NativeForm::set_fg_color_var`.
    pub db_grey: bool,
    /// Tooltips applied by the live lookup (`GUICtrlSetTip`,
    /// 71052/71055/71064/71067), mirrored onto the native controls with
    /// `NativeForm::ensure_tip`.
    pub value_tooltip: String,
    pub label_tooltip: String,
    /// Matching assets of the last search.
    pub hits: Vec<FilterHit>,
    pub result: FilterXmlResult,
    pub done: bool,
    old_value: String,
    old_value_label: String,
    notice: Option<String>,
    info: Option<String>,
}

impl<'a> FilterXmlDialog<'a> {
    /// Create the dialog: load/seed the preset copy, build the runtime
    /// control table, initialise `$CBPROPERTY`/`$CBCOMMAND`/`$IVALUE`/
    /// `$IVALUEXML` and apply the initial property selection (70832–70941).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &'a Resources,
        options: &'a FilterXmlOptions<'a>,
    ) -> Result<Self, String> {
        seed_presets(resources, options.presets_file)?;
        let presets = FilterPresets::load(options.presets_file)?;
        let specs: &'static [ControlSpec] = Box::leak(filter_xml_specs().into_boxed_slice());
        let menus: &'static [MenuSpec] = form_data_extra::form("F54")
            .map(|spec| spec.menus)
            .ok_or("F54 FILTERXML spec missing")?;
        let window = WindowSpec {
            title: "",
            width: FILTER_WIDTH,
            height: FILTER_HEIGHT,
            style: 0x8000_0000,   // $WS_POPUP
            exstyle: 0x0008_0000, // $WS_EX_LAYERED
            color_key: 0x00FF_00FF,
            background: COL_BACKCOLOR as u32,
            function: "FILTERXML",
            source_line: 70832,
        };
        let owner = live_parent(parent);
        let form = NativeForm::create(
            &window,
            specs,
            menus,
            resources,
            lang,
            CreateOptions {
                position: None,
                owner,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: owner
                    .map(|_| ((MAIN_W - FILTER_WIDTH) / 2, (MAIN_H - FILTER_HEIGHT) / 2)),
            },
        )?;
        let mut dialog = Self {
            form,
            parent,
            lang,
            resources,
            options,
            presets,
            display_mode: 7,
            entries: Vec::new(),
            command_string: "*".to_owned(),
            cur_type: 0,
            current_mode: 0,
            commands: &TEXT_COMMANDS,
            settings: options.initial.clone(),
            candidates: Vec::new(),
            candidate_names: Vec::new(),
            db_grey: false,
            value_tooltip: String::new(),
            label_tooltip: String::new(),
            hits: Vec::new(),
            result: FilterXmlResult::Cancelled,
            done: false,
            old_value: String::new(),
            old_value_label: String::new(),
            notice: None,
            info: None,
        };
        // Initial FILLCOMBO for $DISPMODE = 7 (70929–70937).
        let raw = dialog.presets.entries_for(dialog.display_mode);
        dialog.command_string = mode_command(dialog.display_mode).to_owned();
        dialog.fill_property_combo(raw);
        if !dialog.entries.is_empty() {
            let property = if dialog.settings.property >= 0
                && (dialog.settings.property as usize) < dialog.entries.len()
            {
                dialog.settings.property
            } else {
                0
            };
            dialog.form.comboex_select("$CBPROPERTY", property as usize);
        }
        dialog.form.set_text("$IVALUE", &dialog.settings.value);
        dialog
            .form
            .set_text("$IVALUEXML", &dialog.settings.value_xml);
        // `$IDDBLCLK = -330` (70947): apply the initial property selection
        // before the loop starts.
        dialog.refresh_property();
        dialog.form.show();
        dialog.form.foreground();
        dialog.form.set_focus_var("$IVALUE");
        Ok(dialog)
    }

    /// Pending error notice (invalid XML/XPath, preset failures), shown by
    /// [`Self::run`] and inspectable by non-blocking callers/tests.
    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    /// Pending transient info message (`SHOWINFOMSG` equivalent: "No matching
    /// assets.", "Success."); never blocks.
    pub fn take_info(&mut self) -> Option<String> {
        self.info.take()
    }

    /// Foreground colour the original applied to `$DB` (70998/71016/71032):
    /// grey 10526880 for `text`/`int`/`bool`, black 0 for `guid`. The colour is
    /// applied to the label with `NativeForm::set_fg_color_var("$DB", …)` and
    /// exposed here for callers/tests.
    pub fn db_color(&self) -> i32 {
        if self.db_grey { DB_GREY } else { DB_BLACK }
    }

    /// Track and repaint `$DB` with [`Self::db_color`] (`GUICtrlSetColor($DB,
    /// …)`, 70998/71016/71032).
    fn set_db_grey(&mut self, grey: bool) {
        self.db_grey = grey;
        self.form
            .set_fg_color_var("$DB", Some(self.db_color() as u32));
    }

    /// Track and apply the `$IVALUE` tooltip (`GUICtrlSetTip`, 71064/71067).
    fn set_value_tooltip(&mut self, text: &str) {
        if self.value_tooltip != text {
            self.value_tooltip.clear();
            self.value_tooltip.push_str(text);
            self.form.ensure_tip("$IVALUE", text);
        }
    }

    /// Track and apply the `$IVALUELABEL` tooltip (`GUICtrlSetTip`,
    /// 71052/71055).
    fn set_label_tooltip(&mut self, text: &str) {
        if self.label_tooltip != text {
            self.label_tooltip.clear();
            self.label_tooltip.push_str(text);
            self.form.ensure_tip("$IVALUELABEL", text);
        }
    }

    /// Display the `$CBPROPERTY` items for `raw` and reorder
    /// [`Self::entries`] to the actual combo item order (deviation 2).
    fn fill_property_combo(&mut self, raw: Vec<FilterProperty>) {
        let labels: Vec<String> = raw
            .iter()
            .map(|entry| translate(self.lang, &entry.name))
            .collect();
        self.form.comboex_set_items("$CBPROPERTY", &labels, Some(0));
        self.entries = order_entries_like_combo(&self.form, "$CBPROPERTY", &raw, self.lang);
    }

    /// Fill `$CBCOMMAND` with the translated `commands` and select index 0
    /// (70989–70994 etc.).
    fn fill_commands(&mut self) {
        let items: Vec<String> = self
            .commands
            .iter()
            .map(|command| translate(self.lang, command))
            .collect();
        self.form.comboex_set_items("$CBCOMMAND", &items, Some(0));
        self.settings.command = 0;
    }

    /// Raw English command for the current `$CBCOMMAND` selection: the
    /// displayed item text is read back and mapped to its raw command name
    /// (deviation 2); the array index is the fallback.
    pub fn selected_command(&self) -> Option<&'static str> {
        let index = self.form.comboex_selected("$CBCOMMAND")?;
        if let Some(display) = comboex_item_text(&self.form, "$CBCOMMAND", index) {
            for command in self.commands {
                if translate(self.lang, command) == display {
                    return Some(command);
                }
            }
        }
        self.commands.get(index).copied()
    }

    /// Property-change branch (`$IDDBLCLK = -330`, 70963–71034).
    pub fn refresh_property(&mut self) {
        let Some(index) = self.form.comboex_selected("$CBPROPERTY") else {
            return;
        };
        let Some(entry) = self.entries.get(index).cloned() else {
            return;
        };
        self.settings.property = index as i32;
        self.form
            .set_text("$VALDESC", &translate(self.lang, &entry.name));
        self.form.set_text("$IVALUEXML", &entry.xml_path);
        let control_type = entry.kind.to_lowercase();
        let first = control_type.split('_').next().unwrap_or("");
        match first {
            "int" | "text" => {
                let is_int = first == "int";
                self.form.set_text(
                    "$VALLABEL",
                    &translate(self.lang, if is_int { "Number" } else { "Text" }),
                );
                self.cur_type = if is_int { 1 } else { 0 };
                self.current_mode = 0;
                self.commands = if is_int {
                    &INT_COMMANDS
                } else {
                    &TEXT_COMMANDS
                };
                self.fill_commands();
                self.form.set_enabled_var("$IVALUE", true);
                self.form.set_text("$IVALUELABEL", "");
                self.form.set_enabled_var("$IVALUELABEL", false);
                self.set_db_grey(true);
                self.form.set_visible_var("$BTMULTICHOOSE", false);
            }
            "bool" => {
                self.cur_type = 2;
                self.current_mode = 0;
                self.form
                    .set_text("$VALLABEL", &translate(self.lang, "Boolean"));
                self.commands = &BOOL_COMMANDS;
                self.fill_commands();
                self.form.set_text("$IVALUE", "");
                self.form.set_text("$IVALUELABEL", "");
                self.form.set_enabled_var("$IVALUE", false);
                self.form.set_enabled_var("$IVALUELABEL", false);
                self.set_db_grey(true);
                self.form.set_visible_var("$BTMULTICHOOSE", false);
            }
            "guid" => {
                self.cur_type = 3;
                self.current_mode = 1;
                self.form
                    .set_text("$VALLABEL", &translate(self.lang, "GUID"));
                self.commands = &GUID_COMMANDS;
                self.fill_commands();
                self.form.set_enabled_var("$IVALUE", true);
                self.form.set_enabled_var("$IVALUELABEL", true);
                self.set_db_grey(false);
                self.form.set_visible_var("$BTMULTICHOOSE", true);
            }
            _ => {}
        }
    }

    /// `$BTPROPSPOPUP` (71173–71174): `SHOWMENU($FILTERGUI, $BTPROPSPOPUP,
    /// $MFLTCONTEXT)`.
    fn show_preset_menu(&mut self) {
        if let Some(command_id) = self.form.show_menu_at("$BTPROPSPOPUP", false)
            && let Some(var) = self.form.menu_var_by_id(command_id)
        {
            let var = var.to_owned();
            self.apply_preset_menu(&var);
        }
    }

    /// Preset menu commands (71175–71278).
    pub fn apply_preset_menu(&mut self, var: &str) -> bool {
        match var {
            "$M_DEFFLTRESTORE" => {
                if !self.confirm("Are you sure?") {
                    return false;
                }
                if let Some(error) = self.restore_presets() {
                    self.notice = Some(error);
                    return false;
                }
                self.after_presets_changed();
                self.info = Some(translate(self.lang, "Success."));
                true
            }
            "$M_DEFFLTDELETE" => {
                if !self.confirm("Are you sure?") {
                    return false;
                }
                let xml = self.form.text("$IVALUEXML");
                if self.entries.len() <= 1 {
                    return false;
                }
                let removed = self.presets.delete_preset(&self.command_string, &xml);
                if removed == 0 {
                    return false;
                }
                if let Err(error) = self.presets.save(self.options.presets_file) {
                    self.notice = Some(error);
                    return false;
                }
                self.after_presets_changed();
                true
            }
            "$M_DEFFLTSAVE" => {
                let xml = self.form.text("$IVALUEXML");
                let answer = match self.options.preset_prompt {
                    Some(prompt) => {
                        let payload = preset_prompt_payload(self.lang, &xml, self.cur_type);
                        prompt(&payload.default_name, payload.default_type)
                    }
                    None => self.ask_preset_values(&xml),
                };
                let Some((name, kind)) = answer else {
                    // Cancelled prompt: `IsArray($RESULT)` is false, so the
                    // source leaves the combo/property state untouched.
                    return false;
                };
                if name.is_empty() {
                    // Accepted empty name (71222–71275 skipped), but the
                    // source still refreshes FILLCOMBO + the property branch
                    // (71276–71277).
                    self.after_presets_changed();
                    return false;
                }
                let kind = kind.to_lowercase();
                self.presets
                    .save_preset(&self.command_string, &xml, &name, &kind);
                if let Err(error) = self.presets.save(self.options.presets_file) {
                    self.notice = Some(error);
                    return false;
                }
                self.after_presets_changed();
                // Select the saved entry (replaced position or new index).
                if let Some(index) = self
                    .entries
                    .iter()
                    .position(|entry| entry.xml_path == xml && entry.name == name)
                {
                    self.form.comboex_select("$CBPROPERTY", index);
                }
                self.refresh_property();
                true
            }
            _ => false,
        }
    }

    fn confirm(&self, question_key: &str) -> bool {
        let question = translate(self.lang, question_key);
        match self.options.confirm {
            Some(confirm) => confirm(&question),
            None => {
                yes_no(
                    self.form.hwnd,
                    self.lang,
                    self.resources,
                    &YesNoOptions {
                        text: &question,
                        ..Default::default()
                    },
                ) == YesNoResult::Yes
            }
        }
    }

    /// Default Save preset prompt (71219): 2-value `GETUSERVALUE` with the
    /// Type ComboBox (`$VALUES = 2`, `$COMBO = $COMMANDS`, `$CLEAN = 0`,
    /// width 300, style -1). Returns `(name, type)` as read (the caller
    /// lowercases the type), or `None` on cancel.
    fn ask_preset_values(&self, xml: &str) -> Option<(String, String)> {
        let payload = preset_prompt_payload(self.lang, xml, self.cur_type);
        let options = GetUserValueOptions {
            info: &payload.info,
            default: &payload.default_value,
            clean: false, // $CLEAN = 0 (71219)
            width: 300,
            style: -1,
            values: 2,
            combo: Some(&payload.combo),
        };
        match get_user_value(self.form.hwnd, self.lang, self.resources, &options)? {
            GetUserValueResult::Multi(values) if values.len() >= 2 => {
                Some((values[0].clone(), values[1].clone()))
            }
            GetUserValueResult::Single(value) => Some((value, payload.default_type.to_owned())),
            _ => None,
        }
    }

    fn restore_presets(&mut self) -> Option<String> {
        let backup = self.options.presets_backup_file;
        if !backup.is_file() {
            let source = self
                .resources
                .res_file("filter_all.Backup")
                .or_else(|| self.resources.res_file("filter_all.txt"))?;
            if let Some(parent) = backup.parent()
                && !parent.as_os_str().is_empty()
                && let Err(error) = fs::create_dir_all(parent)
            {
                return Some(format!("cannot create {}: {error}", parent.display()));
            }
            if let Err(error) = fs::copy(&source, backup) {
                return Some(format!(
                    "cannot read preset backup {}: {error}",
                    source.display()
                ));
            }
        }
        if let Err(error) = fs::copy(backup, self.options.presets_file) {
            return Some(format!(
                "cannot restore presets from {}: {error}",
                backup.display()
            ));
        }
        if let Err(error) = self.reload_presets() {
            return Some(error);
        }
        None
    }

    fn reload_presets(&mut self) -> Result<(), String> {
        self.presets = FilterPresets::load(self.options.presets_file)?;
        Ok(())
    }

    /// `FILLCOMBO` + `$IDDBLCLK = -330` after a preset change.
    fn after_presets_changed(&mut self) {
        let raw = self.presets.entries_for(self.display_mode);
        self.command_string = mode_command(self.display_mode).to_owned();
        self.fill_property_combo(raw);
        self.refresh_property();
    }

    /// `$IVALUE`/`$IVALUELABEL` `EN_CHANGE` for GUID properties: `FINDASSET`
    /// live lookup (71036–71081, immediate instead of the 1 s timer).
    pub fn refresh_guid_lookup(&mut self) {
        if self.cur_type != 3 {
            return;
        }
        let value_text = self.form.text("$IVALUE");
        let label_text = self.form.text("$IVALUELABEL");
        if value_text != self.old_value {
            self.old_value = value_text.clone();
            let results = find_valid_assets(self.options.loaded, self.options.texts, &value_text);
            if let Some((_, first_name)) = results.first() {
                self.old_value_label = first_name.clone();
                self.form.set_text("$IVALUELABEL", first_name);
                self.set_label_tooltip(&value_text);
            } else {
                self.form.set_text("$IVALUELABEL", "");
                self.set_label_tooltip("");
            }
            self.set_candidates(results);
        } else if label_text != self.old_value_label {
            self.old_value_label = label_text.clone();
            let results = find_valid_assets(self.options.loaded, self.options.texts, &label_text);
            if let Some((first_guid, first_name)) = results.first() {
                self.old_value = first_guid.clone();
                self.form.set_text("$IVALUE", first_guid);
                self.set_label_tooltip(&value_text);
                if results.len() == 1 {
                    self.form.set_text("$IVALUELABEL", first_name);
                }
            } else {
                self.form.set_text("$IVALUE", &value_text);
                self.set_value_tooltip(&value_text);
            }
            self.set_candidates(results);
        }
        self.update_choice_button();
    }

    fn set_candidates(&mut self, results: Vec<(String, String)>) {
        self.candidates = results.iter().map(|(guid, _)| guid.clone()).collect();
        self.candidate_names = results.into_iter().map(|(_, name)| name).collect();
    }

    /// `$BTMULTICHOOSE` text/colour after the lookup (71071–71080): count +
    /// red for several candidates, "..." + green for one, "..." +
    /// `$COL_BACKCOLOR` for none.
    fn update_choice_button(&self) {
        let count = self.candidates.len();
        if count > 1 {
            self.form.set_text("$BTMULTICHOOSE", &count.to_string());
            self.form
                .set_bk_color_var("$BTMULTICHOOSE", Some(COL_RED as u32));
        } else if count == 1 {
            self.form.set_text("$BTMULTICHOOSE", "...");
            self.form
                .set_bk_color_var("$BTMULTICHOOSE", Some(COL_GREEN as u32));
        } else {
            self.form.set_text("$BTMULTICHOOSE", "...");
            self.form
                .set_bk_color_var("$BTMULTICHOOSE", Some(COL_BACKCOLOR as u32));
        }
    }

    fn run_quickload(&self, filter: &str, tag: i32, mode: i32) -> Option<String> {
        if let Some(callback) = self.options.quickload {
            return callback(filter, tag, mode);
        }
        let mut quickload = crate::quickload::QuickLoad::open(
            self.form.hwnd,
            self.lang,
            filter,
            tag,
            mode,
            "",
            self.resources,
            self.resources.editor_files.as_deref(),
            self.options.loaded,
            self.options.texts,
        )
        .ok()?;
        let env = crate::quickload::QuickLoadEnv {
            resources: self.resources,
            loaded: self.options.loaded,
            texts: self.options.texts,
        };
        let owner = self.form.hwnd;
        unsafe {
            EnableWindow(owner, 0);
        }
        let mut quit = false;
        while !quickload.done {
            let (q, events) = pump_ui(&[VK_RETURN, VK_ESCAPE], 10);
            if q {
                quit = true;
                break;
            }
            for event in events {
                if quickload.handle_event(event, &env) {
                    break;
                }
            }
        }
        let result = if quit { None } else { quickload.result.clone() };
        drop(quickload);
        unsafe {
            EnableWindow(owner, 1);
            SetForegroundWindow(owner);
        }
        result.map(|result| result.text)
    }

    fn pick_hits_from_list(&mut self, hits: &[FilterHit]) -> Option<String> {
        if let Some(select) = self.options.select_result {
            return select(hits);
        }
        let parent = self.form.hwnd;
        let lang = self.lang;
        let resources = self.resources;
        let loaded = self.options.loaded;
        let texts = self.options.texts;
        let global_search = self.options.global_search;
        match pick_filter_result(parent, lang, resources, loaded, texts, hits, global_search) {
            Ok(result) => result,
            Err(error) => {
                self.notice = Some(error);
                None
            }
        }
    }

    /// `$BTSEARCHXML` (71106–71140): run the filter and offer the results.
    pub fn execute_search(&mut self) -> bool {
        let mut value = self.form.text("$IVALUE");
        let value_xml = self.form.text("$IVALUEXML");
        let property = self.form.comboex_selected("$CBPROPERTY").unwrap_or(0) as i32;
        let command_index = self.form.comboex_selected("$CBCOMMAND").unwrap_or(0) as i32;
        let comparison = self.selected_command().unwrap_or("");
        self.settings.value = value.clone();
        self.settings.value_xml = value_xml.clone();
        self.settings.property = property;
        self.settings.command = command_index;
        // 71114–71118: boolean comparisons force the value.
        if comparison == "is true" {
            value = "1".to_owned();
        } else if comparison == "is false" {
            value = "0".to_owned();
        }
        let Some(loaded) = self.options.loaded else {
            self.notice =
                Some("No asset catalog is loaded; FILTERXML search needs assets.xml".to_owned());
            return false;
        };
        let xpath = format!("Values//{value_xml}");
        let hits = match run_filter_search(
            &loaded.document,
            self.options.texts,
            &self.command_string,
            &xpath,
            &value,
            comparison,
        ) {
            Ok(hits) => hits,
            Err(error) => {
                self.notice = Some(format!(
                    "{}: {error}",
                    translate(self.lang, "Bad XML format.")
                ));
                return false;
            }
        };
        if hits.is_empty() {
            self.info = Some(translate(self.lang, "No matching assets."));
            return false;
        }
        self.hits = hits.clone();
        let Some(chosen) = self.pick_hits_from_list(&hits) else {
            return false;
        };
        if chosen.is_empty() {
            return false;
        }
        if let Some(hook) = self.options.load_object {
            hook(&chosen);
        }
        self.result = FilterXmlResult::OpenAsset(chosen);
        self.done = true;
        true
    }

    fn candidate_hits(&self) -> Vec<FilterHit> {
        self.candidates
            .iter()
            .zip(self.candidate_names.iter())
            .map(|(guid, name)| FilterHit {
                guid: guid.clone(),
                name: name.clone(),
                file_name: format!("{guid} [{name}].xml"),
            })
            .collect()
    }

    fn asset_template(&self, guid: &str) -> String {
        let Some(loaded) = self.options.loaded else {
            return String::new();
        };
        loaded
            .catalog
            .assets
            .iter()
            .find(|asset| asset.guid == guid)
            .map(|asset| asset.template.clone())
            .unwrap_or_default()
    }

    fn asset_region(&self, guid: &str) -> String {
        let Some(loaded) = self.options.loaded else {
            return String::new();
        };
        let Some(index) = loaded
            .catalog
            .assets
            .iter()
            .position(|asset| asset.guid == guid)
        else {
            return String::new();
        };
        let asset = &loaded.catalog.assets[index];
        let Some(node) = loaded.index.node_for_record(index, asset) else {
            return String::new();
        };
        let document = &loaded.document;
        let text_at = |path: &[&str]| -> String {
            document
                .find_path(node, path)
                .and_then(|value| document.text_content(value))
                .map(|text| text.trim().to_owned())
                .unwrap_or_default()
        };
        let mut region = text_at(&["Values", "Building", "AssociatedRegions"]);
        if region.is_empty() {
            region = text_at(&["Values", "Product", "AssociatedRegion"]);
        }
        if region.is_empty() && asset.template.contains("_arc") {
            region = "Arctic".to_owned();
        }
        if region.is_empty() {
            return String::new();
        }
        region
            .split(';')
            .filter(|part| !part.is_empty())
            .map(|part| translate(self.lang, part))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// `$BTMULTICHOOSE` (71141–71172) / Tab.
    pub fn multi_choose(&mut self) -> bool {
        let button_text = self.form.text("$BTMULTICHOOSE");
        let numeric: i32 = button_text.trim().parse().unwrap_or(0);
        if numeric > 1 {
            let hits = self.candidate_hits();
            let chosen = if let Some(select) = self.options.select_result {
                select(&hits)
            } else {
                let choices: Vec<String> = hits.iter().map(|hit| hit.guid.clone()).collect();
                let title0 = translate(self.lang, "Multiple entries");
                let title1 = translate(self.lang, "Choose an object");
                let loaded = self.options.loaded;
                let template_of = |guid: &str| self.asset_template(guid);
                let region_of = |guid: &str| self.asset_region(guid);
                let picked = quick_from_dict(
                    self.form.hwnd,
                    self.lang,
                    self.resources,
                    &QuickFromDictOptions {
                        title0: &title0,
                        title1: &title1,
                        choices: &choices,
                        numsel: -1,
                        checkboxes: 0,
                        width: 400,
                        height: 400,
                        sort: true,
                        show_regions: 2,
                        single: 0,
                        texts: self.options.texts,
                        region_of: Some(&region_of),
                        template_of: Some(&template_of),
                        is_mod_file: None,
                    },
                );
                let _ = loaded;
                picked
            };
            if let Some(chosen) = chosen
                && !chosen.is_empty()
            {
                let res = chosen.split('|').next().unwrap_or("").to_owned();
                if !res.is_empty() {
                    let text = self.options.texts.text_for_id(&res);
                    self.form.set_text("$IVALUELABEL", &text);
                    self.form.set_text("$IVALUE", &res);
                    self.form.set_text("$BTMULTICHOOSE", "...");
                    self.old_value = res;
                    self.old_value_label = text;
                }
            }
        } else {
            let ctrl_type = self
                .entries
                .iter()
                .find(|entry| entry.xml_path == self.form.text("$IVALUEXML"))
                .map(|entry| entry.kind.clone())
                .unwrap_or_default();
            let filter = get_choice_array(&ctrl_type);
            if let Some(res) = self.run_quickload(filter, 1, 0) {
                let res = res.trim().to_owned();
                if !res.is_empty() {
                    self.form.set_text("$IVALUE", &res);
                    let text = self.options.texts.text_for_id(&res);
                    self.set_value_tooltip(&text);
                    self.set_label_tooltip(&text);
                    self.form.set_text("$IVALUELABEL", &text);
                    self.old_value = res;
                    self.old_value_label = text;
                }
            }
        }
        // 71165–71172: update the button text/colour from its current text.
        let text = self.form.text("$BTMULTICHOOSE");
        let numeric: i32 = text.trim().parse().unwrap_or(0);
        if numeric > 1 {
            let count = self.candidates.len();
            self.form.set_text("$BTMULTICHOOSE", &count.to_string());
            self.form
                .set_bk_color_var("$BTMULTICHOOSE", Some(COL_RED as u32));
        } else if numeric == 1 {
            self.form
                .set_bk_color_var("$BTMULTICHOOSE", Some(COL_GREEN as u32));
        } else {
            self.form
                .set_bk_color_var("$BTMULTICHOOSE", Some(COL_BACKCOLOR as u32));
        }
        true
    }

    /// Radio `$CBEDITOR[n]` selection (71092–71099): switch `$DISPMODE`,
    /// refill `$CBPROPERTY`, then run the property branch.
    pub fn select_display_mode(&mut self, mode: i32) {
        if !(1..=7).contains(&mode) {
            return;
        }
        self.display_mode = mode;
        for index in 1..=7 {
            let var = format!("$CBEDITOR[{index}]");
            self.form.set_checked(&var, index == mode);
        }
        self.after_presets_changed();
    }

    /// Process one UI event; returns `true` when the dialog is finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.done {
            return true;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.result = FilterXmlResult::Cancelled;
                self.done = true;
                true
            }
            UiEvent::Key { vk, .. } => match vk {
                VK_RETURN => self.execute_search(),
                VK_ESCAPE => {
                    self.result = FilterXmlResult::Cancelled;
                    self.done = true;
                    true
                }
                VK_TAB => {
                    self.multi_choose();
                    false
                }
                _ => false,
            },
            UiEvent::MenuCommand { window, id } if window == hwnd => {
                if let Some(var) = self.form.menu_var_by_id(id) {
                    let var = var.to_owned();
                    self.apply_preset_menu(&var);
                }
                self.done
            }
            UiEvent::Command { window, id, code } if window == hwnd => {
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                match var {
                    "$CBPROPERTY" => {
                        if code == CBN_SELCHANGE {
                            self.refresh_property();
                        }
                        false
                    }
                    "$CBCOMMAND" => {
                        if code == CBN_SELCHANGE {
                            if let Some(index) = self.form.comboex_selected("$CBCOMMAND") {
                                self.settings.command = index as i32;
                            }
                        }
                        false
                    }
                    "$IVALUE" | "$IVALUELABEL" => {
                        if code == EN_CHANGE {
                            self.refresh_guid_lookup();
                        }
                        false
                    }
                    _ if code != 0 => false,
                    "$BTSEARCHXML" => self.execute_search(),
                    "$BTCANCEL" => {
                        self.result = FilterXmlResult::Cancelled;
                        self.done = true;
                        true
                    }
                    "$BTQUICK" => {
                        if let Some(hook) = self.options.import_object {
                            hook();
                        }
                        self.result = FilterXmlResult::ImportObject;
                        self.done = true;
                        true
                    }
                    "$BTPROPSPOPUP" => {
                        self.show_preset_menu();
                        self.done
                    }
                    "$BTMULTICHOOSE" => {
                        self.multi_choose();
                        false
                    }
                    other if other.starts_with("$CBEDITOR[") => {
                        let mode: i32 = other
                            .trim_start_matches("$CBEDITOR[")
                            .trim_end_matches(']')
                            .parse()
                            .unwrap_or(0);
                        self.select_display_mode(mode);
                        false
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// Blocking modal loop; returns the same value as [`filter_xml`].
    pub fn run(mut self) -> FilterXmlResult {
        let parent = self.parent;
        let parent_alive = !parent.is_null() && unsafe { IsWindow(parent) != 0 };
        let _ = drain_events();
        // DESATURATEGUI_ON($PARENT, $G_DESATURATE_VALUE) (70826), gated by the
        // INI desaturate_value setting (0 = no-op like 74560).
        let resources = self.resources;
        let desaturation = if parent_alive {
            Some(ModalDesaturation::on(parent, resources))
        } else {
            None
        };
        if parent_alive {
            unsafe {
                EnableWindow(parent, 0);
            }
        }
        self.form.show();
        self.form.foreground();
        let mut quit = false;
        while !self.done {
            let (q, events) = pump_ui(&[VK_RETURN, VK_ESCAPE, VK_TAB], 10);
            if q {
                quit = true;
                break;
            }
            for event in events {
                self.handle_event(event);
                if let Some(notice) = self.take_notice() {
                    message_box(self.form.hwnd, &notice, crate::app::APP_TITLE, 0x30);
                }
                if self.done {
                    break;
                }
            }
        }
        if quit && !self.done {
            self.result = FilterXmlResult::Cancelled;
            self.done = true;
        }
        let result = self.result.clone();
        drop(self);
        // DESATURATEGUI_OFF (71102/71133/71280) on every exit.
        drop(desaturation);
        if parent_alive {
            unsafe {
                EnableWindow(parent, 1);
                SetForegroundWindow(parent);
            }
        }
        result
    }
}

/// Seed the writable preset copy from the shipped `res/filter_all.txt` when
/// it does not exist yet.
fn seed_presets(resources: &Resources, presets_file: &Path) -> Result<(), String> {
    if presets_file.is_file() {
        return Ok(());
    }
    let source = resources
        .res_file("filter_all.txt")
        .ok_or_else(|| "filter_all.txt preset table not found in the resources".to_owned())?;
    if let Some(parent) = presets_file.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    fs::copy(&source, presets_file).map_err(|error| {
        format!(
            "cannot copy preset table {} to {}: {error}",
            source.display(),
            presets_file.display()
        )
    })?;
    Ok(())
}

/// Blocking `FILTERXML` (70818–71286): opens the search dialog owned by
/// `parent` and returns the AutoIt result equivalent (`OpenAsset` for
/// `Return 1` with `$RES`, `ImportObject` for `$BTQUICK`, `Cancelled` for
/// `Return 0` / Esc / close).
pub fn filter_xml(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &FilterXmlOptions<'_>,
) -> FilterXmlResult {
    match FilterXmlDialog::open(parent, lang, resources, options) {
        Ok(dialog) => dialog.run(),
        Err(error) => {
            eprintln!("warning: FILTERXML dialog could not be created: {error}");
            FilterXmlResult::Cancelled
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_commands_and_choice_arrays_follow_source() {
        assert_eq!(mode_command(7), "*");
        assert_eq!(mode_command(1), ";Product");
        assert_eq!(mode_command(2), ";Farm");
        assert_eq!(mode_command(3), ";Factory");
        assert_eq!(mode_command(4), ";Item");
        assert_eq!(mode_command(5), ";Vehicle");
        assert_eq!(mode_command(6), ";Public");
        assert_eq!(get_choice_array("text"), DEFAULT_CHOICE_FILTER);
        assert_eq!(get_choice_array("guid"), DEFAULT_CHOICE_FILTER);
        assert_eq!(get_choice_array("guid_product"), "#_pProducts");
        assert_eq!(get_choice_array("guid_Product"), "#_pProducts");
        assert_eq!(
            get_choice_array("guid_PopulationLevel7"),
            "_pProductsWorkforce"
        );
        assert_eq!(get_choice_array("guid_fertility"), "#_lFertility");
        assert_eq!(
            get_choice_array("guid_target"),
            "_tFarmsAll;_tFactoriesAll;_tPublicAll;_lEffects"
        );
        assert_eq!(get_choice_array("guid_ship"), DEFAULT_CHOICE_FILTER);
    }

    #[test]
    fn presets_parse_sections_and_used_entries() {
        let presets = FilterPresets::from_text(
            ";Product\nAlpha;Alpha/Path;text\nBeta;Beta//Path;int\n\n;Vehicle\nAlpha;Alpha/Path;text\nGamma;Gamma;bool\n;Item\nG;G/*/P;guid_product\n",
        );
        let all = presets.entries_for(7);
        // `*`: every non-`;` line, deduplicated in file order.
        assert_eq!(
            all.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            vec!["Alpha", "Beta", "Gamma", "G"]
        );
        let product = presets.entries_for(1);
        assert_eq!(product.len(), 2);
        assert_eq!(product[0].xml_path, "Alpha/Path");
        assert_eq!(product[1].kind, "int");
        let vehicle = presets.entries_for(5);
        assert_eq!(vehicle.len(), 2);
        assert_eq!(vehicle[1].name, "Gamma");
        assert!(presets.entries_for(6).is_empty(), "no ;Public section");
    }

    #[test]
    fn presets_save_replace_insert_and_delete() {
        let mut presets = FilterPresets::from_text(
            ";Product\nA;A/Path;text\nB;B/Path;int\n;Item\nC;C/Path;bool\n",
        );
        // Replace within the Product scope.
        assert!(presets.save_preset(";Product", "B/Path", "Bee", "text"));
        assert_eq!(presets.lines[2], "Bee;B/Path;text");
        // New entry inserted at the top of the section.
        assert!(!presets.save_preset(";Product", "New/Path", "New", "GUID_Product"));
        assert_eq!(presets.lines[1], "New;New/Path;guid_product");
        assert_eq!(presets.lines[2], "A;A/Path;text");
        // Item scope insert.
        assert!(!presets.save_preset(";Item", "D/Path", "D", "bool"));
        assert_eq!(presets.lines[5], "D;D/Path;bool");
        // Delete within scope only.
        assert_eq!(presets.delete_preset(";Product", "A/Path"), 1);
        assert!(
            presets
                .lines
                .iter()
                .all(|line| !line.starts_with("A;A/Path"))
        );
        assert_eq!(presets.delete_preset(";Item", "A/Path"), 0);
        assert_eq!(presets.delete_preset("*", "C/Path"), 1);
    }

    #[test]
    fn xpath_subset_evaluates_wildcards_descendants_and_predicates() {
        let xml = "<AssetList><Assets>\
            <Asset><Template>Product</Template><Values><Standard><GUID>1</GUID></Standard>\
            <FactoryOutputs><Item><Product>101</Product></Item><Item><Product>102</Product></Item></FactoryOutputs>\
            <InputAmountUpgrade><Item><Product>55</Product></Item></InputAmountUpgrade>\
            <Building><AssociatedRegions>Moderate;Colony01</AssociatedRegions></Building></Values></Asset>\
            <Asset><Template>FactoryBuilding7</Template><Values><Standard><GUID>2</GUID></Standard>\
            <Building><AssociatedRegions>Moderate</AssociatedRegions></Building></Values></Asset>\
            </Assets></AssetList>";
        let document = Document::parse(xml).unwrap();
        let root = document.root_element().unwrap();
        let assets: Vec<NodeId> = document.descendants_named(root, "Asset").collect();
        assert_eq!(assets.len(), 2);
        let values = |node: NodeId, expr: &str| -> Vec<String> {
            select_nodes(&document, node, expr)
                .unwrap()
                .into_iter()
                .map(|n| inner_text(&document, n))
                .collect()
        };
        assert_eq!(
            values(assets[0], "Values//FactoryOutputs/*/Product"),
            vec!["101", "102"]
        );
        assert_eq!(
            values(assets[0], "Values//InputAmountUpgrade/Item//Product"),
            vec!["55"]
        );
        assert_eq!(values(assets[0], "Values//*/ItemSet"), Vec::<String>::new());
        // `../../Asset[./Template[contains(., 'FactoryBuilding')]]/Values/Building/AssociatedRegions`
        let region = values(
            assets[0],
            "Values//../../Asset[./Template[contains(., 'FactoryBuilding')]]/Values/Building/AssociatedRegions",
        );
        assert_eq!(region, vec!["Moderate"]);
        // `Asset[Template contains(., 'Ship')]` sugar form.
        let ship_xml = "<AssetList><Assets><Asset><Template>TradeShip</Template><Values><ItemContainer><StackLimit>5</StackLimit></ItemContainer></Values></Asset></Assets></AssetList>";
        let ship_doc = Document::parse(ship_xml).unwrap();
        let ship_root = ship_doc.root_element().unwrap();
        let ship_asset = ship_doc
            .descendants_named(ship_root, "Asset")
            .next()
            .unwrap();
        let limits: Vec<String> = select_nodes(
            &ship_doc,
            ship_asset,
            "Values//../../Asset[Template contains(., 'Ship')]/Values/ItemContainer/StackLimit",
        )
        .unwrap()
        .into_iter()
        .map(|n| inner_text(&ship_doc, n))
        .collect();
        assert_eq!(limits, vec!["5"]);
    }

    #[test]
    fn filter_search_matches_watchdog_semantics() {
        let xml = "<AssetList><Assets>\
            <Asset><Template>Product</Template><Values><Standard><GUID>10</GUID></Standard><StorageLevel>3</StorageLevel><IsAbstract>1</IsAbstract><Costs><Item><Ingredient>101</Ingredient></Item></Costs><Shipyard><ModuleLimitPercent>25</ModuleLimitPercent></Shipyard></Values></Asset>\
            <Asset><Template>Product</Template><Values><Standard><GUID>11</GUID></Standard><StorageLevel>5</StorageLevel><IsAbstract>0</IsAbstract><Costs><Item><Ingredient>202</Ingredient></Item></Costs></Values></Asset>\
            <Asset><Template>FactoryBuilding7</Template><Values><Standard><GUID>20</GUID></Standard><StorageLevel>3</StorageLevel></Values></Asset>\
            </Assets></AssetList>";
        let document = Document::parse(xml).unwrap();
        let texts = GameTexts::default();
        let guids = |hits: Vec<FilterHit>| hits.into_iter().map(|h| h.guid).collect::<Vec<_>>();
        // `*` includes Products and FactoryBuilding7.
        assert_eq!(
            guids(
                run_filter_search(
                    &document,
                    &texts,
                    "*",
                    "Values//StorageLevel",
                    "3",
                    "is equal to"
                )
                .unwrap()
            ),
            vec!["10", "20"]
        );
        // `;Product` only Products; `greater than`.
        assert_eq!(
            guids(
                run_filter_search(
                    &document,
                    &texts,
                    ";Product",
                    "Values//StorageLevel",
                    "3",
                    "greater than"
                )
                .unwrap()
            ),
            vec!["11"]
        );
        assert_eq!(
            guids(
                run_filter_search(
                    &document,
                    &texts,
                    ";Product",
                    "Values//StorageLevel",
                    "5",
                    "lesser than"
                )
                .unwrap()
            ),
            vec!["10"]
        );
        // Boolean force "1"/"0" is done by the dialog; is true/is false match 1/0.
        assert_eq!(
            guids(
                run_filter_search(
                    &document,
                    &texts,
                    ";Product",
                    "Values//IsAbstract",
                    "1",
                    "is true"
                )
                .unwrap()
            ),
            vec!["10"]
        );
        assert_eq!(
            guids(
                run_filter_search(
                    &document,
                    &texts,
                    ";Product",
                    "Values//IsAbstract",
                    "0",
                    "is false"
                )
                .unwrap()
            ),
            vec!["11"]
        );
        // Contains / does not contain (negative matches assets without nodes).
        assert_eq!(
            guids(
                run_filter_search(
                    &document,
                    &texts,
                    ";Product",
                    "Values//Costs/Item/Ingredient",
                    "10",
                    "contains"
                )
                .unwrap()
            ),
            vec!["10"]
        );
        assert_eq!(
            guids(
                run_filter_search(
                    &document,
                    &texts,
                    ";Product",
                    "Values//Shipyard/ModuleLimitPercent",
                    "25",
                    "does not contain"
                )
                .unwrap(),
            ),
            vec!["11"]
        );
        // Result file name `GUID [name].xml` with TEXTFORID lookup.
        let hits = run_filter_search(
            &document,
            &texts,
            ";Product",
            "Values//StorageLevel",
            "3",
            "is equal to",
        )
        .unwrap();
        assert_eq!(hits[0].file_name, "10 [10].xml");
        assert_eq!(hits[0].name, "10");
        // Invalid comparison and invalid group are errors.
        assert!(
            run_filter_search(
                &document,
                &texts,
                ";Product",
                "Values//StorageLevel",
                "3",
                "bogus"
            )
            .is_err()
        );
        assert!(
            run_filter_search(
                &document,
                &texts,
                ";Nope",
                "Values//StorageLevel",
                "3",
                "is equal to"
            )
            .is_err()
        );
    }

    #[test]
    fn specs_follow_source_geometry_including_offscreen_filter_group() {
        let specs = filter_xml_specs();
        // 8 chrome + 35 controls + 2 groups = 45? counted below by kind.
        let by_var = |var: &str| specs.iter().find(|spec| spec.var == var).unwrap();
        assert_eq!(by_var("$BTSEARCHXML").rect, Rect::new(170, 220, 120, 32));
        assert_eq!(by_var("$BTSEARCHXML").bg, COL_GREEN);
        assert_eq!(by_var("$BTCANCEL").rect, Rect::new(341, 220, 120, 32));
        assert_eq!(by_var("$BTQUICK").rect, Rect::new(608, 220, 16, 32));
        assert_eq!(by_var("$BTQUICK").style_value, 128);
        assert_eq!(by_var("$CBEDITOR[1]").rect, Rect::new(48, -168, 150, 24));
        assert_eq!(by_var("$CBEDITOR[7]").rect, Rect::new(498, -168, 102, 48));
        assert!(by_var("$CBEDITOR[7]").checked);
        assert_eq!(by_var("$CBEDITOR[7]").style_value, 3072);
        assert_eq!(by_var("$CBPROPERTY").rect, Rect::new(16, 76, 188, 175));
        assert_eq!(by_var("$CBPROPERTY").style_value, 259);
        assert_eq!(by_var("$CBCOMMAND").rect, Rect::new(208, 76, 140, 250));
        assert_eq!(by_var("$IVALUE").rect, Rect::new(352, 76, 92, 22));
        assert_eq!(by_var("$IVALUELABEL").rect, Rect::new(448, 76, 168, 22));
        assert_eq!(by_var("$BTMULTICHOOSE").rect, Rect::new(552, 52, 64, 22));
        assert_eq!(by_var("$VALDESC").rect, Rect::new(16, 108, 600, 24));
        assert_eq!(by_var("$IVALUEXML").rect, Rect::new(128, 156, 448, 22));
        assert_eq!(by_var("$BTPROPSPOPUP").rect, Rect::new(580, 156, 32, 22));
        let groups: Vec<&ControlSpec> = specs.iter().filter(|s| s.kind == Kind::Group).collect();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].rect, Rect::new(16, -176, 600, 64));
        assert_eq!(groups[0].style_value, 0x0080_0000);
        assert_eq!(groups[1].rect, Rect::new(-99, -99, 1, 1));
    }
}
