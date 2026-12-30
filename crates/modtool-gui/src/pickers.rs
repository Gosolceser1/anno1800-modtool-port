//! Native Win32 port of the picker / helper dialogs (wave 3C):
//!
//! | Form | AutoIt entry point | Source lines | Port entry point |
//! |---|---|---|---|
//! | F07 | `QUICKFROMDICT` (plus `QUICKDICT` wrapper) | 45421–45601 | [`QuickFromDictDialog`], [`quick_from_dict`], [`quick_dict`] |
//! | F08 | `REFRESHWORKSPACES` + `FILEDLG` | 45609–45680 | [`FileDlgDialog`], [`file_dlg`], [`refresh_workspaces`] |
//! | F19 | `GETOBJECTPERCENT` | 55646–55711 | [`ObjectPercentDialog`], [`get_object_percent`] |
//! | F20 | `GETOBJECTREPLACE` | 55712–55785 | [`ObjectReplaceDialog`], [`get_object_replace`] |
//! | F22 | `STRING_TO_BINARY` | 55845–55897 | [`StringToBinaryDialog`], [`string_to_binary`] |
//! | F62 | `GETSESSIONNAME` (plus `NEWSESSIONFILL`) | 77987–78155 / 77867–77878 | [`SessionNameDialog`], [`get_session_name`] |
//!
//! Every dialog is built on the generic [`NativeForm`] runtime with real Win32
//! controls generated from the AutoIt source (positions/sizes for the
//! parameterised dialogs follow the source formulas; the static 0-valued rows
//! in `form_data_extra` are not used at runtime). Each dialog has a
//! non-blocking core (`open` + `handle_event`) that feeds on synthetic or
//! native [`UiEvent`]s, plus a thin blocking modal wrapper (`quick_from_dict`,
//! `file_dlg`, `get_object_percent`, `get_object_replace`,
//! `string_to_binary`, `get_session_name`). The blocking wrapper owns modal
//! behaviour: the parent is disabled while the dialog is open, the event loop
//! pumps native messages, a close request on the parent cancels the dialog and
//! is re-posted after the parent is re-enabled, and the parent regains focus
//! afterwards. Dialogs are created hidden, populated, then shown (owner
//! centred like the source `$G_GUI_X + ($G_GUI_W - $GUIW) / 2` over the
//! 1600×692 main shell; `GETSESSIONNAME` is desktop-centred like `GUICreate`
//! with `x = y = -1` and has no owner).
//!
//! # Backend wiring
//!
//! * `GETOBJECTPERCENT` uses [`ObjectPercent`] (`confirm`, plus the row
//!   appliers in `modtool-features`).
//! * `GETOBJECTREPLACE` uses [`ObjectReplace`] (`confirm`,
//!   `to_semicolon_string`, `parse`).
//! * `GETSESSIONNAME` uses `modtool_features::worldmap::{NewSessionDialog,
//!   NewSessionSelection, SessionNameCatalog, SessionRegion, WorldMapLayout}`
//!   (`NEWSESSIONFILL` layout list, `names.txt` catalog, `choose_layout`,
//!   `randomize`, `selection`).
//!
//! # Deliberate deviations / fixed legacy defects
//!
//! 1. **`BS_BITMAP` on text buttons** (`$OK`/`$OK2`/`$_NO` in F19/F20/F22):
//!    the original passed `BitOR($BS_BITMAP, $BS_DEFPUSHBUTTON)` to text-only
//!    buttons, which hides the captions under classic button painting. Like
//!    the Product `GETUSERVALUE` prompt (`PORTING_REPORT.md` §5.3) the port
//!    drops `BS_BITMAP` so the real captions render with the source geometry.
//! 2. **`QUICKFROMDICT` `$CC` checkbox counter** (45531–45568): the original
//!    never reset `$CC` between `$GUI_EVENT_PRIMARYUP` events, so the enabled
//!    `$OK` state accumulated. The port recomputes the checked-row count from
//!    the live ListView on every change. Enter/double-click also honour the
//!    `$OK` enabled rule (`numsel` exact count in checkbox mode).
//! 3. **`QUICKFROMDICT` duplicate filter** (45495): the original compared the
//!    raw entry against the column-0 display text (`TEXTFORID & suffix`),
//!    which only deduplicated entries whose display text equals the raw key.
//!    The port deduplicates by entry value.
//! 4. **`QUICKFROMDICT` mod-row colours** (45499–45504): for
//!    `$SHOWREGIONS = 1` mod rows (`is_mod_file`) the original GUID
//!    `< 1400000000` → `15790208`, mod GUID → `8450176`. The port computes
//!    the same RGB colours, paints them on `$QPICKLIST2` with
//!    `listview_set_row_color` (resolved from the GUID column after the list
//!    is filled, so `LVS_SORTASCENDING` order is respected) and exposes them
//!    via [`QuickFromDictDialog::row_background`].
//! 5. **`QUICKFROMDICT` parent** (45436): the original overrode `$PARENT` with
//!    `GETPARENTGUI()` (`WinGetHandle("[active]")`). The port takes the owner
//!    handle explicitly.
//! 6. **`FILEDLG` `$MUST_EXIST`** is never read by the original body; kept in
//!    [`FileDlgOptions`] for signature parity only. The folder prefix is
//!    normalised to end with a separator for the OK/double-click result (the
//!    original concatenated `$FOLDER & name` blindly and relied on callers
//!    passing `$APPWSP`/`$APPSETS` with a trailing `\`). Delete uses
//!    `Path::join` (the original produced `folder\\name`) and does nothing
//!    when no row is selected (the original passed an empty name to
//!    `FileDelete`). Enter = OK and Esc = Cancel were added (the original had
//!    no keyboard handling).
//! 7. **`GETOBJECTPERCENT` / `GETOBJECTREPLACE`**: the original
//!    `DESATURATEGUI_ON($PARENT, -50)` / `_OFF` calls (55653/55707 and
//!    55721/55781) are ported in the blocking wrappers through
//!    `dialogs::ModalDesaturation::on(parent, resources)`: the shared guard
//!    runs `overlay_ui::Desaturation` with saturation `-50` and the default
//!    step `-20` for the modal loop's lifetime (restored on every exit) when
//!    `$G_DESATURATE_VALUE` (INI `desaturate_value`, default 0) is non-zero —
//!    `DESATURATEGUI_ON` itself returns 0 for a zero setting (74560). When
//!    capture fails/blank (e.g. an off-screen parent) the guard is still kept
//!    (`painted() == false`) and the parent disabled/re-enabled. The other
//!    pickers (`QUICKFROMDICT`, `FILEDLG`, `STRING_TO_BINARY`,
//!    `GETSESSIONNAME`) do not call `DESATURATEGUI_ON` in the source and keep
//!    the plain parent disable. `GETOBJECTPERCENT` OK with an empty object
//!    returns no result (the original updated `$DEFPERCENT` and returned
//!    `""`; callers test `<> ""`). `GETOBJECTREPLACE` uses
//!    `ObjectReplace::confirm`: an empty source object cancels instead of
//!    returning the non-empty legacy string `";dst"` that callers treated as
//!    success. The `QUICKLOAD("", $XTEXT, 1, 0, $PARENT)` object picker is an
//!    injected callback (`object_picker`); editors pass a closure that runs
//!    the native QuickLoad dialog, tests pass synthetic GUIDs.
//! 8. **`STRING_TO_BINARY`**: `$RET2` was never assigned in the original, so
//!    it returned `$RET & "|" & ""` where `$RET` was the last converted
//!    *input*; closing the window with X was unhandled (endless loop because
//!    `$GUI_EVENT_CLOSE` never exited the `While`). The port sets `$RET2` to
//!    the conversion *output*, treats window close as Cancel, and on invalid
//!    hex input (`BinToStr`) leaves the string field untouched and records
//!    the error ([`StringToBinaryDialog::error`]) instead of writing the
//!    empty string produced by a failed `BinaryToString`. `<Enter>` is
//!    `StrToBin` (source 55877–55878), `<Esc>` is Cancel.
//! 9. **`GETSESSIONNAME`**: the original `NEWSESSIONFILL`/click handler copied
//!    the chosen `<layout>.a7t/a7tinfo/a7te` over the shipped
//!    `res/Sessions/<Region>/<Region>.*` template files. The port never
//!    overwrites the read-only distribution; `NewSessionDialog::choose_layout`
//!    returns the layout's own file paths ([`SessionNameDialog::preview_png`]
//!    exposes the preview PNG path). The `$PLAYOUT` preview picture shows
//!    `res/Sessions/<Region>/<layout>.png` through a region-scoped `Resources`
//!    lookup, with the original's fallback `bt_empty.bmp` when the PNG is
//!    absent. `selection()` trims the name and shortcut (backend contract);
//!    names containing only whitespace therefore behave as cancelled.
//!    Enter = OK and Esc = Cancel were added. The `$WMFLAGS` ListView is
//!    represented by the `existing_names` slice (column 0 of the existing
//!    session rows).
//! 10. **Background colours applied via AutoIt `-1`** in `GETSESSIONNAME`
//!     (`$RADIOAFRICA` red, keyboard-shortcut label / `$DEFAULTKEY` /
//!     `$LLAYOUT` back colour, `$_OK` green, `$_NO` red; 78032–78068) are
//!     applied from the source because `form_data_extra.rs` records those
//!     `-1`-targeted calls as unassociated. Anonymous source controls get
//!     synthetic variable names (`$LTITLE`, `$LINFO`, `$LKEYLABEL`, …) so the
//!     runtime and tests can address them; they are not user-visible.
//! 11. **Auxiliary windows**: `FILEDLG` creates its own window (the original
//!     used `WinGetHandle("[active]")` as owner like the other dialogs);
//!     the blocking wrappers re-enable and foreground the parent afterwards
//!     (`WinActivate($PARENT)` in the source).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, SetForegroundWindow, WM_CLOSE};

use modtool_features::editors_objects::{ObjectPercent, ObjectReplace};
use modtool_features::worldmap::{
    DEFAULT_SESSION_KEY, NewSessionDialog, NewSessionSelection, SessionNameCatalog, SessionRegion,
    WorldMapLayout,
};

use crate::dialogs::ModalDesaturation;
use crate::form::{Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WindowSpec, translation_de};
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, pump_messages};
use crate::resources::Resources;
use crate::texts::GameTexts;

// ---------------------------------------------------------------------------
// Shared constants / spec helpers
// ---------------------------------------------------------------------------

/// `$COL_BACKCOLOR` (38611).
const COL_BACKCOLOR: i32 = 14_340_007;
/// `$COL_GREEN` (38605).
const COL_GREEN: i32 = 10_547_360;
/// `$COL_YELLOW` (38609).
const COL_YELLOW: i32 = 15_843_084;
/// `$COL_RED` (38603).
const COL_RED: i32 = 15_769_760;
/// `$COL_MODCOLOR`-style row background for original-range GUIDs in
/// `QUICKFROMDICT` (`$SHOWREGIONS = 1`, 45501).
const COL_MOD_ORIGINAL: u32 = 15_790_208;
/// Row background for mod-range GUIDs (`QUICKFROMDICT` 45503).
const COL_MOD_RANGE: u32 = 8_450_176;
/// `$G_BASEGUIDLOWEST` (38958).
const MOD_GUID_BASE: i64 = 1_400_000_000;

const BOOKMAN: &str = "Bookman Old Style";
const SHELL: &str = "MS Shell Dlg";
const WINDOW_BG: u32 = 0x00DA_CF_A7;
const MAGENTA_KEY: u32 = 0x00FF_00FF;
const WS_POPUP_STYLE: u32 = 0x8000_0000;
const WS_EX_LAYERED_STYLE: u32 = 0x0008_0000;
const GUI_WS_EX_PARENTDRAG: i32 = 0x0010_0000;
/// `$G_GUI_W` / `$G_GUI_H` of the 1600×692 main shell used for centring.
const MAIN_W: i32 = 1600;
const MAIN_H: i32 = 692;

