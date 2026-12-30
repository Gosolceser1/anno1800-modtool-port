//! Native internal item preview panel (`ITEMPREVIEW_INTERNAL`, form `F10`).
//!
//! Source of truth: `_research/autoit/AssetEditor.decoded.au3`
//! (`ITEMPREVIEW` 45846–45852, `ITEMPREVIEW_INTERNAL` 45853–46134,
//! `PROPSPREVIEW` 72690–72695, `ITEMFILLDICT` 72669–72689,
//! `GUICTRLSETPNG` 52800+, `_STRINGSIZE` 37168–37328, `CREATEWINDOW`
//! 67710–67732, `ODICTEXPREVERSE` 44397–44421). The panel is read-only: it
//! resolves an item asset (from `Temp/export/current/assets.xml` for
//! `$ID = 0` or from the `EditorFiles/_tAll/<ID> *.xml` wrapper), derives the
//! header (name, translated rarity, rarity colour, "Equipped in …",
//! "Affects …") and renders the property rows described by
//! `res/item_dict.txt` in a dynamic-height layered popup.
//!
//! | AutoIt | Lines | Rust |
//! |---|---|---|
//! | `ITEMPREVIEW` / `PROPSPREVIEW` | 45846–45852, 72690–72695 | [`ItemPreview`] (non-blocking panel; the caller replaces/drops it) |
//! | `ITEMPREVIEW_INTERNAL` | 45853–46134 | [`ItemPreview::open`], [`build_item_preview_layout`] |
//! | `QUICKPREVIEW` / `QUICKPREVIEW_INTERNAL` | 46466–46468, 46135–46450 | [`QuickPreview`], [`QuickPreview::open`]/[`QuickPreview::set_item`], [`build_quick_preview_layout`] |
//! | `QUICKLABEL` (stop at `Y > 590`, clip `Y + H > 590`) | 46451–46465 | `push_quick_label` in [`build_quick_preview_layout`] |
//! | QUICKLOAD preview strip geometry (`$GLOBALX = 360`, `$GUIW += 360`, call at 46745 with `$POS[0] - 360, $POS[1]`) | 46511–46516, 46745 | [`QuickPreview`] 360×640 layered popup owned by QuickLoad at `(QuickLoad.x - 360, QuickLoad.y)` |
//! | source selection (`$ID = 0` → `Temp/export/current/assets.xml`, else `FILENAMEWILD`) | 45872–45884, 46150–46163 | `resolve_source_document` + [`find_preview_wrapper`] |
//! | rarity / template / allocation mapping | 45886–45916, 45934–45942, 46164–46194, 46230–46239 | `RARITIES` / `RARITY_COLORS`, template→allocation table |
//! | header block (`$PREVICON`, `$BKLABEL`, name + rarity/second line) | 45920–45932, 46199–46228 | 64×64 icon button + 280×64 rarity/shade block |
//! | "Affects" / item-dict rows (`simple_list`, `text`, `txt`, `bool`, `percent`, `int`, `header`, `end`, `expedition`, `addgoods`, `replace`) | 45943–46114, 46240–46446 | [`build_item_preview_layout`], [`build_quick_preview_layout`] |
//! | spacer + dynamic height (`$DY > $GUIH` → `WinMove` + `CREATEWINDOW`) | 46115–46125 | final window height `max(100, $DY)` computed before creation (no resize flash); quick preview has no spacer |
//! | title label "Item Preview" | 46126–46129 | 20 pt bold Bookman yellow at (16, 4, 252, 36) (F10 only; quick preview has no title) |
//! | `_STRINGSIZE` width/height | 37168–37328 | local [`strings_size`] |
//! | `ITEMFILLDICT` (`res/item_dict.txt`, `type->xpath#description`) | 72669–72689 | [`parse_item_dictionary`], [`load_item_dictionary`] |
//! | `GUICTRLSETPNG` (F10 icon + rarity background) / `GUICTRLPUREPNG` (quick icon over `back_factory.bmp`) | 45922–45923, 49256–49285 | local RGBA blend + `BM_SETIMAGE` on `$PREVICON` |
//! | `_WINAPI_SETLAYEREDWINDOWATTRIBUTES($GUI, 16711935)` | 46130, 46524 | `WS_EX_LAYERED` magenta colour key |
//! | `MODGETTEMPLATE` / `MODGETREGION($ID, 1)` | 66930–66939, 43978–44009 | quick-preview missing-rarity second line "`Template, Region`" |
//! | `SETNEXTMODEL($ID, $G_CURCAT + 1)` | 46448 | not written: [`crate::model_viewer`] resolves models in-process (no `model.txt`/`model.ok`) |
//!
//! # Form `F10` (34 inventory instances, runtime controls vary)
//!
//! The generated F10 table has 34 static rows (one of each runtime branch) and
//! no skipped instances. The runtime dialog is built dynamically:
//!
//! * 8 `CREATEWINDOW` chrome pictures (top_clear width `360 − 50×$CLOSE`,
//!   back_w/back_e/back_s/corners) resolved to the final height;
//! * `$PREVICON` button (8, 44, 64, 64, `BS_BITMAP`), `$BKLABEL` label
//!   (72, 44, 280, 64) in the rarity colour;
//! * item name label (76, 48, 276, `_STRINGSIZE` height, 11 pt weight 800
//!   Arial, white on rarity colour) and rarity label (76, 48+h, 276, 24,
//!   11 pt Arial, white on rarity colour);
//! * the dynamic labels from "Equipped in" to the spacer, all 11 pt Arial
//!   black (`header` labels weight 800, spacer 12 pt weight 800), then the
//!   title label (last, like the source);
//! * window `360 × max(100, DY)` at `(POSX, POSY)` (default: mouse position,
//!   `MouseGetPos`), owned by `$PARENT`, layered magenta key.
//!
//! # Deliberate deviations / fixed defects
//!
//! 1. **No double frame / resize flash**: the source created the initial
//!    360×100 window, grew it with `WinMove`, then called `CREATEWINDOW` a
//!    second time *after* the content controls (z-order risk); the port
//!    computes the final layout first, creates the chrome once at the top and
//!    sizes the window to `max(100, DY)` at creation.
//! 2. **`$BOX[2] > 396` / `_STRINGSIZE` overlong words**: the port hard-breaks
//!    single words wider than the limit (same fix as `dialogs.rs`), so the
//!    layout never collapses to a zeroed box.
//! 3. **`_STRINGSIZE` GDI measurement**: uses `CreateFontW` +
//!    `GetTextExtentPoint32W` with Arial at the requested pt/weight and the
//!    same greedy word wrap; no GDI+ or external process.
//! 4. **`GUICTRLSETPNG`**: the GDI+ blend of `back_<rarity>.bmp` + icon is
//!    replaced by a Rust RGBA alpha blend/resize to 64×64 (`image` crate)
//!    uploaded with `BM_SETIMAGE`. The icon is resolved through
//!    `IconLibrary::load_modtool_caches` (`Temp/icons.cache` +
//!    `$ODICTICONS`) or an explicit `icon_path`; when the icon or background
//!    is missing the panel falls back to the background (or
//!    `bt_item_unknown.bmp`) and reports `icon_loaded` honestly.
//! 5. **`Arial` face**: the source uses `"Arial"` for the preview; the
//!    port keeps Arial (not the Bookman editor font).
//! 6. **`$G_ITEM_PREVIEW` / missing assets**: `enabled = false`, a missing
//!    document or a document without `//Standard/GUID` return `Ok(None)`
//!    (the source returned silently); malformed XML returns `Err`.
//! 7. **Event handling**: the source panel has no event loop; Esc / `WM_CLOSE`
//!    close it (caller drops/replaces it on the next selection). The legacy
//!    `WinActivate($PARENT)` after `GUISetState(@SW_SHOW)` is kept when an
//!    owner window is given.
//! 8. **Expedition lookup table**: `$ODICTEXPREVERSE` (44397–44421) is a
//!    static table (`EXPEDITION_REVERSE`); unknown attributes render as
//!    `<<Attribute>>` and known ones as `TEXTFORID(mapped GUID)`, like the
//!    source.
//! 9. **Hidden branch details**: `header` followed immediately by another
//!    `header` or `end` removes the previous header (46116–46028) while `$DY`
//!    stays advanced (legacy quirk reproduced); `expedition` only renders
//!    when the base-morale node exists (46043); `replace` trims the trailing
//!    CRLF after the last `a => b` line (46106).
//! 10. **Header-less chrome**: the panel only creates the `CREATEWINDOW`
//!     chrome; it never creates a help/close button (`$CLOSE` only controls
//!     the `top_clear` width, 46123/CREATEWINDOW).
//!
//! # Quick preview strip (`QUICKPREVIEW_INTERNAL`)
//!
//! [`QuickPreview`] ports the left preview strip QuickLoad shows when preview
//! mode is enabled (`$G_ITEM_PREVIEW`/`$DO_SHOWPREVIEW`; drive it through
//! [`crate::quickload::QuickLoad::set_show_preview`] or the
//! `pick_*_preview` helpers):
//!
//! * 360×640 layered popup (`WS_POPUP | WS_EX_LAYERED`, magenta colour key,
//!   `$COL_BACKCOLOR` background) owned by QuickLoad and placed at
//!   `(QuickLoad.x - 360, QuickLoad.y)` — the coordinates QuickLoad passes to
//!   `QUICKPREVIEW($ID, $QUICKLOADGUI, $POS[0] - 360, $POS[1])` (46745). The
//!   source lives inside the widened 1140 px QuickLoad window (`$GLOBALX = 360`,
//!   46511–46516); keeping the existing 780 px QuickLoad and hosting the strip
//!   in its own layered popup preserves the 360 px pane layout and QuickLoad's
//!   existing geometry/tests (documented deviation).
//! * Controls use `$XOFF = 12`, `$YOFF = 10`: `$PREVICON` (14, 52, 64×64)
//!   blended over `back_factory.bmp` via `GUICTRLPUREPNG`, `$BKLABEL`
//!   (84, 53, 280×64), name (88, 58, 276×h), second line (88, 58+h, 276×24).
//!   Known rarity: rarity colour background, white name + translated rarity.
//!   Missing `//Values/Item/Rarity`: `$COL_SHADE01` background, black name and
//!   the second line `MODGETTEMPLATE($ID) & ", " & MODGETREGION($ID, 1)`.
//! * Below the header: "Equipped in <Allocation>" (bold 11 pt at x = 20,
//!   `$DY = 138`), "Affects <names>" (wrapped), then the `res/item_dict.txt`
//!   rows. Quick-preview differences from F10:
//!   `text` rows are skipped when the value is blank/whitespace (46287);
//!   right-hand values use `$SS_RIGHT` at `x = 352 - width`; `header` rows stop
//!   the loop when `$DY >= 560` (46336/46345); labels stop at `Y > 590` and
//!   clip to `Y + H = 590` (`QUICKLABEL`, 46451–46465); there is no trailing
//!   spacer label and no "Item Preview" title (those are F10-only).
//! * The GDI+ border rectangle (13, 51, 356×544, black 1 px pen) is
//!   represented by four 1-px static styles; the right edge is clamped to
//!   x = 359 inside the 360 px popup (the source rectangle extends 9 px into
//!   the gutter before the list at 376).
//! * [`QuickPreview::set_item`]/[`QuickPreview::show_for`] rebuild the popup
//!   for another asset (the source deletes and recreates the `$CTARR_PREVIEW`
//!   controls); missing wrapper/`Standard/GUID` hides the pane and returns
//!   `Ok(false)`, malformed XML returns `Err` (recorded by QuickLoad in
//!   `last_preview_error` without a modal box, like the source's silent
//!   `_XMLFILEOPEN` early return).
//!
//! # Not ported / gaps
//!
//! * `SETNEXTMODEL` (46448) side files (`model.txt`/`model.ok`): the native
//!   [`crate::model_viewer`] resolves models in-process instead, and
//!   QuickLoad's `$Q_TOGGLE_MODEL`/F7 viewer integration opens it for the
//!   selected pick-list GUID (`quickload.rs`). No `model.txt`/`model.ok` files
//!   are written.
//! * `$DO_SHOWPREVIEW` is written by `SHOWRELATEDITEMS` (43771/43774),
//!   `SHOWOBJECTSBYXML` (43785/43788), `FILTERXML` (71128/71145) and the Item
//!   editor `$BTACTIONBUFF` picker (72925/72927) but is never read by
//!   `QUICKLOAD`/`QUICKPREVIEW_INTERNAL` in the 5.5 source (only
//!   `$G_ITEM_PREVIEW` gates the strip there). The port uses an explicit
//!   `show_preview` flag defaulting to off (see `quickload.rs`) and maps those
//!   call sites to [`QuickPreview`]-enabled QuickLoad calls.

