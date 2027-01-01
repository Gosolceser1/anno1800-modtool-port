//! Source-driven native form specification.
//!
//! Every control instance of the recovered AutoIt forms is described by a
//! [`ControlSpec`]: its AutoIt source line/function, native Win32 class, the
//! exact AutoIt style/ex-style values and the styles AutoIt forces, its
//! rectangle, English/German text, final font and colours, bitmap image,
//! tooltip, initial visibility/enabled/checked state and source condition.
//!
//! The generated tables in [`crate::tables`] are produced directly from
//! `_research/ui-forms/product_form.json`; [`native_style`],
//! [`native_exstyle`], [`Kind::class_name`] and friends turn an AutoIt spec into
//! the real Win32 creation parameters. The same runtime is used for every form
//! (the Product form is the first complete port; QuickLoad has its own table).

use std::collections::HashMap;
use std::sync::RwLock;

use crate::program::translations_data::TR_DE;

/// Design-space rectangle in AutoIt pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
}

/// Native control class for an AutoIt `GUICtrlCreate*` kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Label,
    Button,
    Checkbox,
    Radio,
    Input,
    Edit,
    Combo,
    ListView,
    Pic,
    Updown,
    /// `GUICtrlCreateTab` -> native `SysTabControl32`.
    Tab,
    /// `GUICtrlCreateTabItem`: a tab page boundary, not a Win32 window.
    TabItem,
    /// `GUICtrlCreateDummy`: an invisible dummy control, not a Win32 window.
    Dummy,
    /// `_GUICtrlComboBoxEx_Create` -> native `ComboBoxEx32`.
    ComboBoxEx,
    /// `GUICtrlCreateGroup` -> native `BUTTON` with `BS_GROUPBOX` (`0x7`).
    Group,
}

impl Kind {
    /// Real Win32 window class name (the `lpszClassName` passed to
    /// `CreateWindowExW`).
    pub const fn class_name(self) -> &'static str {
        match self {
            Kind::Label | Kind::Pic => "STATIC",
            Kind::Button | Kind::Checkbox | Kind::Radio | Kind::Group => "BUTTON",
            Kind::Input | Kind::Edit => "EDIT",
            Kind::Combo => "COMBOBOX",
            Kind::ListView => "SysListView32",
            Kind::Updown => "msctls_updown32",
            Kind::Tab => "SysTabControl32",
            Kind::ComboBoxEx => "ComboBoxEx32",
            // No Win32 window is created for AutoIt tab items / dummies.
            Kind::TabItem | Kind::Dummy => "",
        }
    }

    /// Kind name as used by the UI inventory (`product_form.json`).
    pub const fn inventory_kind(self) -> &'static str {
        match self {
            Kind::Label => "Label",
            Kind::Button => "Button",
            Kind::Checkbox => "Checkbox",
            Kind::Radio => "Radio",
            Kind::Input => "Input",
            Kind::Edit => "Edit",
            Kind::Combo => "Combo",
            Kind::ListView => "ListView",
            Kind::Pic => "Pic",
            Kind::Updown => "Updown",
            Kind::Tab => "Tab",
            Kind::TabItem => "TabItem",
            Kind::Dummy => "Dummy",
            Kind::ComboBoxEx => "ComboBoxEx",
            Kind::Group => "Group",
        }
    }

    /// Whether this kind is an `AutoIt` native window created as a child.
    pub const fn is_child_window(self) -> bool {
        !matches!(self, Kind::TabItem | Kind::Dummy)
    }
}

/// AutoIt `$G_MANUAL_GUID` branch selected at creation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    /// Created unconditionally.
    None,
    /// `$IGUID = GUICtrlCreateInput(...)` inside `If $G_MANUAL_GUID = 1`.
    ManualGuidInput,
    /// `$IGUID = GUICtrlCreateButton(...)` inside the `Else` branch.
    ManualGuidButton,
    /// `_GUICtrlTab_SetBkColor` label: geometry comes from the tab display
    /// rectangle and is computed by the runtime after the tab items exist.
    TabBkColor,
}

/// Font state (`GUICtrlSetFont` / `GUISetFont`). `pt` is the AutoIt point size;
/// the native layer converts it to a GDI logical height at the system DPI.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontSpec {
    pub pt: f32,
    pub weight: u16,
    pub face: &'static str,
}

impl FontSpec {
    /// Of a window without `GUISetFont`.
    pub const DEFAULT: Self = Self::new(AUTOIT_DEFAULT_FONT_PT, 400, AUTOIT_DEFAULT_FONT_FACE);

    pub const fn new(pt: f32, weight: u16, face: &'static str) -> Self {
        Self { pt, weight, face }
    }
}

// ---------------------------------------------------------------------------
// Original AutoIt visual constants (globals 38380–38671, live visual summary)
// ---------------------------------------------------------------------------