const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
/// `NM_CLICK` (`commctrl.h`: `NM_FIRST - 2`).
const NM_CLICK: i32 = -2;
/// `NM_DBLCLK` (`NM_FIRST - 3`).
const NM_DBLCLK: i32 = -3;
/// `LVN_ITEMCHANGING` / `LVN_ITEMCHANGED`.
const LVN_ITEMCHANGING: i32 = -100;
const LVN_ITEMCHANGED: i32 = -101;
/// `EN_CHANGE`.
const EN_CHANGE: u16 = 0x0300;

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// English / German pair for a literal AutoIt `GT`/`GUI_TRANSLATE` key
/// (original `trans_ger.xml` value when present).
fn pair(key: &'static str) -> (&'static str, &'static str) {
    (key, translation_de(key).unwrap_or(key))
}

/// Default [`ControlSpec`] template (function, font, unset optional fields).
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

/// `CREATEFRAME($GUIW, $GUIH)` (67733–67739): four `$GUI_WS_EX_PARENTDRAG`
/// border pictures `back_s` (top), `back_w`, `back_e`, `back_s` (bottom).
fn frame_specs(function: &'static str, width: i32, height: i32) -> [ControlSpec; 4] {
    let base = base_spec(function, FontSpec::new(8.5, 400, SHELL));
    let pic = |instance: &'static str, line: u32, rect: Rect, image: &'static str| ControlSpec {
        instance,
        line,
        kind: Kind::Pic,
        rect,
        exstyle_value: GUI_WS_EX_PARENTDRAG,
        image,
        ..base
    };
    [
        pic("FRAME-TOP", 67735, Rect::new(0, 0, width, 4), "back_s.bmp"),
        pic("FRAME-W", 67736, Rect::new(0, 0, 4, height), "back_w.bmp"),
        pic(
            "FRAME-E",
            67737,
            Rect::new(width - 4, 0, 4, height),
            "back_e.bmp",
        ),
        pic(
            "FRAME-BOTTOM",
            67738,
            Rect::new(0, height - 4, width, 4),
            "back_s.bmp",
        ),
    ]
}

/// Frameless popup window spec (`GUICreate("", w, h, …, $WS_POPUP, …)`).
fn popup_window(
    function: &'static str,
    line: u32,
    width: i32,
    height: i32,
    layered: bool,
) -> WindowSpec {
    WindowSpec {
        title: "",
        width,
        height,
        style: WS_POPUP_STYLE,
        exstyle: if layered { WS_EX_LAYERED_STYLE } else { 0 },
        color_key: if layered { MAGENTA_KEY } else { 0 },
        background: WINDOW_BG,
        function,
        source_line: line,
    }
}

/// Owner + centring options: owned dialogs are positioned at
/// `((1600 - width) / 2, (692 - height) / 2)` relative to the parent window
/// rect (AutoIt `$G_GUI_X + ($G_GUI_W - $GUIW) / 2`); without a parent the
/// window is centred on the primary monitor.
fn create_options(parent: HWND, width: i32, height: i32) -> CreateOptions {
    if parent.is_null() {
        CreateOptions {
            position: None,
            owner: None,
            manual_guid: false,
            hidden: true,
            initial_text: &[],
            owner_offset: None,
        }
    } else {
        CreateOptions {
            position: None,
            owner: Some(parent),
            manual_guid: false,
            hidden: true,
            initial_text: &[],
            owner_offset: Some(((MAIN_W - width) / 2, (MAIN_H - height) / 2)),
        }
    }
}

/// Non-blocking dialog core used by the blocking modal wrappers.
trait ModalCore {
    type Output;
    fn form_ref(&self) -> &NativeForm;
    fn process_event(&mut self, event: UiEvent) -> bool;
    fn take_result(&mut self) -> Self::Output;
}

/// Blocking modal event loop shared by the `pub fn` wrappers.
///
/// * holds the optional `DESATURATEGUI_ON` guard (`desaturate`, created by the
///   blocking wrappers whose AutoIt functions dim the parent) and disables
///   `parent` while the dialog is open (`modal` and non-null parent);
/// * pumps native messages (`pump_messages(15)`) and feeds drained
///   [`UiEvent`]s to the dialog until `process_event` reports completion;
/// * a `WM_CLOSE` on the parent cancels the dialog and is re-posted after the
///   parent has been re-enabled (so editor `quit` handling still runs);
/// * drops the dialog (destroying its HWND), releases the desaturation guard
///   (`DESATURATEGUI_OFF`), re-enables the parent and brings it to the
///   foreground.
fn run_modal<D: ModalCore>(
    mut dialog: D,
    parent: HWND,
    modal: bool,
    desaturate: Option<ModalDesaturation>,
) -> D::Output {
    let dialog_hwnd = dialog.form_ref().hwnd;
    let has_parent = modal && !parent.is_null();
    if has_parent {
        unsafe {
            EnableWindow(parent, 0);
        }
    }
    let mut parent_close = false;
    let mut finished = false;
    while !finished {
        if !pump_messages(15) {
            break; // WM_QUIT
        }
        for event in drain_events() {
            if has_parent && matches!(event, UiEvent::Close { window } if window == parent as isize)
            {
                parent_close = true;
                finished = dialog.process_event(UiEvent::Close {
                    window: dialog_hwnd as isize,
                });
                break;
            }
            if dialog.process_event(event) {
                finished = true;
                break;
            }
        }
        if !finished && !dialog.form_ref().is_alive() {
            break;
        }
    }
    let output = dialog.take_result();
    drop(dialog);
    drop(desaturate);
    if has_parent {
        unsafe {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
            if parent_close {
                PostMessageW(parent, WM_CLOSE, 0, 0);
            }
        }
    }
    output
}

// ===========================================================================
// F07 — QUICKFROMDICT / QUICKDICT (45421–45601)
// ===========================================================================

/// Inputs of one `QUICKFROMDICT` call (autoit 45428).
pub struct QuickFromDictOptions<'a> {
    /// `$TITLE0` (already translated by the caller; also the label tooltip).
    pub title0: &'a str,
    /// `$TITLE1` (already translated; also the label tooltip).
    pub title1: &'a str,
    /// `$CHOICESARR` entries after the AutoIt count element (raw GUIDs or
    /// dictionary keys). `QUICKDICT` passes the dictionary keys here.
    pub choices: &'a [String],
    /// `$NUMSEL`: exact number of checked rows required (`>= 1000` = any,
    /// `-1` = "all results without checkboxes" branch, `0` = read-only branch).
    pub numsel: i32,
    /// `$CHECKBOXES`: `> 0` uses `LVS_EX_CHECKBOXES` in the
    /// `0 < $NUMSEL < 1000` branch and collects checked rows on OK; `0` uses
    /// row selection and allows double-click accept.
    pub checkboxes: i32,
    /// `$WIDTH` (default 400, clamped to >= 120).
    pub width: i32,
    /// `$HEIGHT` (default 300, clamped to >= 120).
    pub height: i32,
    /// `$SORT = 1` → `LVS_SORTASCENDING`.
    pub sort: bool,
    /// `$SHOWREGIONS`: `0` Name|GUID, `1` `"Name (Region)"` / `"Name (Region, Mod)"`
    /// with translated regions, `2` `Name|GUID|Template|Region`.
    pub show_regions: i32,
    /// `$SINGLE`: 0 = both columns, 1 = Name wide, 2 = GUID wide.
    pub single: i32,
    /// `TEXTFORID` dictionary.
    pub texts: &'a GameTexts,
    /// `MODGETREGION($id, 1)` (translated region list, `;`-separated in the
    /// source, e.g. `"Old World"` or `"Old World;New World"`).
    pub region_of: Option<&'a dyn Fn(&str) -> String>,
    /// `MODGETTEMPLATE($id)` for `$SHOWREGIONS = 2`.
    pub template_of: Option<&'a dyn Fn(&str) -> String>,
    /// `StringInStr(FILENAMEWILD($id), "_MOD].xml")` for `$SHOWREGIONS = 1`.
    pub is_mod_file: Option<&'a dyn Fn(&str) -> bool>,
}