use std::fs;
use std::path::{Path, PathBuf};

use image::{Rgba, RgbaImage};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, GetDC,
    HBITMAP, ReleaseDC,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_SETIMAGE, GetCursorPos, IsWindow, SendMessageW, SetForegroundWindow,
};

use modtool_core::asset_xml::Document;
use modtool_features::editors::autoit_int;
use modtool_features::icons::IconLibrary;
use modtool_features::modmanager::CompatibilityList;
use modtool_features::research::xml_select_values;

use crate::form::{Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WindowSpec, translate};
use crate::form_data_extra::form as extra_form;
use crate::native::{CreateOptions, NativeForm, UiEvent};
use crate::resources::Resources;
use crate::texts::GameTexts;

/// Form id in `form_data_extra`.
pub const FORM_ID: &str = "F10";
/// AutoIt entry point.
pub const FORM_FUNCTION: &str = "ITEMPREVIEW_INTERNAL";
/// Window width (`$GUIW = 360`, 45860).
pub const WINDOW_WIDTH: i32 = 360;
/// Initial / minimum window height (`$GUIH = 100`, 45861).
pub const MIN_WINDOW_HEIGHT: i32 = 100;
/// `$COL_BACKCOLOR` (38611).
pub const COL_BACK: u32 = 14_340_007;
/// `$COL_YELLOW` (38609).
pub const COL_YELLOW: u32 = 15_843_084;
/// `$COL_COMMON` (38612).
pub const COL_COMMON: u32 = 10_855_845;
/// `$COL_UNCOMMON` (38613).
pub const COL_UNCOMMON: u32 = 4_548_155;
/// `$COL_RARE` (38614).
pub const COL_RARE: u32 = 7_637_429;
/// `$COL_EPIC` (38615).
pub const COL_EPIC: u32 = 6_765_434;
/// `$COL_LEGENDARY` (38616).
pub const COL_LEGENDARY: u32 = 11_574_828;
/// `$COL_SHADE01` (38383), missing-rarity background index 5.
pub const COL_SHADE01: u32 = 13_484_957;
/// `$ARRRARITIES` (39319): `$COLORS[0..5]`.
pub const RARITIES: [&str; 5] = ["Common", "Uncommon", "Rare", "Epic", "Legendary"];
/// Rarity background colours `$COLORS[0..5]` (45859).
pub const RARITY_COLORS: [u32; 5] = [COL_COMMON, COL_UNCOMMON, COL_RARE, COL_EPIC, COL_LEGENDARY];
/// `QUICKPREVIEW_INTERNAL` AutoIt entry point recorded in its control specs.
pub const QUICKPREVIEW_FUNCTION: &str = "QUICKPREVIEW_INTERNAL";
/// Quick preview popup width (the 360 px `$GLOBALX` strip, 46511–46513).
pub const QUICK_WINDOW_WIDTH: i32 = 360;
/// Quick preview popup height (QuickLoad window height, 46509).
pub const QUICK_WINDOW_HEIGHT: i32 = 640;
/// `QUICKLABEL` clips/stops at `Y > 590` (46452–46456).
pub const QUICK_CLIP_BOTTOM: i32 = 590;
/// `$XOFF = 12` (46197).
pub const QUICK_XOFF: i32 = 12;
/// `$YOFF = 10` (46198).
pub const QUICK_YOFF: i32 = 10;
/// `$SS_RIGHT` style used by quick-preview value labels (46291 etc.).
const SS_RIGHT: i32 = 0x0000_0002;
/// `$ODICTEXPREVERSE` (44397–44421): expedition attribute → text GUID.
pub const EXPEDITION_REVERSE: [(&str, &str); 24] = [
    ("PerkJackOfAllTraits", "12260"),
    ("PerkAirship", "12263"),
    ("PerkEntertainer", "12261"),
    ("PerkArcheologist", "12262"),
    ("PerkPolyglot", "12266"),
    ("Diplomacy", "3920"),
    ("Melee", "3921"),
    ("Might", "3922"),
    ("Navigation", "3923"),
    ("Medicine", "3924"),
    ("Faith", "3925"),
    ("Crafting", "3926"),
    ("Hunting", "3927"),
    ("PerkAnthropologist", "3928"),
    ("PerkHypnotist", "3929"),
    ("PerkFormerPirate", "3930"),
    ("PerkDiver", "3931"),
    ("PerkMilitaryShip", "3932"),
    ("PerkTradeShip", "3933"),
    ("PerkZoologist", "9998"),
    ("PerkFemale", "15798"),
    ("PerkMale", "15797"),
    ("PerkSailingShip", "15796"),
    ("PerkSteamShip", "15795"),
];

const ARIAL: &str = "Arial";
const COLOR_KEY: u32 = 0x00FF_00FF;
const DIALOG_BG: u32 = 0x00DA_CF_A7;
const VK_ESCAPE: u32 = 0x1B;

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn spec_by_instance(instance: &str) -> ControlSpec {
    extra_form(FORM_ID)
        .and_then(|table| {
            table
                .controls
                .iter()
                .find(|spec| spec.instance == instance)
                .copied()
        })
        .unwrap_or_else(|| panic!("F10 spec {instance} missing"))
}

// ---------------------------------------------------------------------------
// `_STRINGSIZE` (37168–37328): width and height
// ---------------------------------------------------------------------------

fn normalize_crlf(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push_str("\r\n");
            }
            '\n' => out.push_str("\r\n"),
            other => out.push(other),
        }
    }
    out
}

unsafe fn text_extent(dc: windows_sys::Win32::Graphics::Gdi::HDC, text: &str) -> (i32, i32) {
    if text.is_empty() {
        return (0, 0);
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut size: windows_sys::Win32::Foundation::SIZE = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        windows_sys::Win32::Graphics::Gdi::GetTextExtentPoint32W(
            dc,
            units.as_ptr(),
            units.len() as i32,
            &mut size,
        )
    };
    if ok == 0 { (0, 0) } else { (size.cx, size.cy) }
}

fn fallback_strings_size(text: &str, size_pt: f32, max_width: i32) -> (i32, i32) {
    let line_height = ((size_pt * 96.0 / 72.0).round() as i32).max(1);
    let char_width = (size_pt * 0.65).max(1.0);
    let normalized = normalize_crlf(text);
    let lines: Vec<&str> = normalized.split("\r\n").collect();
    let measured = lines
        .iter()
        .map(|line| (line.chars().count() as f32 * char_width).ceil() as i32)
        .max()
        .unwrap_or(0);
    if max_width > 0 && measured > max_width {
        let mut count = 0i32;
        for line in &lines {
            let width = (line.chars().count() as f32 * char_width).ceil() as i32;
            count += (width.max(1) + max_width - 1) / max_width;
        }
        return (max_width, count.max(1) * line_height + 4);
    }
    (measured, lines.len() as i32 * line_height + 4)
}

/// Port of `_STRINGSIZE` (`$BOX[2]` width, `$BOX[3]` height; 37168–37328):
/// measures with `CreateFontW`/`GetTextExtentPoint32W`, greedily wraps at
/// spaces when a positive `max_width` is exceeded and hard-breaks overlong
/// words (fixed).
pub fn strings_size(
    text: &str,
    size_pt: f32,
    weight: u16,
    face: &str,
    max_width: i32,
) -> (i32, i32) {
    use windows_sys::Win32::Graphics::Gdi::{CreateFontW, GetDeviceCaps, LOGPIXELSY, SelectObject};
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return fallback_strings_size(text, size_pt, max_width);
        }
        let dpi = {
            let value = GetDeviceCaps(screen, LOGPIXELSY as i32);
            if value <= 0 { 96 } else { value }
        };
        let height = -(((size_pt * dpi as f32) / 72.0).round() as i32);
        let face_wide = crate::native::wide(face);
        let font = CreateFontW(
            height,
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            face_wide.as_ptr(),
        );
        if font.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen);
            return fallback_strings_size(text, size_pt, max_width);
        }
        let old = SelectObject(screen, font);
        let result = measure_string_size(screen, text, max_width, (-height).max(1));
        SelectObject(screen, old);
        let _ = DeleteObject(font);
        ReleaseDC(std::ptr::null_mut(), screen);
        result
    }
}

unsafe fn measure_string_size(
    dc: windows_sys::Win32::Graphics::Gdi::HDC,
    text: &str,
    max_width: i32,
    font_height: i32,
) -> (i32, i32) {
    let normalized = normalize_crlf(text);
    let mut lines: Vec<String> = normalized.split("\r\n").map(str::to_owned).collect();
    let mut line_height = 0i32;
    let mut line_width = 0i32;
    for line in &lines {
        let (w, h) = unsafe { text_extent(dc, line) };
        line_width = line_width.max(w);
        line_height = line_height.max(h);
    }
    if line_height == 0 {
        line_height = font_height;
    }
    if max_width == 0 || line_width <= max_width {
        return (line_width, lines.len() as i32 * line_height + 4);
    }
    let mut line_count = 0i32;
    for line in &mut lines {
        let (w, _) = unsafe { text_extent(dc, line) };
        if w < max_width - 4 {
            line_count += 1;
            continue;
        }
        let mut rest: Vec<char> = line.chars().collect();
        while !rest.is_empty() {
            let mut last_word = 0usize;
            let mut break_at: Option<usize> = None;
            for i in 1..=rest.len() {
                if rest[i - 1] == ' ' {
                    last_word = i;
                }
                let prefix: String = rest[..i].iter().collect();
                if unsafe { text_extent(dc, &prefix) }.0 >= max_width - 4 {
                    break_at = Some(i);
                    break;
                }
            }
            line_count += 1;
            let Some(_) = break_at else {
                break;
            };
            let keep = if last_word > 0 {
                last_word
            } else {
                let mut take = 1usize;
                for k in 1..=rest.len() {
                    let prefix: String = rest[..k].iter().collect();
                    if unsafe { text_extent(dc, &prefix) }.0 >= max_width - 4 {
                        break;
                    }
                    take = k;
                }
                take
            };
            let next: String = rest[keep..].iter().collect();
            let trimmed = next.trim_start();
            if trimmed.is_empty() {
                break;
            }
            rest = trimmed.chars().collect();
        }
    }
    (max_width, line_count.max(1) * line_height + 4)
}