/// `$G_LVFONT` (38671) — the Bookman Old Style face loaded from
/// `res/BOOKOS.TTF` (`Resources::font_file`).
pub const G_LVFONT: &str = "Bookman Old Style";
/// AutoIt's default dialog font before any `GUISetFont` call (`MS Shell Dlg`,
/// 8.5 pt: controls created before `GUISetFont` report `-11 px` in the
/// original runtime dumps).
pub const AUTOIT_DEFAULT_FONT_FACE: &str = "MS Shell Dlg";
/// Default dialog font size in points (AutoIt `GUISetFont` default 8.5).
pub const AUTOIT_DEFAULT_FONT_PT: f32 = 8.5;
/// `GUISetFont(10, $FW_NORMAL, 0, $G_LVFONT)` — the standard editor font.
pub const GUI_FONT_PT: f32 = 10.0;
/// `$FW_NORMAL` (400).
pub const GUI_FONT_WEIGHT: u16 = 400;
/// `$FW_BOLD` (700).
pub const FW_BOLD: u16 = 700;
/// `$FW_EXTRABOLD` / weight 800 used for editor titles (20 pt).
pub const FW_HEAVY_UI: u16 = 800;

/// `$COL_MODCOLOR` (38380) — `#D0F0D0` (mod-range rows).
pub const COL_MODCOLOR: u32 = 13_693_136;
/// `$COL_ORGCOLOR` (38381) — `#F0F0D0` (original-range rows).
pub const COL_ORGCOLOR: u32 = 15_790_288;
/// `$COL_SHADE01` (38383) — `#CDC39D` (alternating list bands).
pub const COL_SHADE01: u32 = 13_484_957;
/// `$COL_BACK_DARK` (38602) — `#572B5F` (deep purple title band/sidebar).
pub const COL_BACK_DARK: u32 = 5_712_735;
/// `$COL_RED` (38603) — `#F0A0A0` (invalid fields, No/Cancel).
pub const COL_RED: u32 = 15_769_760;
/// `$COL_DGREEN` (38604) — `#1C7215` (dark green text).
pub const COL_DGREEN: u32 = 1_864_213;
/// `$COL_GREEN` (38605) — `#A0F0A0` (Start / OK / Yes / active Auto button).
pub const COL_GREEN: u32 = 10_547_360;
/// `$COL_BLUE` (38606) — `#C0C0FF` (info/status overlays).
pub const COL_BLUE: u32 = 12_632_319;
/// `$COL_LIGHTBLUE` (38607) — `#DACFFF`.
pub const COL_LIGHTBLUE: u32 = 14_340_095;
/// `$COL_DBLUE` (38608) — `#202080` (help headings / section headings).
pub const COL_DBLUE: u32 = 2_105_472;
/// `$COL_YELLOW` (38609) — `#F1BF0C` (window/dialog titles and yellow labels).
pub const COL_YELLOW: u32 = 15_843_084;
/// `$COL_SHADE` (38610) — `#E0D6B4`.
pub const COL_SHADE: u32 = 14_735_028;
/// `$COL_BACKCOLOR` (38611) — `#DACFA7` (beige main/dialog background).
pub const COL_BACKCOLOR: u32 = 14_340_007;
/// `$COL_COMMON` (38612) — `#A5A5A5`.
pub const COL_COMMON: u32 = 10_855_845;
/// `$COL_UNCOMMON` (38613) — `#45663B`.
pub const COL_UNCOMMON: u32 = 4_548_155;
/// `$COL_RARE` (38614) — `#7489B5`.
pub const COL_RARE: u32 = 7_637_429;
/// `$COL_EPIC` (38615) — `#673B7A`.
pub const COL_EPIC: u32 = 6_765_434;
/// `$COL_LEGENDARY` (38616) — `#B09E2C`.
pub const COL_LEGENDARY: u32 = 11_574_828;
/// Sidebar/menu default button colour `DEFMAINCOLOR` (live visual summary) —
/// `0xE8E0A9`.
pub const DEFMAINCOLOR: u32 = 15_261_865;
/// `_WINAPI_SETLAYEREDWINDOWATTRIBUTES($GUI, 16711935)` — magenta colour key
/// (`#FF00FF`) on every `WS_EX_LAYERED` window.
pub const LAYERED_COLOR_KEY: u32 = 0x00FF_00FF;

/// Convert an AutoIt RGB value (`0xRRGGBB`, as used by `$COL_*` and
/// `GUICtrlSetBkColor`) to `#RRGGBB` upper-case hex (evidence/debug helper).
pub fn rgb_hex(rgb: u32) -> String {
    format!("#{:06X}", rgb & 0x00FF_FFFF)
}