impl<'a> QuickFromDictOptions<'a> {
    /// AutoIt defaults (45428): `numsel=1, checkboxes=1, 400×300, sort=1,
    /// show_regions=0, single=0`.
    pub fn new(texts: &'a GameTexts) -> Self {
        Self {
            title0: "",
            title1: "",
            choices: &[],
            numsel: 1,
            checkboxes: 1,
            width: 400,
            height: 300,
            sort: true,
            show_regions: 0,
            single: 0,
            texts,
            region_of: None,
            template_of: None,
            is_mod_file: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QuickDictBranch {
    /// `If $SHOWREGIONS = 2` (45454).
    ShowRegions2,
    /// `ElseIf $NUMSEL = -1` (45460).
    NumSelMinusOne,
    /// `ElseIf $NUMSEL > 0 And $NUMSEL < 1000` (45466).
    CheckBoxes,
    /// `Else` read-only branch (45477).
    ReadOnly,
}

fn quick_dict_branch(numsel: i32, show_regions: i32) -> QuickDictBranch {
    if show_regions == 2 {
        QuickDictBranch::ShowRegions2
    } else if numsel == -1 {
        QuickDictBranch::NumSelMinusOne
    } else if numsel > 0 && numsel < 1000 {
        QuickDictBranch::CheckBoxes
    } else {
        QuickDictBranch::ReadOnly
    }
}

fn quick_from_dict_specs(
    title0: &'static str,
    title1: &'static str,
    width: i32,
    height: i32,
    branch: QuickDictBranch,
    checkboxes: i32,
    sort: bool,
) -> Vec<ControlSpec> {
    let mut specs = frame_specs("QUICKFROMDICT", width, height).to_vec();
    let base = base_spec("QUICKFROMDICT", FontSpec::new(10.0, 200, BOOKMAN));
    // $QTITLE0 (45440–45443): 12 pt bold, colour 4219008, parent-drag marker.
    specs.push(ControlSpec {
        instance: "F07-TITLE0",
        line: 45440,
        kind: Kind::Label,
        var: "$QTITLE0",
        text_en: title0,
        text_de: title0,
        rect: Rect::new(16, 8, width - 32, 24),
        style_value: 1, // $SS_CENTER
        exstyle_value: GUI_WS_EX_PARENTDRAG,
        tooltip_en: title0,
        tooltip_de: title0,
        font: FontSpec::new(12.0, 800, BOOKMAN),
        fg: 4_219_008,
        ..base
    });
    // $QTITLE1 (45444–45447): 10 pt bold, black.
    specs.push(ControlSpec {
        instance: "F07-TITLE1",
        line: 45444,
        kind: Kind::Label,
        var: "$QTITLE1",
        text_en: title1,
        text_de: title1,
        rect: Rect::new(16, 28, width - 32, 16),
        style_value: 1,
        tooltip_en: title1,
        tooltip_de: title1,
        font: FontSpec::new(10.0, 800, BOOKMAN),
        fg: 0,
        ..base
    });

    let list_style = 0x1 /* LVS_REPORT */ | 0x8 /* LVS_SHOWSELALWAYS */ | if sort { 0x10 /* LVS_SORTASCENDING */ } else { 0 };
    let (header, list_line, list_exstyle) = match branch {
        QuickDictBranch::ShowRegions2 => ("Name|GUID|Template|Region", 45455, -1),
        QuickDictBranch::NumSelMinusOne => ("Name|GUID", 45461, -1),
        QuickDictBranch::CheckBoxes => (
            "Name|GUID",
            if checkboxes > 0 { 45468 } else { 45470 },
            if checkboxes > 0 {
                4 /* $LVS_EX_CHECKBOXES */
            } else {
                -1
            },
        ),
        QuickDictBranch::ReadOnly => ("Name|GUID", 45478, -1),
    };
    specs.push(ControlSpec {
        instance: "F07-LIST",
        line: list_line,
        kind: Kind::ListView,
        var: "$QPICKLIST2",
        text_en: header,
        text_de: header,
        rect: Rect::new(16, 56, width - 32, height - 108),
        style_value: list_style,
        exstyle_value: list_exstyle,
        font: FontSpec::new(8.5, 400, SHELL),
        bg: COL_BACKCOLOR,
        ..base
    });

    // Buttons (45456–45484).
    let read_only = branch == QuickDictBranch::ReadOnly;
    let (ok_en, ok_de) = if read_only { pair("Close") } else { pair("OK") };
    let (cancel_en, cancel_de) = if read_only {
        pair("OK")
    } else {
        pair("Cancel")
    };
    let (ok_line, cancel_line) = match branch {
        QuickDictBranch::ShowRegions2 => (45456, 45458),
        QuickDictBranch::NumSelMinusOne => (45462, 45464),
        QuickDictBranch::CheckBoxes => (45472, 45474),
        QuickDictBranch::ReadOnly => (45481, 45483),
    };
    let ok_rect = if read_only {
        // $OK = "Close" off-screen at x = -268, y = $WH - 25.
        Rect::new(-268, height - 25, 64, 24)
    } else {
        Rect::new((width - 160) / 2, height - 40, 64, 24)
    };
    let cancel_rect = if read_only {
        // Visible "OK" button uses the $CANCEL variable (legacy naming).
        Rect::new((width - 64) / 2, height - 40, 64, 24)
    } else {
        Rect::new(width / 2 + 16, height - 40, 64, 24)
    };
    specs.push(ControlSpec {
        instance: "F07-OK",
        line: ok_line,
        kind: Kind::Button,
        var: "$OK",
        text_en: ok_en,
        text_de: ok_de,
        rect: ok_rect,
        style_value: 1, // $BS_DEFPUSHBUTTON
        tooltip_en: ok_en,
        tooltip_de: ok_de,
        // GUICtrlSetState($OK, $GUI_DISABLE) at 45476 (checkbox branch).
        enabled: branch != QuickDictBranch::CheckBoxes,
        ..base
    });
    specs.push(ControlSpec {
        instance: "F07-CANCEL",
        line: cancel_line,
        kind: Kind::Button,
        var: "$CANCEL",
        text_en: cancel_en,
        text_de: cancel_de,
        rect: cancel_rect,
        tooltip_en: cancel_en,
        tooltip_de: cancel_de,
        ..base
    });
    specs
}

fn mod_row_colour(entry: &str) -> u32 {
    match entry.parse::<i64>() {
        Ok(value) if value < MOD_GUID_BASE => COL_MOD_ORIGINAL,
        _ => COL_MOD_RANGE,
    }
}

/// Native `QUICKFROMDICT` dialog (45428–45601).
pub struct QuickFromDictDialog {
    pub form: NativeForm,
    pub lang: Lang,
    branch: QuickDictBranch,
    numsel: i32,
    checkboxes: i32,
    /// Row background colours decided at insertion (`entry GUID` → RGB);
    /// painted on `$QPICKLIST2` with `listview_set_row_color` after the list
    /// is filled and exposed via [`Self::row_background`].
    row_colours: Vec<(String, u32)>,
    /// `Some(joined GUID column)` when accepted with OK/Enter/double-click;
    /// `None` on cancel/close.
    pub result: Option<String>,
    pub done: bool,
    pub accepted: bool,
}

impl QuickFromDictDialog {
    /// Build, populate and show the dialog. The caller owns modality (disable
    /// its own window while the dialog is open; `run_modal` does this for
    /// the blocking [`quick_from_dict`] wrapper).
    pub fn open(
        resources: &Resources,
        lang: Lang,
        parent: HWND,
        options: &QuickFromDictOptions<'_>,
    ) -> Result<Self, String> {
        let width = options.width.max(120);
        let height = options.height.max(120);
        let branch = quick_dict_branch(options.numsel, options.show_regions);
        let title0 = leak(options.title0.to_owned());
        let title1 = leak(options.title1.to_owned());
        let specs = quick_from_dict_specs(
            title0,
            title1,
            width,
            height,
            branch,
            options.checkboxes,
            options.sort,
        );
        let specs: &'static [ControlSpec] = Box::leak(specs.into_boxed_slice());
        let window = popup_window("QUICKFROMDICT", 45437, width, height, false);
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            create_options(parent, width, height),
        )?;
        if branch == QuickDictBranch::CheckBoxes && options.checkboxes > 0 {
            form.listview_enable_checkboxes("$QPICKLIST2");
        }
        // Column widths (45515–45530).
        let proportional = width - 32;
        if options.show_regions == 2 {
            let third = proportional / 3;
            let ninth = proportional * 2 / 9;
            form.listview_set_column_width("$QPICKLIST2", 0, third);
            form.listview_set_column_width("$QPICKLIST2", 1, ninth);
            form.listview_set_column_width("$QPICKLIST2", 2, ninth);
            form.listview_set_column_width("$QPICKLIST2", 3, ninth);
        } else if options.single == 1 {
            form.listview_set_column_width("$QPICKLIST2", 0, width - 32);
            form.listview_set_column_width("$QPICKLIST2", 1, 80);
        } else if options.single == 2 {
            form.listview_set_column_width("$QPICKLIST2", 0, 0);
            form.listview_set_column_width("$QPICKLIST2", 1, width - 32);
        } else {
            form.listview_set_column_width("$QPICKLIST2", 0, width - 32 - 80);
            form.listview_set_column_width("$QPICKLIST2", 1, 80);
        }
        // Rows (45488–45514).
        let mut seen: Vec<String> = Vec::new();
        let mut row_colours: Vec<(String, u32)> = Vec::new();
        for raw in options.choices {
            let entry = raw.trim();
            if entry.is_empty() || seen.iter().any(|existing| existing == entry) {
                continue;
            }
            seen.push(entry.to_owned());
            let name = options.texts.text_for_id(entry);
            let region = options
                .region_of
                .map(|lookup| lookup(entry))
                .unwrap_or_default();
            let is_mod = options
                .is_mod_file
                .map(|check| check(entry))
                .unwrap_or(false);
            let cells: Vec<String> = if options.show_regions == 1 && is_mod {
                row_colours.push((entry.to_owned(), mod_row_colour(entry)));
                vec![format!("{name} ({region}, Mod)"), entry.to_owned()]
            } else if options.show_regions == 1 && !region.is_empty() {
                vec![format!("{name} ({region})"), entry.to_owned()]
            } else if options.show_regions == 2 {
                let template = options
                    .template_of
                    .map(|lookup| lookup(entry))
                    .unwrap_or_default();
                vec![name, entry.to_owned(), template, region]
            } else {
                vec![name, entry.to_owned()]
            };
            form.listview_add_row("$QPICKLIST2", &cells);
        }
        // Paint the mod-row colours on the real ListView once every row is
        // present: with `LVS_SORTASCENDING` each entry's display row is only
        // known after sorting, so resolve the GUID column (column 1) per row.
        let row_count = form.listview_count("$QPICKLIST2");
        for row in 0..row_count {
            let guid = form.listview_cell("$QPICKLIST2", row, 1);
            if let Some((_, colour)) = row_colours.iter().find(|(entry, _)| *entry == guid) {
                form.listview_set_row_color("$QPICKLIST2", row, *colour);
            }
        }
        let dialog = Self {
            form,
            lang,
            branch,
            numsel: options.numsel,
            checkboxes: options.checkboxes,
            row_colours,
            result: None,
            done: false,
            accepted: false,
        };
        dialog.refresh_ok();
        dialog.form.show();
        dialog.form.set_focus_var("$QPICKLIST2");
        Ok(dialog)
    }

    fn checked_count(&self) -> i32 {
        (0..self.form.listview_count("$QPICKLIST2"))
            .filter(|row| self.form.listview_is_checked("$QPICKLIST2", *row))
            .count() as i32
    }

    /// `$OK` enabled rule (45551–45555): in the checkbox branch OK is enabled
    /// when the checked count equals `$NUMSEL`; `$CHECKBOXES = 0`, `>= 1000`
    /// and every other branch enable OK. The original `$CC` accumulation bug
    /// is fixed (recomputed from the live ListView).
    pub fn ok_enabled(&self) -> bool {
        match self.branch {
            QuickDictBranch::CheckBoxes if self.checkboxes > 0 => {
                self.checked_count() == self.numsel
            }
            _ => true,
        }
    }

    /// Row background colour the original applied with `GUICtrlSetBkColor`
    /// (45501/45503) for `$SHOWREGIONS = 1` mod rows (`None` otherwise);
    /// painted on `$QPICKLIST2` with `listview_set_row_color`.
    pub fn row_background(&self, row: usize) -> Option<u32> {
        let guid = self.form.listview_cell("$QPICKLIST2", row, 1);
        self.row_colours
            .iter()
            .find(|(entry, _)| *entry == guid)
            .map(|(_, colour)| *colour)
    }

    fn refresh_ok(&self) {
        self.form.set_enabled_var("$OK", self.ok_enabled());
    }

    fn accept(&mut self) {
        if !self.ok_enabled() {
            return;
        }
        let rows: Vec<usize> = if self.checkboxes > 0 {
            (0..self.form.listview_count("$QPICKLIST2"))
                .filter(|row| self.form.listview_is_checked("$QPICKLIST2", *row))
                .collect()
        } else {
            self.form.listview_selected_rows("$QPICKLIST2")
        };
        let mut values: Vec<String> = Vec::new();
        for row in rows {
            let guid = self.form.listview_cell("$QPICKLIST2", row, 1);
            if !guid.is_empty() {
                values.push(guid);
            }
        }
        self.result = Some(values.join("|"));
        self.accepted = true;
        self.done = true;
    }

    fn cancel(&mut self) {
        self.result = None;
        self.accepted = false;
        self.done = true;
    }

    /// Process one UI event directed at the dialog window. Returns `true` when
    /// the dialog is finished (`result` holds the joined GUID column or
    /// `None` after cancel).
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.cancel();
                true
            }
            // $GUI_EVENT_SECONDARYUP cancels (45569–45575).
            UiEvent::ContextMenu { window, .. } if window == hwnd => {
                self.cancel();
                true
            }
            UiEvent::Key { vk, .. } => match vk {
                VK_RETURN => {
                    self.accept();
                    self.done
                }
                VK_ESCAPE => {
                    self.cancel();
                    true
                }
                _ => false,
            },
            UiEvent::Command { window, id, .. } if window == hwnd => {
                match self.form.var_by_control_id(id) {
                    Some("$OK") => {
                        self.accept();
                        self.done
                    }
                    Some("$CANCEL") => {
                        self.cancel();
                        true
                    }
                    _ => {
                        // Any other click acts as $GUI_EVENT_PRIMARYUP → refresh.
                        self.refresh_ok();
                        false
                    }
                }
            }
            UiEvent::Notify { window, id, code } if window == hwnd => {
                if self.form.var_by_control_id(id) != Some("$QPICKLIST2") {
                    return false;
                }
                match code as i32 {
                    LVN_ITEMCHANGING | LVN_ITEMCHANGED | NM_CLICK => {
                        self.refresh_ok();
                        false
                    }
                    // $IDDBLCLK = -9998 on $QPICKLIST2 (45008–45009): accepts
                    // only when $CHECKBOXES = 0 (45547–45550).
                    NM_DBLCLK if self.checkboxes == 0 => {
                        self.accept();
                        self.done
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }
}

impl ModalCore for QuickFromDictDialog {
    type Output = Option<String>;

    fn form_ref(&self) -> &NativeForm {
        &self.form
    }

    fn process_event(&mut self, event: UiEvent) -> bool {
        self.handle_event(event)
    }

    fn take_result(&mut self) -> Option<String> {
        self.result.clone()
    }
}

/// Blocking `QUICKFROMDICT` helper: returns `Some("|" -joined GUID column)`
/// on OK/Enter/double-click and `None` on Cancel/Esc/right-click/close.
pub fn quick_from_dict(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &QuickFromDictOptions<'_>,
) -> Option<String> {
    let dialog = QuickFromDictDialog::open(resources, lang, parent, options).ok()?;
    run_modal(dialog, parent, true, None)
}

/// `QUICKDICT($TITLE0, $TITLE1, $CHOICESDICT, $PARENT, $NUMSEL, $CHECKBOXES,
/// $WIDTH, $HEIGHT, $SORT, $SHOWREGIONS, $SINGLE)` (45421–45426): feeds the
/// dictionary keys (in dictionary iteration order) into [`quick_from_dict`].
#[allow(clippy::too_many_arguments)]
pub fn quick_dict(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    title0: &str,
    title1: &str,
    keys: &[String],
    numsel: i32,
    checkboxes: i32,
    width: i32,
    height: i32,
    sort: bool,
    show_regions: i32,
    single: i32,
    texts: &GameTexts,
    region_of: Option<&dyn Fn(&str) -> String>,
    template_of: Option<&dyn Fn(&str) -> String>,
    is_mod_file: Option<&dyn Fn(&str) -> bool>,
) -> Option<String> {
    let options = QuickFromDictOptions {
        title0,
        title1,
        choices: keys,
        numsel,
        checkboxes,
        width,
        height,
        sort,
        show_regions,
        single,
        texts,
        region_of,
        template_of,
        is_mod_file,
    };
    quick_from_dict(parent, lang, resources, &options)
}

// ===========================================================================
// F08 — REFRESHWORKSPACES + FILEDLG (45609–45680)
// ===========================================================================

/// `FILEDLG` window size (`$GUIW = 400`, `$GUIH = 350`, 45617–45618).
pub const FILE_DLG_WIDTH: i32 = 400;
pub const FILE_DLG_HEIGHT: i32 = 350;

/// Inputs of one `FILEDLG` call (45616).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileDlgOptions<'a> {
    /// `$TITLE` — label caption (caller passes translated text or the English key).
    pub title: &'a str,
    /// `$FOLDER` — folder prefix used to list, delete and prefix the result
    /// (normalised to end with a separator for the OK/double-click result).
    pub folder: &'a str,
    /// `$FILTER` — `_FileListToArray` wildcard (e.g. `"*.wsp"`).
    pub filter: &'a str,
    /// `$MUST_EXIST` — accepted for signature parity; the original body never
    /// reads it.
    pub must_exist: bool,
}

/// Case-insensitive Windows-like wildcard match (`*`, `?`).
fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ti));
            pi += 1;
        } else if let Some((star_pi, star_ti)) = star {
            pi = star_pi + 1;
            ti = star_ti + 1;
            star = Some((star_pi, ti));
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Data half of `REFRESHWORKSPACES($LIST, $FOLDER, $FILTER)` (45609–45615):
/// every file in `folder` whose name matches the wildcard `filter`
/// (`$FLTA_FILES`), sorted case-insensitively so the result is deterministic
/// across filesystems. A missing folder yields an empty list (AutoIt
/// `_FileListToArray` error → empty array).
pub fn refresh_workspaces(folder: &Path, filter: &str) -> Vec<String> {
    let pattern = if filter.trim().is_empty() {
        "*"
    } else {
        filter
    };
    let mut names: Vec<String> = Vec::new();
    let Ok(entries) = std::fs::read_dir(folder) else {
        return names;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if wildcard_match(pattern, name) {
            names.push(name.to_owned());
        }
    }
    names.sort_by_key(|name| name.to_lowercase());
    names
}

fn file_dlg_specs(title: &'static str) -> Vec<ControlSpec> {
    let mut specs = frame_specs("FILEDLG", FILE_DLG_WIDTH, FILE_DLG_HEIGHT).to_vec();
    let base = base_spec("FILEDLG", FontSpec::new(11.0, 200, BOOKMAN));
    let (ok_en, ok_de) = pair("OK");
    let (delete_en, delete_de) = pair("Delete");
    let (cancel_en, cancel_de) = pair("Cancel");
    // $TITLE label (45624–45626).
    specs.push(ControlSpec {
        instance: "F08-TITLE",
        line: 45624,
        kind: Kind::Label,
        var: "$LTITLE",
        text_en: title,
        text_de: title,
        rect: Rect::new(16, 16, FILE_DLG_WIDTH - 32, 24),
        font: FontSpec::new(12.0, 800, BOOKMAN),
        bg: COL_BACKCOLOR,
        ..base
    });
    // $INPUT (45628–45630).
    specs.push(ControlSpec {
        instance: "F08-INPUT",
        line: 45628,
        kind: Kind::Input,
        var: "$INPUT",
        rect: Rect::new(16, 44, FILE_DLG_WIDTH - 32, 24),
        bg: COL_BACKCOLOR,
        ..base
    });
    // $LIST (45632–45634): LVS_LIST.
    specs.push(ControlSpec {
        instance: "F08-LIST",
        line: 45632,
        kind: Kind::ListView,
        var: "$LIST",
        rect: Rect::new(16, 72, FILE_DLG_WIDTH - 32, FILE_DLG_HEIGHT - 128),
        style_value: 3, // BitOR($LVS_LIST, 0)
        bg: COL_BACKCOLOR,
        ..base
    });
    // Buttons (45635–45643).
    specs.push(ControlSpec {
        instance: "F08-OK",
        line: 45635,
        kind: Kind::Button,
        var: "$BT_OK",
        text_en: ok_en,
        text_de: ok_de,
        rect: Rect::new(16, FILE_DLG_HEIGHT - 40, 80, 24),
        bg: COL_GREEN,
        ..base
    });
    specs.push(ControlSpec {
        instance: "F08-DELETE",
        line: 45638,
        kind: Kind::Button,
        var: "$BT_DELETE",
        text_en: delete_en,
        text_de: delete_de,
        rect: Rect::new(160, FILE_DLG_HEIGHT - 40, 80, 24),
        bg: COL_YELLOW,
        ..base
    });
    specs.push(ControlSpec {
        instance: "F08-CANCEL",
        line: 45641,
        kind: Kind::Button,
        var: "$BT_CANCEL",
        text_en: cancel_en,
        text_de: cancel_de,
        rect: Rect::new(FILE_DLG_WIDTH - 96, FILE_DLG_HEIGHT - 40, 80, 24),
        bg: COL_RED,
        ..base
    });
    specs
}

/// Native `FILEDLG` workspace/file dialog (45616–45680).
pub struct FileDlgDialog {
    pub form: NativeForm,
    pub lang: Lang,
    dir: PathBuf,
    folder_prefix: String,
    filter: String,
    /// `Some(folder + name)` on OK/Enter/double-click; `None` on cancel/close.
    pub result: Option<String>,
    pub done: bool,
    pub accepted: bool,
}

impl FileDlgDialog {
    /// Build, populate (`REFRESHWORKSPACES`) and show the dialog.
    pub fn open(
        resources: &Resources,
        lang: Lang,
        parent: HWND,
        options: &FileDlgOptions<'_>,
    ) -> Result<Self, String> {
        let title = leak(options.title.to_owned());
        let specs = file_dlg_specs(title);
        let specs: &'static [ControlSpec] = Box::leak(specs.into_boxed_slice());
        let window = popup_window("FILEDLG", 45621, FILE_DLG_WIDTH, FILE_DLG_HEIGHT, false);
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            create_options(parent, FILE_DLG_WIDTH, FILE_DLG_HEIGHT),
        )?;
        let raw_folder = options.folder.to_owned();
        let folder_prefix = if raw_folder.ends_with('\\') || raw_folder.ends_with('/') {
            raw_folder.clone()
        } else {
            format!("{raw_folder}\\")
        };
        let dialog = Self {
            form,
            lang,
            dir: PathBuf::from(&raw_folder),
            folder_prefix,
            filter: options.filter.to_owned(),
            result: None,
            done: false,
            accepted: false,
        };
        dialog.refresh_list();
        dialog.form.show();
        Ok(dialog)
    }

    /// `REFRESHWORKSPACES($LIST, $FOLDER, $FILTER)`: reset the `$LIST` rows and
    /// insert the current folder listing.
    pub fn refresh_list(&self) {
        self.form.listview_clear("$LIST");
        for name in refresh_workspaces(&self.dir, &self.filter) {
            self.form.listview_add_row("$LIST", &[name]);
        }
    }

    fn ok_action(&mut self) -> bool {
        // $BT_OK: non-empty input only; returns $FOLDER & $INPUT.
        let text = self.form.text("$INPUT");
        if text.is_empty() {
            return false;
        }
        self.result = Some(format!("{}{}", self.folder_prefix, text));
        self.accepted = true;
        self.done = true;
        true
    }

    fn accept_row(&mut self, row: usize) -> bool {
        let text = self.form.listview_cell("$LIST", row, 0);
        if text.is_empty() {
            return false;
        }
        self.result = Some(format!("{}{}", self.folder_prefix, text));
        self.accepted = true;
        self.done = true;
        true
    }

    fn delete_selected(&mut self) {
        if let Some(row) = self.form.listview_selected("$LIST") {
            let name = self.form.listview_cell("$LIST", row, 0);
            if !name.is_empty() {
                let _ = std::fs::remove_file(self.dir.join(&name));
            }
        }
        self.refresh_list();
    }

    fn cancel(&mut self) {
        self.result = None;
        self.accepted = false;
        self.done = true;
    }

    /// Feed one UI event to the dialog. Returns `true` when finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.cancel();
                true
            }
            UiEvent::Key { vk, .. } => match vk {
                // Added keyboard handling (deviation 6): Enter = OK, Esc = Cancel.
                VK_RETURN => self.ok_action(),
                VK_ESCAPE => {
                    self.cancel();
                    true
                }
                _ => false,
            },
            UiEvent::Command { window, id, .. } if window == hwnd => {
                match self.form.var_by_control_id(id) {
                    Some("$BT_OK") => self.ok_action(),
                    Some("$BT_CANCEL") => {
                        self.cancel();
                        true
                    }
                    Some("$BT_DELETE") => {
                        self.delete_selected();
                        false
                    }
                    _ => false,
                }
            }
            UiEvent::Notify { window, id, code } if window == hwnd => {
                if self.form.var_by_control_id(id) != Some("$LIST") {
                    return false;
                }
                match code as i32 {
                    // NM_CLICK on a generic ListView ($IDDBLCLK = 2, 45101):
                    // copies the selected row text into $INPUT.
                    NM_CLICK => {
                        if let Some(row) = self.form.listview_selected("$LIST") {
                            let text = self.form.listview_cell("$LIST", row, 0);
                            if !text.is_empty() {
                                self.form.set_text("$INPUT", &text);
                            }
                        }
                        false
                    }
                    // NM_DBLCLK ($IDDBLCLK = 1, 45043): returns $FOLDER & text.
                    NM_DBLCLK => match self.form.listview_selected("$LIST") {
                        Some(row) => self.accept_row(row),
                        None => false,
                    },
                    _ => false,
                }
            }
            _ => false,
        }
    }
}