// ---------------------------------------------------------------------------
// Item dictionary (`ITEMFILLDICT`, 72669–72689)
// ---------------------------------------------------------------------------

/// One `res/item_dict.txt` entry (`type->xpath#description`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemDictionaryEntry {
    /// Render kind (`header`, `text`, `txt`, `bool`, `percent`, `int`,
    /// `simple_list`, `expedition`, `addgoods`, `replace`, `end`, ...).
    pub kind: String,
    /// XPath relative to the asset document (`_XMLGETVALUE`).
    pub xpath: String,
    /// Description/label (key itself when no `#`).
    pub description: String,
}

/// Parse `res/item_dict.txt` (72669–72689): lines containing `->`, split at
/// the first `#` into `type->xpath` and description; without `#` the
/// description is the whole key (legacy `$ITEM = $ARR[1]`).
pub fn parse_item_dictionary(text: &str) -> Vec<ItemDictionaryEntry> {
    let mut entries = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        if !line.contains("->") {
            continue;
        }
        let (key, description) = match line.split_once('#') {
            Some((key, description)) => (key, description.to_owned()),
            None => (line, line.to_owned()),
        };
        let Some((kind, xpath)) = key.split_once("->") else {
            continue;
        };
        entries.push(ItemDictionaryEntry {
            kind: kind.to_owned(),
            xpath: xpath.to_owned(),
            description,
        });
    }
    entries
}

/// Load and parse `<res>/item_dict.txt`; missing file yields an empty list
/// (like `ITEMFILLDICT` returning early).
pub fn load_item_dictionary(resources: &Resources) -> Vec<ItemDictionaryEntry> {
    let Some(path) = resources.res_file("item_dict.txt") else {
        return Vec::new();
    };
    let bytes = fs::read(&path).unwrap_or_default();
    parse_item_dictionary(&String::from_utf8_lossy(&bytes))
}

// ---------------------------------------------------------------------------
// Layout model
// ---------------------------------------------------------------------------

/// One dynamic label of the F10 panel (in AutoIt creation order).
#[derive(Debug, Clone, PartialEq)]
pub struct ItemPreviewLabel {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub text: String,
    pub font_pt: f32,
    pub weight: u16,
    pub face: &'static str,
    /// Text colour; `None` = default black.
    pub fg: Option<u32>,
    /// Background: `-3` default, `-2` transparent or a colour value.
    pub bg: i32,
    pub style: i32,
    /// AutoIt creation line.
    pub line: u32,
    /// `true` for the trailing spacer label (" ", 12 pt bold, 46117).
    pub spacer: bool,
    /// `true` for section headers (11 pt bold, 46121/46021).
    pub header: bool,
}

/// Pure geometry/text model of the F10 item preview panel.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemPreviewLayout {
    /// `$PID` (`//Standard/GUID`).
    pub guid: String,
    /// `TEXTFORID($PID)`.
    pub name: String,
    /// Raw `//Values/Item/Rarity` value, when present.
    pub rarity: Option<String>,
    /// Displayed rarity (`GUI_TRANSLATE($VAL[1])`, or `"Common"` when absent).
    pub rarity_label: String,
    /// Rarity colour index (`0..4`; `5` = missing-rarity `$COL_SHADE01`).
    pub rarity_index: usize,
    /// Background colour of the name/rarity block (`$COLORS[$PSELRARITY]`).
    pub rarity_color: u32,
    /// `//Asset/Template` value.
    pub template: Option<String>,
    /// Resolved allocation (`//Item/Allocation` or template mapping /
    /// `CultureItem` → `Zoo`).
    pub allocation: Option<String>,
    /// `$PREVICON` rectangle (8, 44, 64, 64).
    pub icon_rect: Rect,
    /// `$BKLABEL` rectangle (72, 44, 280, 64).
    pub background_rect: Rect,
    /// Name label rectangle (76, 48, 276, name height).
    pub name_rect: Rect,
    /// Rarity label rectangle (76, 48 + name height, 276, 24).
    pub rarity_rect: Rect,
    /// Title label rectangle (16, 4, 252, 36).
    pub title_rect: Rect,
    /// Window size (`width = 360`, `height = max(100, DY)`).
    pub width: i32,
    pub height: i32,
    /// Dynamic labels from "Equipped in" to the spacer (creation order).
    pub labels: Vec<ItemPreviewLabel>,
}

impl ItemPreviewLayout {
    /// Dynamic label texts in order.
    pub fn label_texts(&self) -> Vec<&str> {
        self.labels
            .iter()
            .map(|label| label.text.as_str())
            .collect()
    }

    /// Find a dynamic label by exact text.
    pub fn label(&self, text: &str) -> Option<&ItemPreviewLabel> {
        self.labels.iter().find(|label| label.text == text)
    }
}

fn xml_values(document: &Document, xpath: &str) -> Option<Vec<String>> {
    xml_select_values(document, xpath).ok().flatten()
}

fn first_value(document: &Document, xpath: &str) -> Option<String> {
    xml_values(document, xpath).and_then(|values| values.into_iter().next())
}

fn expedition_display(attribute: &str, texts: &GameTexts) -> String {
    match EXPEDITION_REVERSE.iter().find(|(key, _)| *key == attribute) {
        Some((_, guid)) => texts.text_for_id(guid),
        None => format!("<<{attribute}>>"),
    }
}

#[allow(clippy::too_many_arguments)]
fn push_label(
    labels: &mut Vec<ItemPreviewLabel>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    text: String,
    font_pt: f32,
    weight: u16,
    line: u32,
    header: bool,
) {
    labels.push(ItemPreviewLabel {
        x,
        y,
        w,
        h,
        text,
        font_pt,
        weight,
        face: ARIAL,
        fg: Some(0),
        bg: -3,
        style: -1,
        line,
        spacer: false,
        header,
    });
}