/// Swap the R and B channels of an AutoIt RGB value (`COLORREF` byte order).
pub fn swap_rgb(rgb: u32) -> u32 {
    ((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF)
}

/// One control instance in a native form (in AutoIt creation order).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ControlSpec {
    /// Inventory instance id (`I0016`, ...).
    pub instance: &'static str,
    /// 1-based line of the creating call in `AssetEditor.decoded.au3`.
    pub line: u32,
    /// Enclosing AutoIt function (e.g. `CREATEPRODUCTGUI`).
    pub function: &'static str,
    pub kind: Kind,
    /// AutoIt control variable (`$BTICON`), empty for anonymous controls.
    pub var: &'static str,
    /// Literal translation key when the source uses `GUI_TRANSLATE`/`GT`.
    pub text_key: &'static str,
    /// English text: the AutoIt source string, or "" when dynamic/empty.
    pub text_en: &'static str,
    /// German text from the original `trans_ger.xml` (inventory `final`).
    pub text_de: &'static str,
    pub rect: Rect,
    /// Explicit AutoIt style argument, or -1 when the source used the default.
    pub style_value: i32,
    /// AutoIt source expression of the style argument.
    pub style_expr: &'static str,
    /// Explicit AutoIt exStyle argument, or -1 when the source used the default.
    pub exstyle_value: i32,
    /// AutoIt source expression of the exStyle argument.
    pub exstyle_expr: &'static str,
    /// Logical parent variable (only the expedition UpDown has `$IEXPBASEMORALE`).
    pub parent: &'static str,
    /// Initial bitmap filename (resolved, last `GUICtrlSetImage`).
    pub image: &'static str,
    /// Every image filename referenced by the control (inventory `final_images`).
    pub images: &'static [&'static str],
    /// Whether the image depends on the GUI language (`$BTSWITCHLANG`).
    pub dynamic_image: bool,
    pub tooltip_key: &'static str,
    pub tooltip_en: &'static str,
    pub tooltip_de: &'static str,
    pub font: FontSpec,
    /// Final text colour (`GUICtrlSetColor`), or -1 for the native default.
    pub fg: i32,
    /// Final background colour (`GUICtrlSetBkColor`), -2 = `$GUI_BKCOLOR_TRANSPARENT`,
    /// -3 = native/default (`GUICtrlSetDefBkColor` inherited where applicable).
    pub bg: i32,
    pub visible: bool,
    pub enabled: bool,
    pub checked: bool,
    pub condition: Condition,
    /// Kinds of the editor-init property calls (`PRODUCT_EDITOR` 71473-71499).
    pub init_kinds: &'static [&'static str],
    /// Source lines of those init property calls.
    pub init_lines: &'static [u32],
}

impl ControlSpec {
    /// Whether this instance is created for the given `$G_MANUAL_GUID` value
    /// (`Global $G_MANUAL_GUID = 0`, source line 38399).
    pub fn active(self, manual_guid: bool) -> bool {
        match self.condition {
            Condition::None => true,
            Condition::ManualGuidInput => manual_guid,
            Condition::ManualGuidButton => !manual_guid,
            Condition::TabBkColor => true,
        }
    }

    /// Visible text in `lang`.
    pub fn text(self, lang: Lang) -> &'static str {
        if let Some(text) = user_translation(lang, self.text_en) {
            return text;
        }
        spelled(match lang {
            Lang::German => self.text_de,
            _ => self.text_en,
        })
    }

    /// Tooltip text in `lang`.
    pub fn tooltip(self, lang: Lang) -> &'static str {
        if let Some(text) = user_translation(lang, self.tooltip_en) {
            return text;
        }
        spelled(match lang {
            Lang::German => self.tooltip_de,
            _ => self.tooltip_en,
        })
    }

    /// Resolved initial image filename for the language.
    pub fn image_for(self, lang: Lang) -> &'static str {
        if self.dynamic_image {
            language_button_image(lang)
        } else {
            self.image
        }
    }
}

/// A native context menu (created from `GUICtrlCreateContextMenu` +
/// `GUICtrlCreateMenuItem`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuItemSpec {
    pub var: &'static str,
    pub text_en: &'static str,
    pub text_de: &'static str,
    pub line: u32,
    pub separator: bool,
    /// `GUICtrlSetState($item, $GUI_DISABLE)` -> `MF_GRAYED`.
    pub disabled: bool,
}

/// A popup menu attached to a control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuSpec {
    pub var: &'static str,
    pub owner: &'static str,
    pub line: u32,
    pub items: &'static [MenuItemSpec],
}

/// Top-level window geometry/style for a form (`GUICreate`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowSpec {
    pub title: &'static str,
    pub width: i32,
    pub height: i32,
    pub style: u32,
    pub exstyle: u32,
    pub color_key: u32,
    pub background: u32,
    pub function: &'static str,
    pub source_line: u32,
}

/// UI language (`$G_LANG`), one of the eleven of `$G_LANG_NAMES` (38952).
/// The forms carry English and German texts; every other language uses the
/// user's `local\trans_<suffix>.xml` and falls back to English like `GT`.
pub use modtool_features::translation::Language as Lang;

// ---------------------------------------------------------------------------
// AutoIt native style rules
// ---------------------------------------------------------------------------

pub const WS_CHILD: u32 = 0x4000_0000;
pub const WS_VISIBLE: u32 = 0x1000_0000;
pub const WS_DISABLED: u32 = 0x0800_0000;
pub const WS_TABSTOP: u32 = 0x0001_0000;
pub const WS_GROUP: u32 = 0x0002_0000;
pub const WS_CLIPSIBLINGS: u32 = 0x0200_0000;
/// `TCS_TOOLTIPS` (AutoIt forces it on every Tab control).
pub const TCS_TOOLTIPS: u32 = 0x0000_4000;

pub const WS_EX_WINDOWEDGE: u32 = 0x0000_0100;
pub const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
/// `$GUI_WS_EX_PARENTDRAG` = 0x00100000: AutoIt treats it as the parent-drag
/// marker for pictures/labels instead of a normal extended style.
pub const GUI_WS_EX_PARENTDRAG: u32 = 0x0010_0000;

/// `LVS_EX_FULLROWSELECT` (default ListView extended style, docs).
pub const LVS_EX_FULLROWSELECT: u32 = 0x0000_0020;
/// `LVS_REPORT` (forced for ListView).
pub const LVS_REPORT: u32 = 0x0000_0001;