impl ModalCore for FileDlgDialog {
    type Output = Option<String>;

    fn form_ref(&self) -> &NativeForm {
        &self.form
    }

    fn process_event(&mut self, event: UiEvent) -> bool {
        self.handle_event(event)
    }

    fn take_result(&mut self) -> Option<String> {
        self.result.clone()
    }
}

/// Blocking `FILEDLG` helper: `Some(folder + name)` on OK/Enter/double-click,
/// `None` on Cancel/Esc/close.
pub fn file_dlg(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &FileDlgOptions<'_>,
) -> Option<String> {
    let dialog = FileDlgDialog::open(resources, lang, parent, options).ok()?;
    run_modal(dialog, parent, true, None)
}

// ===========================================================================
// F19 — GETOBJECTPERCENT (55646–55711)
// ===========================================================================

/// Replacement for `QUICKLOAD("", $XTEXT, 1, 0, $PARENT)`: receives the
/// filter and returns the chosen GUID (`None`/empty = picker cancelled).
/// Editors pass a closure that runs the native `QuickLoad` dialog; tests pass
/// synthetic GUIDs.
pub type ObjectPickerFn<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Inputs of one `GETOBJECTPERCENT` call (55646).
///
/// `$XTEXT`, `$DEFOBJ`, `$DEFPERCENT`, `$SHOW_PERCENT`; the `ByRef` outputs
/// are returned as [`ObjectPercent`] (`confirm()`), and `$PARENT` is the
/// owner handle passed to [`ObjectPercentDialog::open`] / [`get_object_percent`].
pub struct ObjectPercentOptions<'a> {
    /// `$XTEXT` — QuickLoad filter passed to the object picker (e.g. `"#_pProducts"`).
    pub filter: &'a str,
    /// `$DEFOBJ` — initial object GUID (empty = none selected, shows `- Select -`).
    pub object: &'a str,
    /// `$DEFPERCENT` — initial percent/value text.
    pub percent: &'a str,
    /// `$SHOW_PERCENT` — shows the `%` label and the 40 px input instead of 64 px.
    pub show_percent: bool,
    /// `TEXTFORID` dictionary for the object button label.
    pub texts: &'a GameTexts,
    /// Replacement for `QUICKLOAD("", $XTEXT, 1, 0, $PARENT)`.
    pub object_picker: Option<ObjectPickerFn<'a>>,
}