/// Build the F10 preview layout from an asset document
/// (`ITEMPREVIEW_INTERNAL`, 45853–46134). Returns `Ok(None)` when the
/// document has no `//Standard/GUID` (legacy silent return, 45884).
pub fn build_item_preview_layout(
    document: &Document,
    texts: &GameTexts,
    dictionary: &[ItemDictionaryEntry],
    lang: Lang,
) -> Result<Option<ItemPreviewLayout>, String> {
    let Some(guid) = first_value(document, "//Standard/GUID") else {
        return Ok(None);
    };
    if guid.is_empty() {
        return Ok(None);
    }
    let name = texts.text_for_id(&guid);
    // Rarity (45886–45894): missing node → index 5, label "Common".
    let rarity = first_value(document, "//Values/Item/Rarity");
    let (rarity_index, rarity_label, rarity_color) = match &rarity {
        Some(raw) => {
            let index = RARITIES
                .iter()
                .position(|candidate| candidate == raw)
                .unwrap_or(0);
            (index, translate(lang, raw), RARITY_COLORS[index])
        }
        None => (5, translate(lang, "Common"), COL_SHADE01),
    };
    // Template → default allocation (45895–45916, 45934–45942).
    let template = first_value(document, "//Asset/Template");
    let mut allocation = match template.as_deref() {
        Some("ItemSpecialAction" | "ShipSpecialist" | "VehicleItem") => "Ship".to_owned(),
        Some("GuildhouseItem") => "Guildhouse".to_owned(),
        Some("HarborOfficeItem") => "HarborOffice".to_owned(),
        Some("TownhallItem") => "Townhall".to_owned(),
        _ => String::new(),
    };
    if let Some(value) = first_value(document, "//Item/Allocation") {
        allocation = value;
    }
    if allocation.is_empty() && template.as_deref() == Some("CultureItem") {
        allocation = "Zoo".to_owned();
    }
    let allocation = (!allocation.is_empty()).then_some(allocation);

    let mut labels: Vec<ItemPreviewLabel> = Vec::new();
    let mut dy = 80 + 24 + 24; // 128
    let width = WINDOW_WIDTH;
    let mut last_header: Option<usize> = None;
    let mut last_header_pos = dy;

    if let Some(allocation) = &allocation {
        let text = format!(
            "{} {}",
            translate(lang, "Equipped in"),
            translate(lang, allocation)
        );
        push_label(&mut labels, 8, dy, 290, 24, text, 11.0, 800, 45939, false);
        dy += 24;
    }
    if let Some(targets) = xml_values(document, "//ItemEffect/EffectTargets/Item/GUID") {
        let mut text = format!("{} ", translate(lang, "Affects"));
        let names: Vec<String> = targets
            .iter()
            .map(|target| texts.text_for_id(target))
            .collect();
        text.push_str(&names.join(", "));
        let (_, box_h) = strings_size(&text, 11.0, 200, ARIAL, 344);
        push_label(
            &mut labels,
            8,
            dy,
            344,
            box_h,
            text,
            11.0,
            200,
            45951,
            false,
        );
        dy += box_h;
    }

    let mut index = 0usize;
    while index < dictionary.len() {
        let entry = &dictionary[index];
        let val = xml_values(document, &entry.xpath);
        let process = val.is_some() || entry.kind == "header";
        if !process {
            index += 1;
            continue;
        }
        let first = val
            .as_ref()
            .and_then(|values| values.first())
            .cloned()
            .unwrap_or_default();
        match entry.kind.as_str() {
            "simple_list" => {
                let text = val
                    .as_ref()
                    .map(|values| {
                        values
                            .iter()
                            .map(|value| texts.text_for_id(value))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                let (box_w, box_h) = strings_size(&text, 11.0, 200, ARIAL, 344);
                push_label(
                    &mut labels,
                    8,
                    dy,
                    box_w,
                    box_h,
                    text,
                    11.0,
                    200,
                    45982,
                    false,
                );
                dy += box_h;
            }
            "text" => {
                let description = translate(lang, &entry.description);
                push_label(
                    &mut labels,
                    8,
                    dy,
                    290,
                    18,
                    description,
                    11.0,
                    200,
                    45985,
                    false,
                );
                let value = translate(lang, &first);
                let (box_w, _) = strings_size(&value, 11.0, 200, ARIAL, 160);
                push_label(
                    &mut labels,
                    360 - box_w - 20,
                    dy,
                    box_w,
                    18,
                    value,
                    11.0,
                    200,
                    45987,
                    false,
                );
                dy += 18;
            }
            "txt" => {
                let value = texts.text_for_id(&first);
                if value != "0" && !value.is_empty() {
                    let description = translate(lang, &entry.description);
                    push_label(
                        &mut labels,
                        8,
                        dy,
                        290,
                        18,
                        description,
                        11.0,
                        200,
                        45992,
                        false,
                    );
                    let (box_w, _) = strings_size(&value, 11.0, 200, ARIAL, 160);
                    push_label(
                        &mut labels,
                        360 - box_w - 20,
                        dy,
                        box_w,
                        18,
                        value,
                        11.0,
                        200,
                        45994,
                        false,
                    );
                    dy += 18;
                }
            }
            "bool" => {
                if autoit_int(&first) != 0 {
                    let description = translate(lang, &entry.description);
                    push_label(
                        &mut labels,
                        8,
                        dy,
                        290,
                        18,
                        description,
                        11.0,
                        200,
                        45999,
                        false,
                    );
                    dy += 18;
                }
            }
            "percent" => {
                let description = translate(lang, &entry.description);
                push_label(
                    &mut labels,
                    8,
                    dy,
                    290,
                    18,
                    description,
                    11.0,
                    200,
                    46003,
                    false,
                );
                let mut value = first.clone();
                if autoit_int(&value) > 0 {
                    value = format!("+{value}");
                }
                value.push('%');
                let (box_w, _) = strings_size(&value, 11.0, 200, ARIAL, 160);
                push_label(
                    &mut labels,
                    360 - box_w - 20,
                    dy,
                    box_w,
                    18,
                    value,
                    11.0,
                    200,
                    46007,
                    false,
                );
                dy += 18;
            }
            "int" => {
                let description = translate(lang, &entry.description);
                push_label(
                    &mut labels,
                    8,
                    dy,
                    290,
                    18,
                    description,
                    11.0,
                    200,
                    46010,
                    false,
                );
                let mut value = first.clone();
                if autoit_int(&value) > 0 {
                    value = format!("+{value}");
                }
                let (box_w, _) = strings_size(&value, 11.0, 200, ARIAL, 160);
                push_label(
                    &mut labels,
                    360 - box_w - 20,
                    dy,
                    box_w,
                    18,
                    value,
                    11.0,
                    200,
                    46013,
                    false,
                );
                dy += 18;
            }
            "header" => {
                if last_header_pos == dy
                    && let Some(header_index) = last_header
                {
                    dy -= 28;
                    if header_index < labels.len() {
                        labels.remove(header_index);
                    }
                }
                dy += 10;
                let text = translate(lang, &entry.description);
                push_label(&mut labels, 8, dy, 290, 18, text, 11.0, 800, 46021, true);
                last_header = Some(labels.len() - 1);
                dy += 18;
                last_header_pos = dy;
            }
            "end" => {
                if last_header_pos == dy
                    && let Some(header_index) = last_header
                {
                    if header_index < labels.len() {
                        labels.remove(header_index);
                    }
                    last_header = None;
                }
            }
            "expedition" => {
                let val2 = dictionary
                    .get(index + 1)
                    .and_then(|next| xml_values(document, &next.xpath));
                let val3 = dictionary
                    .get(index + 2)
                    .and_then(|next| xml_values(document, &next.xpath));
                if let (Some(val), Some(val2), Some(val3)) = (&val, &val2, &val3) {
                    let base = val.first().cloned().unwrap_or_default();
                    if autoit_int(&base) != 0 {
                        let label = translate(lang, "Base Morale");
                        push_label(&mut labels, 8, dy, 180, 18, label, 11.0, 200, 46047, false);
                        let (box_w, _) = strings_size(&base, 11.0, 200, ARIAL, 160);
                        push_label(
                            &mut labels,
                            360 - box_w - 20,
                            dy,
                            box_w,
                            18,
                            base,
                            11.0,
                            200,
                            46049,
                            false,
                        );
                        dy += 18;
                    }
                    let count = val2.len().min(val3.len());
                    for row in 0..count {
                        let display = expedition_display(&val2[row], texts);
                        push_label(
                            &mut labels,
                            8,
                            dy,
                            290,
                            18,
                            display,
                            11.0,
                            200,
                            46062,
                            false,
                        );
                        let amount = val3[row].clone();
                        let (box_w, _) = strings_size(&amount, 11.0, 200, ARIAL, 160);
                        push_label(
                            &mut labels,
                            360 - box_w - 20,
                            dy,
                            box_w,
                            18,
                            amount,
                            11.0,
                            200,
                            46065,
                            false,
                        );
                        dy += 18;
                    }
                }
                index += 2;
            }
            "addgoods" => {
                let val2 = dictionary
                    .get(index + 1)
                    .and_then(|next| xml_values(document, &next.xpath));
                let val3 = dictionary
                    .get(index + 2)
                    .and_then(|next| xml_values(document, &next.xpath));
                if let (Some(val), Some(val2), Some(val3)) = (&val, &val2, &val3) {
                    for row in 0..val.len() {
                        if row >= val2.len() || row >= val3.len() {
                            break;
                        }
                        let name = texts.text_for_id(&val[row]);
                        push_label(&mut labels, 8, dy, 290, 18, name, 11.0, 200, 46087, false);
                        let right = format!("({}/{})", val2[row], val3[row]);
                        let (box_w, _) = strings_size(&right, 11.0, 200, ARIAL, 160);
                        push_label(
                            &mut labels,
                            360 - box_w - 20,
                            dy,
                            box_w,
                            18,
                            right,
                            11.0,
                            200,
                            46090,
                            false,
                        );
                        dy += 18;
                    }
                }
                index += 2;
            }
            "replace" => {
                if let Some(val) = &val {
                    if let Some(val2) = dictionary
                        .get(index + 1)
                        .and_then(|next| xml_values(document, &next.xpath))
                    {
                        let mut text = String::new();
                        for row in 0..val.len() {
                            let new = val2.get(row).cloned().unwrap_or_default();
                            text.push_str(&format!(
                                "{} => {}\r\n",
                                texts.text_for_id(&val[row]),
                                texts.text_for_id(&new)
                            ));
                        }
                        if text.ends_with("\r\n") {
                            text.truncate(text.len() - 2);
                        }
                        let (_, box_h) = strings_size(&text, 11.0, 200, ARIAL, 344);
                        push_label(
                            &mut labels,
                            8,
                            dy,
                            344,
                            box_h,
                            text,
                            11.0,
                            200,
                            46108,
                            false,
                        );
                        dy += box_h;
                    }
                    index += 1;
                }
            }
            _ => {}
        }
        index += 1;
    }

    // Spacer label " " (12 pt weight 800) and dynamic height (46115–46125).
    let (_, spacer_h) = strings_size(" ", 12.0, 800, ARIAL, 344);
    push_label(
        &mut labels,
        8,
        dy,
        344,
        spacer_h,
        " ".to_owned(),
        12.0,
        800,
        46117,
        false,
    );
    labels.last_mut().expect("spacer label").spacer = true;
    dy += 24 + spacer_h;
    let height = dy.max(MIN_WINDOW_HEIGHT);

    let (_, name_height) = strings_size(&name, 11.0, 800, ARIAL, 284);
    Ok(Some(ItemPreviewLayout {
        guid,
        name,
        rarity,
        rarity_label,
        rarity_index,
        rarity_color,
        template,
        allocation,
        icon_rect: Rect::new(8, 44, 64, 64),
        background_rect: Rect::new(72, 44, 280, 64),
        name_rect: Rect::new(76, 48, 276, name_height),
        rarity_rect: Rect::new(76, 48 + name_height, 276, 24),
        title_rect: Rect::new(16, 4, 252, 36),
        width,
        height,
        labels,
    }))
}

// ---------------------------------------------------------------------------
// Quick preview layout (`QUICKPREVIEW_INTERNAL`, 46135–46450)
// ---------------------------------------------------------------------------

/// Pure geometry/text model of the QuickLoad preview strip
/// (`QUICKPREVIEW_INTERNAL`, 46135–46450).
#[derive(Debug, Clone, PartialEq)]
pub struct QuickPreviewLayout {
    /// `$PID` (`//Standard/GUID`).
    pub guid: String,
    /// `TEXTFORID($PID)`.
    pub name: String,
    /// Raw `//Values/Item/Rarity`, when present.
    pub rarity: Option<String>,
    /// Second header line: translated rarity when known, otherwise
    /// `"{Template}, {Region}"` (`MODGETTEMPLATE`/`MODGETREGION`, 46213).
    pub second_line: String,
    /// Rarity colour index (`0..4`; `5` = missing-rarity `$COL_SHADE01`).
    pub rarity_index: usize,
    /// Background colour of the name/second-line block.
    pub rarity_color: u32,
    /// `true` when `//Values/Item/Rarity` is missing (`$PSELRARITY = 5`):
    /// shade background with black text and the template/region line.
    pub shade: bool,
    /// `//Asset/Template` value.
    pub template: Option<String>,
    /// `MODGETREGION($ID, 1)` translated region list (`;`-joined).
    pub region: String,
    /// Resolved allocation (`//Item/Allocation` / template map / Zoo).
    pub allocation: Option<String>,
    /// `$PREVICON` rectangle (14, 52, 64, 64).
    pub icon_rect: Rect,
    /// `$BKLABEL` rectangle (84, 53, 280, 64).
    pub background_rect: Rect,
    /// Name label rectangle (88, 58, 276, name height).
    pub name_rect: Rect,
    /// Second-line label rectangle (88, 58 + name height, 276, 24).
    pub second_line_rect: Rect,
    /// Popup size (`360 × 640`, the QuickLoad preview strip).
    pub width: i32,
    pub height: i32,
    /// Dynamic labels from "Equipped in" to the last clipped item-dict row.
    pub labels: Vec<ItemPreviewLabel>,
}

impl QuickPreviewLayout {
    /// Dynamic label texts in order.
    pub fn label_texts(&self) -> Vec<&str> {
        self.labels
            .iter()
            .map(|label| label.text.as_str())
            .collect()
    }

    /// Find a dynamic label by exact text.
    pub fn label(&self, text: &str) -> Option<&ItemPreviewLabel> {
        self.labels.iter().find(|label| label.text == text)
    }
}

fn quick_region(document: &Document, lang: Lang) -> String {
    let raw = first_value(document, "//Values/Building/AssociatedRegions")
        .or_else(|| first_value(document, "//Values/Product/AssociatedRegion"))
        .unwrap_or_default();
    raw.split(';')
        .filter(|part| !part.is_empty())
        .map(|part| translate(lang, part))
        .collect::<Vec<_>>()
        .join(";")
}

/// `QUICKLABEL` (46451–46465): stop when `Y > 590`, clip `H` so `Y + H <= 590`,
/// then append the black label. Returns `false` when the label was dropped
/// (source `Return 1` → caller `ExitLoop`).
#[allow(clippy::too_many_arguments)]
fn push_quick_label(
    labels: &mut Vec<ItemPreviewLabel>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    text: String,
    font_pt: f32,
    weight: u16,
    line: u32,
    header: bool,
    style: i32,
) -> bool {
    if y > QUICK_CLIP_BOTTOM {
        return false;
    }
    let h = if y + h > QUICK_CLIP_BOTTOM {
        QUICK_CLIP_BOTTOM - y
    } else {
        h
    };
    labels.push(ItemPreviewLabel {
        x,
        y,
        w,
        h,
        text,
        font_pt,
        weight,
        face: ARIAL,
        fg: Some(0),
        bg: -3,
        style,
        line,
        spacer: false,
        header,
    });
    true
}

/// Build the `QUICKPREVIEW_INTERNAL` layout from an asset document
/// (46135–46450). Returns `Ok(None)` when the document has no
/// `//Standard/GUID` (legacy silent return, 46162).
pub fn build_quick_preview_layout(
    document: &Document,
    texts: &GameTexts,
    dictionary: &[ItemDictionaryEntry],
    lang: Lang,
) -> Result<Option<QuickPreviewLayout>, String> {
    let Some(guid) = first_value(document, "//Standard/GUID") else {
        return Ok(None);
    };
    if guid.is_empty() {
        return Ok(None);
    }
    let name = texts.text_for_id(&guid);
    let rarity = first_value(document, "//Values/Item/Rarity");
    let template = first_value(document, "//Asset/Template");
    let region = quick_region(document, lang);
    let (rarity_index, rarity_color, shade, second_line) = match &rarity {
        Some(raw) => {
            let index = RARITIES
                .iter()
                .position(|candidate| candidate == raw)
                .unwrap_or(0);
            (index, RARITY_COLORS[index], false, translate(lang, raw))
        }
        None => (
            5,
            COL_SHADE01,
            true,
            format!("{}, {}", template.clone().unwrap_or_default(), region),
        ),
    };
    // Template → default allocation (46173–46194, 46231–46234).
    let mut allocation = match template.as_deref() {
        Some("ItemSpecialAction" | "ShipSpecialist" | "VehicleItem") => "Ship".to_owned(),
        Some("GuildhouseItem") => "Guildhouse".to_owned(),
        Some("HarborOfficeItem") => "HarborOffice".to_owned(),
        Some("TownhallItem") => "Townhall".to_owned(),
        _ => String::new(),
    };
    if let Some(value) = first_value(document, "//Item/Allocation") {
        allocation = value;
    }
    if allocation.is_empty() && template.as_deref() == Some("CultureItem") {
        allocation = "Zoo".to_owned();
    }
    let allocation = (!allocation.is_empty()).then_some(allocation);

    let (_, name_height) = strings_size(&name, 11.0, 800, ARIAL, 284);
    let xoff = QUICK_XOFF;
    let yoff = QUICK_YOFF;
    let mut labels: Vec<ItemPreviewLabel> = Vec::new();
    let mut dy = 80 + 24 + 24 + yoff; // 138 (46230)
    if let Some(allocation) = &allocation {
        let text = format!(
            "{} {}",
            translate(lang, "Equipped in"),
            translate(lang, allocation)
        );
        push_quick_label(
            &mut labels,
            8 + xoff,
            dy,
            290,
            24,
            text,
            11.0,
            800,
            46236,
            false,
            -1,
        );
        dy += 24;
    }
    if let Some(targets) = xml_values(document, "//ItemEffect/EffectTargets/Item/GUID") {
        let mut text = format!("{} ", translate(lang, "Affects"));
        let names: Vec<String> = targets
            .iter()
            .map(|target| texts.text_for_id(target))
            .collect();
        text.push_str(&names.join(", "));
        let (_, box_h) = strings_size(&text, 11.0, 200, ARIAL, 344);
        push_quick_label(
            &mut labels,
            8 + xoff,
            dy,
            344,
            box_h,
            text,
            11.0,
            200,
            46248,
            false,
            -1,
        );
        dy += box_h;
    }

    let mut last_header: Option<usize> = None;
    let mut last_header_pos = dy;
    let mut stop = false;
    let mut index = 0usize;
    while index < dictionary.len() {
        let entry = &dictionary[index];
        let val = xml_values(document, &entry.xpath);
        if val.is_none() && entry.kind != "header" {
            index += 1;
            continue;
        }
        let first = val
            .as_ref()
            .and_then(|values| values.first())
            .cloned()
            .unwrap_or_default();
        match entry.kind.as_str() {
            "simple_list" => {
                let text = val
                    .as_ref()
                    .map(|values| {
                        values
                            .iter()
                            .map(|value| texts.text_for_id(value))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                let (box_w, box_h) = strings_size(&text, 11.0, 200, ARIAL, 344);
                if !push_quick_label(
                    &mut labels,
                    8 + xoff,
                    dy,
                    box_w,
                    box_h,
                    text,
                    11.0,
                    200,
                    46283,
                    false,
                    -1,
                ) {
                    stop = true;
                } else {
                    dy += box_h;
                }
            }
            "text" => {
                // 46287: QUICKPREVIEW skips blank/whitespace text values.
                if !first.trim().is_empty() {
                    let description = translate(lang, &entry.description);
                    if !push_quick_label(
                        &mut labels,
                        8 + xoff,
                        dy,
                        290,
                        18,
                        description,
                        11.0,
                        200,
                        46288,
                        false,
                        -1,
                    ) {
                        stop = true;
                    } else {
                        let value = translate(lang, &first);
                        let (box_w, _) = strings_size(&value, 11.0, 200, ARIAL, 160);
                        if !push_quick_label(
                            &mut labels,
                            360 - box_w - 20 + xoff,
                            dy,
                            box_w,
                            18,
                            value,
                            11.0,
                            200,
                            46291,
                            false,
                            SS_RIGHT,
                        ) {
                            stop = true;
                        } else {
                            dy += 18;
                        }
                    }
                }
            }
            "txt" => {
                let value = texts.text_for_id(&first);
                if value != "0" && !value.is_empty() {
                    let description = translate(lang, &entry.description);
                    if !push_quick_label(
                        &mut labels,
                        8 + xoff,
                        dy,
                        290,
                        18,
                        description,
                        11.0,
                        200,
                        46298,
                        false,
                        -1,
                    ) {
                        stop = true;
                    } else {
                        let (box_w, _) = strings_size(&value, 11.0, 200, ARIAL, 160);
                        if !push_quick_label(
                            &mut labels,
                            360 - box_w - 20 + xoff,
                            dy,
                            box_w,
                            18,
                            value,
                            11.0,
                            200,
                            46301,
                            false,
                            SS_RIGHT,
                        ) {
                            stop = true;
                        } else {
                            dy += 18;
                        }
                    }
                }
            }
            "bool" => {
                if first != "0" && autoit_int(&first) != 0 {
                    let description = translate(lang, &entry.description);
                    if !push_quick_label(
                        &mut labels,
                        8 + xoff,
                        dy,
                        290,
                        18,
                        description,
                        11.0,
                        200,
                        46307,
                        false,
                        -1,
                    ) {
                        stop = true;
                    } else {
                        dy += 18;
                    }
                }
            }
            "percent" => {
                let description = translate(lang, &entry.description);
                if !push_quick_label(
                    &mut labels,
                    8 + xoff,
                    dy,
                    290,
                    18,
                    description,
                    11.0,
                    200,
                    46312,
                    false,
                    -1,
                ) {
                    stop = true;
                } else {
                    let mut value = first.clone();
                    if autoit_int(&value) > 0 {
                        value = format!("+{value}");
                    }
                    value.push('%');
                    let (box_w, _) = strings_size(&value, 11.0, 200, ARIAL, 160);
                    if !push_quick_label(
                        &mut labels,
                        360 - box_w - 20 + xoff,
                        dy,
                        box_w,
                        18,
                        value,
                        11.0,
                        200,
                        46317,
                        false,
                        SS_RIGHT,
                    ) {
                        stop = true;
                    } else {
                        dy += 18;
                    }
                }
            }
            "int" => {
                let description = translate(lang, &entry.description);
                if !push_quick_label(
                    &mut labels,
                    8 + xoff,
                    dy,
                    290,
                    18,
                    description,
                    11.0,
                    200,
                    46321,
                    false,
                    -1,
                ) {
                    stop = true;
                } else {
                    let mut value = first.clone();
                    if autoit_int(&value) > 0 {
                        value = format!("+{value}");
                    }
                    let (box_w, _) = strings_size(&value, 11.0, 200, ARIAL, 160);
                    if !push_quick_label(
                        &mut labels,
                        360 - box_w - 20 + xoff,
                        dy,
                        box_w,
                        18,
                        value,
                        11.0,
                        200,
                        46325,
                        false,
                        SS_RIGHT,
                    ) {
                        stop = true;
                    } else {
                        dy += 18;
                    }
                }
            }
            "header" => {
                if last_header_pos == dy
                    && let Some(header_index) = last_header.take()
                {
                    dy -= 28;
                    if header_index < labels.len() {
                        labels.remove(header_index);
                    }
                }
                dy += 10;
                if dy < 560 {
                    let text = translate(lang, &entry.description);
                    if !push_quick_label(
                        &mut labels,
                        8 + xoff,
                        dy,
                        290,
                        18,
                        text,
                        11.0,
                        800,
                        46337,
                        true,
                        -1,
                    ) {
                        stop = true;
                    } else {
                        last_header = Some(labels.len() - 1);
                        dy += 18;
                        last_header_pos = dy;
                    }
                } else {
                    stop = true;
                }
            }
            "end" => {
                if last_header_pos == dy
                    && let Some(header_index) = last_header.take()
                    && header_index < labels.len()
                {
                    labels.remove(header_index);
                }
            }
            "expedition" => {
                let val2 = dictionary
                    .get(index + 1)
                    .and_then(|next| xml_values(document, &next.xpath));
                let val3 = dictionary
                    .get(index + 2)
                    .and_then(|next| xml_values(document, &next.xpath));
                if let (Some(val), Some(val2), Some(val3)) = (&val, &val2, &val3) {
                    let base = val.first().cloned().unwrap_or_default();
                    if autoit_int(&base) != 0 {
                        let label = translate(lang, "Base Morale");
                        if !push_quick_label(
                            &mut labels,
                            8 + xoff,
                            dy,
                            180,
                            18,
                            label,
                            11.0,
                            200,
                            46370,
                            false,
                            -1,
                        ) {
                            stop = true;
                        } else {
                            let (box_w, _) = strings_size(&base, 11.0, 200, ARIAL, 160);
                            if !push_quick_label(
                                &mut labels,
                                360 - box_w - 20 + xoff,
                                dy,
                                box_w,
                                18,
                                base,
                                11.0,
                                200,
                                46373,
                                false,
                                SS_RIGHT,
                            ) {
                                stop = true;
                            } else {
                                dy += 18;
                            }
                        }
                    }
                    if !stop {
                        let count = val2.len().min(val3.len());
                        for row in 0..count {
                            let display = expedition_display(&val2[row], texts);
                            if !push_quick_label(
                                &mut labels,
                                8 + xoff,
                                dy,
                                290,
                                18,
                                display,
                                11.0,
                                200,
                                46387,
                                false,
                                -1,
                            ) {
                                stop = true;
                                break;
                            }
                            let amount = val3[row].clone();
                            let (box_w, _) = strings_size(&amount, 11.0, 200, ARIAL, 160);
                            if !push_quick_label(
                                &mut labels,
                                360 - box_w - 20 + xoff,
                                dy,
                                box_w,
                                18,
                                amount,
                                11.0,
                                200,
                                46391,
                                false,
                                SS_RIGHT,
                            ) {
                                stop = true;
                                break;
                            }
                            dy += 18;
                        }
                    }
                }
                index += 2;
            }
            "addgoods" => {
                let val2 = dictionary
                    .get(index + 1)
                    .and_then(|next| xml_values(document, &next.xpath));
                let val3 = dictionary
                    .get(index + 2)
                    .and_then(|next| xml_values(document, &next.xpath));
                if let (Some(val), Some(val2), Some(val3)) = (&val, &val2, &val3) {
                    for row in 0..val.len() {
                        if row >= val2.len() || row >= val3.len() {
                            break;
                        }
                        let name = texts.text_for_id(&val[row]);
                        if !push_quick_label(
                            &mut labels,
                            8 + xoff,
                            dy,
                            290,
                            18,
                            name,
                            11.0,
                            200,
                            46414,
                            false,
                            -1,
                        ) {
                            stop = true;
                            break;
                        }
                        let right = format!("({}/{})", val2[row], val3[row]);
                        let (box_w, _) = strings_size(&right, 11.0, 200, ARIAL, 160);
                        if !push_quick_label(
                            &mut labels,
                            360 - box_w - 20 + xoff,
                            dy,
                            box_w,
                            18,
                            right,
                            11.0,
                            200,
                            46418,
                            false,
                            SS_RIGHT,
                        ) {
                            stop = true;
                            break;
                        }
                        dy += 18;
                    }
                }
                index += 2;
            }
            "replace" => {
                if let Some(val) = &val {
                    if let Some(val2) = dictionary
                        .get(index + 1)
                        .and_then(|next| xml_values(document, &next.xpath))
                    {
                        let mut text = String::new();
                        for row in 0..val.len() {
                            let new = val2.get(row).cloned().unwrap_or_default();
                            text.push_str(&format!(
                                "{} => {}\r\n",
                                texts.text_for_id(&val[row]),
                                texts.text_for_id(&new)
                            ));
                        }
                        if text.ends_with("\r\n") {
                            text.truncate(text.len() - 2);
                        }
                        let (box_w, box_h) = strings_size(&text, 11.0, 200, ARIAL, 344);
                        if !push_quick_label(
                            &mut labels,
                            8 + xoff,
                            dy,
                            box_w,
                            box_h,
                            text,
                            11.0,
                            200,
                            46437,
                            false,
                            -1,
                        ) {
                            stop = true;
                        } else {
                            dy += box_h;
                        }
                    }
                    index += 1;
                }
            }
            _ => {}
        }
        if stop {
            break;
        }
        index += 1;
    }

    Ok(Some(QuickPreviewLayout {
        guid,
        name,
        rarity,
        second_line,
        rarity_index,
        rarity_color,
        shade,
        template,
        region,
        allocation,
        icon_rect: Rect::new(2 + xoff, 42 + yoff, 64, 64),
        background_rect: Rect::new(72 + xoff, 43 + yoff, 280, 64),
        name_rect: Rect::new(76 + xoff, 48 + yoff, 276, name_height),
        second_line_rect: Rect::new(76 + xoff, 48 + name_height + yoff, 276, 24),
        width: QUICK_WINDOW_WIDTH,
        height: QUICK_WINDOW_HEIGHT,
        labels,
    }))
}

// ---------------------------------------------------------------------------
// Image helpers
// ---------------------------------------------------------------------------

fn decode_raster(path: &Path) -> Result<RgbaImage, String> {
    let reader = image::ImageReader::open(path)
        .map_err(|error| format!("cannot open {}: {error}", path.display()))?
        .with_guessed_format()
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let decoded = reader
        .decode()
        .map_err(|error| format!("cannot decode {}: {error}", path.display()))?;
    Ok(decoded.to_rgba8())
}

fn resize_rgba(image: &RgbaImage, width: u32, height: u32) -> RgbaImage {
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

fn alpha_blend_over(dst: &mut RgbaImage, src: &RgbaImage) {
    let (width, height) = dst.dimensions();
    for y in 0..height.min(src.height()) {
        for x in 0..width.min(src.width()) {
            let top = src.get_pixel(x, y).0;
            let sa = u32::from(top[3]);
            if sa == 0 {
                continue;
            }
            if sa == 255 {
                dst.put_pixel(x, y, Rgba([top[0], top[1], top[2], 255]));
                continue;
            }
            let bottom = dst.get_pixel(x, y).0;
            let da = u32::from(bottom[3]);
            let out_a = sa + (da * (255 - sa) + 127) / 255;
            let blend = |s: u32, d: u32| -> u8 {
                let value = (s * sa + d * da * (255 - sa) / 255 + out_a / 2) / out_a.max(1);
                value.min(255) as u8
            };
            dst.put_pixel(
                x,
                y,
                Rgba([
                    blend(u32::from(top[0]), u32::from(bottom[0])),
                    blend(u32::from(top[1]), u32::from(bottom[1])),
                    blend(u32::from(top[2]), u32::from(bottom[2])),
                    out_a.min(255) as u8,
                ]),
            );
        }
    }
}

fn create_hbitmap(image: &RgbaImage) -> Option<HBITMAP> {
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return None;
    }
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return None;
        }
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
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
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

/// Compose the `$PREVICON` 64×64 bitmap: `back_<rarity>.bmp` (fallback
/// `back_factory.bmp` / `bt_item_unknown.bmp`) with the icon PNG blended on
/// top (`GUICTRLSETPNG` 45922–45923).
fn compose_preview_icon(
    resources: &Resources,
    rarity: Option<&str>,
    icon_path: Option<&Path>,
) -> Option<RgbaImage> {
    let background = rarity
        .and_then(|rarity| resources.res_file(&format!("back_{rarity}.bmp")))
        .or_else(|| resources.res_file("back_factory.bmp"))
        .or_else(|| resources.res_file("bt_item_unknown.bmp"));
    let mut canvas = background
        .as_deref()
        .and_then(|path| decode_raster(path).ok())
        .map(|image| resize_rgba(&image, 64, 64))
        .unwrap_or_else(|| RgbaImage::from_pixel(64, 64, Rgba([0, 0, 0, 0])));
    let mut drew_icon = false;
    if let Some(path) = icon_path
        && let Ok(icon) = decode_raster(path)
    {
        let icon = resize_rgba(&icon, 64, 64);
        alpha_blend_over(&mut canvas, &icon);
        drew_icon = true;
    }
    if !drew_icon && background.is_none() {
        return None;
    }
    Some(canvas)
}

fn resolve_icon_path_override(
    icon_override: Option<&Path>,
    app_dir: Option<&Path>,
    id: &str,
) -> Option<PathBuf> {
    if let Some(path) = icon_override {
        return Some(path.to_path_buf());
    }
    let app_dir = app_dir?;
    let library = IconLibrary::load_modtool_caches(app_dir, &CompatibilityList::default());
    let resolved = library.icon_for_id(id);
    let path = PathBuf::from(&resolved);
    if path.is_file() {
        return Some(path);
    }
    None
}

fn resolve_icon_path(
    options: &ItemPreviewOptions,
    app_dir: Option<&Path>,
    id: &str,
) -> Option<PathBuf> {
    resolve_icon_path_override(options.icon_path.as_deref(), app_dir, id)
}

// ---------------------------------------------------------------------------
// Options / dialog
// ---------------------------------------------------------------------------

/// Options of one `ITEMPREVIEW_INTERNAL` panel.
#[derive(Debug, Clone, Default)]
pub struct ItemPreviewOptions {
    /// `$ID`: `None`/`"0"` opens `Temp/export/current/assets.xml`; otherwise
    /// the `EditorFiles/_tAll/<ID> *.xml` wrapper is opened.
    pub id: Option<String>,
    /// Explicit asset XML path override (tests/embedders).
    pub document_path: Option<PathBuf>,
    /// Explicit screen position (`$POSX`, `$POSY`); `None` = mouse position.
    pub position: Option<(i32, i32)>,
    /// `$CLOSE` passed to `CREATEWINDOW($GUIW, $GUIH, $CLOSE)` (only changes
    /// the `top_clear.bmp` width, 46123).
    pub close_param: i32,
    /// `$G_ITEM_PREVIEW` (38399 global default 1); `false` = no panel.
    pub enabled: bool,
    /// `@ScriptDir` override (`Temp/export/current/assets.xml`,
    /// `EditorFiles/_tAll`, `Temp/icons.cache`); default
    /// `resources.modtool_dir`.
    pub app_dir: Option<PathBuf>,
    /// `$G_PREFER_MODS` for wrapper lookup.
    pub prefer_mods: bool,
    /// Explicit icon PNG override instead of `IconLibrary` (`$ODICTICONS`).
    pub icon_path: Option<PathBuf>,
}

impl ItemPreviewOptions {
    /// Enabled panel for asset `id`.
    pub fn for_id(id: impl Into<String>) -> Self {
        Self {
            id: Some(id.into()),
            enabled: true,
            ..Self::default()
        }
    }

    /// Enabled panel for an explicit XML file (tests/tools).
    pub fn for_document(path: impl Into<PathBuf>) -> Self {
        Self {
            document_path: Some(path.into()),
            enabled: true,
            ..Self::default()
        }
    }
}

/// Find `EditorFiles/_tAll/<id> *.xml` (`FILENAMEWILD($ID & " *")`,
/// 45877). `$G_PREFER_MODS` selects the `_MOD].xml` wrapper first; otherwise
/// the first non-mod wrapper is preferred.
pub fn find_preview_wrapper(editor_files: &Path, id: &str, prefer_mods: bool) -> Option<PathBuf> {
    let dir = editor_files.join("_tAll");
    let prefix = format!("{id} ");
    let mut candidates: Vec<PathBuf> = fs::read_dir(&dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.file_name().is_some_and(|name| {
                let name = name.to_string_lossy();
                name.starts_with(&prefix) && name.to_ascii_lowercase().ends_with(".xml")
            })
        })
        .collect();
    candidates.sort();
    let is_mod = |path: &Path| {
        path.file_name()
            .is_some_and(|name| name.to_string_lossy().contains("_MOD].xml"))
    };
    if prefer_mods {
        if let Some(path) = candidates.iter().find(|path| is_mod(path)) {
            return Some(path.clone());
        }
    } else if let Some(path) = candidates.iter().find(|path| !is_mod(path)) {
        return Some(path.clone());
    }
    candidates.into_iter().next()
}

fn resolve_source_document(
    id: Option<&str>,
    document_path: Option<&Path>,
    editor_files: Option<&Path>,
    app_dir: Option<&Path>,
    resources: &Resources,
    prefer_mods: bool,
) -> Option<PathBuf> {
    if let Some(path) = document_path {
        return Some(path.to_path_buf());
    }
    let id = id.unwrap_or("0").trim();
    if id.is_empty() || id == "0" {
        return app_dir.map(|dir| dir.join("Temp/export/current/assets.xml"));
    }
    let editor_files = editor_files
        .map(Path::to_path_buf)
        .or_else(|| app_dir.map(|dir| dir.join("EditorFiles")))
        .or_else(|| resources.editor_files.clone())?;
    find_preview_wrapper(&editor_files, id, prefer_mods)
}

fn resolve_document_path(
    options: &ItemPreviewOptions,
    resources: &Resources,
    app_dir: Option<&Path>,
) -> Option<PathBuf> {
    resolve_source_document(
        options.id.as_deref(),
        options.document_path.as_deref(),
        None,
        app_dir,
        resources,
        options.prefer_mods,
    )
}

fn build_preview_specs(
    layout: &ItemPreviewLayout,
    close_param: i32,
    tooltip: &str,
) -> Vec<ControlSpec> {
    let height = layout.height;
    let width = layout.width;
    let mut specs: Vec<ControlSpec> = Vec::new();
    // CREATEWINDOW($GUIW, $GUIH, $CLOSE) 67710–67720 (F10-I0026..I0033).
    let top_width = (width - 50 * close_param).max(0);
    let frames = [
        ("F10-I0026", "top_clear.bmp", Rect::new(0, 0, top_width, 40)),
        ("F10-I0027", "back_w.bmp", Rect::new(0, 40, 4, height - 40)),
        (
            "F10-I0028",
            "back_e.bmp",
            Rect::new(width - 4, 40, 4, height - 40),
        ),
        (
            "F10-I0029",
            "back_s.bmp",
            Rect::new(0, height - 4, width, 4),
        ),
        (
            "F10-I0030",
            "back_sw.bmp",
            Rect::new(0, height - 16, 16, 16),
        ),
        (
            "F10-I0031",
            "back_se.bmp",
            Rect::new(width - 16, height - 16, 16, 16),
        ),
        ("F10-I0032", "back_nw.bmp", Rect::new(0, 0, 16, 16)),
        ("F10-I0033", "back_ne.bmp", Rect::new(width - 16, 0, 16, 16)),
    ];
    for (instance, image, rect) in frames {
        let mut spec = spec_by_instance(instance);
        spec.rect = rect;
        spec.image = image;
        specs.push(spec);
    }
    // $PREVICON (45920) + $BKLABEL (45921).
    let mut icon = spec_by_instance("F10-I0001");
    icon.rect = layout.icon_rect;
    let tip = leak(tooltip.to_owned());
    icon.tooltip_en = tip;
    icon.tooltip_de = tip;
    specs.push(icon);
    let mut background = spec_by_instance("F10-I0002");
    background.rect = layout.background_rect;
    background.bg = layout.rarity_color as i32;
    specs.push(background);
    // Name label (45927, 11 pt weight 800, white on rarity colour).
    let mut name = spec_by_instance("F10-I0003");
    name.rect = layout.name_rect;
    let name_text = leak(layout.name.clone());
    name.text_en = name_text;
    name.text_de = name_text;
    name.font = FontSpec::new(11.0, 800, ARIAL);
    name.fg = 16_777_215;
    name.bg = layout.rarity_color as i32;
    specs.push(name);
    // Rarity label (45930, 11 pt regular, white on rarity colour).
    let mut rarity = spec_by_instance("F10-I0004");
    rarity.rect = layout.rarity_rect;
    let rarity_text = leak(layout.rarity_label.clone());
    rarity.text_en = rarity_text;
    rarity.text_de = rarity_text;
    rarity.font = FontSpec::new(11.0, 200, ARIAL);
    rarity.fg = 16_777_215;
    rarity.bg = layout.rarity_color as i32;
    specs.push(rarity);
    // Dynamic labels (Equipped/Affects/item-dict rows/spacer).
    for (index, label) in layout.labels.iter().enumerate() {
        let instance = leak(format!("P{:04}", index + 1));
        let text = leak(label.text.clone());
        specs.push(ControlSpec {
            instance,
            line: label.line,
            function: FORM_FUNCTION,
            kind: Kind::Label,
            var: "",
            text_key: "",
            text_en: text,
            text_de: text,
            rect: Rect::new(label.x, label.y, label.w, label.h),
            style_value: label.style,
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
            font: FontSpec::new(label.font_pt, label.weight, label.face),
            fg: label.fg.map(|value| value as i32).unwrap_or(0),
            bg: label.bg,
            visible: true,
            enabled: true,
            checked: false,
            condition: Condition::None,
            init_kinds: &[],
            init_lines: &[],
        });
    }
    // Title label created last (46126–46129; F10-I0034); keeps the generated
    // EN/DE text ("Item Preview" / "Item-Vorschau").
    let mut title = spec_by_instance("F10-I0034");
    title.rect = layout.title_rect;
    specs.push(title);
    specs
}

/// Live native `ITEMPREVIEW_INTERNAL` panel.
pub struct ItemPreview {
    /// The native layered window.
    pub form: NativeForm,
    /// UI language used for the labels.
    pub lang: Lang,
    /// Computed layout/text model.
    pub layout: ItemPreviewLayout,
    /// Resolved preview icon path (`IconLibrary`/`icon_path`), when any.
    pub icon_path: Option<PathBuf>,
    /// A preview bitmap was uploaded to `$PREVICON` (icon or fallback).
    pub icon_loaded: bool,
    /// Esc/Close closed the panel.
    pub closed: bool,
}

impl ItemPreview {
    /// Open the item preview panel.
    ///
    /// Returns `Ok(None)` when `enabled` is false (`$G_ITEM_PREVIEW = 0`),
    /// when the source document/wrapper is missing or when it has no
    /// `//Standard/GUID` (legacy silent returns). `Err` describes malformed
    /// input (XML parse error, failed window creation).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        options: &ItemPreviewOptions,
    ) -> Result<Option<Self>, String> {
        if !options.enabled {
            return Ok(None);
        }
        let app_dir = options
            .app_dir
            .clone()
            .or_else(|| resources.modtool_dir.clone());
        let Some(document_path) = resolve_document_path(options, resources, app_dir.as_deref())
        else {
            return Ok(None);
        };
        if !document_path.is_file() {
            return Ok(None);
        }
        let bytes = fs::read(&document_path)
            .map_err(|error| format!("cannot read {}: {error}", document_path.display()))?;
        let document = Document::parse_bytes(&bytes)
            .map_err(|error| format!("cannot parse {}: {error}", document_path.display()))?;
        let texts = resources.load_texts(lang).unwrap_or_default();
        let dictionary = load_item_dictionary(resources);
        let Some(layout) = build_item_preview_layout(&document, &texts, &dictionary, lang)? else {
            return Ok(None);
        };
        let icon_path = resolve_icon_path(options, app_dir.as_deref(), &layout.guid);
        let icon_image =
            compose_preview_icon(resources, layout.rarity.as_deref(), icon_path.as_deref());
        let mut tooltip = layout.name.clone();
        if let Some(rarity) = &layout.rarity {
            tooltip.push_str("\r\n");
            tooltip.push_str(&translate(lang, rarity));
        }
        tooltip.push_str(&format!("\r\nGUID: {}", layout.guid));
        let specs: &'static [ControlSpec] = Box::leak(
            build_preview_specs(&layout, options.close_param, &tooltip).into_boxed_slice(),
        );
        let window = WindowSpec {
            title: "",
            width: layout.width,
            height: layout.height,
            style: 0x8000_0000,   // $WS_POPUP
            exstyle: 0x0008_0000, // $WS_EX_LAYERED
            color_key: COLOR_KEY,
            background: DIALOG_BG,
            function: FORM_FUNCTION,
            source_line: 45918,
        };
        let position = match options.position {
            Some(position) => position,
            None => {
                let mut point = POINT { x: 0, y: 0 };
                unsafe {
                    GetCursorPos(&mut point);
                }
                (point.x, point.y)
            }
        };
        let live = (!parent.is_null() && unsafe { IsWindow(parent) } != 0).then_some(parent);
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            CreateOptions {
                position: Some(position),
                owner: live,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        let mut icon_loaded = false;
        if let Some(image) = icon_image
            && let Some(hbmp) = create_hbitmap(&image)
            && let Some(hwnd) = form.hwnd_by_var("$PREVICON")
        {
            unsafe {
                SendMessageW(hwnd, BM_SETIMAGE, 0, hbmp as isize);
            }
            icon_loaded = true;
        }
        form.show();
        if let Some(parent) = live {
            // `WinActivate($PARENT)` (46132).
            unsafe {
                SetForegroundWindow(parent);
            }
        }
        Ok(Some(Self {
            form,
            lang,
            layout,
            icon_path,
            icon_loaded,
            closed: false,
        }))
    }

    /// Window handle.
    pub fn hwnd(&self) -> HWND {
        self.form.hwnd
    }

    /// Whether the panel is visible.
    pub fn is_visible(&self) -> bool {
        !self.closed && self.form.is_visible()
    }

    /// Whether the panel was closed with Esc/Close/[`Self::close`].
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// Hide the panel (the caller replaces/drops it on the next selection).
    pub fn close(&mut self) {
        if self.closed {
            return;
        }
        self.form.hide();
        self.closed = true;
    }

    /// Process a UI event; Esc and window close/WM_CLOSE close the panel.
    /// Returns `true` when closed.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.closed {
            return true;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } | UiEvent::Destroyed { window } if window == hwnd => {
                self.close();
                true
            }
            UiEvent::Key { vk, .. } if vk == VK_ESCAPE => {
                self.close();
                true
            }
            _ => false,
        }
    }
}