/// AutoIt's default style when the caller passes -1 (from the documented
/// default/forced style tables; constants match the decoded AutoIt source).
pub const fn default_style(kind: Kind) -> u32 {
    match kind {
        Kind::Button => 0x0,
        Kind::Label => 0x0,
        Kind::Checkbox => 0x3,           // BS_AUTOCHECKBOX
        Kind::Radio => 0x9,              // BS_AUTORADIOBUTTON
        Kind::Input => 0x80,             // ES_AUTOHSCROLL
        Kind::Edit => 0x3010C0, // ES_WANTRETURN|WS_VSCROLL|WS_HSCROLL|ES_AUTOVSCROLL|ES_AUTOHSCROLL
        Kind::Combo => 0x200042, // WS_VSCROLL|CBS_AUTOHSCROLL|CBS_DROPDOWN
        Kind::ListView => 0xC,  // LVS_SHOWSELALWAYS|LVS_SINGLESEL
        Kind::Pic => 0x100,     // SS_NOTIFY
        Kind::Updown => 0x4,    // UDS_ALIGNRIGHT (Docklands 69017, seen on screen)
        Kind::Tab => 0x0,       // $GUI_SS_DEFAULT_TAB = $TCS_TABS | $TCS_SINGLELINE
        Kind::TabItem => 0x0,   // not a window
        Kind::Dummy => 0x0,     // not a window
        Kind::ComboBoxEx => 0x0020_0002, // WS_VSCROLL | CBS_DROPDOWN
        Kind::Group => 0x7,     // BS_GROUPBOX
    }
}

/// Style bits AutoIt forces on top of the explicit style argument.
pub const fn forced_style(kind: Kind) -> u32 {
    match kind {
        Kind::Button => WS_TABSTOP,
        Kind::Label => 0x100, // SS_NOTIFY | SS_LEFT (SS_LEFT == 0)
        // Checkbox/Radio always get WS_TABSTOP; the button-type bits
        // (BS_CHECKBOX/BS_AUTOCHECKBOX/BS_3STATE/BS_AUTO3STATE/...) are only
        // defaulted in `native_style` when the caller supplied none.
        Kind::Checkbox => WS_TABSTOP,
        Kind::Radio => WS_TABSTOP,
        Kind::Input => WS_TABSTOP,
        Kind::Edit => 0x4 | WS_TABSTOP, // ES_MULTILINE | WS_TABSTOP
        Kind::Combo => WS_TABSTOP,
        Kind::ListView => LVS_REPORT | WS_TABSTOP, // read from the running original
        Kind::Pic => 0xE, // SS_BITMAP; the image is stretched to the control
        // UDS_SETBUDDYINT | UDS_NOTHOUSANDS. Without the second one the arrow
        // makes "1,000" of 999, and the original saves that text (59529, 69563).
        Kind::Updown => 0x2 | 0x80,
        // GUICtrlCreateTab docs: forced $TCS_TOOLTIPS, $WS_TABSTOP, $WS_CLIPSIBLINGS.
        Kind::Tab => TCS_TOOLTIPS | WS_TABSTOP | WS_CLIPSIBLINGS,
        Kind::TabItem => 0,
        Kind::Dummy => 0,
        // _GUICtrlComboBoxEx_Create docs: forced $WS_CHILD, $WS_TABSTOP, $WS_VISIBLE.
        Kind::ComboBoxEx => WS_TABSTOP,
        // Group boxes are Buttons with BS_GROUPBOX and are not tab stops.
        Kind::Group => 0,
    }
}

/// AutoIt's default exStyle when the caller passes -1.
pub const fn default_exstyle(kind: Kind) -> u32 {
    match kind {
        Kind::Button => WS_EX_WINDOWEDGE,
        Kind::Input | Kind::Edit | Kind::Combo | Kind::ListView => WS_EX_CLIENTEDGE,
        _ => 0,
    }
}

/// Compute the exact `dwStyle` that AutoIt passes to `CreateWindowEx` for a
/// spec (including `WS_CHILD`, visibility/disabled state and forced styles).
pub fn native_style(spec: &ControlSpec) -> u32 {
    let kind = spec.kind;
    let mut style = if spec.style_value < 0 {
        default_style(kind)
    } else {
        spec.style_value as u32
    };
    style |= forced_style(kind);
    // Checkbox/Radio: only supply BS_AUTOCHECKBOX/BS_AUTORADIOBUTTON when the
    // caller gave no button-type bits (`style & 0xF == 0`). Explicit types
    // such as BS_AUTO3STATE (0x6), BS_AUTOCHECKBOX (0x3), BS_CHECKBOX (0x2),
    // BS_3STATE (0x5) or BS_AUTORADIOBUTTON (0x9) are preserved verbatim
    // instead of being OR-ed with the default bits (which turned 0x6 into
    // BS_GROUPBOX 0x7).
    if matches!(kind, Kind::Checkbox | Kind::Radio) && style & 0xF == 0 {
        style |= default_style(kind);
    }
    // Group boxes keep BS_GROUPBOX (0x7) even when an explicit border style is
    // passed (`GUICtrlCreateGroup("", …, $WS_BORDER)` in FILTERXML).
    if kind == Kind::Group && style & 0xF == 0 {
        style |= 0x7;
    }
    // Input: "$ES_MULTILINE is always reset" (docs).
    if kind == Kind::Input {
        style &= !0x4;
    }
    style |= WS_CHILD;
    if spec.visible {
        style |= WS_VISIBLE;
    } else {
        style &= !WS_VISIBLE;
    }
    if !spec.enabled {
        style |= WS_DISABLED;
    }
    style
}