fn object_percent_specs(
    title: (&'static str, &'static str),
    object_label: (&'static str, &'static str),
    percent: &'static str,
    object: &'static str,
    show_percent: bool,
) -> Vec<ControlSpec> {
    let mut specs = frame_specs("GETOBJECTPERCENT", 296, 140).to_vec();
    let base = base_spec("GETOBJECTPERCENT", FontSpec::new(10.0, 400, BOOKMAN));
    let (ok_en, ok_de) = pair("OK");
    let (cancel_en, cancel_de) = pair("Cancel");
    // "Pick an object" label (55660–55661).
    specs.push(ControlSpec {
        instance: "F19-TITLE",
        line: 55660,
        kind: Kind::Label,
        var: "$LTITLE",
        text_en: title.0,
        text_de: title.1,
        rect: Rect::new(16, 12, 296 - 32, 24),
        tooltip_en: title.0,
        tooltip_de: title.1,
        font: FontSpec::new(12.0, 600, BOOKMAN),
        ..base
    });
    // $DOBJECT (55663–55667).
    specs.push(ControlSpec {
        instance: "F19-OBJECT",
        line: if object.is_empty() { 55666 } else { 55664 },
        kind: Kind::Button,
        var: "$DOBJECT",
        text_en: object_label.0,
        text_de: object_label.1,
        rect: Rect::new(16, 48, 190, 24),
        ..base
    });
    // $DPERCENT (+ "%" label) (55669–55674).
    if show_percent {
        specs.push(ControlSpec {
            instance: "F19-PERCENT",
            line: 55670,
            kind: Kind::Input,
            var: "$DPERCENT",
            text_en: percent,
            text_de: percent,
            rect: Rect::new(210, 48, 40, 24),
            style_value: 1, // $ES_CENTER
            ..base
        });
        specs.push(ControlSpec {
            instance: "F19-PERCENT-LABEL",
            line: 55671,
            kind: Kind::Label,
            var: "$LPERCENT",
            text_en: "%",
            text_de: "%",
            rect: Rect::new(250, 48, 24, 24),
            ..base
        });
    } else {
        specs.push(ControlSpec {
            instance: "F19-PERCENT",
            line: 55673,
            kind: Kind::Input,
            var: "$DPERCENT",
            text_en: percent,
            text_de: percent,
            rect: Rect::new(210, 48, 64, 24),
            style_value: 1,
            ..base
        });
    }
    // $DID hidden input (55675–55676).
    specs.push(ControlSpec {
        instance: "F19-DID",
        line: 55675,
        kind: Kind::Input,
        var: "$DID",
        text_en: object,
        text_de: object,
        rect: Rect::new(-100, -100, 10, 20),
        visible: false,
        ..base
    });
    // $_OK / $_NO (55677–55678): BS_BITMAP dropped so the captions render.
    specs.push(ControlSpec {
        instance: "F19-OK",
        line: 55677,
        kind: Kind::Button,
        var: "$_OK",
        text_en: ok_en,
        text_de: ok_de,
        rect: Rect::new(48, 100, 80, 24),
        style_value: 1, // $BS_DEFPUSHBUTTON (original also had $BS_BITMAP)
        tooltip_en: ok_en,
        tooltip_de: ok_de,
        ..base
    });
    specs.push(ControlSpec {
        instance: "F19-CANCEL",
        line: 55678,
        kind: Kind::Button,
        var: "$_NO",
        text_en: cancel_en,
        text_de: cancel_de,
        rect: Rect::new(168, 100, 80, 24),
        tooltip_en: cancel_en,
        tooltip_de: cancel_de,
        ..base
    });
    specs
}

/// Native `GETOBJECTPERCENT` dialog (55646–55711).
pub struct ObjectPercentDialog<'a> {
    pub form: NativeForm,
    pub lang: Lang,
    filter: &'a str,
    show_percent: bool,
    texts: &'a GameTexts,
    object_picker: Option<ObjectPickerFn<'a>>,
    /// Confirmed `ObjectPercent` (both `ByRef` values) on OK; `None` on
    /// cancel/close or when no object was selected.
    pub result: Option<ObjectPercent>,
    pub done: bool,
    pub accepted: bool,
}

impl<'a> ObjectPercentDialog<'a> {
    /// Build and show the dialog. `$DEFOBJ`/`$DEFPERCENT` are the initial values.
    pub fn open(
        resources: &Resources,
        lang: Lang,
        parent: HWND,
        options: &ObjectPercentOptions<'a>,
    ) -> Result<Self, String> {
        let title = pair("Pick an object");
        let (select_en, select_de) = pair("- Select -");
        let object_label = if options.object.is_empty() {
            select_en
        } else {
            leak(options.texts.text_for_id(options.object))
        };
        let object_label_de = if options.object.is_empty() {
            select_de
        } else {
            object_label
        };
        let percent = leak(options.percent.to_owned());
        let object = leak(options.object.to_owned());
        let specs = object_percent_specs(
            title,
            (object_label, object_label_de),
            percent,
            object,
            options.show_percent,
        );
        let specs: &'static [ControlSpec] = Box::leak(specs.into_boxed_slice());
        let window = popup_window("GETOBJECTPERCENT", 55656, 296, 140, true);
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            create_options(parent, 296, 140),
        )?;
        let dialog = Self {
            form,
            lang,
            filter: options.filter,
            show_percent: options.show_percent,
            texts: options.texts,
            object_picker: options.object_picker,
            result: None,
            done: false,
            accepted: false,
        };
        dialog.form.show();
        dialog.form.set_focus_var("$DPERCENT");
        Ok(dialog)
    }

    fn accept(&mut self) {
        // $DEFOBJ = GUICtrlRead($DID); $DEFPERCENT = GUICtrlRead($DPERCENT);
        // $RET = $DEFOBJ (55698–55702).
        let state = ObjectPercent::new(
            self.form.text("$DID"),
            self.form.text("$DPERCENT"),
            self.show_percent,
        );
        match state.confirm() {
            Some(confirmed) => {
                self.result = Some(confirmed);
                self.accepted = true;
            }
            None => {
                self.result = None;
                self.accepted = false;
            }
        }
        self.done = true;
    }

    fn cancel(&mut self) {
        self.result = None;
        self.accepted = false;
        self.done = true;
    }

    /// Feed one UI event to the dialog. Returns `true` when finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.cancel();
                true
            }
            UiEvent::Key { vk, .. } => match vk {
                VK_RETURN => {
                    self.accept();
                    true
                }
                VK_ESCAPE => {
                    self.cancel();
                    true
                }
                _ => false,
            },
            UiEvent::Command { window, id, .. } if window == hwnd => {
                match self.form.var_by_control_id(id) {
                    // $DOBJECT (55692–55697): QUICKLOAD + TEXTFORID update.
                    Some("$DOBJECT") => {
                        if let Some(picker) = self.object_picker {
                            if let Some(res) = picker(self.filter) {
                                if !res.is_empty() {
                                    self.form.set_text("$DID", &res);
                                    let label = self.texts.text_for_id(&res);
                                    self.form.set_text("$DOBJECT", &label);
                                }
                            }
                        }
                        false
                    }
                    Some("$_OK") => {
                        self.accept();
                        true
                    }
                    Some("$_NO") => {
                        self.cancel();
                        true
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }
}

impl ModalCore for ObjectPercentDialog<'_> {
    type Output = Option<ObjectPercent>;

    fn form_ref(&self) -> &NativeForm {
        &self.form
    }

    fn process_event(&mut self, event: UiEvent) -> bool {
        self.handle_event(event)
    }

    fn take_result(&mut self) -> Option<ObjectPercent> {
        self.result.clone()
    }
}

/// Blocking `GETOBJECTPERCENT` helper: returns the confirmed [`ObjectPercent`]
/// (object GUID + percent/value, `show_percent`) on OK, `None` on
/// Cancel/Esc/close or when no object is selected.
pub fn get_object_percent(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &ObjectPercentOptions<'_>,
) -> Option<ObjectPercent> {
    let dialog = ObjectPercentDialog::open(resources, lang, parent, options).ok()?;
    // DESATURATEGUI_ON($PARENT, -50) (55653), gated by $G_DESATURATE_VALUE.
    let desaturation = ModalDesaturation::on(parent, resources);
    run_modal(dialog, parent, true, Some(desaturation))
}

// ===========================================================================
// F20 — GETOBJECTREPLACE (55712–55785)
// ===========================================================================

/// Inputs of one `GETOBJECTREPLACE($XTEXT, $PARENT, ByRef $DEFSRC,
/// ByRef $DEFDST)` call (55712).
pub struct ObjectReplaceOptions<'a> {
    /// `$XTEXT` — QuickLoad filter passed to the object picker (e.g. `"#_pProducts"`).
    pub filter: &'a str,
    /// `$DEFSRC` — initial source object GUID (`$DID1`).
    pub source: &'a str,
    /// `$DEFDST` — initial replacement object GUID (`$DID2`).
    pub target: &'a str,
    /// `TEXTFORID` dictionary for both object buttons.
    pub texts: &'a GameTexts,
    /// Replacement for `QUICKLOAD("", $XTEXT, 1, 0, $PARENT)`.
    pub object_picker: Option<ObjectPickerFn<'a>>,
}

fn object_replace_specs(
    replace: (&'static str, &'static str),
    with: (&'static str, &'static str),
    first: (&'static str, &'static str),
    second: (&'static str, &'static str),
    first_line: u32,
    second_line: u32,
) -> Vec<ControlSpec> {
    let mut specs = frame_specs("GETOBJECTREPLACE", 416, 148).to_vec();
    let base = base_spec("GETOBJECTREPLACE", FontSpec::new(10.0, 400, BOOKMAN));
    let (ok_en, ok_de) = pair("OK");
    let (cancel_en, cancel_de) = pair("Cancel");
    let heading = FontSpec::new(12.0, 600, BOOKMAN);
    // "Replace" / "with" labels (55728–55731).
    specs.push(ControlSpec {
        instance: "F20-REPLACE",
        line: 55728,
        kind: Kind::Label,
        var: "$LREPLACE",
        text_en: replace.0,
        text_de: replace.1,
        rect: Rect::new(16, 20, 190, 24),
        tooltip_en: replace.0,
        tooltip_de: replace.1,
        font: heading,
        ..base
    });
    specs.push(ControlSpec {
        instance: "F20-WITH",
        line: 55730,
        kind: Kind::Label,
        var: "$LWITH",
        text_en: with.0,
        text_de: with.1,
        rect: Rect::new(210, 20, 190, 24),
        tooltip_en: with.0,
        tooltip_de: with.1,
        font: heading,
        ..base
    });
    // $DOBJECT1 / $DOBJECT2 (55732–55742).
    specs.push(ControlSpec {
        instance: "F20-OBJECT1",
        line: first_line,
        kind: Kind::Button,
        var: "$DOBJECT1",
        text_en: first.0,
        text_de: first.1,
        rect: Rect::new(16, 48, 190, 24),
        ..base
    });
    specs.push(ControlSpec {
        instance: "F20-OBJECT2",
        line: second_line,
        kind: Kind::Button,
        var: "$DOBJECT2",
        text_en: second.0,
        text_de: second.1,
        rect: Rect::new(210, 48, 190, 24),
        ..base
    });
    // $_OK / $_NO (55743–55744): BS_BITMAP dropped so the captions render.
    specs.push(ControlSpec {
        instance: "F20-OK",
        line: 55743,
        kind: Kind::Button,
        var: "$_OK",
        text_en: ok_en,
        text_de: ok_de,
        rect: Rect::new(108, 108, 80, 24),
        style_value: 1, // $BS_DEFPUSHBUTTON (original also had $BS_BITMAP)
        tooltip_en: ok_en,
        tooltip_de: ok_de,
        ..base
    });
    specs.push(ControlSpec {
        instance: "F20-CANCEL",
        line: 55744,
        kind: Kind::Button,
        var: "$_NO",
        text_en: cancel_en,
        text_de: cancel_de,
        rect: Rect::new(228, 108, 80, 24),
        tooltip_en: cancel_en,
        tooltip_de: cancel_de,
        ..base
    });
    specs
}