// ---------------------------------------------------------------------------
// Quick preview popup (`QUICKPREVIEW_INTERNAL`, 46135–46450)
// ---------------------------------------------------------------------------

/// Options of one [`QuickPreview`] strip.
#[derive(Debug, Clone, Default)]
pub struct QuickPreviewOptions {
    /// `$ID`: `None`/`"0"` opens `Temp/export/current/assets.xml`; otherwise
    /// the `EditorFiles/_tAll/<ID> *.xml` wrapper is opened.
    pub id: Option<String>,
    /// Explicit asset XML path override (tests/embedders).
    pub document_path: Option<PathBuf>,
    /// Explicit screen position (`$POSX`, `$POSY`); `None` = mouse position.
    pub position: Option<(i32, i32)>,
    /// `$G_ITEM_PREVIEW` / preview mode; `false` = no strip.
    pub enabled: bool,
    /// `@ScriptDir` override (`Temp/export/current/assets.xml`,
    /// `EditorFiles/_tAll`, `Temp/icons.cache`); default
    /// `resources.modtool_dir`.
    pub app_dir: Option<PathBuf>,
    /// Explicit `EditorFiles` root for `_tAll/<ID> *.xml` wrappers (QuickLoad
    /// passes its own `editor_files`); falls back to `<app-dir>/EditorFiles`
    /// and then `resources.editor_files`.
    pub editor_files: Option<PathBuf>,
    /// `$G_PREFER_MODS` for wrapper lookup.
    pub prefer_mods: bool,
    /// Explicit icon PNG override instead of `IconLibrary` (`$ODICTICONS`).
    pub icon_path: Option<PathBuf>,
}