/// Compute the exact `dwExStyle` for `CreateWindowEx` (without the ListView
/// extended style bits, which are applied via `LVM_SETEXTENDEDLISTVIEWSTYLE`).
pub fn native_exstyle(spec: &ControlSpec) -> u32 {
    if spec.exstyle_value < 0 {
        default_exstyle(spec.kind)
    } else {
        spec.exstyle_value as u32
    }
}

/// ListView extended style (from AutoIt's default exStyle) for the control.
pub fn listview_exstyle(spec: &ControlSpec) -> u32 {
    if spec.kind != Kind::ListView {
        return 0;
    }
    // AutoIt's ListView default exStyle includes LVS_EX_FULLROWSELECT. Any
    // LVS_EX_* bits passed explicitly are split out by AutoIt as well; the
    // Product form uses the default.
    LVS_EX_FULLROWSELECT
}

/// Whether the original auto-drags the parent window when the picture is
/// clicked (`$GUI_WS_EX_PARENTDRAG` = 0x100000 on CREATEWINDOW tick/edge pics).
pub fn is_drag_handle(spec: &ControlSpec) -> bool {
    spec.kind == Kind::Pic && (spec.exstyle_value as u32 & 0x100000) != 0
}

/// `GUI_TRANSLATE` (51879–51887) / `GT` (51888–51890) for runtime strings (QuickLoad labels,
/// messages, tooltips, wrapped `<<attribute>>` names).
///
/// * A dictionary hit returns the `<trans>` value with AutoIt's literal
///   `\n` → `\r\n` conversion (`StringReplace($ODICTTRANS.Item($TEXT), "\n",
///   @CRLF)`, 51882).
/// * Without a dictionary (no `trans_*.xml`) the key is returned unchanged.
///   With one, a missing key starting with `<<` is unwrapped
///   (`StringTrimLeft(StringTrimRight($TEXT, 2), 2)`, 51883–51885), e.g.
///   `"<<perk_x>>"` → `"perk_x"`.
pub fn translate(lang: Lang, key: &str) -> String {
    if let Some(text) = user_translation(lang, key) {
        return text.to_owned();
    }
    match lang {
        Lang::German => match lookup_de(key) {
            Some(value) => spelled(value).replace("\\n", "\r\n"),
            None => strip_angle_wrapper(key),
        },
        _ if has_user_translations(lang) => strip_angle_wrapper(spelled(key)),
        _ => spelled(key).to_owned(),
    }
}

/// Texts of the original with a spelling mistake, and how they are shown. The English ones stay
/// what a translation is looked up by (the `<gui>` of `trans_*.xml`, also in a user's own file);
/// the last one is a `<trans>` of `trans_ger.xml`. A text that a user wrote is not touched.
const SPELLING: [(&str, &str); 7] = [
    // 64343
    ("Add asset group from menues", "Add asset group from menus"),
    // 68137
    ("Add oject to current list", "Add object to current list"),
    // 62563
    (
        "Calculate necessary percental increase based on number of residents",
        "Calculate necessary percentage increase based on number of residents",
    ),
    // 57535
    ("Elektricity mandatory", "Electricity mandatory"),
    // 62565
    (
        "Influence settign only works with engineers and investors as targets",
        "Influence setting only works with engineers and investors as targets",
    ),
    // 39255, 62099, 62170: the game calls them Jornaleros, in German too.
    ("Journalero", "Jornalero"),
    ("Journaleros", "Jornaleros"),
];

/// A built-in text as it is shown.
fn spelled(text: &str) -> &str {
    SPELLING
        .iter()
        .find(|(original, _)| *original == text)
        .map_or(text, |(_, right)| right)
}

/// Interface texts the user changed in the translator (`local\trans_*.xml`),
/// per language. Only entries that differ from the built-in texts are kept.
type UserTranslations = [HashMap<String, &'static str>; Lang::ALL.len()];
static USER_TRANSLATIONS: RwLock<Option<UserTranslations>> = RwLock::new(None);

fn user_translation(lang: Lang, key: &str) -> Option<&'static str> {
    if key.is_empty() {
        return None;
    }
    let guard = USER_TRANSLATIONS
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.as_ref()?[lang.index()].get(key).copied()
}

fn has_user_translations(lang: Lang) -> bool {
    USER_TRANSLATIONS
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .is_some_and(|loaded| !loaded[lang.index()].is_empty())
}

/// `CREATEGUITRANS` (44195): load the texts changed by the user from
/// `<app_dir>\local`. Call it at start-up and after the translator closes.
pub fn load_user_translations(app_dir: &std::path::Path) {
    let load = |lang: Lang| {
        let path = app_dir.join("local").join(lang.gui_file_name());
        let rows = modtool_features::translation::GuiTranslations::load(&path)
            .map(|file| file.translation_rows())
            .unwrap_or_default();
        let mut changed = HashMap::new();
        for (key, text) in rows {
            let built_in = match lang {
                Lang::German => lookup_de(&key),
                _ => Some(key.as_str()),
            };
            if built_in != Some(text.as_str()) {
                // Labels keep `&'static str`; the file is only read again after
                // the user edits it, so this stays small.
                let text: &'static str = Box::leak(text.replace("\\n", "\r\n").into_boxed_str());
                changed.insert(key, text);
            }
        }
        changed
    };
    let loaded = Lang::ALL.map(load);
    *USER_TRANSLATIONS
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(loaded);
}