/// Native `GETOBJECTREPLACE` dialog (55712–55785).
pub struct ObjectReplaceDialog<'a> {
    pub form: NativeForm,
    pub lang: Lang,
    filter: &'a str,
    texts: &'a GameTexts,
    object_picker: Option<ObjectPickerFn<'a>>,
    /// `$DID1` / `$DID2` (local copies of `$DEFSRC` / `$DEFDST`).
    did1: String,
    did2: String,
    /// Confirmed [`ObjectReplace`] on OK (`source` non-empty); `None` on
    /// cancel/close or when the source object is empty.
    pub result: Option<ObjectReplace>,
    pub done: bool,
    pub accepted: bool,
}

impl<'a> ObjectReplaceDialog<'a> {
    /// Build and show the dialog with the initial `$DEFSRC` / `$DEFDST`.
    pub fn open(
        resources: &Resources,
        lang: Lang,
        parent: HWND,
        options: &ObjectReplaceOptions<'a>,
    ) -> Result<Self, String> {
        let replace = pair("Replace");
        let with = pair("with");
        let (select_en, select_de) = pair("- Select -");
        let first_en = if options.source.is_empty() {
            select_en
        } else {
            leak(options.texts.text_for_id(options.source))
        };
        let first_de = if options.source.is_empty() {
            select_de
        } else {
            first_en
        };
        let second_en = if options.target.is_empty() {
            select_en
        } else {
            leak(options.texts.text_for_id(options.target))
        };
        let second_de = if options.target.is_empty() {
            select_de
        } else {
            second_en
        };
        let specs = object_replace_specs(
            replace,
            with,
            (first_en, first_de),
            (second_en, second_de),
            if options.source.is_empty() {
                55736
            } else {
                55734
            },
            if options.target.is_empty() {
                55741
            } else {
                55739
            },
        );
        let specs: &'static [ControlSpec] = Box::leak(specs.into_boxed_slice());
        let window = popup_window("GETOBJECTREPLACE", 55724, 416, 148, true);
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            create_options(parent, 416, 148),
        )?;
        let dialog = Self {
            form,
            lang,
            filter: options.filter,
            texts: options.texts,
            object_picker: options.object_picker,
            did1: options.source.to_owned(),
            did2: options.target.to_owned(),
            result: None,
            done: false,
            accepted: false,
        };
        dialog.form.show();
        Ok(dialog)
    }

    /// Current `$DID1` / `$DID2` values (source / replacement GUIDs).
    pub fn values(&self) -> (&str, &str) {
        (&self.did1, &self.did2)
    }

    fn pick_into(&mut self, first: bool) {
        let Some(picker) = self.object_picker else {
            return;
        };
        let Some(res) = picker(self.filter) else {
            return;
        };
        if res.is_empty() {
            return;
        }
        let label = self.texts.text_for_id(&res);
        let (var, slot) = if first {
            ("$DOBJECT1", &mut self.did1)
        } else {
            ("$DOBJECT2", &mut self.did2)
        };
        *slot = res;
        self.form.set_text(var, &label);
    }

    fn accept(&mut self) {
        // $DEFSRC = $DID1; $DEFDST = $DID2; $RET = $DID1 & ";" & $DID2
        // (55772–55776) — `ObjectReplace::confirm` rejects an empty source.
        let state = ObjectReplace::new(self.did1.clone(), self.did2.clone());
        match state.confirm() {
            Some(confirmed) => {
                self.result = Some(confirmed);
                self.accepted = true;
            }
            None => {
                self.result = None;
                self.accepted = false;
            }
        }
        self.done = true;
    }

    fn cancel(&mut self) {
        self.result = None;
        self.accepted = false;
        self.done = true;
    }

    /// Feed one UI event to the dialog. Returns `true` when finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.cancel();
                true
            }
            UiEvent::Key { vk, .. } => match vk {
                VK_RETURN => {
                    self.accept();
                    true
                }
                VK_ESCAPE => {
                    self.cancel();
                    true
                }
                _ => false,
            },
            UiEvent::Command { window, id, .. } if window == hwnd => {
                match self.form.var_by_control_id(id) {
                    Some("$DOBJECT1") => {
                        self.pick_into(true);
                        false
                    }
                    Some("$DOBJECT2") => {
                        self.pick_into(false);
                        false
                    }
                    Some("$_OK") => {
                        self.accept();
                        true
                    }
                    Some("$_NO") => {
                        self.cancel();
                        true
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }
}

impl ModalCore for ObjectReplaceDialog<'_> {
    type Output = Option<ObjectReplace>;

    fn form_ref(&self) -> &NativeForm {
        &self.form
    }

    fn process_event(&mut self, event: UiEvent) -> bool {
        self.handle_event(event)
    }

    fn take_result(&mut self) -> Option<ObjectReplace> {
        self.result.clone()
    }
}

/// Blocking `GETOBJECTREPLACE` helper: returns the confirmed [`ObjectReplace`]
/// (`to_semicolon_string()` is the AutoIt `$DID1 & ";" & $DID2` return) on OK,
/// `None` on Cancel/Esc/close or when the source object is empty.
pub fn get_object_replace(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &ObjectReplaceOptions<'_>,
) -> Option<ObjectReplace> {
    let dialog = ObjectReplaceDialog::open(resources, lang, parent, options).ok()?;
    // DESATURATEGUI_ON($PARENT, -50) (55721), gated by $G_DESATURATE_VALUE.
    let desaturation = ModalDesaturation::on(parent, resources);
    run_modal(dialog, parent, true, Some(desaturation))
}

// ===========================================================================
// F22 — STRING_TO_BINARY (55845–55897)
// ===========================================================================

/// `StringToBinary($text, 2)` (`$SB_UTF16LE`) without the `0x` prefix
/// (`StringTrimLeft($BIN, 2)`, 55883–55884): uppercase hexadecimal of the
/// UTF-16LE bytes of `text` (`"AB"` → `"41004200"`, `""` → `""`).
pub fn string_to_binary_hex(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 4);
    for unit in text.encode_utf16() {
        for byte in unit.to_le_bytes() {
            let _ = write!(&mut out, "{byte:02X}");
        }
    }
    out
}

/// `BinaryToString("0x" & $hex, 2)` (`$SB_UTF16LE`, 55887): decodes
/// hex-encoded UTF-16LE bytes (optional `0x` prefix, upper/lower case) back to
/// text. Odd digit counts, non-hex characters, odd byte counts and unpaired
/// surrogates are rejected with an explicit error (the original wrote the
/// failed result as an empty string and only set `@error`).
pub fn binary_hex_to_string(hex: &str) -> Result<String, String> {
    let trimmed = hex.trim();
    let digits = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    let digits: Vec<char> = digits.chars().collect();
    if digits.len() % 2 != 0 {
        return Err("binary hex string has an odd number of digits".to_owned());
    }
    let mut bytes: Vec<u8> = Vec::with_capacity(digits.len() / 2);
    for pair in digits.as_chunks::<2>().0 {
        let hi = pair[0]
            .to_digit(16)
            .ok_or_else(|| format!("invalid hex digit {:?}", pair[0]))?;
        let lo = pair[1]
            .to_digit(16)
            .ok_or_else(|| format!("invalid hex digit {:?}", pair[1]))?;
        bytes.push(((hi << 4) | lo) as u8);
    }
    if bytes.len() % 2 != 0 {
        return Err("binary data is not a whole number of UTF-16 code units".to_owned());
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|chunk| u16::from_le_bytes(*chunk))
        .collect();
    String::from_utf16(&units).map_err(|_| "binary data is not valid UTF-16LE text".to_owned())
}

fn string_to_binary_specs() -> Vec<ControlSpec> {
    let mut specs = frame_specs("STRING_TO_BINARY", 300, 210).to_vec();
    let base = base_spec("STRING_TO_BINARY", FontSpec::new(10.0, 400, BOOKMAN));
    let (string_en, string_de) = pair("string");
    let (binary_en, binary_de) = pair("binary");
    let (str_to_bin_en, str_to_bin_de) = pair("StrToBin");
    let (bin_to_str_en, bin_to_str_de) = pair("BinToStr");
    let (cancel_en, cancel_de) = pair("Cancel");
    // $DTEXT / $DUSERINPUT (55859–55860).
    specs.push(ControlSpec {
        instance: "F22-STRING-LABEL",
        line: 55859,
        kind: Kind::Label,
        var: "$DTEXT",
        text_en: string_en,
        text_de: string_de,
        rect: Rect::new(8, 12, 284, 24),
        style_value: 1, // $SS_CENTER
        tooltip_en: string_en,
        tooltip_de: string_de,
        ..base
    });
    specs.push(ControlSpec {
        instance: "F22-STRING-INPUT",
        line: 55860,
        kind: Kind::Input,
        var: "$DUSERINPUT",
        rect: Rect::new(8, 32, 284, 24),
        ..base
    });
    // $DTEXT2 / $DUSERINPUT2 (55861–55862).
    specs.push(ControlSpec {
        instance: "F22-BINARY-LABEL",
        line: 55861,
        kind: Kind::Label,
        var: "$DTEXT2",
        text_en: binary_en,
        text_de: binary_de,
        rect: Rect::new(8, 70, 284, 24),
        style_value: 1,
        tooltip_en: binary_en,
        tooltip_de: binary_de,
        ..base
    });
    specs.push(ControlSpec {
        instance: "F22-BINARY-INPUT",
        line: 55862,
        kind: Kind::Input,
        var: "$DUSERINPUT2",
        rect: Rect::new(8, 90, 284, 24),
        style_value: 4, // $ES_MULTILINE (AutoIt resets it on Input controls)
        ..base
    });
    // $_OK / $_OK2 / $_NO (55863–55865): BS_BITMAP dropped so the captions render.
    specs.push(ControlSpec {
        instance: "F22-STRTOBIN",
        line: 55863,
        kind: Kind::Button,
        var: "$_OK",
        text_en: str_to_bin_en,
        text_de: str_to_bin_de,
        rect: Rect::new(20, 170, 68, 20),
        style_value: 1, // $BS_DEFPUSHBUTTON (original also had $BS_BITMAP)
        tooltip_en: str_to_bin_en,
        tooltip_de: str_to_bin_de,
        ..base
    });
    specs.push(ControlSpec {
        instance: "F22-BINTOSTR",
        line: 55864,
        kind: Kind::Button,
        var: "$_OK2",
        text_en: bin_to_str_en,
        text_de: bin_to_str_de,
        rect: Rect::new(90, 170, 68, 20),
        style_value: 1,
        tooltip_en: bin_to_str_en,
        tooltip_de: bin_to_str_de,
        ..base
    });
    specs.push(ControlSpec {
        instance: "F22-CANCEL",
        line: 55865,
        kind: Kind::Button,
        var: "$_NO",
        text_en: cancel_en,
        text_de: cancel_de,
        rect: Rect::new(212, 170, 68, 20),
        tooltip_en: cancel_en,
        tooltip_de: cancel_de,
        ..base
    });
    specs
}

/// Native `STRING_TO_BINARY` dialog (55845–55897).
///
/// `StrToBin` converts the string input to uppercase UTF-16LE hex in the
/// binary input; `BinToStr` converts the binary input back into the string
/// input. Neither button closes the dialog: the dialog ends on Cancel, Esc or
/// window close and returns the last conversion (`input|output`).
pub struct StringToBinaryDialog {
    pub form: NativeForm,
    pub lang: Lang,
    /// Last conversion as `(input, output)` read from the source field and
    /// written to the other field (`$RET`, `$RET2`).
    last: Option<(String, String)>,
    error: Option<String>,
    pub done: bool,
}