impl QuickPreviewOptions {
    /// Enabled strip for asset `id`.
    pub fn for_id(id: impl Into<String>) -> Self {
        Self {
            id: Some(id.into()),
            enabled: true,
            ..Self::default()
        }
    }

    /// Enabled strip for an explicit XML file (tests/tools).
    pub fn for_document(path: impl Into<PathBuf>) -> Self {
        Self {
            document_path: Some(path.into()),
            enabled: true,
            ..Self::default()
        }
    }
}

fn quick_border_spec(instance: &'static str, rect: Rect) -> ControlSpec {
    ControlSpec {
        instance,
        line: 46203,
        function: QUICKPREVIEW_FUNCTION,
        kind: Kind::Label,
        var: "",
        text_key: "",
        text_en: "",
        text_de: "",
        rect,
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
        font: FontSpec::new(11.0, 200, ARIAL),
        fg: 0,
        bg: 0,
        visible: true,
        enabled: true,
        checked: false,
        condition: Condition::None,
        init_kinds: &[],
        init_lines: &[],
    }
}

fn build_quick_preview_specs(layout: &QuickPreviewLayout, tooltip: &str) -> Vec<ControlSpec> {
    let mut specs: Vec<ControlSpec> = Vec::new();
    // `_GDIPLUS_GRAPHICSDRAWRECT($HGRAPHIC, 13, 51, 356, 544)` (46203): a 1 px
    // black border, represented by four static styles clamped to the 360 px
    // popup (`x <= 359`).
    specs.push(quick_border_spec("QP-BORDER-T", Rect::new(13, 51, 347, 1)));
    specs.push(quick_border_spec("QP-BORDER-B", Rect::new(13, 595, 347, 1)));
    specs.push(quick_border_spec("QP-BORDER-L", Rect::new(13, 51, 1, 545)));
    specs.push(quick_border_spec("QP-BORDER-R", Rect::new(359, 51, 1, 545)));
    // `$PREVICON` (46199): 64×64 BS_BITMAP button, tooltip from
    // `GUICTRLPUREPNG` (49265–49266: Name/GUID).
    let mut icon = spec_by_instance("F10-I0001");
    icon.instance = "QP-ICON";
    icon.line = 46199;
    icon.function = QUICKPREVIEW_FUNCTION;
    icon.rect = layout.icon_rect;
    let tip = leak(tooltip.to_owned());
    icon.tooltip_en = tip;
    icon.tooltip_de = tip;
    specs.push(icon);
    // `$BKLABEL` (46205/46217).
    let mut background = spec_by_instance("F10-I0002");
    background.instance = "QP-BK";
    background.line = if layout.shade { 46205 } else { 46217 };
    background.function = QUICKPREVIEW_FUNCTION;
    background.rect = layout.background_rect;
    background.bg = layout.rarity_color as i32;
    specs.push(background);
    // Name label (46209/46221): white on rarity colour, black on shade.
    let fg = if layout.shade { 0 } else { 16_777_215 };
    let mut name = spec_by_instance("F10-I0003");
    name.instance = "QP-NAME";
    name.line = if layout.shade { 46209 } else { 46221 };
    name.function = QUICKPREVIEW_FUNCTION;
    name.rect = layout.name_rect;
    let name_text = leak(layout.name.clone());
    name.text_en = name_text;
    name.text_de = name_text;
    name.font = FontSpec::new(11.0, 800, ARIAL);
    name.fg = fg;
    name.bg = layout.rarity_color as i32;
    specs.push(name);
    // Second line (46213/46225): template+region on shade, rarity otherwise.
    let mut second = spec_by_instance("F10-I0004");
    second.instance = "QP-LINE";
    second.line = if layout.shade { 46213 } else { 46225 };
    second.function = QUICKPREVIEW_FUNCTION;
    second.rect = layout.second_line_rect;
    let second_text = leak(layout.second_line.clone());
    second.text_en = second_text;
    second.text_de = second_text;
    second.font = FontSpec::new(11.0, 200, ARIAL);
    second.fg = fg;
    second.bg = layout.rarity_color as i32;
    specs.push(second);
    // Dynamic labels (Equipped/Affects/item-dict rows).
    for (index, label) in layout.labels.iter().enumerate() {
        let instance = leak(format!("QP-L{:03}", index + 1));
        let text = leak(label.text.clone());
        specs.push(ControlSpec {
            instance,
            line: label.line,
            function: QUICKPREVIEW_FUNCTION,
            kind: Kind::Label,
            var: "",
            text_key: "",
            text_en: text,
            text_de: text,
            rect: Rect::new(label.x, label.y, label.w, label.h),
            style_value: label.style,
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
            font: FontSpec::new(label.font_pt, label.weight, label.face),
            fg: label.fg.map(|value| value as i32).unwrap_or(0),
            bg: label.bg,
            visible: true,
            enabled: true,
            checked: false,
            condition: Condition::None,
            init_kinds: &[],
            init_lines: &[],
        });
    }
    specs
}