/// `<<...>>` fallback of `GUI_TRANSLATE` (51883–51885): AutoIt checks
/// `StringLeft($TEXT, 2) = "<<"`, drops the last two characters and then the
/// leading `<<` (exactly `StringTrimLeft(StringTrimRight($TEXT, 2), 2)`).
fn strip_angle_wrapper(key: &str) -> String {
    if !key.starts_with("<<") {
        return key.to_owned();
    }
    let chars: Vec<char> = key.chars().collect();
    let end = chars.len().saturating_sub(2);
    chars[..end].iter().skip(2).collect()
}

/// German translation for a source key, if the original `trans_ger.xml` has
/// one (raw `<trans>` value; use [`translate`] for AutoIt's `\n` → CRLF
/// conversion and `<<...>>` fallback) or the port has one of its own.
pub fn translation_de(key: &str) -> Option<&'static str> {
    lookup_de(key)
}

/// The line of the original first, then the port's own ([`super::own_texts`]).
fn lookup_de(key: &str) -> Option<&'static str> {
    TR_DE
        .binary_search_by(|(en, _)| en.cmp(&key))
        .ok()
        .map(|index| TR_DE[index].1)
        .or_else(|| super::own_texts::own_de(key))
}

/// `GT()` is the same translation helper used with short keys.
pub fn gt(lang: Lang, key: &str) -> String {
    translate(lang, key)
}