impl StringToBinaryDialog {
    /// Build and show the dialog (focus on the string input, 55870).
    pub fn open(resources: &Resources, lang: Lang, parent: HWND) -> Result<Self, String> {
        let specs = string_to_binary_specs();
        let specs: &'static [ControlSpec] = Box::leak(specs.into_boxed_slice());
        let window = popup_window("STRING_TO_BINARY", 55856, 300, 210, true);
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            create_options(parent, 300, 210),
        )?;
        let dialog = Self {
            form,
            lang,
            last: None,
            error: None,
            done: false,
        };
        dialog.form.show();
        dialog.form.set_focus_var("$DUSERINPUT");
        Ok(dialog)
    }

    /// Last conversion error of `BinToStr` (`None` after a success / before any
    /// conversion).
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// `$RET & "|" & $RET2`: `Some("input|output")` of the last conversion,
    /// `None` when no conversion happened.
    pub fn result(&self) -> Option<String> {
        self.last
            .as_ref()
            .map(|(input, output)| format!("{input}|{output}"))
    }

    /// Exact AutoIt return expression `Return $RET & "|" & $RET2` (55896):
    /// `"|"` before any conversion, `"input|output"` afterwards (deviation 8:
    /// `$RET2` now holds the conversion output instead of staying empty).
    pub fn autoit_return(&self) -> String {
        self.result().unwrap_or_else(|| "|".to_owned())
    }

    fn str_to_bin(&mut self) {
        // $RET = GUICtrlRead($DUSERINPUT); $BIN = StringToBinary($RET, 2);
        // GUICtrlSetData($DUSERINPUT2, StringTrimLeft($BIN, 2)) (55881–55884).
        let input = self.form.text("$DUSERINPUT");
        let output = string_to_binary_hex(&input);
        self.form.set_text("$DUSERINPUT2", &output);
        self.last = Some((input, output));
        self.error = None;
    }

    fn bin_to_str(&mut self) {
        // $RET = GUICtrlRead($DUSERINPUT2); $BIN = BinaryToString("0x" & $RET, 2);
        // GUICtrlSetData($DUSERINPUT, $BIN) (55885–55888).
        let input = self.form.text("$DUSERINPUT2");
        match binary_hex_to_string(&input) {
            Ok(decoded) => {
                self.form.set_text("$DUSERINPUT", &decoded);
                self.last = Some((input, decoded));
                self.error = None;
            }
            Err(err) => {
                // Deviation 8: keep the string field untouched on invalid hex.
                self.error = Some(err);
            }
        }
    }

    fn cancel(&mut self) {
        self.done = true;
    }

    /// Feed one UI event to the dialog. Returns `true` on Cancel/Esc/close.
    /// `StrToBin`/`BinToStr`/Enter only convert and keep the dialog open.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.cancel();
                true
            }
            UiEvent::Key { vk, .. } => match vk {
                // 55877–55878: Enter maps to $_OK (StrToBin).
                VK_RETURN => {
                    self.str_to_bin();
                    false
                }
                VK_ESCAPE => {
                    self.cancel();
                    true
                }
                _ => false,
            },
            UiEvent::Command { window, id, .. } if window == hwnd => {
                match self.form.var_by_control_id(id) {
                    Some("$_OK") => {
                        self.str_to_bin();
                        false
                    }
                    Some("$_OK2") => {
                        self.bin_to_str();
                        false
                    }
                    Some("$_NO") => {
                        self.cancel();
                        true
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }
}

impl ModalCore for StringToBinaryDialog {
    type Output = Option<String>;

    fn form_ref(&self) -> &NativeForm {
        &self.form
    }

    fn process_event(&mut self, event: UiEvent) -> bool {
        self.handle_event(event)
    }

    fn take_result(&mut self) -> Option<String> {
        self.result()
    }
}

/// Blocking `STRING_TO_BINARY` helper: returns `Some("input|output")` of the
/// last conversion when the dialog closes (Cancel/Esc/close), `None` when no
/// conversion took place.
pub fn string_to_binary(parent: HWND, lang: Lang, resources: &Resources) -> Option<String> {
    let dialog = StringToBinaryDialog::open(resources, lang, parent).ok()?;
    run_modal(dialog, parent, true, None)
}

// ===========================================================================
// F62 — GETSESSIONNAME (77987–78155) + NEWSESSIONFILL (77867–77878)
// ===========================================================================

/// `GETSESSIONNAME` window size (77993–77994).
pub const SESSION_DIALOG_WIDTH: i32 = 600;
pub const SESSION_DIALOG_HEIGHT: i32 = 424;

/// `$TRADERNAMES[0..5]` (78016): labels of the six trader checkboxes; the
/// matching asset ids live in `modtool_features::worldmap::SESSION_TRADERS`.
pub const SESSION_TRADER_NAMES: [&str; 6] =
    ["Blake", "Eli", "Kahina", "Nate", "Harlow", "Sarmento"];

/// Radio buttons in creation order with their region (77954–78010 / 78112–78135).
const REGION_RADIOS: [(&str, SessionRegion); 4] = [
    ("$RADIOOLDWORLD", SessionRegion::Moderate),
    ("$RADIONEWWORLD", SessionRegion::Colony01),
    ("$RADIOARCTIC", SessionRegion::Arctic),
    ("$RADIOAFRICA", SessionRegion::Africa),
];

/// Inputs of one `GETSESSIONNAME($INFO, $DEF, $WMFLAGS, $DEFREGION)` call
/// (77987).
#[derive(Clone, Copy)]
pub struct SessionNameOptions<'a> {
    /// `$INFO` — caption label text (caller passes translated text or the English key).
    pub info: &'a str,
    /// `$DEF` — default session name; empty = pick a random unused name.
    pub default_name: &'a str,
    /// `$DEFREGION` — 0 Moderate, 1 Colony01, 2 Arctic, 3 Africa.
    pub default_region: SessionRegion,
    /// `$WMFLAGS` column 0 — names of the existing session rows the random
    /// picker must avoid.
    pub existing_names: &'a [String],
    /// `WorldMapLayout` roots (`res/Sessions`); `None` derives it from
    /// `resources.modtool_dir` (the shipped `ModTool_5.5/ModTool` directory).
    pub layout: Option<&'a WorldMapLayout>,
    /// Random-name catalog (`names.txt`); `None` loads it from the layout.
    pub catalog: Option<&'a SessionNameCatalog>,
    /// Deterministic seed for the random-name picker (0 → the backend's fixed
    /// fallback seed; the blocking helper uses a time-derived seed when the
    /// caller leaves it 0).
    pub seed: u64,
}

impl Default for SessionNameOptions<'_> {
    fn default() -> Self {
        Self {
            info: "",
            default_name: "",
            default_region: SessionRegion::Moderate,
            existing_names: &[],
            layout: None,
            catalog: None,
            seed: 0,
        }
    }
}