/// Built quick preview: native popup, layout, resolved icon path and whether
/// an icon/background bitmap was uploaded.
type QuickPreviewBuild = (NativeForm, QuickPreviewLayout, Option<PathBuf>, bool);

fn open_quick_preview_form(
    parent: Option<HWND>,
    lang: Lang,
    resources: &Resources,
    options: &QuickPreviewOptions,
    position: (i32, i32),
) -> Result<Option<QuickPreviewBuild>, String> {
    if !options.enabled {
        return Ok(None);
    }
    let app_dir = options
        .app_dir
        .clone()
        .or_else(|| resources.modtool_dir.clone());
    let Some(document_path) = resolve_source_document(
        options.id.as_deref(),
        options.document_path.as_deref(),
        options.editor_files.as_deref(),
        app_dir.as_deref(),
        resources,
        options.prefer_mods,
    ) else {
        return Ok(None);
    };
    if !document_path.is_file() {
        return Ok(None);
    }
    let bytes = fs::read(&document_path)
        .map_err(|error| format!("cannot read {}: {error}", document_path.display()))?;
    let document = Document::parse_bytes(&bytes)
        .map_err(|error| format!("cannot parse {}: {error}", document_path.display()))?;
    let texts = resources.load_texts(lang).unwrap_or_default();
    let dictionary = load_item_dictionary(resources);
    let Some(layout) = build_quick_preview_layout(&document, &texts, &dictionary, lang)? else {
        return Ok(None);
    };
    let icon_path = resolve_icon_path_override(
        options.icon_path.as_deref(),
        app_dir.as_deref(),
        &layout.guid,
    );
    // `GUICTRLPUREPNG` (49256–49285): icon over `back_factory.bmp` (no rarity
    // background).
    let icon_image = compose_preview_icon(resources, None, icon_path.as_deref());
    let tooltip = format!("Name: {}\r\nGUID: {}", layout.name, layout.guid);
    let specs: &'static [ControlSpec] =
        Box::leak(build_quick_preview_specs(&layout, &tooltip).into_boxed_slice());
    let window = WindowSpec {
        title: "",
        width: layout.width,
        height: layout.height,
        style: 0x8000_0000,   // $WS_POPUP
        exstyle: 0x0008_0000, // $WS_EX_LAYERED
        color_key: COLOR_KEY,
        background: DIALOG_BG,
        function: QUICKPREVIEW_FUNCTION,
        source_line: 46135,
    };
    let live = parent.filter(|hwnd| !hwnd.is_null() && unsafe { IsWindow(*hwnd) } != 0);
    let form = NativeForm::create(
        &window,
        specs,
        &[],
        resources,
        lang,
        CreateOptions {
            position: Some(position),
            owner: live,
            manual_guid: false,
            hidden: true,
            initial_text: &[],
            owner_offset: None,
        },
    )?;
    let mut icon_loaded = false;
    if let Some(image) = icon_image
        && let Some(hbmp) = create_hbitmap(&image)
        && let Some(hwnd) = form.hwnd_by_var("$PREVICON")
    {
        unsafe {
            SendMessageW(hwnd, BM_SETIMAGE, 0, hbmp as isize);
        }
        icon_loaded = true;
    }
    Ok(Some((form, layout, icon_path, icon_loaded)))
}