/// Picture of `$BTSWITCHLANG`: `bt_glang_<suffix>.bmp` (52968). The shipped
/// folder has no `fra`, `chn` and `twn` file, only the same flags by name.
pub fn language_button_image(lang: Lang) -> &'static str {
    match lang {
        Lang::English => "bt_glang_eng.bmp",
        Lang::German => "bt_glang_ger.bmp",
        Lang::French => "bt_glang_french.bmp",
        Lang::Italian => "bt_glang_ita.bmp",
        Lang::Chinese => "bt_glang_chinese.bmp",
        Lang::Japanese => "bt_glang_jap.bmp",
        Lang::Korean => "bt_glang_kor.bmp",
        Lang::Polish => "bt_glang_pol.bmp",
        Lang::Russian => "bt_glang_rus.bmp",
        Lang::Spanish => "bt_glang_spa.bmp",
        Lang::Taiwanese => "bt_glang_taiwanese.bmp",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_style_forced_and_state_bits() {
        // Label: explicit right/centerimage + SS_NOTIFY|SS_LEFT + WS_CHILD|WS_VISIBLE.
        let spec = ControlSpec {
            instance: "T",
            line: 1,
            function: "F",
            kind: Kind::Label,
            var: "",
            text_key: "",
            text_en: "",
            text_de: "",
            rect: Rect::new(0, 0, 1, 1),
            style_value: 514,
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
            font: FontSpec::new(10.0, 400, ""),
            fg: -1,
            bg: -3,
            visible: true,
            enabled: true,
            checked: false,
            condition: Condition::None,
            init_kinds: &[],
            init_lines: &[],
        };
        assert_eq!(native_style(&spec), 514 | 0x100 | WS_CHILD | WS_VISIBLE);
        assert_eq!(native_exstyle(&spec), 0);
    }

    #[test]
    fn group_box_is_a_button_with_bs_groupbox_and_no_tabstop() {
        let mut spec = ControlSpec {
            instance: "G",
            line: 1,
            function: "F",
            kind: Kind::Group,
            var: "",
            text_key: "",
            text_en: "Costs",
            text_de: "Baukosten",
            rect: Rect::new(16, 336, 212, 164),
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
            font: FontSpec::new(12.0, 800, ""),
            fg: -1,
            bg: -3,
            visible: true,
            enabled: true,
            checked: false,
            condition: Condition::None,
            init_kinds: &[],
            init_lines: &[],
        };
        assert_eq!(Kind::Group.class_name(), "BUTTON");
        assert_eq!(Kind::Group.inventory_kind(), "Group");
        assert_eq!(native_style(&spec), 0x7 | WS_CHILD | WS_VISIBLE);
        assert_eq!(native_style(&spec) & WS_TABSTOP, 0);
        // Explicit $WS_BORDER style keeps BS_GROUPBOX.
        spec.style_value = 0x0080_0000;
        assert_eq!(native_style(&spec), 0x0080_0007 | WS_CHILD | WS_VISIBLE);
        // Exposed controls (VISIBLE false) stay hidden.
        spec.visible = false;
        assert_eq!(native_style(&spec) & WS_VISIBLE, 0);
    }

    #[test]
    fn palette_and_font_constants_match_autoit_globals_and_visual_summary() {
        // AutoIt globals 38380–38383 / 38602–38616 (decimal literals).
        assert_eq!(COL_MODCOLOR, 13693136);
        assert_eq!(COL_ORGCOLOR, 15790288);
        assert_eq!(COL_SHADE01, 13484957);
        assert_eq!(COL_BACK_DARK, 5712735);
        assert_eq!(COL_RED, 15769760);
        assert_eq!(COL_DGREEN, 1864213);
        assert_eq!(COL_GREEN, 10547360);
        assert_eq!(COL_BLUE, 12632319);
        assert_eq!(COL_LIGHTBLUE, 14340095);
        assert_eq!(COL_DBLUE, 2105472);
        assert_eq!(COL_YELLOW, 15843084);
        assert_eq!(COL_SHADE, 14735028);
        assert_eq!(COL_BACKCOLOR, 14340007);
        assert_eq!(COL_COMMON, 10855845);
        assert_eq!(COL_UNCOMMON, 4548155);
        assert_eq!(COL_RARE, 7637429);
        assert_eq!(COL_EPIC, 6765434);
        assert_eq!(COL_LEGENDARY, 11574828);
        // Live visual summary hex samples (screenshots / dumps).
        assert_eq!(rgb_hex(COL_BACKCOLOR), "#DACFA7");
        assert_eq!(rgb_hex(COL_BACK_DARK), "#572B5F");
        assert_eq!(rgb_hex(COL_YELLOW), "#F1BF0C");
        assert_eq!(rgb_hex(COL_GREEN), "#A0F0A0");
        assert_eq!(rgb_hex(COL_RED), "#F0A0A0");
        assert_eq!(rgb_hex(COL_BLUE), "#C0C0FF");
        assert_eq!(rgb_hex(COL_LIGHTBLUE), "#DACFFF");
        assert_eq!(rgb_hex(COL_DBLUE), "#202080");
        assert_eq!(rgb_hex(COL_SHADE), "#E0D6B4");
        assert_eq!(rgb_hex(COL_SHADE01), "#CDC39D");
        assert_eq!(rgb_hex(COL_MODCOLOR), "#D0F0D0");
        assert_eq!(rgb_hex(COL_ORGCOLOR), "#F0F0D0");
        assert_eq!(rgb_hex(COL_DGREEN), "#1C7215");
        assert_eq!(rgb_hex(DEFMAINCOLOR), "#E8E0A9");
        assert_eq!(swap_rgb(COL_BACKCOLOR), 0x00A7_CFDA);
        assert_eq!(LAYERED_COLOR_KEY, 16_711_935);
        assert_eq!(rgb_hex(LAYERED_COLOR_KEY), "#FF00FF");
        // Fonts: $G_LVFONT = "Bookman Old Style"; AutoIt default MS Shell Dlg
        // 8.5 pt; editors call GUISetFont(10, $FW_NORMAL, 0, $G_LVFONT).
        assert_eq!(G_LVFONT, "Bookman Old Style");
        assert_eq!(AUTOIT_DEFAULT_FONT_FACE, "MS Shell Dlg");
        assert_eq!(AUTOIT_DEFAULT_FONT_PT, 8.5);
        assert_eq!(GUI_FONT_PT, 10.0);
        assert_eq!(GUI_FONT_WEIGHT, 400);
        assert_eq!(FW_BOLD, 700);
        assert_eq!(FW_HEAVY_UI, 800);
    }

    #[test]
    fn translate_matches_gui_translate_lookup_crlf_and_angle_wrapper() {
        // Example keys referenced by form specs/tooltips (all translated).
        assert_eq!(
            translate(Lang::German, "The native region of this object"),
            "In welcher Region soll das Objekt benutzt werden"
        );
        assert_eq!(
            translate(Lang::German, "Elektricity mandatory"),
            "Braucht Elektrizität"
        );
        assert_eq!(
            translate(Lang::German, "Maintenance costs"),
            "Unterhaltskosten"
        );
        assert_eq!(
            translate(Lang::German, "Choose a menu for preview"),
            "Wähle ein Menü, in welches das Objekt integriert werden soll."
        );
        // Keys added from the full trans_ger.xml dictionary (not literal keys in
        // the UI inventory) now translate for runtime lookups.
        assert_eq!(
            translate(Lang::German, "Enter Farm Field name"),
            "Namen des Feldes eingeben"
        );
        assert_eq!(translate(Lang::German, "no_fertility"), "Keine benötigt");
        // English returns the key unchanged; unknown German keys fall back to
        // the key.
        assert_eq!(
            translate(Lang::English, "Maintenance costs"),
            "Maintenance costs"
        );
        assert_eq!(
            translate(Lang::German, "nonexistent key"),
            "nonexistent key"
        );
        // GUI_TRANSLATE literal "\n" -> @CRLF (51882); the table stores the raw
        // backslash-n sequence, the lookup converts it.
        assert_eq!(
            translation_de("Value is calculated."),
            Some(
                "Wert wird automatisch errechnet.\\nÄndere stattdessen den Wert Zusätzliche Einwohner!"
            )
        );
        let value = translate(Lang::German, "Value is calculated.");
        assert!(value.contains("\r\n"), "{value:?}");
        assert!(!value.contains("\\n"), "{value:?}");
        // GUI_TRANSLATE "<<...>>" fallback (51883–51885): trim last 2 chars,
        // then leading "<<".
        assert_eq!(
            translate(Lang::German, "<<UnknownAttribute>>"),
            "UnknownAttribute"
        );
        assert_eq!(translate(Lang::German, "<<abc"), "a");
        assert_eq!(translate(Lang::German, "<<"), "");
        // English does not build the German dictionary and returns text as-is.
        assert_eq!(
            translate(Lang::English, "<<UnknownAttribute>>"),
            "<<UnknownAttribute>>"
        );
    }

    #[test]
    fn translation_table_is_sorted_unique_and_covers_raw_dictionary() {
        assert!(TR_DE.len() >= 1210, "TR_DE entries: {}", TR_DE.len());
        for pair in TR_DE.windows(2) {
            assert!(
                pair[0].0 < pair[1].0,
                "TR_DE not strictly sorted: {:?} >= {:?}",
                pair[0].0,
                pair[1].0
            );
        }
        assert_eq!(TR_DE[0].0, " GUIDs released.");
        assert!(
            TR_DE
                .iter()
                .all(|(en, de)| !en.is_empty() && !de.is_empty())
        );
        // The first of several entries counts.
        assert_eq!(translation_de("Costs"), Some("Kosten"));
        assert_eq!(translation_de("All"), Some("Alle"));
        assert_eq!(translation_de("Choose"), Some("Auswahl"));
        assert_eq!(translation_de("Save"), Some("Speichern"));
        // Raw-dictionary keys outside the literal-key subset are present.
        assert!(translation_de("AdditionalHappiness").is_some());
        assert!(translation_de("RequiresHeat").is_some());
        assert_eq!(translation_de("nonexistent key"), None);
    }

    #[test]
    fn other_languages_fall_back_to_english_and_use_the_users_file() {
        let spec = crate::tables::product::PRODUCT_CONTROLS
            .iter()
            .find(|spec| spec.text_en != spec.text_de)
            .unwrap();
        for lang in Lang::ALL.into_iter().filter(|lang| *lang != Lang::German) {
            assert_eq!(spec.text(lang), spec.text_en);
            assert_eq!(translate(lang, "Success."), "Success.");
        }

        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("local")).unwrap();
        std::fs::write(
            dir.path().join("local/trans_pol.xml"),
            "<Translations><Item><gui>Test only key</gui><trans>Klucz\\n2</trans></Item></Translations>",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("local/trans_kor.xml"),
            "<Translations><Item><gui>Elektricity mandatory</gui><trans>Own text</trans></Item></Translations>",
        )
        .unwrap();
        load_user_translations(dir.path());
        // The text of the original stays the key of a user's file, mistake and all.
        assert_eq!(translate(Lang::Korean, "Elektricity mandatory"), "Own text");
        assert_eq!(
            translate(Lang::Polish, "Elektricity mandatory"),
            "Electricity mandatory"
        );
        assert_eq!(translate(Lang::Polish, "Test only key"), "Klucz\r\n2");
        assert_eq!(translate(Lang::Polish, "<<perk>>"), "perk");
        assert_eq!(translate(Lang::Spanish, "Test only key"), "Test only key");
        assert_eq!(translate(Lang::Spanish, "<<perk>>"), "<<perk>>");
        *USER_TRANSLATIONS.write().unwrap() = None;
    }

    /// The six texts of the original with a spelling mistake (64343, 68137, 62563, 57535, 62565,
    /// 39255) are shown corrected; the mistaken text stays what a translation is looked up by.
    #[test]
    fn a_spelling_mistake_of_the_original_is_not_shown() {
        let shown = [
            ("Add asset group from menues", "Add asset group from menus"),
            ("Add oject to current list", "Add object to current list"),
            (
                "Calculate necessary percental increase based on number of residents",
                "Calculate necessary percentage increase based on number of residents",
            ),
            ("Elektricity mandatory", "Electricity mandatory"),
            (
                "Influence settign only works with engineers and investors as targets",
                "Influence setting only works with engineers and investors as targets",
            ),
            ("Journalero", "Jornalero"),
        ];
        for (original, right) in shown {
            assert_eq!(translate(Lang::English, original), right);
            assert_eq!(translate(Lang::French, original), right);
            assert!(translation_de(original).is_some(), "{original}");
        }
        // German: the text of trans_ger.xml, but for the name of the residents.
        assert_eq!(
            translate(Lang::German, "Elektricity mandatory"),
            "Braucht Elektrizität"
        );
        assert_eq!(translate(Lang::German, "Journalero"), "Jornaleros");
        assert_eq!(
            translate(Lang::English, "Electricity optional"),
            "Electricity optional"
        );

        let tip = |var: &str, lang| {
            let all = [
                crate::tables::buildings::FARM_CONTROLS,
                crate::tables::item::ITEM_CONTROLS,
            ];
            let spec = all
                .iter()
                .flat_map(|controls| controls.iter())
                .find(|spec| spec.var == var)
                .unwrap_or_else(|| panic!("{var}"));
            (spec.text(lang), spec.tooltip(lang))
        };
        assert_eq!(
            tip("$CELECTRICITY", Lang::English).1,
            "Electricity mandatory"
        );
        assert_eq!(tip("$LBLJOURNALERO", Lang::English).0, "Jornalero");
        assert_eq!(tip("$LBLJOURNALERO", Lang::German).0, "Jornaleros");
        assert_eq!(tip("$CJOURNALERO", Lang::Italian).0, "Jornalero");
    }
}