fn session_name_specs(
    info: &'static str,
    initial_name: &'static str,
    default_region: SessionRegion,
) -> Vec<ControlSpec> {
    let mut specs = frame_specs(
        "GETSESSIONNAME",
        SESSION_DIALOG_WIDTH,
        SESSION_DIALOG_HEIGHT,
    )
    .to_vec();
    // GUISetFont(11, $FW_NORMAL, 0, $G_LVFONT) at 78022 applies to every
    // control created afterwards (the frame pictures keep the 8.5 shell font).
    let base = base_spec("GETSESSIONNAME", FontSpec::new(11.0, 400, BOOKMAN));
    let (moderate_en, moderate_de) = pair("Moderate");
    let (colony_en, colony_de) = pair("Colony01");
    let (arctic_en, arctic_de) = pair("Arctic");
    let (africa_en, africa_de) = pair("Africa");
    let (key_label_en, key_label_de) = pair("Keyboard shortcut");
    // $INFO label (78023).
    specs.push(ControlSpec {
        instance: "F62-INFO",
        line: 78023,
        kind: Kind::Label,
        var: "$LINFO",
        text_en: info,
        text_de: info,
        rect: Rect::new(16, 16, 268, 24),
        style_value: 0, // $SS_LEFT
        ..base
    });
    // $INPUT (78024–78025): 11 pt bold.
    specs.push(ControlSpec {
        instance: "F62-INPUT",
        line: 78024,
        kind: Kind::Input,
        var: "$INPUT",
        text_en: initial_name,
        text_de: initial_name,
        rect: Rect::new(16, 36, 240, 24),
        font: FontSpec::new(11.0, 800, BOOKMAN),
        ..base
    });
    // $RANDNAME dice button (78026–78027).
    specs.push(ControlSpec {
        instance: "F62-RANDNAME",
        line: 78026,
        kind: Kind::Button,
        var: "$RANDNAME",
        rect: Rect::new(260, 36, 24, 24),
        style_value: 0x80, // $BS_BITMAP
        image: "bt_dice.bmp",
        ..base
    });
    // Region radios (78028–78032).
    let radios: [(&'static str, &'static str, &'static str, i32, i32, i32); 4] = [
        ("$RADIOOLDWORLD", moderate_en, moderate_de, 16, 70, -3),
        ("$RADIONEWWORLD", colony_en, colony_de, 157, 70, -3),
        ("$RADIOARCTIC", arctic_en, arctic_de, 16, 94, -3),
        // The `-1`-targeted GUICtrlSetBkColor at 78032 paints $RADIOAFRICA red.
        ("$RADIOAFRICA", africa_en, africa_de, 157, 94, COL_RED),
    ];
    for (index, (var, text_en, text_de, x, y, bg)) in radios.into_iter().enumerate() {
        specs.push(ControlSpec {
            instance: leak(format!("F62-RADIO-{index}")),
            line: 78028 + index as u32,
            kind: Kind::Radio,
            var,
            text_en,
            text_de,
            rect: Rect::new(x, y, 134, 24),
            bg,
            checked: REGION_RADIOS[index].1 == default_region,
            ..base
        });
    }
    // Six trader checkboxes (78033–78038): $DX = 16, +94 each, y = 310.
    for (index, name) in SESSION_TRADER_NAMES.iter().enumerate() {
        specs.push(ControlSpec {
            instance: leak(format!("F62-TRADER-{index}")),
            line: 78035,
            kind: Kind::Checkbox,
            var: leak(format!("$TRADER[{index}]")),
            text_en: name,
            text_de: name,
            rect: Rect::new(16 + 94 * index as i32, 310, 94, 24),
            ..base
        });
    }
    // "Keyboard shortcut" label + $DEFAULTKEY input (78039–78042).
    specs.push(ControlSpec {
        instance: "F62-KEY-LABEL",
        line: 78039,
        kind: Kind::Label,
        var: "$LKEYLABEL",
        text_en: key_label_en,
        text_de: key_label_de,
        rect: Rect::new(16, 340, 150, 24),
        bg: COL_BACKCOLOR,
        ..base
    });
    specs.push(ControlSpec {
        instance: "F62-DEFAULTKEY",
        line: 78041,
        kind: Kind::Input,
        var: "$DEFAULTKEY",
        text_en: DEFAULT_SESSION_KEY,
        text_de: DEFAULT_SESSION_KEY,
        rect: Rect::new(170, 340, 134, 24),
        bg: COL_BACKCOLOR,
        ..base
    });
    // $LLAYOUT list (78043–78044) and $PLAYOUT preview button (78045).
    specs.push(ControlSpec {
        instance: "F62-LLAYOUT",
        line: 78043,
        kind: Kind::ListView,
        var: "$LLAYOUT",
        text_en: "Layout",
        text_de: "Layout",
        rect: Rect::new(16, 130, 268, 174),
        bg: COL_BACKCOLOR,
        ..base
    });
    specs.push(ControlSpec {
        instance: "F62-PLAYOUT",
        line: 78045,
        kind: Kind::Button,
        var: "$PLAYOUT",
        rect: Rect::new(316, 36, 268, 268),
        style_value: 0x80, // $BS_BITMAP
        ..base
    });
    // $_OK / $_NO (78065–78068): green / red background, plain "OK"/"Cancel".
    specs.push(ControlSpec {
        instance: "F62-OK",
        line: 78065,
        kind: Kind::Button,
        var: "$_OK",
        text_en: "OK",
        text_de: "OK",
        rect: Rect::new(353, 384, 68, 24),
        bg: COL_GREEN,
        ..base
    });
    specs.push(ControlSpec {
        instance: "F62-CANCEL",
        line: 78067,
        kind: Kind::Button,
        var: "$_NO",
        text_en: "Cancel",
        text_de: "Cancel",
        rect: Rect::new(459, 384, 68, 24),
        bg: COL_RED,
        ..base
    });
    specs
}

/// Native `GETSESSIONNAME` dialog (77987–78155).
pub struct SessionNameDialog {
    pub form: NativeForm,
    pub lang: Lang,
    model: NewSessionDialog,
    layout: WorldMapLayout,
    catalog: SessionNameCatalog,
    existing: Vec<String>,
    seed: u64,
    preview_png: Option<PathBuf>,
    /// `$RETARR` as [`NewSessionSelection`] on OK (non-empty name); `None` on
    /// Cancel/Esc/close.
    pub result: Option<NewSessionSelection>,
    pub done: bool,
    pub accepted: bool,
}

impl SessionNameDialog {
    /// Build and show the dialog. The initial name is `$DEF` or, when empty, a
    /// random unused name from the catalog; the layout list comes from
    /// `NEWSESSIONFILL` and its first row is selected immediately (source
    /// `_GUICtrlListView_ClickItem($LLAYOUT, 0)` + first loop pass), which
    /// replaces the input with the first layout stem when any layout exists.
    pub fn open(
        resources: &Resources,
        lang: Lang,
        parent: HWND,
        options: &SessionNameOptions<'_>,
    ) -> Result<Self, String> {
        let _ = parent; // GETSESSIONNAME creates its window without an owner.
        let layout = options.layout.cloned().unwrap_or_else(|| {
            WorldMapLayout::new("", resources.modtool_dir.clone().unwrap_or_default())
        });
        let catalog = options
            .catalog
            .cloned()
            .unwrap_or_else(|| SessionNameCatalog::load(&layout));
        let model = NewSessionDialog::new(
            &layout,
            &catalog,
            options.info,
            options.default_name,
            options.default_region,
            options.existing_names,
            options.seed,
        )
        .map_err(|err| err.to_string())?;
        let info = leak(options.info.to_owned());
        let initial_name = leak(model.name.clone());
        let specs = session_name_specs(info, initial_name, model.region);
        let specs: &'static [ControlSpec] = Box::leak(specs.into_boxed_slice());
        // GUICreate("", 600, 424, -1, -1, $WS_POPUP, $WS_EX_LAYERED) (78019):
        // no owner, desktop-centred (same as CreateOptions position None).
        let window = popup_window(
            "GETSESSIONNAME",
            78019,
            SESSION_DIALOG_WIDTH,
            SESSION_DIALOG_HEIGHT,
            true,
        );
        let create = CreateOptions {
            position: None,
            owner: None,
            manual_guid: false,
            hidden: true,
            initial_text: &[],
            owner_offset: None,
        };
        let form = NativeForm::create(&window, specs, &[], resources, lang, create)?;
        // Regions radio checked state (78047–78064): NativeForm::create does
        // not apply `ControlSpec::checked`, so set the initial radio here.
        let radio_var = REGION_RADIOS
            .iter()
            .find(|(_, region)| *region == model.region)
            .map(|(var, _)| *var)
            .unwrap_or("$RADIOOLDWORLD");
        form.set_checked(radio_var, true);
        // NEWSESSIONFILL (77867–77878): single "Layout" column, width 300.
        form.listview_set_column_width("$LLAYOUT", 0, 300);
        // Preview fallback (CONTROLSETIMAGE($PLAYOUT, preview, bt_empty.bmp)).
        form.set_image("$PLAYOUT", resources, "bt_empty.bmp");
        let mut dialog = Self {
            form,
            lang,
            model,
            layout,
            catalog,
            existing: options.existing_names.to_vec(),
            seed: options.seed,
            preview_png: None,
            result: None,
            done: false,
            accepted: false,
        };
        dialog.refresh_layout_list();
        dialog.form.show();
        dialog.form.set_focus_var("$INPUT");
        Ok(dialog)
    }

    /// Backend dialog model (`NewSessionDialog`: name, region, layouts,
    /// traders, keyboard shortcut, selected layout).
    pub fn model(&self) -> &NewSessionDialog {
        &self.model
    }

    /// Preview PNG path of the last applied layout
    /// (`res/Sessions/<Region>/<layout>.png`). The same picture is loaded into
    /// `$PLAYOUT` when the file exists (fallback `bt_empty.bmp` otherwise).
    pub fn preview_png(&self) -> Option<&Path> {
        self.preview_png.as_deref()
    }

    /// `CONTROLSETIMAGE($PLAYOUT, preview.png, bt_empty.bmp)` (78085): show
    /// the chosen layout's preview PNG, or keep the `bt_empty.bmp` fallback
    /// set in [`Self::open`]. `NativeForm::set_image` resolves file names
    /// through a `Resources` res index, so a region-folder-scoped view is
    /// built to address `res/Sessions/<Region>/<layout>.png` without copying
    /// or writing anything into the read-only distribution.
    fn apply_preview_image(&self) {
        let Some(png) = self.preview_png.as_ref() else {
            return;
        };
        if !png.is_file() {
            return;
        }
        let (Some(dir), Some(name)) = (png.parent(), png.file_name().and_then(|n| n.to_str()))
        else {
            return;
        };
        let view = Resources::discover(None, Some(dir), None, None, None);
        self.form.set_image("$PLAYOUT", &view, name);
    }

    fn refresh_layout_list(&mut self) {
        let layouts = self.model.layouts.clone();
        self.form.listview_clear("$LLAYOUT");
        for name in &layouts {
            self.form
                .listview_add_row("$LLAYOUT", std::slice::from_ref(name));
        }
        if !layouts.is_empty() {
            self.form.listview_select("$LLAYOUT", 0);
            self.select_layout_row(0);
        }
    }

    /// Click a row of `$LLAYOUT` (`NEWSESSIONFILL` + 78076–78089): the name
    /// input receives the layout stem and `NewSessionDialog::choose_layout`
    /// resolves the preview/source paths. The original copied `<layout>.*`
    /// over the shipped `res/Sessions/<Region>/<Region>.*` files; this port
    /// never writes into the read-only original tree.
    pub fn select_layout_row(&mut self, row: usize) -> bool {
        let Some(name) = self.model.layouts.get(row).cloned() else {
            return false;
        };
        match self.model.choose_layout(&self.layout, &name) {
            Ok(preview) => {
                self.form.set_text("$INPUT", &self.model.name);
                self.preview_png = Some(preview.png);
                self.apply_preview_image();
                true
            }
            Err(_) => false,
        }
    }

    /// Switch the region radio (78112–78135): updates the backend model,
    /// checks the radio, refills `$LLAYOUT` via `NEWSESSIONFILL` and applies
    /// the first row.
    fn switch_region(&mut self, region: SessionRegion) {
        if self.model.region == region {
            return;
        }
        if self.model.set_region(&self.layout, region).is_ok() {
            for (var, candidate) in REGION_RADIOS {
                self.form.set_checked(var, candidate == region);
            }
            self.refresh_layout_list();
        }
    }

    /// `$RANDNAME` (78092–78111): pick another unused name from the catalog
    /// (avoiding `existing_names`) and put it into `$INPUT`.
    pub fn randomize(&mut self) {
        self.seed = self.seed.wrapping_add(1).max(1);
        self.model
            .randomize(&self.catalog, &self.existing, self.seed);
        self.form.set_text("$INPUT", &self.model.name);
    }

    fn accept(&mut self) {
        // 78136–78140: $RET = GUICtrlRead($INPUT); exit only when non-empty.
        let name = self.form.text("$INPUT");
        if name.is_empty() {
            return;
        }
        self.model.name = name;
        self.model.keyboard_shortcut = self.form.text("$DEFAULTKEY");
        for (index, trader) in self.model.traders.iter_mut().enumerate() {
            *trader = self.form.is_checked(&format!("$TRADER[{index}]"));
        }
        // $RETARR[0] = $RET, [1] = region, [2..8] = trader flags, [8] = key
        // (78145–78152) → typed backend selection.
        self.result = Some(self.model.selection());
        self.accepted = true;
        self.done = true;
    }

    fn cancel(&mut self) {
        self.result = None;
        self.accepted = false;
        self.done = true;
    }

    /// Feed one UI event to the dialog. Returns `true` when finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.cancel();
                true
            }
            UiEvent::Key { vk, .. } => match vk {
                // Added keyboard handling (deviation 9): Enter = OK, Esc = Cancel.
                VK_RETURN => {
                    self.accept();
                    self.done
                }
                VK_ESCAPE => {
                    self.cancel();
                    true
                }
                _ => false,
            },
            UiEvent::Command { window, id, code } if window == hwnd => {
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                match var {
                    "$RANDNAME" => {
                        self.randomize();
                        false
                    }
                    "$RADIOOLDWORLD" => {
                        self.form.set_checked("$RADIOOLDWORLD", true);
                        self.switch_region(SessionRegion::Moderate);
                        false
                    }
                    "$RADIONEWWORLD" => {
                        self.form.set_checked("$RADIONEWWORLD", true);
                        self.switch_region(SessionRegion::Colony01);
                        false
                    }
                    "$RADIOARCTIC" => {
                        self.form.set_checked("$RADIOARCTIC", true);
                        self.switch_region(SessionRegion::Arctic);
                        false
                    }
                    "$RADIOAFRICA" => {
                        self.form.set_checked("$RADIOAFRICA", true);
                        self.switch_region(SessionRegion::Africa);
                        false
                    }
                    "$_OK" => {
                        self.accept();
                        self.done
                    }
                    "$_NO" => {
                        self.cancel();
                        true
                    }
                    "$INPUT" if code == EN_CHANGE => {
                        self.model.name = self.form.text("$INPUT");
                        false
                    }
                    "$DEFAULTKEY" if code == EN_CHANGE => {
                        self.model.keyboard_shortcut = self.form.text("$DEFAULTKEY");
                        false
                    }
                    _ => false,
                }
            }
            UiEvent::Notify { window, id, code } if window == hwnd => {
                // 78076–78089: clicking a layout row ($IDHITLIST = $LLAYOUT)
                // selects it: name input = row text, preview refreshed.
                if self.form.var_by_control_id(id) == Some("$LLAYOUT") && code as i32 == NM_CLICK {
                    if let Some(row) = self.form.listview_selected("$LLAYOUT") {
                        self.select_layout_row(row);
                    }
                }
                false
            }
            _ => false,
        }
    }
}

impl ModalCore for SessionNameDialog {
    type Output = Option<NewSessionSelection>;

    fn form_ref(&self) -> &NativeForm {
        &self.form
    }

    fn process_event(&mut self, event: UiEvent) -> bool {
        self.handle_event(event)
    }

    fn take_result(&mut self) -> Option<NewSessionSelection> {
        self.result.clone()
    }
}

/// Blocking `GETSESSIONNAME` helper (`$INFO, $DEF, $WMFLAGS, $DEFREGION`;
/// 77987). Returns the confirmed [`NewSessionSelection`] (`name`, `region`,
/// `traders`, `keyboard_shortcut`, `layout`) on OK with a non-empty name;
/// `None` on Cancel/Esc/close. When `options.seed == 0` the helper uses a
/// time-derived seed so repeated dialogs do not suggest the same name.
pub fn get_session_name(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &SessionNameOptions<'_>,
) -> Option<NewSessionSelection> {
    let seed = if options.seed == 0 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos() as u64)
            .unwrap_or(1)
    } else {
        options.seed
    };
    let options = SessionNameOptions { seed, ..*options };
    let dialog = SessionNameDialog::open(resources, lang, parent, &options).ok()?;
    run_modal(dialog, parent, true, None)
}