/// Native non-blocking QuickLoad preview strip (`QUICKPREVIEW_INTERNAL`,
/// 46135–46450). See the module header for geometry, control and deviation
/// details.
pub struct QuickPreview {
    /// Live native layered popup.
    pub form: NativeForm,
    /// UI language used for the labels.
    pub lang: Lang,
    /// Computed layout/text model of the current asset.
    pub layout: QuickPreviewLayout,
    /// Resolved preview icon path (`IconLibrary`/`icon_path`), when any.
    pub icon_path: Option<PathBuf>,
    /// A preview bitmap was uploaded to `$PREVICON` (icon/background fallback).
    pub icon_loaded: bool,
    /// Esc/Close/[`Self::close`] closed the strip.
    pub closed: bool,
    /// Requested outer screen position (kept across [`Self::set_item`]).
    pub position: (i32, i32),
    visible: bool,
    parent: Option<HWND>,
    app_dir: Option<PathBuf>,
    editor_files: Option<PathBuf>,
    prefer_mods: bool,
    icon_override: Option<PathBuf>,
}

impl QuickPreview {
    /// Open the quick preview strip.
    ///
    /// Returns `Ok(None)` when `enabled` is false, the source
    /// document/wrapper is missing, or it has no `//Standard/GUID` (legacy
    /// silent returns 46136/46156/46162). `Err` describes malformed input
    /// (XML parse error, failed window creation).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        options: &QuickPreviewOptions,
    ) -> Result<Option<Self>, String> {
        let position = match options.position {
            Some(position) => position,
            None => {
                let mut point = POINT { x: 0, y: 0 };
                unsafe {
                    GetCursorPos(&mut point);
                }
                (point.x, point.y)
            }
        };
        let parent = (!parent.is_null()).then_some(parent);
        let Some((form, layout, icon_path, icon_loaded)) =
            open_quick_preview_form(parent, lang, resources, options, position)?
        else {
            return Ok(None);
        };
        let mut preview = Self {
            form,
            lang,
            layout,
            icon_path,
            icon_loaded,
            closed: false,
            position,
            visible: false,
            parent,
            app_dir: options.app_dir.clone(),
            editor_files: options.editor_files.clone(),
            prefer_mods: options.prefer_mods,
            icon_override: options.icon_path.clone(),
        };
        preview.form.show();
        preview.visible = true;
        Ok(Some(preview))
    }

    /// Rebuild the strip for another asset (`QUICKPREVIEW_INTERNAL` deletes
    /// and recreates the `$CTARR_PREVIEW` controls; the port replaces its
    /// popup form at the same position/owner). Returns `Ok(false)` when the
    /// asset has no wrapper/`Standard/GUID` (the strip is hidden); `Err` on
    /// malformed XML or creation failure.
    pub fn set_item(&mut self, resources: &Resources, id: &str) -> Result<bool, String> {
        let options = QuickPreviewOptions {
            id: Some(id.to_owned()),
            document_path: None,
            position: Some(self.position),
            enabled: true,
            app_dir: self.app_dir.clone(),
            editor_files: self.editor_files.clone(),
            prefer_mods: self.prefer_mods,
            icon_path: self.icon_override.clone(),
        };
        let Some((form, layout, icon_path, icon_loaded)) =
            open_quick_preview_form(self.parent, self.lang, resources, &options, self.position)?
        else {
            self.form.hide();
            self.visible = false;
            self.closed = false;
            return Ok(false);
        };
        let old = std::mem::replace(&mut self.form, form);
        drop(old);
        self.layout = layout;
        self.icon_path = icon_path;
        self.icon_loaded = icon_loaded;
        self.closed = false;
        self.form.show();
        self.visible = true;
        Ok(true)
    }

    /// Alias of [`Self::set_item`].
    pub fn show_for(&mut self, resources: &Resources, id: &str) -> Result<bool, String> {
        self.set_item(resources, id)
    }

    /// Window handle.
    pub fn hwnd(&self) -> HWND {
        self.form.hwnd
    }

    /// Whether the strip is currently visible.
    pub fn is_visible(&self) -> bool {
        !self.closed && self.visible && self.form.is_visible()
    }

    /// Whether the strip was closed with Esc/Close/[`Self::close`].
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// Show the strip again (no-op once closed).
    pub fn show(&mut self) {
        if self.closed {
            return;
        }
        self.form.show();
        self.visible = true;
    }

    /// Hide the strip without closing it.
    pub fn hide(&mut self) {
        self.form.hide();
        self.visible = false;
    }

    /// Hide and mark the strip closed.
    pub fn close(&mut self) {
        if self.closed {
            return;
        }
        self.hide();
        self.closed = true;
    }

    /// Process a UI event; Esc and window close/WM_CLOSE close the strip.
    /// Returns `true` when closed.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.closed {
            return true;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } | UiEvent::Destroyed { window } if window == hwnd => {
                self.close();
                true
            }
            UiEvent::Key { vk, .. } if vk == VK_ESCAPE => {
                self.close();
                true
            }
            _ => false,
        }
    }
}
