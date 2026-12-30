//! Native Win32 port of the ModTool HTML help panel (`INITHTML`, F49) and its
//! navigation helper (`SHOWHTML`, `HIDEHTML`, `CHECKHTML`, `INFOBOX`,
//! `SHOWVIDEO`).
//!
//! Source of truth: `_research/autoit/AssetEditor.decoded.au3` (ModTool 5.5,
//! SHA-256 `0D2723C6…EF22F716`). Every visible element is a real Win32 control
//! created through [`crate::native::NativeForm`]; pure Rust, no AutoIt/.NET/
//! ActiveX/Internet Explorer/WebView.
//!
//! | AutoIt function | Lines | Rust entry points |
//! |---|---|---|
//! | `INITHTML($XPOS, $YPOS, $W, $H, $EXCLUSIVE)` | 68345–68422 | [`HtmlPanel::open`] / [`html_panel_controls`] |
//! | `SHOWHTML($ADDRESS, $TAG, $EXCLUSIVE, $_X, $_Y)` | 68423–68441 | [`HtmlPanel::show_html`] |
//! | `HIDEHTML()` | 68275–68278 | [`HtmlPanel::hide_html`] |
//! | `CHECKHTML($NMSG)` | 68279–68340 | [`HtmlPanel::check_html`] / [`HtmlPanel::handle_event`] |
//! | `INFOBOX($TAG, $_X, $_Y)` | 68268–68274 | [`HtmlPanel::open_info_box`] / [`open_info_box`] / [`show_info_box`] / [`dispatch_info_box`] / [`help_file_path`] |
//! | `SHOWVIDEO($S_URL)` | 68341–68344 | [`show_video`] / [`HtmlPanel::open_website`] |
//! | `CHECKERROR` (empty stub) | 68442–68443 | not ported (no-op in source) |
//!
//! Shared helpers from the same source: `CREATEWINDOW($GUIW, $GUIH)` mode 0
//! (67711–67720), `_GUICTRLCREATEBUTTONTIP` 65910–65916,
//! `_GUICTRLCREATELABELTIP` 65917–65922, `_WINAPI_SETLAYEREDWINDOWATTRIBUTES`
//! (16711935 = magenta colour key), globals `$COL_BACKCOLOR` (38611),
//! `$COL_YELLOW` (38609), `$COL_DBLUE` (38608), `$G_LVFONT` (38671),
//! `$G_LANG_SUFFIX` (38953), `$HTML_HOME` (38591/44225/52969), `$G_HELP_ON`
//! (38494), `$WEBURL` (38450).
//!
//! # Native replacement of the ActiveX/IE object (styled HTML viewer)
//!
//! The source creates the panel with `GUICtrlCreateObj($OIE, 4, 64, $GUIW-8,
//! $GUIH-112)` (68363) where `$OIE = _IECreateEmbedded()` (38500) is an
//! embedded Internet Explorer ActiveX control, and navigates it with
//! `_IENavigate`/`_IEAction` (`back`, `forward`, `stop`, `refresh`). The native
//! GUI has no ActiveX/IE embedding (`Kind::Obj` is unsupported), so the
//! skipped inventory row `F49-I0010` (`Obj`) is replaced 1:1 at the same
//! rectangle and creation position by the read-only multiline `EDIT`
//! `$HTMLCONTENT`, **subclassed into a pure Rust + GDI styled HTML document
//! view**:
//!
//! * [`parse_html`] builds a lightweight DOM ([`HtmlDocument`], [`HtmlElement`],
//!   [`HtmlNode`], [`HtmlStyle`]) for the subset used by the shipped Word HTML
//!   help page and ordinary hand-written help pages: `html`/`head`/`title`/
//!   `body`, `div`/`span`/`p`/`br`/`hr`, `h1`–`h6`, `b`/`strong`/`i`/`em`/
//!   `u`/`ins`/`s`/`strike`/`del`/`sub`/`sup`/`small`/`big`/`code`/`font`/
//!   `center`/`blockquote`, `ul`/`ol`/`li`, `table`/`tr`/`td`/`th`, `a`
//!   `href`/`name`/`id`, `img` `src`/`width`/`height`/`align`/`hspace`/
//!   `vspace`/`alt`, inline `style` declarations, the CSS `font`/`margin`/
//!   `padding`/`border`/`background` shorthands, legacy `color`/`face`/
//!   `size`/`align`/`bgcolor`/`link`/`text` attributes, HTML comments,
//!   Word `o:p` / `<![if …]>` markers, and named/numeric entities
//!   ([`decode_entities`]). Scripts, VML and ActiveX are not interpreted.
//! * **in-document `<style>` blocks** are parsed by [`parse_css`] into
//!   [`HtmlCssRule`]s and cascaded per element ([`resolve_element_style`]):
//!   compound selectors with tag, `.class`, `#id`, combined `tag.class.class#id`
//!   and `a:link`, comma lists, specificity `id × 100 + class/pseudo × 10 + tag`
//!   with source-order tie-breaks, overridden by inline `style`. Supported
//!   declarations: font family/size/weight/style/`font` shorthand, colour,
//!   background(-color), `text-align`, `text-decoration`, margins, paddings,
//!   `border`/`border-width`/`border-color`/`border-style`, `width`/`height`
//!   (`px`/`pt`/`%`), `line-height`, `text-indent`, `vertical-align`,
//!   `border-collapse`, `display:none`. This applies the shipped Word CSS
//!   (`p.MsoNormal`, `p.MsoListParagraphCxSpFirst/Middle/Last`, `a:link`,
//!   `span.MsoHyperlink`, …) — Word-only conditional-comment blocks
//!   (`<!--[if !mso]>` VML behavior, `<!--[if gte mso 10]>` table style) and
//!   `@font-face`/`@page` at-rules stay hidden like in IE.
//! * the layout engine (pure Rust text measuring through GDI
//!   `GetTextExtentPoint32W`, see [`HtmlPanel`] evidence helpers) wraps text in
//!   the content viewport, resolves font sizes/families/weights/italics/
//!   underlines/strikethrough/colours/backgrounds, per-run `line-height`,
//!   paragraph margins/paddings/backgrounds/borders, hanging indents, list
//!   bullets/numbers, horizontal rules (`width`/`align`/`size`/CSS colour),
//!   CSS table borders/backgrounds/padding/widths, **`colspan`/`rowspan`
//!   grids** and word-wrapped cells. The body `bgcolor`/`text`/`link` colours
//!   are honoured (`#D8CDA4` beige page, `#0563C1` underlined links in the
//!   shipped page).
//! * **font families follow IE's resolution**: a named family is used only if
//!   installed as a system font (`EnumFontFamiliesExW`; the bundled
//!   `BOOKOS.TTF` loaded `FR_PRIVATE|FR_NOT_ENUM` for the GUI controls is
//!   invisible to IE), then generic families (`serif` → Times New Roman,
//!   `sans-serif` → Arial, `monospace` → Courier New), else Times New Roman.
//!   On the reference machine the shipped `"Bookman Old Style",serif` page
//!   therefore renders in Times New Roman exactly like the live IE screenshots
//!   (same heading widths, line breaks and page height).
//! * **images** (`<img src>` resolved relative to the help file's directory,
//!   `html/`, `res/` and the ModTool directory; BMP/PNG/JPEG decoded with the
//!   `image` crate already in the workspace) are drawn inline or floated left
//!   (`align=left hspace=…`), scaled to fit the content width when wider;
//!   missing/undecodable images become an honest placeholder box with the alt
//!   text or source path ([`HtmlImageStatus`], [`HtmlPanel::images`]).
//! * **anchors** (`<a name="…">`, `id="…"`) scroll the view to the anchor;
//!   an unknown anchor scrolls to the top like IE (and is recorded as
//!   `anchor_found = false`). [`HtmlPanel::active_anchor`] reports the anchor
//!   at the top of the viewport, and [`HtmlPanel::info_box`] /
//!   [`HtmlPanel::show_html`] scroll to `#tag`.
//! * **links**: `#anchor` links navigate the same page to the anchor (pushing
//!   the previous location onto the Back stack like IE); `http(s)`/`mailto`
//!   links become [`HtmlCommand::Website`] and [`HtmlPanel::open_website`]
//!   opens the clicked URL (or `$WEBURL` for the Website button) in the
//!   default browser; relative file links are shown underlined but inert.
//!   Mouse clicks are routed asynchronously through `WM_COMMAND` (custom
//!   notification code) so dialogs handle them through `CHECKHTML` /
//!   `dispatch_info_box` exactly like toolbar clicks.
//! * scrolling: always-visible vertical/horizontal scrollbars
//!   (`SIF_DISABLENOSCROLL`, like the IE frame), mouse wheel, keyboard
//!   PgUp/PgDn/Up/Down/Home/End/Left/Right/Space.
//! * the toolbar buttons `Products … Research`, `Home` and `Content` navigate
//!   the native content area to the same anchors (`#producteditor` …
//!   `#research`, `#title`, `#content`); `<<`/`>>` navigate a native
//!   back/forward history stack. The whole document is rendered and scrolled
//!   to the anchor (like IE), not just an extracted section.
//! * the shipped distribution only ships German help (`html/Ger/modtool.htm`,
//!   Windows-1252), which is also the source's fallback for every other
//!   language (68269–68272); an `html/<lang>/modtool.htm` file is used when
//!   present.
//! * missing/unreadable help files show an honest fallback text in the content
//!   area (recorded in [`HtmlContentSource::Fallback`]) instead of a blank IE
//!   frame; an HTML file that parses to nothing renderable falls back to
//!   plain text ([`html_to_plain_text`], [`HtmlContentKind::PlainText`]) or to
//!   the honest fallback when there is no text either.
//! * `Website` (`$IDBUTTON_VIDEOS`) returns [`HtmlCommand::Website`]; the
//!   caller may call [`HtmlPanel::open_website`] / [`show_video`] which open
//!   the original URL in the default browser via `ShellExecuteW` (the source
//!   used `ObjCreate("Shell.Application").Open`, 68342–68343) — the event
//!   handler itself never launches a browser;
//! * `_IEERRORHANDLERREGISTER("CheckError")` / `CHECKERROR` (68417–68420,
//!   68442–68443) is an empty IE stub and is not ported.
//!
//! # HTML subset / rendering deviations from IE
//!
//! * No JavaScript, external stylesheets (`<link rel=stylesheet>`), CSS
//!   layout/positioning, ActiveX or VML: Word's VML `<v:shape>` blocks live
//!   inside HTML comments and are skipped, the downlevel-revealed
//!   `<![if !vml]>` fallback `<img>` elements are rendered.
//! * Stylesheet selectors support compound tag/`.class`/`#id`/`:link`
//!   selectors, comma lists and specificity; descendant/child/sibling
//!   combinators, attribute selectors and dynamic/structural pseudo-classes
//!   (`:visited`, `:hover`, `:active`, `:first-child`, …) are parsed as inert
//!   rules. There is no visited-link tracking (all links use the `:link` /
//!   body `link` colour). `@font-face`, `@page`, `@media` and other at-rules
//!   are skipped. CSS borders are uniform (`border`/`border-width` shorthand);
//!   per-side `border-top/right/bottom/left` variants are ignored. CSS-height
//!   on blocks is not enforced (table cells honour `height`).
//! * Text is always wrapped to the viewport; the reference screenshots'
//!   layout is reproduced down to line breaks (IE's Times New Roman fallback,
//!   24 pt bold headings, 18 pt red notice, 12 pt body, 19 px line boxes,
//!   beige page, blue underlined links, Word list indents and 7 pt bullet
//!   spacers).
//! * Images are scaled to fit the content width (IE would show a horizontal
//!   scrollbar for the 849 px screenshots); GIF is not enabled in the
//!   `image` crate feature set (PNG/JPEG/BMP/DDS via `image` are decoded),
//!   SVG and other formats show the placeholder box.
//! * Left-floated (`align=left`) images reserve horizontal space for the
//!   following lines/paragraphs; complex CSS floats (`float:`/`position:`) and
//!   `vspace`/`hspace` nuances are approximated.
//! * Tables: `colspan`/`rowspan` are laid out on the cell grid (rowspan
//!   heights are enforced against the spanned rows), `border`/`cellpadding`/
//!   `cellspacing`/`width`/`height`/`bgcolor` attributes and CSS width,
//!   padding, background, border and `border-collapse` are honoured; table
//!   row/col `span` width distribution for spanning cells with explicit widths
//!   divides the width evenly across the spanned columns.
//! * The content text is still kept in the read-only `EDIT` window text (used
//!   by `WM_GETTEXT`, [`HtmlPanel::content_text`], tests and evidence dumps);
//!   the window itself paints the styled document.
//!
//! # Layout (from the AutoIt formulas)
//!
//! `$GUIW = 640`, `$GUIH = 590` (the source first sets 800×470 and immediately
//! overwrites both, 68346–68349); `$W`/`$H` override them (68351–68352). The
//! window is centred on the editor origin when `$XPOS`/`$YPOS` are `-1`
//! (68353–68354): `$G_GUI_X + (1600-$GUIW)/2, $G_GUI_Y + (692-$GUIH)/2`.
//! Controls in creation order:
//!
//! 1. `CREATEWINDOW($GUIW, $GUIH)`: 8 chrome pictures — `top_clear.bmp`
//!    (0,0,w,40), `back_w` (0,40,4,h-40), `back_e` (w-4,40,4,h-40), `back_s`
//!    (0,h-4,w,4), `back_sw` (0,h-16,16,16), `back_se` (w-16,h-16,16,16),
//!    `back_nw` (0,0,16,16), `back_ne` (w-16,0,16,16) — all with
//!    `$GUI_WS_EX_PARENTDRAG` (67713–67720);
//! 2. `$LBHTMLTOP` label `GUI_TRANSLATE("Help")` at (16,4,w-108,36), yellow,
//!    transparent background, 20 pt / 800 Bookman (68358–68361);
//! 3. `$HTMLCONTENT` read-only EDIT replacing `GUICtrlCreateObj($OIE, 4, 64,
//!    w-8, h-112)` (68363);
//! 4. eight topic labels `$IDBUTTON_PRODUCT` … `$IDBUTTON_RESEARCH` at
//!    `$DX = 5 + i*79`, `$DY = 44`, 75×24, `SS_CENTER`, 8 pt / 300 Bookman,
//!    `$COL_DBLUE` on `$COL_BACKCOLOR` with the translated caption as tooltip
//!    (68364–68404; `Products` passes `GUI_TRANSLATE("Products")`, the others
//!    raw keys — the `_GUICtrlCreateLabelTip` wrapper translates all eight);
//! 5. six buttons: `<<` (20,h-34,30,24), `>>` (60,h-34,30,24), `Home`
//!    (100,h-34,120,24), `Content` (230,h-34,120,24), `Website`
//!    (360,h-34,120,24), `Close` (490,h-34,120,24), 12 pt / 800 Bookman,
//!    `$COL_BACKCOLOR` background; the four tip-wrapper buttons carry their
//!    translated caption as tooltip (68405–68416).
//!
//! `INITHTML` creates the window **hidden**; `SHOWHTML` shows it the first
//! time (`If $G_HELP_ON = 0 Then GUISetState(@SW_SHOW)`, 68439–68440) and sets
//! `WinSetOnTop($HTMLGUI, "", $EXCLUSIVE)` (68431–68435). `HIDEHTML` hides it
//! and clears `$G_HELP_ON` without destroying it (68275–68278). All of that is
//! reproduced. `SHOWHTML` also calls `GUICtrlSetData($DBTEXT, $ADDRESS & $TAG)`
//! (68436) on `$DBTEXT`, a variable that is never created in the source — the
//! call is a silent no-op in AutoIt and is not modelled.
//!
//! # Fixed defects / deliberate deviations
//!
//! 1. **ActiveX/IE replaced** by the read-only native EDIT `$HTMLCONTENT`
//!    subclassed into the pure Rust + GDI styled HTML document view described
//!    above (no COM/IE, no WebBrowser/WebView2, no external process).
//! 2. **Unresolved generator geometry** — the generated F49 table has 0×0
//!    window size, 0 widths/heights and bottom-button `y = 0` because
//!    `$GUIW/$GUIH` are locals; [`html_panel_controls`] recomputes every
//!    formula for the requested width/height (the table rows remain the
//!    source of all other attributes).
//! 3. **`$IDBUTTON_VIDEOSCLOSE`** (68335–68337) belongs to the IE video popup
//!    `$VIDEOGUI` which is not created in `INITHTML`; it is reported as
//!    [`HtmlCommand::VideoClose`] and otherwise ignored.
//! 4. **`GUICtrlSetData($DBTEXT, …)`** targets an undefined variable in the
//!    source (no-op) — not modelled.
//! 5. **`INITHTML`'s `$EXCLUSIVE` parameter** is unused in the source (it is
//!    only read by `SHOWHTML`); kept for signature parity via
//!    [`HtmlPanel::show_html`].
//! 6. **`SHOWVIDEO`** uses `ShellExecuteW("open", url)` instead of
//!    `ObjCreate("Shell.Application").Open(url)` (no COM); it is only called
//!    explicitly, never from [`HtmlPanel::handle_event`]. The Website button
//!    opens `$WEBURL`; a clicked `http(s)`/`mailto` help-document link yields
//!    [`HtmlCommand::Website`] with its URL recorded as
//!    [`HtmlPanel::pending_external_url`], which [`HtmlPanel::open_website`]
//!    prefers over `$WEBURL` (external links open in the default browser
//!    instead of navigating the embedded IE frame). The `INFOBOX` popup
//!    helpers ([`open_info_box`] / [`show_info_box`]) never launch a browser:
//!    `INFOBOX` opens the native panel itself (68268–68274).
//!    [`open_info_box`] returns `Err` when `html/<lang>/modtool.htm` (and the
//!    `ger` fallback) is missing so tool dialogs can show an honest notice.
//! 7. **Close button / Alt+F4** — the source editor loops call `CHECKHTML`
//!    for button notifications only; closing the panel is `$IDBUTTON_EXIT` →
//!    `HIDEHTML`. The port additionally treats `UiEvent::Close` as
//!    [`HtmlCommand::Hide`] so Alt+F4 on the frameless popup hides the panel
//!    instead of leaving it dead.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CreateCompatibleBitmap,
    CreateCompatibleDC, CreateFontW, CreateSolidBrush, DIB_RGB_COLORS, DeleteDC, DeleteObject,
    EndPaint, EnumFontFamiliesExW, FillRect, FrameRect, GetDC, GetDeviceCaps,
    GetTextExtentPoint32W, GetTextMetricsW, HALFTONE, HDC, HFONT, HGDIOBJ, InvalidateRect,
    LOGFONTW, LOGPIXELSY, PAINTSTRUCT, ReleaseDC, SRCCOPY, SelectObject, SetBkMode,
    SetStretchBltMode, SetTextColor, StretchDIBits, TEXTMETRICW, TRANSPARENT, TextOutW,
};
use windows_sys::Win32::UI::Controls::SetScrollInfo;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SetFocus, VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_SPACE, VK_UP,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, DLGC_WANTARROWS, DLGC_WANTCHARS, DefWindowProcW, GWL_EXSTYLE, GWLP_WNDPROC,
    GetClientRect, GetDlgCtrlID, GetParent, GetScrollInfo, GetSystemMetrics, GetWindowLongPtrW,
    HWND_NOTOPMOST, HWND_TOPMOST, IsWindow, PostMessageW, SB_BOTTOM, SB_HORZ, SB_LINEDOWN,
    SB_LINELEFT, SB_LINERIGHT, SB_LINEUP, SB_PAGEDOWN, SB_PAGELEFT, SB_PAGERIGHT, SB_PAGEUP,
    SB_THUMBPOSITION, SB_THUMBTRACK, SB_TOP, SB_VERT, SCROLLINFO, SIF_DISABLENOSCROLL, SIF_PAGE,
    SIF_POS, SIF_RANGE, SIF_TRACKPOS, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOOWNERZORDER, SWP_NOSIZE, SendMessageW, SetWindowLongPtrW, SetWindowPos, WM_CHAR,
    WM_COMMAND, WM_ERASEBKGND, WM_GETDLGCODE, WM_HSCROLL, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN,
    WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT, WM_SETFOCUS, WM_SIZE, WM_VSCROLL, WS_EX_TOPMOST,
};

use crate::form::{Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WindowSpec, translate};
use crate::form_data_extra::{self, ExtraFormSpec, SkippedInstance};
use crate::native::{CreateOptions, NativeForm, UiEvent, wide};
use crate::resources::Resources;

/// Inventory id of `INITHTML` (F49).
pub const INITHTML_FORM_ID: &str = "F49";
/// `$GUIW` default of `INITHTML` (68348).
pub const HTML_DEFAULT_WIDTH: i32 = 640;
/// `$GUIH` default of `INITHTML` (68349).
pub const HTML_DEFAULT_HEIGHT: i32 = 590;
/// `$G_GUI_W` (55252).
pub const G_GUI_W: i32 = 1600;
/// `$G_GUI_H` (55253).
pub const G_GUI_H: i32 = 692;

/// `$COL_BACKCOLOR` (38611).
pub const COL_BACKCOLOR: i32 = 14_340_007;
/// `$COL_YELLOW` (38609).
pub const COL_YELLOW: i32 = 15_843_084;
/// `$COL_DBLUE` (38608).
pub const COL_DBLUE: i32 = 2_105_472;

/// `$WEBURL` (38450) opened by `$IDBUTTON_VIDEOS` → `SHOWVIDEO($WEBURL)`.
pub const HTML_WEB_URL: &str = "https://annomodtool.wixsite.com/main";

/// `GUICtrlCreateObj($OIE, 4, 64, $GUIW + -8, $GUIH + -112)` (68363) is
/// replaced by this read-only multiline EDIT (`$HTMLCONTENT`), keeping the
/// skipped inventory instance id `F49-I0010` and its rectangle.
pub const HTML_CONTENT_VAR: &str = "$HTMLCONTENT";
/// Inventory instance id of the replaced `Obj` row (`F49-I0010`, 68363).
pub const HTML_CONTENT_INSTANCE: &str = "F49-I0010";
/// `ES_MULTILINE | ES_AUTOVSCROLL | ES_AUTOHSCROLL | ES_READONLY |
/// WS_VSCROLL | WS_HSCROLL` for `$HTMLCONTENT`.
pub const HTML_CONTENT_STYLE: i32 = 0x0030_08C4;
/// Legacy limit of the old plain-text section extraction
/// ([`extract_anchor_text`] / [`extract_start_text`]); the styled HTML view
/// renders the whole help page (the read-only EDIT window text holds the full
/// rendered text, `EM_SETLIMITTEXT(0)` is sent to lift the 32 K default).
pub const MAX_CONTENT_CHARS: usize = 16_000;

/// `WM_COMMAND` notification code posted by the HTML view when a link is
/// clicked: `HIWORD(wParam) = HTML_LINK_NOTIFY_CODE`, `LOWORD(wParam) =`
/// `$HTMLCONTENT` control id, `lParam =` content window. Routed through
/// [`HtmlPanel::handle_event`] / `CHECKHTML` like a toolbar button.
pub const HTML_LINK_NOTIFY_CODE: u16 = 0x484C;
/// `EM_SETLIMITTEXT` for the read-only EDIT that carries the rendered text.
const EM_SETLIMITTEXT: u32 = 0x00C5;
/// Horizontal page margin of the rendered document (logical px; matches the
/// reference IE screenshots' body inset).
const HTML_PAGE_MARGIN_X: i32 = 11;
/// Top page margin of the rendered document (logical px).
const HTML_PAGE_MARGIN_TOP: i32 = 8;
/// Bottom padding of the rendered document (logical px).
const HTML_PAGE_PADDING_BOTTOM: i32 = 12;
/// Default text colour when the HTML body has no `text=` attribute.
const HTML_DEFAULT_TEXT_COLOR: u32 = 0x000000;
/// Default hyperlink colour when the HTML body has no `link=` attribute.
const HTML_DEFAULT_LINK_COLOR: u32 = 0x0563_C1;
/// Default page background when the HTML body has no `bgcolor=`.
const HTML_DEFAULT_PAGE_BG: u32 = 0xFF_FF_FF;
/// Line scroll step (logical px) for arrow keys / scrollbar line commands.
const HTML_SCROLL_LINE_PX: i32 = 24;
/// Wheel scroll step per notch (logical px).
const HTML_WHEEL_STEP_PX: i32 = 60;

/// Maximum characters of raw HTML inspected from an anchor (bounds work on
/// the 408 KB Word HTML help file).
const ANCHOR_SPAN_CHARS: usize = 120_000;
/// Maximum characters of raw HTML inspected for the document start.
const START_SPAN_CHARS: usize = 80_000;

/// Anchors used by `CHECKHTML` / `INITHTML` (68281–68332).
pub const ANCHOR_TITLE: &str = "#title";
pub const ANCHOR_CONTENT: &str = "#content";
pub const ANCHOR_PRODUCT: &str = "#producteditor";
pub const ANCHOR_FARM: &str = "#farmeditor";
pub const ANCHOR_FACTORY: &str = "#factoryeditor";
pub const ANCHOR_ITEM: &str = "#itemeditor";
pub const ANCHOR_SHIP: &str = "#shipeditor";
pub const ANCHOR_PUBLIC: &str = "#publiceditor";
pub const ANCHOR_DOCKLANDS: &str = "#docklands";
pub const ANCHOR_RESEARCH: &str = "#research";

// ---------------------------------------------------------------------------
// Topic buttons
// ---------------------------------------------------------------------------

/// The eight editor/tool topic labels of the help toolbar (68366–68404).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HtmlTopic {
    Product,
    Farm,
    Factory,
    Item,
    Ship,
    Public,
    Docklands,
    Research,
}

impl HtmlTopic {
    pub const ALL: [HtmlTopic; 8] = [
        HtmlTopic::Product,
        HtmlTopic::Farm,
        HtmlTopic::Factory,
        HtmlTopic::Item,
        HtmlTopic::Ship,
        HtmlTopic::Public,
        HtmlTopic::Docklands,
        HtmlTopic::Research,
    ];

    /// AutoIt control variable of the label.
    pub const fn var(self) -> &'static str {
        match self {
            HtmlTopic::Product => "$IDBUTTON_PRODUCT",
            HtmlTopic::Farm => "$IDBUTTON_FARM",
            HtmlTopic::Factory => "$IDBUTTON_FACTORY",
            HtmlTopic::Item => "$IDBUTTON_ITEM",
            HtmlTopic::Ship => "$IDBUTTON_SHIP",
            HtmlTopic::Public => "$IDBUTTON_PUBLIC",
            HtmlTopic::Docklands => "$IDBUTTON_DOCKLANDS",
            HtmlTopic::Research => "$IDBUTTON_RESEARCH",
        }
    }

    /// Anchor navigated by `CHECKHTML` (68301–68332).
    pub const fn anchor(self) -> &'static str {
        match self {
            HtmlTopic::Product => ANCHOR_PRODUCT,
            HtmlTopic::Farm => ANCHOR_FARM,
            HtmlTopic::Factory => ANCHOR_FACTORY,
            HtmlTopic::Item => ANCHOR_ITEM,
            HtmlTopic::Ship => ANCHOR_SHIP,
            HtmlTopic::Public => ANCHOR_PUBLIC,
            HtmlTopic::Docklands => ANCHOR_DOCKLANDS,
            HtmlTopic::Research => ANCHOR_RESEARCH,
        }
    }

    /// `GUI_TRANSLATE` key of the label (68366–68401).
    pub const fn label_key(self) -> &'static str {
        match self {
            HtmlTopic::Product => "Products",
            HtmlTopic::Farm => "Farms",
            HtmlTopic::Factory => "Factories",
            HtmlTopic::Item => "Items",
            HtmlTopic::Ship => "Ships",
            HtmlTopic::Public => "Public",
            HtmlTopic::Docklands => "Docklands",
            HtmlTopic::Research => "Research",
        }
    }

    /// Topic for an AutoIt control variable (`$IDBUTTON_PRODUCT` …).
    pub fn from_var(var: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|topic| topic.var() == var)
    }
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

/// Result of one `CHECKHTML` button notification / [`HtmlPanel::handle_event`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HtmlCommand {
    /// `$IDBUTTON_*` topic, `$IDBUTTON_HOME`, `$IDBUTTON_CONTENT` or
    /// [`HtmlPanel::show_html`]: navigated to `address` + `tag`.
    Navigate { address: String, tag: String },
    /// `$IDBUTTON_BACK` (IE `back`).
    Back,
    /// `$IDBUTTON_FORWARD` (IE `forward`).
    Forward,
    /// `$IDBUTTON_STOP` (IE `stop`; not created by `INITHTML`, handled 1:1).
    Stop,
    /// `$IDBUTTON_VIDEOS` → `SHOWVIDEO($WEBURL)`; the caller decides whether
    /// to launch the browser via [`HtmlPanel::open_website`] / [`show_video`].
    Website,
    /// `$IDBUTTON_EXIT` → `HIDEHTML`, or `UiEvent::Close`.
    Hide,
    /// `$IDBUTTON_VIDEOSCLOSE` (IE video popup close; not created here).
    VideoClose,
}

/// Where the content currently shown in `$HTMLCONTENT` came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HtmlContentSource {
    /// Rendered from the local help HTML (`html/<lang>/modtool.htm`, Win-1252).
    HelpFile {
        path: PathBuf,
        /// Whether the requested anchor existed in the document (a missing
        /// anchor scrolls to the top like IE).
        anchor_found: bool,
    },
    /// Help file missing/unreadable/empty: honest fallback notice rendered in
    /// the view and mirrored into the EDIT text.
    Fallback { reason: String },
}

/// Options of [`HtmlPanel::open`] (`INITHTML` parameters, 68345).
#[derive(Debug, Clone, Copy)]
pub struct HtmlPanelOptions {
    /// UI language (`$G_LANG`): `Help`/`Hilfe` title, topic captions and the
    /// `html/<suffix>/modtool.htm` help file (fallback `ger`).
    pub lang: Lang,
    /// `$XPOS` (`-1` = centred on the editor origin).
    pub x: Option<i32>,
    /// `$YPOS`.
    pub y: Option<i32>,
    /// `$W` (`-1` = [`HTML_DEFAULT_WIDTH`]).
    pub width: Option<i32>,
    /// `$H` (`-1` = [`HTML_DEFAULT_HEIGHT`]).
    pub height: Option<i32>,
    /// Editor origin (`$G_GUI_X, $G_GUI_Y`) used when `x`/`y` are `None`;
    /// `None` = centred 1600×692 editor origin on the primary monitor.
    pub editor_origin: Option<(i32, i32)>,
}

impl Default for HtmlPanelOptions {
    fn default() -> Self {
        Self {
            lang: Lang::English,
            x: None,
            y: None,
            width: None,
            height: None,
            editor_origin: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Dynamic F49 layout
// ---------------------------------------------------------------------------

fn form_spec() -> &'static ExtraFormSpec {
    form_data_extra::form(INITHTML_FORM_ID).expect("F49 INITHTML is in form_data_extra")
}

fn centered_editor_origin() -> (i32, i32) {
    if let Some(origin) = crate::native::editor_origin() {
        return origin;
    }
    let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    ((screen_w - G_GUI_W) / 2, (screen_h - G_GUI_H) / 2)
}

fn html_window_spec(width: i32, height: i32) -> WindowSpec {
    let mut window = form_spec().window;
    window.width = width;
    window.height = height;
    window
}

/// Build the F49 control table for a `width × height` panel.
///
/// Starts from `form_data_extra::form("F49").controls` (23 rows) and applies
/// the AutoIt formulas of `CREATEWINDOW` (67713–67720), `$LBHTMLTOP`
/// (68358), the skipped `Obj` replacement (68363) and the bottom buttons
/// (68405–68415). Result: **24** controls (23 table rows + the native
/// `$HTMLCONTENT` EDIT that takes the place of the skipped `Obj` row).
fn build_html_controls(width: i32, height: i32) -> Vec<ControlSpec> {
    let table = form_spec();
    let mut specs = Vec::with_capacity(table.controls.len() + 1);
    for spec in table.controls {
        let mut adjusted = *spec;
        match spec.instance {
            // CREATEWINDOW($GUIW, $GUIH) mode 0 — 67713–67720.
            "F49-I0001" => adjusted.rect = Rect::new(0, 0, width, 40),
            "F49-I0002" => adjusted.rect = Rect::new(0, 40, 4, height - 40),
            "F49-I0003" => adjusted.rect = Rect::new(width - 4, 40, 4, height - 40),
            "F49-I0004" => adjusted.rect = Rect::new(0, height - 4, width, 4),
            "F49-I0005" => adjusted.rect = Rect::new(0, height - 16, 16, 16),
            "F49-I0006" => adjusted.rect = Rect::new(width - 16, height - 16, 16, 16),
            "F49-I0007" => adjusted.rect = Rect::new(0, 0, 16, 16),
            "F49-I0008" => adjusted.rect = Rect::new(width - 16, 0, 16, 16),
            // $LBHTMLTOP = GUICtrlCreateLabel(GUI_TRANSLATE("Help"), 16, 4,
            // $GUIW + -108, 36) — 68358.
            "F49-I0009" => adjusted.rect = Rect::new(16, 4, width - 108, 36),
            // $IDBUTTON_BACK .. $IDBUTTON_EXIT — y = $GUIH + -34
            // (68405–68415); x/width stay from the table.
            "F49-I0019" | "F49-I0020" | "F49-I0021" | "F49-I0022" | "F49-I0023" | "F49-I0024" => {
                adjusted.rect = Rect::new(spec.rect.x, height - 34, spec.rect.w, 24)
            }
            _ => {}
        }
        specs.push(adjusted);
        if spec.instance == "F49-I0009" {
            // 68363: GUICtrlCreateObj($OIE, 4, 64, $GUIW + -8, $GUIH + -112)
            // → native read-only EDIT replacing the skipped F49-I0010 Obj.
            specs.push(ControlSpec {
                instance: HTML_CONTENT_INSTANCE,
                line: 68363,
                function: "INITHTML",
                kind: Kind::Edit,
                var: HTML_CONTENT_VAR,
                text_key: "",
                text_en: "",
                text_de: "",
                rect: Rect::new(4, 64, width - 8, height - 112),
                style_value: HTML_CONTENT_STYLE,
                style_expr: "ES_MULTILINE|ES_READONLY|ES_AUTOVSCROLL|ES_AUTOHSCROLL|WS_VSCROLL|WS_HSCROLL",
                exstyle_value: -1,
                exstyle_expr: "",
                parent: "",
                image: "",
                images: &[],
                dynamic_image: false,
                tooltip_key: "",
                tooltip_en: "",
                tooltip_de: "",
                font: FontSpec::new(10.0, 400, "Bookman Old Style"),
                fg: -1,
                bg: -1,
                visible: true,
                enabled: true,
                checked: false,
                condition: Condition::None,
                init_kinds: &[],
                init_lines: &[],
            });
        }
    }
    specs
}

/// F49 control table for a `width × height` panel (leaked once per call, the
/// established dynamic-spec pattern of `choice.rs`/`dialogs.rs`).
pub fn html_panel_controls(width: i32, height: i32) -> &'static [ControlSpec] {
    Box::leak(build_html_controls(width, height).into_boxed_slice())
}

/// The skipped F49 inventory rows (`F49-I0010` `Obj`, 68363) — replaced by
/// the native `$HTMLCONTENT` EDIT, never silently dropped.
pub fn skipped_instances() -> &'static [SkippedInstance] {
    form_spec().skipped
}

// ---------------------------------------------------------------------------
// HTML → plain text (Windows-1252 help page)
// ---------------------------------------------------------------------------

/// Decode a help HTML byte buffer: UTF-8 BOM / valid UTF-8 use UTF-8,
/// otherwise Windows-1252 (`<meta ... charset=windows-1252>` in
/// `html/Ger/modtool.htm`; 0x80–0x9F use the Windows-1252 table, everything
/// else maps 1:1 to Unicode).
pub fn decode_html_bytes(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_owned();
    }
    let mut out = String::with_capacity(bytes.len());
    for &byte in bytes {
        if !(0x80..0xA0).contains(&byte) {
            out.push(byte as char);
        } else {
            out.push(match byte {
                0x80 => '\u{20AC}',
                0x82 => '\u{201A}',
                0x83 => '\u{0192}',
                0x84 => '\u{201E}',
                0x85 => '\u{2026}',
                0x86 => '\u{2020}',
                0x87 => '\u{2021}',
                0x88 => '\u{02C6}',
                0x89 => '\u{2030}',
                0x8A => '\u{0160}',
                0x8B => '\u{2039}',
                0x8C => '\u{0152}',
                0x8E => '\u{017D}',
                0x91 => '\u{2018}',
                0x92 => '\u{2019}',
                0x93 => '\u{201C}',
                0x94 => '\u{201D}',
                0x95 => '\u{2022}',
                0x96 => '\u{2013}',
                0x97 => '\u{2014}',
                0x98 => '\u{02DC}',
                0x99 => '\u{2122}',
                0x9A => '\u{0161}',
                0x9B => '\u{203A}',
                0x9C => '\u{0153}',
                0x9E => '\u{017E}',
                0x9F => '\u{0178}',
                _ => '\u{FFFD}',
            });
        }
    }
    out
}

fn is_plain_block_tag(name: &str) -> bool {
    matches!(
        name,
        "p" | "div"
            | "tr"
            | "li"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "table"
            | "ul"
            | "ol"
            | "blockquote"
            | "body"
    )
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 1..];
        let decoded = after.find(';').filter(|semi| *semi <= 12).and_then(|semi| {
            let entity = &after[..semi];
            let ch = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                // Non-breaking space is kept as U+00A0 here so the styled
                // layout can distinguish it from collapsible whitespace;
                // `normalize_text` maps it to a plain space for plain text.
                "nbsp" => Some('\u{00A0}'),
                "shy" => Some('\u{00AD}'),
                "ndash" => Some('\u{2013}'),
                "mdash" => Some('\u{2014}'),
                "hellip" => Some('\u{2026}'),
                "lsquo" => Some('\u{2018}'),
                "rsquo" => Some('\u{2019}'),
                "ldquo" => Some('\u{201C}'),
                "rdquo" => Some('\u{201D}'),
                "sbquo" => Some('\u{201A}'),
                "bdquo" => Some('\u{201E}'),
                "dagger" => Some('\u{2020}'),
                "Dagger" => Some('\u{2021}'),
                "bull" => Some('\u{2022}'),
                "middot" => Some('\u{00B7}'),
                "copy" => Some('\u{00A9}'),
                "reg" => Some('\u{00AE}'),
                "trade" => Some('\u{2122}'),
                "euro" => Some('\u{20AC}'),
                "pound" => Some('\u{00A3}'),
                "yen" => Some('\u{00A5}'),
                "cent" => Some('\u{00A2}'),
                "deg" => Some('\u{00B0}'),
                "plusmn" => Some('\u{00B1}'),
                "times" => Some('\u{00D7}'),
                "divide" => Some('\u{00F7}'),
                "frac12" => Some('\u{00BD}'),
                "sup2" => Some('\u{00B2}'),
                "sup3" => Some('\u{00B3}'),
                "micro" => Some('\u{00B5}'),
                "sect" => Some('\u{00A7}'),
                "para" => Some('\u{00B6}'),
                "laquo" => Some('\u{00AB}'),
                "raquo" => Some('\u{00BB}'),
                "iexcl" => Some('\u{00A1}'),
                "iquest" => Some('\u{00BF}'),
                "szlig" => Some('ß'),
                "auml" => Some('ä'),
                "ouml" => Some('ö'),
                "uuml" => Some('ü'),
                "Auml" => Some('Ä'),
                "Ouml" => Some('Ö'),
                "Uuml" => Some('Ü'),
                "eacute" => Some('é'),
                "egrave" => Some('è'),
                "agrave" => Some('à'),
                "ccedil" => Some('ç'),
                _ => {
                    if let Some(num) = entity
                        .strip_prefix("#x")
                        .or_else(|| entity.strip_prefix("#X"))
                    {
                        u32::from_str_radix(num, 16).ok().and_then(char::from_u32)
                    } else if let Some(num) = entity.strip_prefix('#') {
                        num.parse::<u32>().ok().and_then(char::from_u32)
                    } else {
                        None
                    }
                }
            };
            ch.map(|ch| (ch, semi))
        });
        if let Some((ch, semi)) = decoded {
            out.push(ch);
            rest = &after[semi + 1..];
        } else {
            out.push('&');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// Convert HTML to readable plain text: comments/script/style/xml blocks
/// removed, block tags (`</p>`, `</div>`, `<br>`, `</tr>`, `</li>`, headings,
/// tables, …) turned into line breaks, `<td>`/`<th>` into tab stops, other
/// tags dropped, entities decoded, whitespace collapsed.
pub fn html_to_plain_text(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let len = html.len();
    let mut out = String::with_capacity(len / 3);
    let mut i = 0;
    while i < len {
        if lower[i..].starts_with("<!--") {
            i = match lower[i + 4..].find("-->") {
                Some(end) => i + 4 + end + 3,
                None => break,
            };
            continue;
        }
        if lower.as_bytes()[i] == b'<' {
            let Some(rel_end) = lower[i..].find('>') else {
                out.push('<');
                i += 1;
                continue;
            };
            let tag_end = i + rel_end + 1;
            let inner = &lower[i + 1..tag_end - 1];
            let closing = inner.starts_with('/');
            let trimmed = if closing { &inner[1..] } else { inner };
            let name: String = trimmed
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == ':' || *ch == '!')
                .collect::<String>()
                .to_ascii_lowercase();
            if !closing && (name == "script" || name == "style") {
                let close = format!("</{name}");
                i = match lower[tag_end..].find(&close) {
                    Some(pos) => match lower[tag_end + pos..].find('>') {
                        Some(gt) => tag_end + pos + gt + 1,
                        None => len,
                    },
                    None => len,
                };
                continue;
            }
            let simple = name.rsplit(':').next().unwrap_or(&name);
            if closing {
                if simple == "td" || simple == "th" {
                    out.push('\t');
                } else if is_plain_block_tag(simple) {
                    out.push('\n');
                }
            } else if simple == "br" {
                out.push('\n');
            } else if simple == "li" {
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
            }
            i = tag_end;
            continue;
        }
        let next = lower[i..].find('<').map_or(len, |pos| i + pos);
        for ch in html[i..next].chars() {
            out.push(match ch {
                '\r' | '\n' | '\t' | '\u{000C}' => ' ',
                other => other,
            });
        }
        i = next;
    }
    normalize_text(&decode_entities(&out))
}

fn normalize_text(text: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for raw_line in text.split('\n') {
        let mut line = String::new();
        let mut last_space = false;
        for ch in raw_line.chars() {
            let ch = match ch {
                '\u{00A0}' => ' ',
                '\u{200B}' | '\u{FEFF}' => continue,
                other => other,
            };
            if ch == ' ' || ch == '\t' {
                if !last_space {
                    line.push(if ch == '\t' { '\t' } else { ' ' });
                    last_space = true;
                }
            } else {
                line.push(ch);
                last_space = false;
            }
        }
        let trimmed = line.trim().to_owned();
        if trimmed.is_empty() {
            if lines.last().is_some_and(|last| !last.is_empty()) {
                lines.push(String::new());
            }
        } else {
            lines.push(trimmed);
        }
    }
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

fn take_chars(text: &str, max_chars: usize) -> &str {
    match text.char_indices().nth(max_chars) {
        Some((index, _)) => &text[..index],
        None => text,
    }
}

fn truncate_text(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    if max_chars <= 4 {
        return text.chars().take(max_chars).collect();
    }
    let body = take_chars(text, max_chars - 4);
    format!("{body}\n...")
}

fn body_start(html: &str) -> usize {
    let lower = html.to_ascii_lowercase();
    lower.find("<body").unwrap_or(0)
}

fn html_without_body_start(html: &str) -> &str {
    let start = body_start(html);
    &html[start..]
}

struct AnchorAttr {
    tag_start: usize,
    value: String,
}

/// Collect `name=…` / `id=…` anchor attributes of the HTML body in document
/// order (`tag_start` is the byte offset of the `<` that opens the tag).
fn collect_anchor_attrs(lower_body: &str) -> Vec<AnchorAttr> {
    let bytes = lower_body.as_bytes();
    let mut out = Vec::new();
    for needle in ["name=", "id="] {
        let mut search_from = 0;
        while search_from + needle.len() <= bytes.len() {
            let Some(rel) = lower_body[search_from..].find(needle) else {
                break;
            };
            let candidate = search_from + rel;
            // Require a tag-attribute boundary before `name=`/`id=` so
            // `filename=` or `grid=` never match.
            let before = candidate.checked_sub(1).and_then(|i| bytes.get(i)).copied();
            let attribute_start = matches!(
                before,
                None | Some(b' ')
                    | Some(b'\t')
                    | Some(b'\n')
                    | Some(b'\r')
                    | Some(b'<')
                    | Some(b'"')
                    | Some(b'\'')
            );
            let mut value = candidate + needle.len();
            if value < bytes.len() && (bytes[value] == b'"' || bytes[value] == b'\'') {
                value += 1;
            }
            let value_end = bytes[value..]
                .iter()
                .position(|b| {
                    !(b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-' || *b == b'.')
                })
                .map_or(bytes.len(), |len| value + len);
            if attribute_start && value_end > value {
                let tag_start = lower_body[..candidate].rfind('<').unwrap_or(candidate);
                out.push(AnchorAttr {
                    tag_start,
                    value: lower_body[value..value_end].to_owned(),
                });
            }
            search_from = candidate + 1;
        }
    }
    out.sort_by_key(|attr| attr.tag_start);
    out
}

/// Extract the plain text of the section starting at `<a name="tag">` /
/// `id="tag"` in the document body. The section ends at the next non-bookmark
/// anchor (Word bookmarks start with `_`) or after a large span. Returns
/// `None` when the anchor does not exist (the caller then shows the start of
/// the document, like IE).
pub fn extract_anchor_text(html: &str, tag: &str, max_chars: usize) -> Option<String> {
    let anchor = tag.trim().trim_start_matches('#').trim();
    if anchor.is_empty() {
        return None;
    }
    let body_offset = body_start(html);
    let body = &html[body_offset..];
    let lower = body.to_ascii_lowercase();
    let anchor_lower = anchor.to_ascii_lowercase();
    let anchors = collect_anchor_attrs(&lower);
    let index = anchors
        .iter()
        .position(|candidate| candidate.value == anchor_lower)?;
    let start = body_offset + anchors[index].tag_start;
    // Stop at the next user-facing anchor heading (Word `_Hlk…`/`_Toc…`
    // bookmarks do not end a section).
    let anchor_tag_start = anchors[index].tag_start;
    let end = anchors[index + 1..]
        .iter()
        .find(|candidate| {
            candidate.tag_start > anchor_tag_start && !candidate.value.starts_with('_')
        })
        .map_or(html.len(), |candidate| body_offset + candidate.tag_start);
    let end = end.max(start);
    let rest = &html[start..end];
    let span = take_chars(rest, ANCHOR_SPAN_CHARS);
    let text = html_to_plain_text(span);
    Some(truncate_text(text.trim(), max_chars))
}

/// Plain text from the start of the document body (used when `SHOWHTML` has
/// no fragment, the anchor is missing, or `#title` has no dedicated anchor).
pub fn extract_start_text(html: &str, max_chars: usize) -> String {
    let span = take_chars(html_without_body_start(html), START_SPAN_CHARS);
    let text = html_to_plain_text(span);
    truncate_text(text.trim(), max_chars)
}

// ---------------------------------------------------------------------------
// Focused HTML parser (Word-generated help page + ordinary hand-written HTML)
// ---------------------------------------------------------------------------

/// Text alignment parsed from `align=` / `text-align:`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HtmlTextAlign {
    Left,
    Center,
    Right,
    Justify,
}

/// CSS length used by `width` / `height` declarations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HtmlLength {
    /// Logical pixels.
    Px(f32),
    /// Percentage of the containing block / table width.
    Percent(f32),
}

/// Parsed CSS declarations and legacy presentational attributes of one HTML
/// element (the inline `style="…"` attribute, matched stylesheet rules and
/// `color`/`face`/`size`/`align`/`bgcolor` attributes). `None` fields inherit
/// from the parent.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HtmlStyle {
    /// Full comma-separated font-family list (`"Bookman Old Style",serif`).
    pub font_family: Option<String>,
    pub font_size_pt: Option<f32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    pub color: Option<u32>,
    pub background: Option<u32>,
    pub text_align: Option<HtmlTextAlign>,
    pub margin_left_pt: Option<f32>,
    pub margin_right_pt: Option<f32>,
    pub margin_top_pt: Option<f32>,
    pub margin_bottom_pt: Option<f32>,
    pub padding_left_pt: Option<f32>,
    pub padding_right_pt: Option<f32>,
    pub padding_top_pt: Option<f32>,
    pub padding_bottom_pt: Option<f32>,
    /// Uniform CSS border width in points (`border` / `border-width`); `0`
    /// when `border-style: none` was declared.
    pub border_width_pt: Option<f32>,
    pub border_color: Option<u32>,
    /// `border-collapse: collapse` on tables.
    pub border_collapse: bool,
    pub width: Option<HtmlLength>,
    pub height: Option<HtmlLength>,
    pub text_indent_pt: Option<f32>,
    /// Unitless line-height factor (`115%` → `1.15`).
    pub line_height: Option<f32>,
    pub sub: Option<bool>,
    pub sup: Option<bool>,
    pub display_none: bool,
}

/// One HTML element of the parsed document tree.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HtmlElement {
    /// Lower-case tag name (`p`, `span`, `a`, `img`, `o:p`, …).
    pub tag: String,
    /// Lower-case attribute names with entity-decoded values, in source order.
    pub attrs: Vec<(String, String)>,
    /// Parsed inline style + legacy presentational attributes of this element.
    pub style: HtmlStyle,
    pub children: Vec<HtmlNode>,
}

impl HtmlElement {
    /// Case-insensitive attribute lookup.
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// Whether the attribute is present (even with an empty value).
    pub fn has_attr(&self, name: &str) -> bool {
        self.attrs
            .iter()
            .any(|(key, _)| key.eq_ignore_ascii_case(name))
    }
}

/// Node of the parsed HTML tree.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum HtmlNode {
    Element(HtmlElement),
    Text(String),
}

impl HtmlNode {
    pub fn as_element(&self) -> Option<&HtmlElement> {
        match self {
            HtmlNode::Element(element) => Some(element),
            HtmlNode::Text(_) => None,
        }
    }
}

/// One compound CSS selector (`p.MsoNormal`, `#content`, `.note`, `a:link`).
/// Descendant/child combinators are not evaluated: such rules are parsed with
/// `never_matches = true`, as are `:visited`/`:hover`/`:active`/structural
/// pseudo-classes (the viewer keeps no visited/hover state).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HtmlCssSelector {
    pub tag: Option<String>,
    pub id: Option<String>,
    pub classes: Vec<String>,
    /// `:link` — matches `<a href>`.
    pub link_pseudo: bool,
    pub never_matches: bool,
    /// `(id × 100) + (class/pseudo × 10) + tag`.
    pub specificity: u32,
}

/// One rule of an in-document `<style>` block.
#[derive(Debug, Clone, PartialEq)]
pub struct HtmlCssRule {
    /// Original selector text of this rule (trimmed, without the `,` list).
    pub selector: String,
    pub compound: HtmlCssSelector,
    pub style: HtmlStyle,
}

/// Parsed help document: `<head><title>`, `<style>` rules, `<body>`
/// presentational attributes and the body tree (`root` = children of `<body>`,
/// or the whole document when there is no explicit `<body>` tag).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HtmlDocument {
    pub title: String,
    pub bgcolor: Option<u32>,
    pub link_color: Option<u32>,
    pub text_color: Option<u32>,
    pub body_style: HtmlStyle,
    /// Rules collected from the document's `<style>` blocks in source order.
    pub stylesheet: Vec<HtmlCssRule>,
    pub root: Vec<HtmlNode>,
}

fn merge_style(base: &mut HtmlStyle, overlay: &HtmlStyle) {
    if overlay.font_family.is_some() {
        base.font_family = overlay.font_family.clone();
    }
    if overlay.font_size_pt.is_some() {
        base.font_size_pt = overlay.font_size_pt;
    }
    if overlay.bold.is_some() {
        base.bold = overlay.bold;
    }
    if overlay.italic.is_some() {
        base.italic = overlay.italic;
    }
    if overlay.underline.is_some() {
        base.underline = overlay.underline;
    }
    if overlay.strike.is_some() {
        base.strike = overlay.strike;
    }
    if overlay.color.is_some() {
        base.color = overlay.color;
    }
    if overlay.background.is_some() {
        base.background = overlay.background;
    }
    if overlay.text_align.is_some() {
        base.text_align = overlay.text_align;
    }
    if overlay.margin_left_pt.is_some() {
        base.margin_left_pt = overlay.margin_left_pt;
    }
    if overlay.margin_right_pt.is_some() {
        base.margin_right_pt = overlay.margin_right_pt;
    }
    if overlay.margin_top_pt.is_some() {
        base.margin_top_pt = overlay.margin_top_pt;
    }
    if overlay.margin_bottom_pt.is_some() {
        base.margin_bottom_pt = overlay.margin_bottom_pt;
    }
    if overlay.padding_left_pt.is_some() {
        base.padding_left_pt = overlay.padding_left_pt;
    }
    if overlay.padding_right_pt.is_some() {
        base.padding_right_pt = overlay.padding_right_pt;
    }
    if overlay.padding_top_pt.is_some() {
        base.padding_top_pt = overlay.padding_top_pt;
    }
    if overlay.padding_bottom_pt.is_some() {
        base.padding_bottom_pt = overlay.padding_bottom_pt;
    }
    if overlay.border_width_pt.is_some() {
        base.border_width_pt = overlay.border_width_pt;
    }
    if overlay.border_color.is_some() {
        base.border_color = overlay.border_color;
    }
    if overlay.border_collapse {
        base.border_collapse = true;
    }
    if overlay.width.is_some() {
        base.width = overlay.width;
    }
    if overlay.height.is_some() {
        base.height = overlay.height;
    }
    if overlay.text_indent_pt.is_some() {
        base.text_indent_pt = overlay.text_indent_pt;
    }
    if overlay.line_height.is_some() {
        base.line_height = overlay.line_height;
    }
    if overlay.sub.is_some() {
        base.sub = overlay.sub;
    }
    if overlay.sup.is_some() {
        base.sup = overlay.sup;
    }
    if overlay.display_none {
        base.display_none = true;
    }
}

/// Parse a CSS/HTML colour (`#rgb`, `#rrggbb`, `rgb(r,g,b)` or a common
/// colour name) into `0xRRGGBB`.
pub fn parse_color(value: &str) -> Option<u32> {
    let value = value.trim().trim_matches(|c| c == '"' || c == '\'').trim();
    if let Some(hex) = value.strip_prefix('#') {
        let hex = hex.trim();
        if hex.len() == 3 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            return Some((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b));
        }
        if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return u32::from_str_radix(hex, 16).ok();
        }
        return None;
    }
    if let Some(inner) = value
        .strip_prefix("rgb(")
        .or_else(|| value.strip_prefix("RGB("))
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split(',').collect();
        if parts.len() == 3 {
            let r = parts[0].trim().parse::<u8>().ok()?;
            let g = parts[1].trim().parse::<u8>().ok()?;
            let b = parts[2].trim().parse::<u8>().ok()?;
            return Some((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b));
        }
        return None;
    }
    match value.to_ascii_lowercase().as_str() {
        "black" | "windowtext" => Some(0x000000),
        "white" => Some(0xFF_FFFF),
        "red" => Some(0xFF_0000),
        "green" => Some(0x008000),
        "lime" => Some(0x00_FF00),
        "blue" => Some(0x00_00FF),
        "yellow" => Some(0xFF_FF00),
        "gray" | "grey" => Some(0x808080),
        "silver" => Some(0xC0_C0C0),
        "maroon" => Some(0x800000),
        "purple" => Some(0x800080),
        "fuchsia" | "magenta" => Some(0xFF00FF),
        "olive" => Some(0x808000),
        "navy" => Some(0x000080),
        "teal" => Some(0x008080),
        "aqua" | "cyan" => Some(0x00_FFFF),
        "orange" => Some(0xFFA500),
        "brown" => Some(0xA52A2A),
        "pink" => Some(0xFFC0CB),
        "gold" => Some(0xFFD700),
        "lightgray" | "lightgrey" => Some(0xD3_D3D3),
        "darkgray" | "darkgrey" => Some(0xA9_A9A9),
        "whitesmoke" => Some(0xF5_F5F5),
        "ivory" => Some(0xFF_FFF0),
        "beige" => Some(0xF5_F5DC),
        "khaki" => Some(0xF0_E68C),
        "salmon" => Some(0xFA8072),
        "crimson" => Some(0xDC143C),
        "darkred" => Some(0x8B0000),
        "darkblue" => Some(0x00008B),
        "darkgreen" => Some(0x006400),
        "lightblue" => Some(0xADD8E6),
        "lightyellow" => Some(0xFF_FFE0),
        "lightgreen" => Some(0x90EE90),
        _ => None,
    }
}

/// Parse a CSS length (`pt`, `px`, `in`, `cm`, `em` or bare `0`) into points.
fn parse_length_pt(value: &str) -> Option<f32> {
    let value = value.trim().to_ascii_lowercase();
    let (number, factor) = if let Some(number) = value.strip_suffix("pt") {
        (number, 1.0)
    } else if let Some(number) = value.strip_suffix("px") {
        (number, 0.75)
    } else if let Some(number) = value.strip_suffix("in") {
        (number, 72.0)
    } else if let Some(number) = value.strip_suffix("cm") {
        (number, 72.0 / 2.54)
    } else if let Some(number) = value.strip_suffix("em") {
        (number, 12.0)
    } else {
        (value.as_str(), 1.0)
    };
    number
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|number| number.is_finite())
        .map(|number| number * factor)
}

fn parse_align(value: &str) -> Option<HtmlTextAlign> {
    match value.trim().to_ascii_lowercase().as_str() {
        "left" => Some(HtmlTextAlign::Left),
        "center" | "middle" => Some(HtmlTextAlign::Center),
        "right" => Some(HtmlTextAlign::Right),
        "justify" => Some(HtmlTextAlign::Justify),
        _ => None,
    }
}

fn clean_font_family(value: &str) -> String {
    value.trim().to_owned()
}

fn font_tag_size_pt(size: i32) -> f32 {
    match size {
        i32::MIN..=1 => 8.0,
        2 => 10.0,
        3 => 12.0,
        4 => 14.0,
        5 => 18.0,
        6 => 24.0,
        _ => 36.0,
    }
}

thread_local! {
    static FONT_FACE_CACHE: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
    static SYSTEM_FONT_AVAILABLE: RefCell<HashMap<String, bool>> = RefCell::new(HashMap::new());
}

unsafe extern "system" fn font_enum_proc(
    _logfont: *const LOGFONTW,
    _metric: *const TEXTMETRICW,
    _font_type: u32,
    lparam: LPARAM,
) -> i32 {
    let found = lparam as *mut bool;
    if !found.is_null() {
        unsafe {
            *found = true;
        }
    }
    0
}

/// Whether `face` is installed as a *system* font. `EnumFontFamiliesExW` does
/// not enumerate `FR_NOT_ENUM` private fonts, so the bundled `BOOKOS.TTF`
/// loaded by [`NativeForm`] for the GUI controls is invisible here — exactly
/// like it is invisible to the embedded Internet Explorer of the original.
fn system_font_available(face: &str) -> bool {
    let face = face
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim()
        .to_ascii_lowercase();
    if face.is_empty() {
        return false;
    }
    if let Some(available) = SYSTEM_FONT_AVAILABLE.with(|cache| cache.borrow().get(&face).copied())
    {
        return available;
    }
    let available = unsafe {
        let dc = GetDC(std::ptr::null_mut());
        if dc.is_null() {
            false
        } else {
            let mut logfont: LOGFONTW = std::mem::zeroed();
            logfont.lfCharSet = 1; // DEFAULT_CHARSET
            let utf16: Vec<u16> = face.encode_utf16().take(31).collect();
            logfont.lfFaceName[..utf16.len()].copy_from_slice(&utf16);
            let mut found = false;
            EnumFontFamiliesExW(
                dc,
                &logfont,
                Some(font_enum_proc),
                &mut found as *mut bool as LPARAM,
                0,
            );
            ReleaseDC(std::ptr::null_mut(), dc);
            found
        }
    };
    SYSTEM_FONT_AVAILABLE.with(|cache| cache.borrow_mut().insert(face, available));
    available
}

/// Resolve a CSS `font-family` list the way IE does: named families are used
/// only when installed as system fonts, then generic families (`serif` → Times
/// New Roman, `sans-serif` → Arial, `monospace` → Courier New), else Times New
/// Roman. The live reference screenshots show IE falling back from
/// `"Bookman Old Style",serif` (not installed) to Times New Roman.
fn resolve_font_face(declared: &str) -> String {
    let declared_key = declared.trim().to_ascii_lowercase();
    if declared_key.is_empty() {
        return "times new roman".to_owned();
    }
    if let Some(face) = FONT_FACE_CACHE.with(|cache| cache.borrow().get(&declared_key).cloned()) {
        return face;
    }
    let mut resolved: Option<String> = None;
    for part in declared.split(',') {
        let name = part
            .trim()
            .trim_matches(|c| c == '"' || c == '\'')
            .trim()
            .to_ascii_lowercase();
        if name.is_empty() {
            continue;
        }
        let candidate: Option<String> = match name.as_str() {
            "serif" => Some("times new roman".to_owned()),
            "sans-serif" => Some("arial".to_owned()),
            "monospace" => Some("courier new".to_owned()),
            "cursive" => Some(if system_font_available("comic sans ms") {
                "comic sans ms".to_owned()
            } else {
                "times new roman".to_owned()
            }),
            "fantasy" => Some(if system_font_available("impact") {
                "impact".to_owned()
            } else {
                "times new roman".to_owned()
            }),
            "system-ui" | "ui" => Some(if system_font_available("segoe ui") {
                "segoe ui".to_owned()
            } else {
                "arial".to_owned()
            }),
            other => {
                if system_font_available(other) {
                    Some(other.to_owned())
                } else {
                    None
                }
            }
        };
        if let Some(face) = candidate {
            resolved = Some(face);
            break;
        }
    }
    let face = resolved.unwrap_or_else(|| "times new roman".to_owned());
    FONT_FACE_CACHE.with(|cache| {
        cache.borrow_mut().insert(declared_key, face.clone());
    });
    face
}

fn parse_css_length(value: &str) -> Option<HtmlLength> {
    let value = value.trim().to_ascii_lowercase();
    if value == "auto" || value == "none" {
        return None;
    }
    if let Some(percent) = value.strip_suffix('%') {
        return percent
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|number| number.is_finite() && *number >= 0.0)
            .map(HtmlLength::Percent);
    }
    if let Some(number) = value.strip_suffix("px") {
        return number
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|number| number.is_finite() && *number >= 0.0)
            .map(HtmlLength::Px);
    }
    parse_length_pt(&value)
        .filter(|number| *number >= 0.0)
        .map(|pt| HtmlLength::Px(pt * 96.0 / 72.0))
}

/// Parse a CSS box shorthand (`margin` / `padding`) into `[top, right, bottom,
/// left]` points.
fn parse_box_pt(value: &str) -> Option<[f32; 4]> {
    let parts: Vec<f32> = value
        .split_whitespace()
        .filter_map(parse_length_pt)
        .collect();
    if parts.is_empty() {
        return None;
    }
    Some(match parts.len() {
        1 => [parts[0], parts[0], parts[0], parts[0]],
        2 => [parts[0], parts[1], parts[0], parts[1]],
        3 => [parts[0], parts[1], parts[2], parts[1]],
        _ => [parts[0], parts[1], parts[2], parts[3]],
    })
}

fn parse_border_shorthand(value: &str) -> (Option<f32>, Option<u32>) {
    let lower = value.to_ascii_lowercase();
    if lower
        .split_whitespace()
        .any(|token| token == "none" || token == "hidden")
    {
        return (Some(0.0), None);
    }
    let mut width = None;
    let mut color = None;
    for token in value.split_whitespace() {
        if let Some(pt) = parse_length_pt(token) {
            if pt >= 0.0 {
                width = Some(pt);
            }
        } else if let Some(parsed) = parse_color(token) {
            color = Some(parsed);
        }
    }
    (width, color)
}

/// Parse the CSS `font` shorthand (`font:7.0pt "Times New Roman"`,
/// `font: bold italic 12pt/1.15 Arial, sans-serif`).
fn parse_font_shorthand(value: &str) -> HtmlStyle {
    let mut style = HtmlStyle::default();
    let bytes = value.as_bytes();
    let mut i = 0;
    let mut size_end: Option<(usize, usize)> = None;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let token = &value[start..i];
        let (size_part, line_part) = match token.split_once('/') {
            Some((size, line)) => (size, Some(line)),
            None => (token, None),
        };
        let size_lower = size_part.to_ascii_lowercase();
        let is_size = size_lower.ends_with("pt")
            || size_lower.ends_with("px")
            || size_lower.ends_with("em")
            || (size_lower.ends_with('%') && size_lower.len() > 1);
        if is_size {
            if let Some(pt) = parse_length_pt(size_part) {
                if pt > 0.0 && pt < 400.0 {
                    style.font_size_pt = Some(pt);
                }
            }
            if let Some(line) = line_part {
                if let Some(percent) = line.strip_suffix('%') {
                    if let Ok(number) = percent.trim().parse::<f32>() {
                        let factor = number / 100.0;
                        if factor > 0.1 && factor < 5.0 {
                            style.line_height = Some(factor);
                        }
                    }
                } else if let Ok(number) = line.parse::<f32>() {
                    if number > 0.1 && number < 5.0 {
                        style.line_height = Some(number);
                    }
                }
            }
            size_end = Some((start, i));
            break;
        }
    }
    let Some((start, _end)) = size_end else {
        return style;
    };
    let prefix = value[..start].to_ascii_lowercase();
    let tokens: Vec<&str> = prefix.split_whitespace().collect();
    style.bold = Some(tokens.iter().any(|token| {
        *token == "bold"
            || *token == "bolder"
            || token.parse::<u32>().is_ok_and(|weight| weight >= 600)
    }));
    style.italic = Some(
        tokens
            .iter()
            .any(|token| *token == "italic" || *token == "oblique"),
    );
    let family = value[i..].trim();
    if !family.is_empty() {
        style.font_family = Some(family.to_owned());
    }
    style
}

/// Parse the declarations of an inline `style="…"` attribute or a CSS rule
/// block. Unknown properties (including Word's `mso-*` hints) are ignored.
pub fn parse_inline_style(css: &str) -> HtmlStyle {
    let mut style = HtmlStyle::default();
    for declaration in css.split(';') {
        let Some((name, value)) = declaration.split_once(':') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        let lower = value.to_ascii_lowercase();
        match name.as_str() {
            "font" => merge_style(&mut style, &parse_font_shorthand(value)),
            "font-size" => {
                if let Some(pt) = parse_length_pt(value) {
                    if pt > 0.0 && pt < 400.0 {
                        style.font_size_pt = Some(pt);
                    }
                }
            }
            "font-family" => {
                let family = clean_font_family(value);
                if !family.is_empty() {
                    style.font_family = Some(family);
                }
            }
            "font-weight" => match lower.as_str() {
                "bold" | "bolder" => style.bold = Some(true),
                "normal" | "lighter" => style.bold = Some(false),
                other => {
                    if let Ok(weight) = other.parse::<u32>() {
                        style.bold = Some(weight >= 600);
                    }
                }
            },
            "font-style" => match lower.as_str() {
                "italic" | "oblique" => style.italic = Some(true),
                "normal" => style.italic = Some(false),
                _ => {}
            },
            "text-decoration" | "text-decoration-line" => {
                if lower.contains("none") {
                    style.underline = Some(false);
                    style.strike = Some(false);
                } else {
                    if lower.contains("underline") {
                        style.underline = Some(true);
                    }
                    if lower.contains("line-through") {
                        style.strike = Some(true);
                    }
                }
            }
            "color" => {
                if let Some(color) = parse_color(value) {
                    style.color = Some(color);
                }
            }
            "background-color" => {
                if let Some(color) = parse_color(value) {
                    style.background = Some(color);
                }
            }
            "background" => {
                if let Some(color) =
                    parse_color(value).or_else(|| value.split_whitespace().find_map(parse_color))
                {
                    style.background = Some(color);
                }
            }
            "text-align" => {
                if let Some(align) = parse_align(value) {
                    style.text_align = Some(align);
                }
            }
            "margin" => {
                if let Some([top, right, bottom, left]) = parse_box_pt(value) {
                    style.margin_top_pt = Some(top);
                    style.margin_right_pt = Some(right);
                    style.margin_bottom_pt = Some(bottom);
                    style.margin_left_pt = Some(left);
                }
            }
            "margin-left" => {
                if let Some(pt) = parse_length_pt(value) {
                    style.margin_left_pt = Some(pt);
                }
            }
            "margin-right" => {
                if let Some(pt) = parse_length_pt(value) {
                    style.margin_right_pt = Some(pt);
                }
            }
            "margin-top" => {
                if let Some(pt) = parse_length_pt(value) {
                    style.margin_top_pt = Some(pt);
                }
            }
            "margin-bottom" => {
                if let Some(pt) = parse_length_pt(value) {
                    style.margin_bottom_pt = Some(pt);
                }
            }
            "padding" => {
                if let Some([top, right, bottom, left]) = parse_box_pt(value) {
                    style.padding_top_pt = Some(top);
                    style.padding_right_pt = Some(right);
                    style.padding_bottom_pt = Some(bottom);
                    style.padding_left_pt = Some(left);
                }
            }
            "padding-left" => {
                if let Some(pt) = parse_length_pt(value) {
                    style.padding_left_pt = Some(pt);
                }
            }
            "padding-right" => {
                if let Some(pt) = parse_length_pt(value) {
                    style.padding_right_pt = Some(pt);
                }
            }
            "padding-top" => {
                if let Some(pt) = parse_length_pt(value) {
                    style.padding_top_pt = Some(pt);
                }
            }
            "padding-bottom" => {
                if let Some(pt) = parse_length_pt(value) {
                    style.padding_bottom_pt = Some(pt);
                }
            }
            "border" => {
                let (width, color) = parse_border_shorthand(value);
                if width.is_some() {
                    style.border_width_pt = width;
                }
                if color.is_some() {
                    style.border_color = color;
                }
            }
            "border-width" => {
                if let Some(width) = value.split_whitespace().find_map(parse_length_pt) {
                    style.border_width_pt = Some(width.max(0.0));
                }
            }
            "border-color" => {
                if let Some(color) = value.split_whitespace().find_map(parse_color) {
                    style.border_color = Some(color);
                }
            }
            "border-style" => {
                let first = lower.split_whitespace().next().unwrap_or("");
                if first == "none" || first == "hidden" {
                    style.border_width_pt = Some(0.0);
                }
            }
            "border-collapse" => {
                if lower == "collapse" {
                    style.border_collapse = true;
                }
            }
            "width" => {
                if let Some(width) = parse_css_length(value) {
                    style.width = Some(width);
                }
            }
            "height" => {
                if let Some(height) = parse_css_length(value) {
                    style.height = Some(height);
                }
            }
            "text-indent" => {
                if let Some(pt) = parse_length_pt(value) {
                    style.text_indent_pt = Some(pt);
                }
            }
            "line-height" => {
                if let Some(percent) = value.strip_suffix('%') {
                    if let Ok(number) = percent.trim().parse::<f32>() {
                        let factor = number / 100.0;
                        if factor > 0.1 && factor < 5.0 {
                            style.line_height = Some(factor);
                        }
                    }
                } else if let Ok(number) = value.parse::<f32>() {
                    if number > 0.1 && number < 5.0 {
                        style.line_height = Some(number);
                    }
                }
            }
            "vertical-align" => match lower.as_str() {
                "sub" => style.sub = Some(true),
                "super" => style.sup = Some(true),
                _ => {}
            },
            "display" if lower == "none" => {
                style.display_none = true;
            }
            _ => {}
        }
    }
    style
}

/// Parse one compound CSS selector. Descendant/child/sibling combinators and
/// `:visited`/`:hover`/`:active`/structural pseudo-classes are reported as
/// `never_matches` (documented deviation).
fn parse_css_selector(selector: &str) -> HtmlCssSelector {
    let mut out = HtmlCssSelector::default();
    let selector = selector.trim();
    if selector.is_empty() {
        out.never_matches = true;
        return out;
    }
    let lower = selector.to_ascii_lowercase();
    if lower
        .chars()
        .any(|ch| ch.is_whitespace() || matches!(ch, '>' | '+' | '~'))
    {
        out.never_matches = true;
        return out;
    }
    let bytes = lower.as_bytes();
    let mut i = 0;
    if i < bytes.len() && bytes[i] == b'*' {
        i += 1;
    } else if i < bytes.len() && bytes[i].is_ascii_alphabetic() {
        let start = i;
        while i < bytes.len()
            && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'-' | b'_'))
        {
            i += 1;
        }
        out.tag = Some(lower[start..i].to_owned());
    }
    let mut class_like = 0u32;
    while i < bytes.len() {
        match bytes[i] {
            b'.' => {
                i += 1;
                let start = i;
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'-' | b'_'))
                {
                    i += 1;
                }
                if i == start {
                    out.never_matches = true;
                    break;
                }
                out.classes.push(lower[start..i].to_owned());
                class_like += 1;
            }
            b'#' => {
                i += 1;
                let start = i;
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'-' | b'_'))
                {
                    i += 1;
                }
                if i == start {
                    out.never_matches = true;
                    break;
                }
                out.id = Some(lower[start..i].to_owned());
            }
            b':' => {
                i += 1;
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-') {
                    i += 1;
                }
                let pseudo = lower[start..i].to_owned();
                if bytes.get(i) == Some(&b'(') {
                    let mut depth = 0i32;
                    while i < bytes.len() {
                        if bytes[i] == b'(' {
                            depth += 1;
                        } else if bytes[i] == b')' {
                            depth -= 1;
                            if depth == 0 {
                                i += 1;
                                break;
                            }
                        }
                        i += 1;
                    }
                }
                class_like += 1;
                match pseudo.as_str() {
                    "link" => out.link_pseudo = true,
                    _ => out.never_matches = true,
                }
            }
            _ => {
                out.never_matches = true;
                break;
            }
        }
    }
    out.specificity =
        u32::from(out.id.is_some()) * 100 + class_like * 10 + u32::from(out.tag.is_some());
    out
}

/// Parse an in-document CSS stylesheet (the raw text of a `<style>` block):
/// strips `/* … */` comments and Word's `<!--`/`-->` wrappers, skips at-rules
/// (`@font-face`, `@page`, …) and returns one [`HtmlCssRule`] per selector.
pub fn parse_css(css: &str) -> Vec<HtmlCssRule> {
    let mut cleaned = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        cleaned.push_str(&rest[..start]);
        rest = match rest[start + 2..].find("*/") {
            Some(end) => &rest[start + 2 + end + 2..],
            None => "",
        };
    }
    cleaned.push_str(rest);
    let cleaned = cleaned.replace("<!--", " ").replace("-->", " ");
    let bytes = cleaned.as_bytes();
    let len = bytes.len();
    let mut rules = Vec::new();
    let mut i = 0;
    while i < len {
        while i < len && (bytes[i].is_ascii_whitespace() || bytes[i] == b';') {
            i += 1;
        }
        if i >= len {
            break;
        }
        if bytes[i] == b'@' {
            let mut j = i;
            while j < len && bytes[j] != b';' && bytes[j] != b'{' {
                j += 1;
            }
            if j < len && bytes[j] == b'{' {
                let mut depth = 0i32;
                while j < len {
                    if bytes[j] == b'{' {
                        depth += 1;
                    } else if bytes[j] == b'}' {
                        depth -= 1;
                        if depth == 0 {
                            j += 1;
                            break;
                        }
                    }
                    j += 1;
                }
            } else if j < len {
                j += 1;
            }
            i = j;
            continue;
        }
        let selector_start = i;
        while i < len && bytes[i] != b'{' && bytes[i] != b'}' {
            i += 1;
        }
        if i >= len {
            break;
        }
        if bytes[i] == b'}' {
            i += 1;
            continue;
        }
        let selector_text = cleaned[selector_start..i].trim().to_owned();
        i += 1;
        let body_start = i;
        while i < len && bytes[i] != b'}' {
            i += 1;
        }
        let body = cleaned[body_start..i].trim();
        if i < len {
            i += 1;
        }
        if selector_text.is_empty() || body.is_empty() {
            continue;
        }
        let style = parse_inline_style(body);
        for selector in selector_text.split(',') {
            let selector = selector.trim();
            if selector.is_empty() {
                continue;
            }
            rules.push(HtmlCssRule {
                selector: selector.to_owned(),
                compound: parse_css_selector(selector),
                style: style.clone(),
            });
        }
    }
    rules
}

/// Cascade stylesheet rules matching `element` (specificity, then source
/// order) and overlay the element's own inline style/legacy attributes.
pub fn resolve_element_style(rules: &[HtmlCssRule], element: &HtmlElement) -> HtmlStyle {
    let classes: Vec<String> = element
        .attr("class")
        .map(|value| {
            value
                .split_whitespace()
                .map(|class| class.to_ascii_lowercase())
                .collect()
        })
        .unwrap_or_default();
    let id = element.attr("id").map(str::trim);
    let mut matched: Vec<(u32, usize, &HtmlStyle)> = Vec::new();
    for (index, rule) in rules.iter().enumerate() {
        let selector = &rule.compound;
        if selector.never_matches {
            continue;
        }
        if let Some(tag) = &selector.tag {
            if !element.tag.eq_ignore_ascii_case(tag) {
                continue;
            }
        }
        if let Some(selector_id) = &selector.id {
            if !id.is_some_and(|value| value.eq_ignore_ascii_case(selector_id)) {
                continue;
            }
        }
        if !selector
            .classes
            .iter()
            .all(|class| classes.iter().any(|element_class| element_class == class))
        {
            continue;
        }
        if selector.link_pseudo && !(element.tag == "a" && element.attr("href").is_some()) {
            continue;
        }
        matched.push((selector.specificity, index, &rule.style));
    }
    matched.sort_by_key(|(specificity, index, _)| (*specificity, *index));
    let mut style = HtmlStyle::default();
    for (_, _, rule_style) in matched {
        merge_style(&mut style, rule_style);
    }
    merge_style(&mut style, &element.style);
    style
}

fn element_declared_style(tag: &str, attrs: &[(String, String)]) -> HtmlStyle {
    let mut style = HtmlStyle::default();
    let get = |name: &str| {
        attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    match tag {
        "font" => {
            if let Some(color) = get("color").and_then(parse_color) {
                style.color = Some(color);
            }
            if let Some(face) = get("face") {
                let family = clean_font_family(face);
                if !family.is_empty() {
                    style.font_family = Some(family);
                }
            }
            if let Some(size) = get("size").and_then(|s| s.trim().parse::<i32>().ok()) {
                style.font_size_pt = Some(font_tag_size_pt(size));
            }
        }
        "body" | "table" | "tr" | "td" | "th" => {
            if let Some(bg) = get("bgcolor").and_then(parse_color) {
                style.background = Some(bg);
            }
            if let Some(align) = get("align").and_then(parse_align) {
                style.text_align = Some(align);
            }
        }
        _ => {
            if let Some(align) = get("align").and_then(parse_align) {
                style.text_align = Some(align);
            }
        }
    }
    if let Some(css) = get("style") {
        merge_style(&mut style, &parse_inline_style(css));
    }
    style
}

fn is_void_tag(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn is_block_tag(tag: &str) -> bool {
    matches!(
        tag,
        "p" | "div"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "ul"
            | "ol"
            | "li"
            | "table"
            | "thead"
            | "tbody"
            | "tfoot"
            | "tr"
            | "td"
            | "th"
            | "blockquote"
            | "center"
            | "hr"
            | "pre"
            | "address"
            | "article"
            | "aside"
            | "section"
            | "header"
            | "footer"
            | "nav"
            | "main"
            | "figure"
            | "figcaption"
            | "form"
            | "fieldset"
            | "dl"
            | "dt"
            | "dd"
    )
}

fn is_ignored_tag(tag: &str) -> bool {
    matches!(
        tag,
        "head"
            | "title"
            | "style"
            | "script"
            | "meta"
            | "link"
            | "xml"
            | "base"
            | "noscript"
            | "template"
    )
}

fn blocks_closing_p(tag: &str) -> bool {
    matches!(
        tag,
        "address"
            | "article"
            | "aside"
            | "blockquote"
            | "center"
            | "div"
            | "dl"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hr"
            | "main"
            | "nav"
            | "ol"
            | "p"
            | "pre"
            | "section"
            | "table"
            | "ul"
    )
}

fn parse_tag_name(lower: &str, start: usize) -> (String, usize) {
    let bytes = lower.as_bytes();
    let mut end = start;
    while end < bytes.len() {
        let byte = bytes[end];
        if byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'-' | b'_') {
            end += 1;
        } else {
            break;
        }
    }
    (lower[start..end].to_owned(), end)
}

#[derive(Default)]
struct DomBuilder {
    root: Vec<HtmlNode>,
    stack: Vec<HtmlElement>,
}

impl DomBuilder {
    fn push_node(&mut self, node: HtmlNode) {
        if let Some(top) = self.stack.last_mut() {
            top.children.push(node);
        } else {
            self.root.push(node);
        }
    }

    fn close_top(&mut self) {
        if let Some(element) = self.stack.pop() {
            self.push_node(HtmlNode::Element(element));
        }
    }

    fn start_element(&mut self, element: HtmlElement) {
        let tag = element.tag.as_str();
        if blocks_closing_p(tag) && self.stack.last().is_some_and(|top| top.tag == "p") {
            self.close_top();
        }
        match tag {
            "li" => {
                if self
                    .stack
                    .iter()
                    .rev()
                    .any(|open| matches!(open.tag.as_str(), "ul" | "ol"))
                {
                    while let Some(top) = self.stack.last() {
                        if matches!(top.tag.as_str(), "ul" | "ol") {
                            break;
                        }
                        self.close_top();
                    }
                }
            }
            "dt" | "dd" => {
                if self.stack.iter().any(|open| open.tag == "dl") {
                    while let Some(top) = self.stack.last() {
                        if matches!(top.tag.as_str(), "dl" | "dt" | "dd") {
                            if top.tag == "dt" || top.tag == "dd" {
                                self.close_top();
                                break;
                            }
                            break;
                        }
                        self.close_top();
                    }
                }
            }
            "tr" => {
                if self.stack.iter().any(|open| open.tag == "table") {
                    while let Some(top) = self.stack.last() {
                        if matches!(
                            top.tag.as_str(),
                            "table" | "tbody" | "thead" | "tfoot" | "tr"
                        ) {
                            if top.tag == "tr" {
                                self.close_top();
                            }
                            break;
                        }
                        self.close_top();
                    }
                }
            }
            "td" | "th" if self.stack.iter().any(|open| open.tag == "tr") => {
                while let Some(top) = self.stack.last() {
                    if matches!(top.tag.as_str(), "tr" | "table") {
                        break;
                    }
                    self.close_top();
                }
            }
            _ => {}
        }
        self.stack.push(element);
    }

    fn end_tag(&mut self, name: &str) {
        let Some(position) = self
            .stack
            .iter()
            .rposition(|open| open.tag.eq_ignore_ascii_case(name))
        else {
            return;
        };
        while self.stack.len() > position {
            self.close_top();
        }
    }
}

fn extract_body_element(nodes: &mut Vec<HtmlNode>) -> Option<HtmlElement> {
    if let Some(index) = nodes
        .iter()
        .position(|node| matches!(node, HtmlNode::Element(element) if element.tag == "body"))
    {
        if let HtmlNode::Element(body) = nodes.remove(index) {
            return Some(body);
        }
    }
    for node in nodes.iter_mut() {
        if let HtmlNode::Element(element) = node {
            if let Some(body) = extract_body_element(&mut element.children) {
                return Some(body);
            }
        }
    }
    None
}

/// Parse the focused HTML subset into an [`HtmlDocument`] tree. Comments,
/// `<style>`/`<script>`/`<xml>` blocks, doctypes and Word's downlevel-revealed
/// conditional markers (`<![if …]>`, `<![endif]>`) are skipped; text and
/// attributes are entity-decoded; `void` elements and `<p>`/`<li>`/table
/// implicit closes are handled.
pub fn parse_html(html: &str) -> HtmlDocument {
    let lower = html.to_ascii_lowercase();
    let bytes = html.as_bytes();
    let len = bytes.len();
    let mut builder = DomBuilder::default();
    let mut title: Option<String> = None;
    let mut style_rules: Vec<HtmlCssRule> = Vec::new();
    let mut i = 0;
    while i < len {
        if bytes[i] != b'<' {
            let next = html[i..].find('<').map_or(len, |offset| i + offset);
            let text = decode_entities(&html[i..next]);
            if !text.is_empty() {
                builder.push_node(HtmlNode::Text(text));
            }
            i = next;
            continue;
        }
        if html[i..].starts_with("<!--") {
            i = match lower[i + 4..].find("-->") {
                Some(offset) => i + 4 + offset + 3,
                None => len,
            };
            continue;
        }
        if html[i..].starts_with("<!") || html[i..].starts_with("<?") {
            i = match html[i + 2..].find('>') {
                Some(offset) => i + 2 + offset + 1,
                None => len,
            };
            continue;
        }
        if html[i..].starts_with("</") {
            let Some(offset) = html[i + 2..].find('>') else {
                break;
            };
            let (name, _) = parse_tag_name(&lower, i + 2);
            if !name.is_empty() {
                builder.end_tag(&name);
            }
            i = i + 2 + offset + 1;
            continue;
        }
        if i + 1 < len && bytes[i + 1].is_ascii_alphabetic() {
            let (name, mut j) = parse_tag_name(&lower, i + 1);
            let mut attrs: Vec<(String, String)> = Vec::new();
            let mut self_closing = false;
            let mut closed = false;
            while j < len {
                while j < len && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j >= len {
                    break;
                }
                if bytes[j] == b'>' {
                    j += 1;
                    closed = true;
                    break;
                }
                if bytes[j] == b'/' && j + 1 < len && bytes[j + 1] == b'>' {
                    self_closing = true;
                    j += 2;
                    closed = true;
                    break;
                }
                if bytes[j] == b'<' {
                    closed = true;
                    break;
                }
                let name_start = j;
                while j < len
                    && !bytes[j].is_ascii_whitespace()
                    && !matches!(bytes[j], b'=' | b'>' | b'/' | b'<')
                {
                    j += 1;
                }
                let attr_name = lower[name_start..j].to_owned();
                if attr_name.is_empty() {
                    j += 1;
                    continue;
                }
                while j < len && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                let mut value = String::new();
                if j < len && bytes[j] == b'=' {
                    j += 1;
                    while j < len && bytes[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if j < len && (bytes[j] == b'"' || bytes[j] == b'\'') {
                        let quote = bytes[j];
                        j += 1;
                        let value_start = j;
                        while j < len && bytes[j] != quote {
                            j += 1;
                        }
                        value = decode_entities(&html[value_start..j]);
                        if j < len {
                            j += 1;
                        }
                    } else {
                        let value_start = j;
                        while j < len
                            && !bytes[j].is_ascii_whitespace()
                            && !matches!(bytes[j], b'>' | b'<')
                        {
                            j += 1;
                        }
                        value = decode_entities(&html[value_start..j]);
                    }
                }
                if !attrs.iter().any(|(existing, _)| *existing == attr_name) {
                    attrs.push((attr_name, value));
                }
            }
            i = if closed { j } else { len };
            if !self_closing && name == "style" {
                if let Some(offset) = lower[i..].find("</style") {
                    let raw = &html[i..i + offset];
                    style_rules.extend(parse_css(raw));
                    i = match lower[i + offset..].find('>') {
                        Some(gt) => i + offset + gt + 1,
                        None => len,
                    };
                } else {
                    i = len;
                }
                continue;
            }
            if !self_closing && matches!(name.as_str(), "script" | "xmp") {
                let close = format!("</{name}");
                i = match lower[i..].find(&close) {
                    Some(offset) => match lower[i + offset..].find('>') {
                        Some(gt) => i + offset + gt + 1,
                        None => len,
                    },
                    None => len,
                };
                continue;
            }
            if !self_closing && name == "title" {
                if let Some(offset) = lower[i..].find("</title") {
                    let raw = &html[i..i + offset];
                    if title.is_none() {
                        title = Some(decode_entities(raw).trim().to_owned());
                    }
                    i = match lower[i + offset..].find('>') {
                        Some(gt) => i + offset + gt + 1,
                        None => len,
                    };
                } else {
                    i = len;
                }
                continue;
            }
            if !self_closing && name == "xml" {
                i = match lower[i..].find("</xml") {
                    Some(offset) => match lower[i + offset..].find('>') {
                        Some(gt) => i + offset + gt + 1,
                        None => len,
                    },
                    None => len,
                };
                continue;
            }
            let style = element_declared_style(&name, &attrs);
            let element = HtmlElement {
                tag: name.clone(),
                attrs,
                style,
                children: Vec::new(),
            };
            if self_closing || is_void_tag(&name) {
                builder.push_node(HtmlNode::Element(element));
            } else {
                builder.start_element(element);
            }
            continue;
        }
        // A bare '<' that does not start markup is literal text.
        builder.push_node(HtmlNode::Text("<".to_owned()));
        i += 1;
    }
    while !builder.stack.is_empty() {
        builder.close_top();
    }
    let mut doc = HtmlDocument {
        title: title.unwrap_or_default(),
        stylesheet: style_rules,
        ..HtmlDocument::default()
    };
    if let Some(body) = extract_body_element(&mut builder.root) {
        let body_style = resolve_element_style(&doc.stylesheet, &body);
        doc.bgcolor = body
            .attr("bgcolor")
            .and_then(parse_color)
            .or(body_style.background);
        doc.link_color = body.attr("link").and_then(parse_color);
        doc.text_color = body.attr("text").and_then(parse_color);
        doc.body_style = body_style;
        doc.root = body.children;
    } else {
        doc.root = builder.root;
    }
    doc
}

// ---------------------------------------------------------------------------
// Help file lookup
// ---------------------------------------------------------------------------

fn find_entry_ci(dir: &Path, name: &str) -> Option<PathBuf> {
    let exact = dir.join(name);
    if exact.exists() {
        return Some(exact);
    }
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        if file_name
            .to_str()
            .is_some_and(|candidate| candidate.eq_ignore_ascii_case(name))
        {
            return Some(entry.path());
        }
    }
    None
}

/// Resolve `html/<lang>/modtool.htm` (fallback `html/ger/modtool.htm`,
/// `INFOBOX` 68269–68272), case-insensitively (`html/Ger` in the shipped
/// distribution). Returns `Some(path)` only when the file exists.
pub fn help_file_path(resources: &Resources, lang: Lang) -> Option<PathBuf> {
    let modtool_dir = resources.modtool_dir.as_deref()?;
    let html_dir = find_entry_ci(modtool_dir, "html")?;
    for suffix in [lang.suffix(), "ger"] {
        if let Some(dir) = find_entry_ci(&html_dir, suffix) {
            let dir = if dir.is_dir() {
                dir
            } else {
                continue;
            };
            if let Some(file) = find_entry_ci(&dir, "modtool.htm") {
                if file.is_file() {
                    return Some(file);
                }
            }
        }
    }
    None
}

fn expected_help_path(resources: &Resources, lang: Lang) -> PathBuf {
    let base = resources
        .modtool_dir
        .clone()
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("html").join(lang.suffix()).join("modtool.htm")
}

fn fallback_content(reason: &str) -> String {
    format!(
        "Help page not available:\n{reason}\n\nThe original ModTool displayed this page in an embedded Internet Explorer control; the native port renders the shipped help HTML with its built-in styled viewer when the file is present."
    )
}

// ---------------------------------------------------------------------------
// Styled HTML layout engine (pure Rust + GDI text measurement)
// ---------------------------------------------------------------------------

/// What the content view currently shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HtmlContentKind {
    /// No navigation happened yet (blank view).
    Empty,
    /// Styled HTML document rendered by the built-in viewer.
    StyledHtml,
    /// HTML parse produced nothing renderable; plain-text fallback rows.
    PlainText,
    /// Help file missing/unreadable/empty: honest fallback notice.
    Fallback,
}

/// Rectangle in document coordinates (logical px; add the scroll offset to
/// obtain viewport coordinates).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HtmlRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl HtmlRect {
    fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self {
            x,
            y,
            w: w.max(0),
            h: h.max(0),
        }
    }

    pub fn right(&self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
}

/// Target class of an `<a href>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HtmlLinkKind {
    /// `#anchor` link to the same document.
    Anchor,
    /// `http(s)://` or `mailto:` link (opens through [`HtmlPanel::open_website`]).
    External,
    /// Other relative link (rendered underlined, inert in the native viewer).
    Other,
}

/// One rendered link occurrence with its clickable rectangles (one per line
/// fragment, document coordinates).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlLink {
    pub text: String,
    pub href: String,
    pub kind: HtmlLinkKind,
    /// `#name` for [`HtmlLinkKind::Anchor`] links.
    pub anchor: Option<String>,
    pub rects: Vec<HtmlRect>,
}

/// Outcome of resolving an `<img src>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HtmlImageStatus {
    Loaded,
    Missing,
    DecodeError,
    NoSource,
}

/// One rendered `<img>` occurrence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlImage {
    pub src: String,
    pub alt: String,
    pub resolved_path: Option<PathBuf>,
    /// `width` × `height` attributes when both were present.
    pub declared_size: Option<(i32, i32)>,
    /// Natural size of the decoded bitmap.
    pub decoded_size: Option<(u32, u32)>,
    /// Rendered rectangle in document coordinates (after fit-to-width scaling).
    pub rect: HtmlRect,
    pub status: HtmlImageStatus,
    pub error: Option<String>,
}

/// Honest placeholder drawn for a missing/undecodable image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlPlaceholder {
    pub rect: HtmlRect,
    pub text: String,
}

/// Visual heading: an `h1`–`h6` element or a paragraph whose largest run is
/// at least `max(16 pt, 1.3 × base size)` (the shipped Word help page uses
/// 24 pt bold paragraphs for its editor titles and an 18 pt red notice).
#[derive(Debug, Clone, PartialEq)]
pub struct HtmlHeading {
    pub text: String,
    pub size_pt: f32,
    pub bold: bool,
    pub color: Option<u32>,
    /// `Some("h1")`…`Some("h6")` for real heading elements, `None` for visual
    /// headings.
    pub tag: Option<String>,
    pub y: i32,
}

/// Named anchor (`<a name="…">`, `id="…"`) with its document `y` position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlAnchor {
    pub name: String,
    pub y: i32,
}

/// One table cell rectangle and rendered text. `row`/`col` are the starting
/// grid coordinates; `rowspan`/`colspan` are the effective spans (clamped to
/// the table grid).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlTableCell {
    pub row: usize,
    pub col: usize,
    pub rowspan: usize,
    pub colspan: usize,
    pub header: bool,
    pub rect: HtmlRect,
    pub text: String,
}

/// One laid out `<table>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlTable {
    pub rect: HtmlRect,
    pub rows: usize,
    pub cols: usize,
    pub cells: Vec<HtmlTableCell>,
}

/// One styled text fragment of the rendered document.
#[derive(Debug, Clone, PartialEq)]
pub struct HtmlTextRun {
    pub text: String,
    pub face: String,
    pub size_pt: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub color: u32,
    pub background: Option<u32>,
    pub link: Option<usize>,
    pub rect: HtmlRect,
}

#[derive(Debug, Clone)]
struct ImageBitmap {
    width: u32,
    height: u32,
    /// Top-down BGRA, alpha flattened onto the page background.
    bgra: Vec<u8>,
}

impl ImageBitmap {
    fn flatten(width: u32, height: u32, rgba: &[u8], page_bg: u32) -> Self {
        let bg_r = (page_bg >> 16) & 0xFF;
        let bg_g = (page_bg >> 8) & 0xFF;
        let bg_b = page_bg & 0xFF;
        let mut bgra = Vec::with_capacity((width as usize * height as usize * 4).max(4));
        for pixel in rgba.as_chunks::<4>().0 {
            let alpha = u32::from(pixel[3]);
            let inverse = 255 - alpha;
            let blend = |source: u8, backdrop: u32| -> u8 {
                ((u32::from(source) * alpha + backdrop * inverse + 127) / 255).min(255) as u8
            };
            let r = blend(pixel[0], bg_r);
            let g = blend(pixel[1], bg_g);
            let b = blend(pixel[2], bg_b);
            bgra.extend_from_slice(&[b, g, r, 255]);
        }
        Self {
            width,
            height,
            bgra,
        }
    }
}

#[derive(Debug, Clone)]
struct CachedImage {
    resolved_path: Option<PathBuf>,
    decoded_size: Option<(u32, u32)>,
    status: HtmlImageStatus,
    error: Option<String>,
    rgba: Option<(u32, u32, Vec<u8>)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct FontKey {
    face: String,
    px: i32,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
}

impl FontKey {
    fn new(face: &str, px: i32, bold: bool, italic: bool, underline: bool, strike: bool) -> Self {
        Self {
            face: resolve_font_face(face),
            px: px.max(1),
            bold,
            italic,
            underline,
            strike,
        }
    }
}

struct CachedFont {
    handle: HFONT,
    height: i32,
    ascent: i32,
}

struct FontCache {
    dc: HDC,
    dpi: i32,
    fonts: HashMap<FontKey, CachedFont>,
    widths: HashMap<(FontKey, String), i32>,
}

fn approx_text_width(px: i32, text: &str) -> i32 {
    (text.chars().count() as f32 * px.max(1) as f32 * 0.55).ceil() as i32
}

impl FontCache {
    fn new() -> Self {
        let dc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
        let dpi = unsafe {
            let screen = GetDC(std::ptr::null_mut());
            if screen.is_null() {
                96
            } else {
                let dpi = GetDeviceCaps(screen, LOGPIXELSY as i32);
                ReleaseDC(std::ptr::null_mut(), screen);
                if dpi <= 0 { 96 } else { dpi }
            }
        };
        Self {
            dc,
            dpi,
            fonts: HashMap::new(),
            widths: HashMap::new(),
        }
    }

    fn ensure(&mut self, key: &FontKey) -> Option<(HFONT, i32, i32)> {
        if !self.fonts.contains_key(key) {
            if self.dc.is_null() {
                return None;
            }
            let face_wide = wide(&key.face);
            let font = unsafe {
                CreateFontW(
                    -key.px,
                    0,
                    0,
                    0,
                    if key.bold { 700 } else { 400 },
                    u32::from(key.italic),
                    u32::from(key.underline),
                    u32::from(key.strike),
                    1, // DEFAULT_CHARSET
                    0,
                    0,
                    0,
                    0,
                    face_wide.as_ptr(),
                )
            };
            if font.is_null() {
                return None;
            }
            let old = unsafe { SelectObject(self.dc, font as HGDIOBJ) };
            let mut metrics: TEXTMETRICW = unsafe { std::mem::zeroed() };
            let measured = unsafe { GetTextMetricsW(self.dc, &mut metrics) };
            unsafe {
                SelectObject(self.dc, old);
            }
            let height = if measured != 0 && metrics.tmHeight > 0 {
                metrics.tmHeight
            } else {
                (key.px as f32 * 1.25).round() as i32
            };
            let ascent = if measured != 0 && metrics.tmAscent > 0 {
                metrics.tmAscent
            } else {
                key.px
            };
            self.fonts.insert(
                key.clone(),
                CachedFont {
                    handle: font,
                    height,
                    ascent,
                },
            );
        }
        self.fonts
            .get(key)
            .map(|font| (font.handle, font.height, font.ascent))
    }

    fn measure(&mut self, key: &FontKey, text: &str) -> i32 {
        if text.is_empty() {
            return 0;
        }
        let cache_key = (key.clone(), text.to_owned());
        if let Some(width) = self.widths.get(&cache_key) {
            return *width;
        }
        let width = match self.ensure(key) {
            Some((handle, _, _)) => {
                let utf16 = wide(text);
                let old = unsafe { SelectObject(self.dc, handle as HGDIOBJ) };
                let mut size: SIZE = unsafe { std::mem::zeroed() };
                let measured = unsafe {
                    GetTextExtentPoint32W(
                        self.dc,
                        utf16.as_ptr(),
                        (utf16.len() - 1) as i32,
                        &mut size,
                    )
                };
                unsafe {
                    SelectObject(self.dc, old);
                }
                if measured != 0 && size.cx > 0 {
                    size.cx
                } else {
                    approx_text_width(key.px, text)
                }
            }
            None => approx_text_width(key.px, text),
        };
        self.widths.insert(cache_key, width);
        width
    }

    fn metrics(&mut self, key: &FontKey) -> (i32, i32) {
        match self.ensure(key) {
            Some((_, height, ascent)) => (height, ascent),
            None => ((key.px as f32 * 1.25).round() as i32, key.px),
        }
    }
}

impl Drop for FontCache {
    fn drop(&mut self) {
        for (_, font) in self.fonts.drain() {
            unsafe {
                DeleteObject(font.handle as HGDIOBJ);
            }
        }
        if !self.dc.is_null() {
            unsafe {
                DeleteDC(self.dc);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct ComputedStyle {
    face: String,
    size_pt: f32,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    color: u32,
    background: Option<u32>,
    line_height: f32,
    sub: bool,
    sup: bool,
}

impl ComputedStyle {
    fn base(text_color: u32) -> Self {
        Self {
            face: "serif".to_owned(),
            size_pt: 12.0,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            color: text_color,
            background: None,
            line_height: 1.15,
            sub: false,
            sup: false,
        }
    }

    fn apply_declared(&mut self, decl: &HtmlStyle) {
        if let Some(face) = &decl.font_family {
            self.face = face.clone();
        }
        if let Some(size) = decl.font_size_pt {
            if size > 0.0 {
                self.size_pt = size;
            }
        }
        if let Some(value) = decl.bold {
            self.bold = value;
        }
        if let Some(value) = decl.italic {
            self.italic = value;
        }
        if let Some(value) = decl.underline {
            self.underline = value;
        }
        if let Some(value) = decl.strike {
            self.strike = value;
        }
        if let Some(value) = decl.color {
            self.color = value;
        }
        if let Some(value) = decl.background {
            self.background = Some(value);
        }
        if let Some(value) = decl.line_height {
            self.line_height = value;
        }
        if let Some(value) = decl.sub {
            self.sub = value;
            if value {
                self.sup = false;
            }
        }
        if let Some(value) = decl.sup {
            self.sup = value;
            if value {
                self.sub = false;
            }
        }
    }
}

fn compute_child_style(
    parent: &ComputedStyle,
    element: &HtmlElement,
    declared: &HtmlStyle,
    link_color: u32,
) -> ComputedStyle {
    let mut style = parent.clone();
    let tag = element.tag.as_str();
    match tag {
        "small" => style.size_pt = (style.size_pt * 0.83).max(1.0),
        "big" => style.size_pt = (style.size_pt * 1.2).max(1.0),
        "code" | "tt" | "kbd" | "samp" => style.face = "Courier New".to_owned(),
        _ => {}
    }
    match tag {
        "b" | "strong" => style.bold = true,
        "i" | "em" | "cite" | "var" | "dfn" => style.italic = true,
        "u" | "ins" => style.underline = true,
        "s" | "strike" | "del" => style.strike = true,
        "sub" => {
            style.sub = true;
            style.sup = false;
        }
        "sup" => {
            style.sup = true;
            style.sub = false;
        }
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            style.bold = true;
            style.size_pt = match tag {
                "h1" => 24.0,
                "h2" => 18.0,
                "h3" => 14.0,
                "h4" => 12.0,
                "h5" => 10.0,
                _ => 9.0,
            };
        }
        "th" => style.bold = true,
        _ => {}
    }
    style.apply_declared(declared);
    if tag == "a" && element.attr("href").is_some() {
        if declared.color.is_none() {
            style.color = link_color;
        }
        if declared.underline.is_none() {
            style.underline = true;
        }
    }
    style
}

fn font_key(style: &ComputedStyle, dpi: i32) -> FontKey {
    let mut px = ((style.size_pt * dpi as f32) / 72.0).round() as i32;
    px = px.max(1);
    if style.sub || style.sup {
        px = ((px as f32) * 0.75).round().max(1.0) as i32;
    }
    FontKey::new(
        &style.face,
        px,
        style.bold,
        style.italic,
        style.underline,
        style.strike,
    )
}

fn pt_to_px(pt: f32, dpi: i32) -> i32 {
    (pt * dpi as f32 / 72.0).round() as i32
}

fn parse_attr_px(value: Option<&str>) -> Option<i32> {
    let value = value?.trim().trim_end_matches("px").trim();
    value.parse::<i32>().ok()
}

fn percent_decode_path(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(value) = u8::from_str_radix(hex, 16) {
                    out.push(value);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn resolve_image_path(
    src: &str,
    html_path: Option<&Path>,
    resources: &Resources,
) -> Option<PathBuf> {
    let raw = src.trim();
    if raw.is_empty() {
        return None;
    }
    let cleaned = raw.split(['?', '#']).next().unwrap_or(raw);
    let decoded = percent_decode_path(cleaned).replace('\\', "/");
    let relative = Path::new(&decoded);
    if relative.is_absolute() && relative.is_file() {
        return Some(relative.to_path_buf());
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(parent) = html_path.and_then(Path::parent) {
        candidates.push(parent.join(&decoded));
        if let Some(html_dir) = parent.parent() {
            candidates.push(html_dir.join(&decoded));
        }
    }
    if let Some(dir) = &resources.modtool_dir {
        candidates.push(dir.join("html").join(&decoded));
        candidates.push(dir.join("res").join(&decoded));
        candidates.push(dir.join(&decoded));
    }
    if let Some(dir) = &resources.res_dir {
        candidates.push(dir.join(&decoded));
    }
    for candidate in &candidates {
        if candidate.is_file() {
            return Some(candidate.clone());
        }
    }
    if let Some(name) = relative.file_name().and_then(|name| name.to_str()) {
        if let Some(parent) = html_path.and_then(Path::parent) {
            if let Some(found) = find_entry_ci(parent, name) {
                if found.is_file() {
                    return Some(found);
                }
            }
        }
        if let Some(found) = resources.res_file(name) {
            if found.is_file() {
                return Some(found);
            }
        }
    }
    None
}

fn decode_raster_rgba(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let reader = image::ImageReader::open(path)
        .map_err(|error| format!("cannot open {}: {error}", path.display()))?
        .with_guessed_format()
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let decoded = reader
        .decode()
        .map_err(|error| format!("cannot decode {}: {error}", path.display()))?;
    let width = decoded.width();
    let height = decoded.height();
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return Err(format!("unsupported image size {width}x{height}"));
    }
    let rgba = decoded.to_rgba8();
    Ok((width, height, rgba.into_raw()))
}

fn load_cached_image(src: &str, html_path: Option<&Path>, resources: &Resources) -> CachedImage {
    let Some(path) = resolve_image_path(src, html_path, resources) else {
        return CachedImage {
            resolved_path: None,
            decoded_size: None,
            status: if src.trim().is_empty() {
                HtmlImageStatus::NoSource
            } else {
                HtmlImageStatus::Missing
            },
            error: Some(format!("image not found: {src}")),
            rgba: None,
        };
    };
    match decode_raster_rgba(&path) {
        Ok((width, height, rgba)) => CachedImage {
            resolved_path: Some(path),
            decoded_size: Some((width, height)),
            status: HtmlImageStatus::Loaded,
            error: None,
            rgba: Some((width, height, rgba)),
        },
        Err(error) => CachedImage {
            resolved_path: Some(path),
            decoded_size: None,
            status: HtmlImageStatus::DecodeError,
            error: Some(error),
            rgba: None,
        },
    }
}

#[derive(Debug)]
enum DrawOp {
    Fill {
        rect: HtmlRect,
        color: u32,
    },
    Border {
        rect: HtmlRect,
        color: u32,
        width: i32,
    },
    Image {
        rect: HtmlRect,
        image: usize,
    },
    Placeholder {
        rect: HtmlRect,
        text: String,
    },
    Text {
        x: i32,
        y: i32,
        text: String,
        font: FontKey,
        color: u32,
        background: Option<u32>,
        link: Option<usize>,
        line_top: i32,
        line_h: i32,
        width: i32,
    },
}

#[derive(Debug, Default)]
struct DocumentLayout {
    width: i32,
    content_width: i32,
    content_height: i32,
    page_bg: u32,
    ops: Vec<DrawOp>,
    links: Vec<HtmlLink>,
    anchors: Vec<HtmlAnchor>,
    headings: Vec<HtmlHeading>,
    images: Vec<HtmlImage>,
    placeholders: Vec<HtmlPlaceholder>,
    tables: Vec<HtmlTable>,
    image_pixels: Vec<Option<ImageBitmap>>,
    lines_text: Vec<String>,
}

impl DocumentLayout {
    fn plain_text(&self) -> String {
        self.lines_text.join("\n")
    }
}

#[derive(Debug, Clone, Copy)]
struct FloatBox {
    #[allow(dead_code)]
    x: i32,
    right: i32,
    top: i32,
    bottom: i32,
}

struct FlowCtx {
    left: i32,
    right: i32,
    y: i32,
    float_box: Option<FloatBox>,
}

#[derive(Debug, Clone)]
struct ImagePlacement {
    image_index: usize,
    w: i32,
    h: i32,
    align_left: bool,
    hspace: i32,
    vspace: i32,
    link: Option<usize>,
}

#[derive(Debug, Clone)]
enum InlinePiece {
    Text {
        text: String,
        style: ComputedStyle,
        link: Option<usize>,
        preserve_ws: bool,
    },
    Break,
    Image(ImagePlacement),
}

#[derive(Debug, Clone)]
struct LineSeg {
    x: i32,
    text: String,
    style: ComputedStyle,
    font: FontKey,
    link: Option<usize>,
    width: i32,
}

#[derive(Debug, Clone)]
struct PlacedImageRel {
    x: i32,
    w: i32,
    h: i32,
    image: usize,
    link: Option<usize>,
}

#[derive(Debug, Default)]
struct ParagraphLineState {
    segs: Vec<LineSeg>,
    images: Vec<PlacedImageRel>,
    used: i32,
    max_px: i32,
    /// Largest inline line-height contribution (`ceil(px × line-height)`).
    line_height_px: i32,
    max_image_h: i32,
    max_size: f32,
    max_bold: bool,
    max_color: Option<u32>,
    line_top: i32,
}

impl ParagraphLineState {
    fn new(line_top: i32) -> Self {
        Self {
            line_top,
            ..Self::default()
        }
    }

    fn has_content(&self) -> bool {
        !self.segs.is_empty() || !self.images.is_empty()
    }
}

#[derive(Debug, Default)]
struct ParagraphStats {
    max_size: f32,
    max_bold: bool,
    max_color: Option<u32>,
    text: String,
}

struct ParagraphCtx {
    align: HtmlTextAlign,
    base_line_height: f32,
    fallback_px: i32,
    para_left: i32,
    para_right: i32,
    first_indent: i32,
    stats: ParagraphStats,
}

struct LayoutEngine<'a> {
    fonts: &'a mut FontCache,
    image_cache: &'a mut HashMap<String, CachedImage>,
    html_path: Option<&'a Path>,
    resources: &'a Resources,
    rules: &'a [HtmlCssRule],
    dpi: i32,
    page_bg: u32,
    link_color: u32,
    heading_threshold: f32,
    layout: DocumentLayout,
}

fn segment_line_height(style: &ComputedStyle, dpi: i32) -> i32 {
    let natural_px = ((style.size_pt * dpi as f32) / 72.0).round().max(1.0);
    ((natural_px * style.line_height).ceil() as i32).max(1)
}

fn resolve_length_px(length: HtmlLength, base: i32) -> i32 {
    match length {
        HtmlLength::Px(value) => value.round() as i32,
        HtmlLength::Percent(percent) => ((base.max(0) as f32) * percent / 100.0).round() as i32,
    }
}

/// Insert background fill and CSS border operations for a block/container box
/// at `op_start` so they paint underneath the content operations.
fn insert_box_decoration(
    ops: &mut Vec<DrawOp>,
    op_start: usize,
    rect: HtmlRect,
    decl: &HtmlStyle,
    dpi: i32,
) -> (Option<usize>, Option<usize>) {
    let mut fill_index = None;
    let mut border_index = None;
    let mut insert_at = op_start.min(ops.len());
    if let Some(color) = decl.background {
        if rect.w > 0 && rect.h > 0 {
            ops.insert(insert_at, DrawOp::Fill { rect, color });
            fill_index = Some(insert_at);
            insert_at += 1;
        }
    }
    let border_width = pt_to_px(decl.border_width_pt.unwrap_or(0.0), dpi).max(0);
    if border_width > 0 && rect.w > 0 && rect.h > 0 {
        let color = decl.border_color.unwrap_or(0x80_8080);
        ops.insert(
            insert_at,
            DrawOp::Border {
                rect,
                color,
                width: border_width,
            },
        );
        border_index = Some(insert_at);
    }
    (fill_index, border_index)
}

fn update_op_rect(ops: &mut [DrawOp], index: usize, rect: HtmlRect) {
    match ops.get_mut(index) {
        Some(DrawOp::Fill { rect: stored, .. }) | Some(DrawOp::Border { rect: stored, .. }) => {
            *stored = rect;
        }
        _ => {}
    }
}

fn fit_image_size(w: i32, h: i32, available: i32) -> (i32, i32) {
    let available = available.max(16);
    let (w, h) = (w.max(1), h.max(1));
    if w <= available {
        (w, h)
    } else {
        let scale = available as f32 / w as f32;
        (
            (available).max(1),
            ((h as f32 * scale).round() as i32).max(1),
        )
    }
}

fn open_paragraph_line(
    line: &mut ParagraphLineState,
    flow: &mut FlowCtx,
    ctx: &ParagraphCtx,
    is_first: bool,
) -> (i32, i32) {
    let base_left = (if is_first {
        ctx.para_left + ctx.first_indent
    } else {
        ctx.para_left
    })
    .max(2);
    loop {
        if let Some(float) = flow.float_box {
            if flow.y >= float.bottom {
                flow.float_box = None;
            } else {
                let left = base_left.max(float.right);
                if ctx.para_right - left >= 60 {
                    line.line_top = flow.y;
                    return (left, ctx.para_right);
                }
                flow.y = float.bottom;
                flow.float_box = None;
                continue;
            }
        }
        break;
    }
    line.line_top = flow.y;
    (base_left, ctx.para_right)
}

fn push_line_segment(
    line: &mut ParagraphLineState,
    text: &str,
    style: &ComputedStyle,
    font: &FontKey,
    link: Option<usize>,
    width: i32,
    dpi: i32,
) {
    if text.is_empty() {
        return;
    }
    let line_height = segment_line_height(style, dpi);
    if let Some(last) = line.segs.last_mut() {
        if last.link == link && last.style == *style && last.font == *font {
            last.text.push_str(text);
            last.width += width;
            line.used += width;
            line.max_px = line.max_px.max(font.px);
            line.line_height_px = line.line_height_px.max(line_height);
            if style.size_pt > line.max_size + 0.01 {
                line.max_size = style.size_pt;
                line.max_bold = style.bold;
                line.max_color = Some(style.color);
            } else if (style.size_pt - line.max_size).abs() <= 0.01 {
                line.max_bold |= style.bold;
                if line.max_color.is_none() {
                    line.max_color = Some(style.color);
                }
            }
            return;
        }
    }
    line.segs.push(LineSeg {
        x: line.used,
        text: text.to_owned(),
        style: style.clone(),
        font: font.clone(),
        link,
        width,
    });
    line.used += width;
    line.max_px = line.max_px.max(font.px);
    line.line_height_px = line.line_height_px.max(line_height);
    if style.size_pt > line.max_size + 0.01 {
        line.max_size = style.size_pt;
        line.max_bold = style.bold;
        line.max_color = Some(style.color);
    } else if (style.size_pt - line.max_size).abs() <= 0.01 {
        line.max_bold |= style.bold;
        if line.max_color.is_none() {
            line.max_color = Some(style.color);
        }
    }
}

enum TextToken {
    Space,
    Word(String),
    LineBreak,
}

fn tokenize_text(text: &str, preserve_ws: bool) -> Vec<TextToken> {
    let mut tokens = Vec::new();
    if preserve_ws {
        let mut current = String::new();
        for ch in text.chars() {
            if ch == '\n' {
                if !current.is_empty() {
                    tokens.push(TextToken::Word(std::mem::take(&mut current)));
                }
                tokens.push(TextToken::LineBreak);
            } else if ch == '\r' {
                continue;
            } else {
                current.push(ch);
            }
        }
        if !current.is_empty() {
            tokens.push(TextToken::Word(current));
        }
        return tokens;
    }
    let mut current = String::new();
    let mut in_space = false;
    for ch in text.chars() {
        let collapsible = matches!(ch, ' ' | '\t' | '\r' | '\n' | '\u{000C}');
        if collapsible {
            if !current.is_empty() {
                tokens.push(TextToken::Word(std::mem::take(&mut current)));
            }
            if !in_space {
                tokens.push(TextToken::Space);
                in_space = true;
            }
        } else {
            in_space = false;
            current.push(ch);
        }
    }
    if !current.is_empty() {
        tokens.push(TextToken::Word(current));
    }
    tokens
}

fn classify_href(href: &str) -> (HtmlLinkKind, Option<String>) {
    let href = href.trim();
    if let Some(anchor) = href.strip_prefix('#') {
        let anchor = anchor.trim();
        return (HtmlLinkKind::Anchor, Some(format!("#{anchor}")));
    }
    let lower = href.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
    {
        return (HtmlLinkKind::External, None);
    }
    (HtmlLinkKind::Other, None)
}

fn collect_table_rows<'a>(nodes: &'a [HtmlNode], rows: &mut Vec<Vec<&'a HtmlElement>>) {
    for node in nodes {
        let Some(element) = node.as_element() else {
            continue;
        };
        match element.tag.as_str() {
            "tr" => {
                let cells: Vec<&HtmlElement> = element
                    .children
                    .iter()
                    .filter_map(HtmlNode::as_element)
                    .filter(|cell| cell.tag == "td" || cell.tag == "th")
                    .collect();
                rows.push(cells);
            }
            "thead" | "tbody" | "tfoot" => collect_table_rows(&element.children, rows),
            _ => {}
        }
    }
}

impl<'a> LayoutEngine<'a> {
    /// Stylesheet + inline/legacy declarations of one element.
    fn declared(&self, element: &HtmlElement) -> HtmlStyle {
        resolve_element_style(self.rules, element)
    }

    fn begin_link(&mut self, href: &str) -> usize {
        let href = href.trim();
        let (kind, anchor) = classify_href(href);
        let index = self.layout.links.len();
        self.layout.links.push(HtmlLink {
            text: String::new(),
            href: href.to_owned(),
            kind,
            anchor,
            rects: Vec::new(),
        });
        index
    }

    fn collect_inline(
        &mut self,
        node: &HtmlNode,
        parent_style: &ComputedStyle,
        link: Option<usize>,
        preserve_ws: bool,
        out: &mut Vec<InlinePiece>,
        anchors: &mut Vec<String>,
    ) {
        match node {
            HtmlNode::Text(text) => {
                if !text.is_empty() {
                    out.push(InlinePiece::Text {
                        text: text.clone(),
                        style: parent_style.clone(),
                        link,
                        preserve_ws,
                    });
                }
            }
            HtmlNode::Element(element) => {
                if is_ignored_tag(&element.tag) {
                    return;
                }
                let declared = self.declared(element);
                if declared.display_none {
                    return;
                }
                if element.tag == "a" {
                    if let Some(name) = element.attr("name") {
                        let name = name.trim();
                        if !name.is_empty() {
                            anchors.push(name.to_owned());
                        }
                    }
                }
                if let Some(id) = element.attr("id") {
                    let id = id.trim();
                    if !id.is_empty() && element.tag != "img" {
                        anchors.push(id.to_owned());
                    }
                }
                if element.tag == "br" {
                    out.push(InlinePiece::Break);
                    return;
                }
                if element.tag == "img" {
                    self.collect_image(element, link, out);
                    return;
                }
                let style = compute_child_style(parent_style, element, &declared, self.link_color);
                let mut child_link = link;
                if element.tag == "a" {
                    if let Some(href) = element.attr("href") {
                        let href = href.trim();
                        if !href.is_empty() {
                            child_link = Some(self.begin_link(href));
                        }
                    }
                }
                let child_preserve = preserve_ws || element.tag == "pre";
                for child in &element.children {
                    self.collect_inline(child, &style, child_link, child_preserve, out, anchors);
                }
            }
        }
    }

    fn collect_image(
        &mut self,
        element: &HtmlElement,
        link: Option<usize>,
        out: &mut Vec<InlinePiece>,
    ) {
        let declared = self.declared(element);
        let src = element.attr("src").unwrap_or("").trim().to_owned();
        let alt = element.attr("alt").unwrap_or("").to_owned();
        let css_px = |length: Option<HtmlLength>| match length {
            Some(HtmlLength::Px(value)) => Some(value.round() as i32),
            _ => None,
        };
        let width_attr = parse_attr_px(element.attr("width")).or_else(|| css_px(declared.width));
        let height_attr = parse_attr_px(element.attr("height")).or_else(|| css_px(declared.height));
        if !src.is_empty() && !self.image_cache.contains_key(&src) {
            let cached = load_cached_image(&src, self.html_path, self.resources);
            self.image_cache.insert(src.clone(), cached);
        }
        let cached = if src.is_empty() {
            None
        } else {
            self.image_cache.get(&src)
        };
        let (status, resolved_path, decoded_size, error, pixels) = match cached {
            Some(cached) => {
                let pixels = cached
                    .rgba
                    .as_ref()
                    .map(|(w, h, rgba)| ImageBitmap::flatten(*w, *h, rgba, self.page_bg));
                (
                    cached.status,
                    cached.resolved_path.clone(),
                    cached.decoded_size,
                    cached.error.clone(),
                    pixels,
                )
            }
            None => (
                HtmlImageStatus::NoSource,
                None,
                None,
                Some("missing img src".to_owned()),
                None,
            ),
        };
        let natural = decoded_size.map(|(w, h)| (w as i32, h as i32));
        let (mut w, mut h) = match (width_attr, height_attr) {
            (Some(w), Some(h)) => (w, h),
            (Some(w), None) => {
                let h = natural
                    .map(|(nw, nh)| {
                        if nw > 0 {
                            ((nh as f32) * (w as f32) / nw as f32).round() as i32
                        } else {
                            (w * 3 / 4).max(24)
                        }
                    })
                    .unwrap_or((w * 3 / 4).max(24));
                (w, h)
            }
            (None, Some(h)) => {
                let w = natural
                    .map(|(nw, nh)| {
                        if nh > 0 {
                            ((nw as f32) * (h as f32) / nh as f32).round() as i32
                        } else {
                            (h * 4 / 3).max(48)
                        }
                    })
                    .unwrap_or((h * 4 / 3).max(48));
                (w, h)
            }
            (None, None) => match natural {
                Some((nw, nh)) => (nw, nh),
                None => (160, 24),
            },
        };
        w = w.max(1);
        h = h.max(1);
        let image_index = self.layout.images.len();
        self.layout.image_pixels.push(pixels);
        self.layout.images.push(HtmlImage {
            src: src.clone(),
            alt,
            resolved_path,
            declared_size: width_attr.zip(height_attr),
            decoded_size,
            rect: HtmlRect::default(),
            status,
            error,
        });
        let align_left = element
            .attr("align")
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("left"));
        let hspace = parse_attr_px(element.attr("hspace")).unwrap_or(0).max(0);
        let vspace = parse_attr_px(element.attr("vspace")).unwrap_or(0).max(0);
        out.push(InlinePiece::Image(ImagePlacement {
            image_index,
            w,
            h,
            align_left,
            hspace,
            vspace,
            link,
        }));
    }

    fn emit_image_op(&mut self, image_index: usize, rect: HtmlRect, link: Option<usize>) {
        if let Some(image) = self.layout.images.get_mut(image_index) {
            image.rect = rect;
        }
        let placeholder_text = match self.layout.images.get(image_index) {
            Some(image) => match image.status {
                HtmlImageStatus::Loaded => None,
                HtmlImageStatus::Missing | HtmlImageStatus::NoSource => {
                    Some(if image.alt.is_empty() {
                        format!("[Image not available: {}]", image.src)
                    } else {
                        format!("[Image not available: {}]", image.alt)
                    })
                }
                HtmlImageStatus::DecodeError => Some(if image.alt.is_empty() {
                    format!("[Image cannot be decoded: {}]", image.src)
                } else {
                    format!("[Image cannot be decoded: {}]", image.alt)
                }),
            },
            None => None,
        };
        if let Some(text) = placeholder_text {
            self.layout.placeholders.push(HtmlPlaceholder {
                rect,
                text: text.clone(),
            });
            self.layout.ops.push(DrawOp::Placeholder { rect, text });
        } else {
            self.layout.ops.push(DrawOp::Image {
                rect,
                image: image_index,
            });
        }
        if let Some(link_index) = link {
            if let Some(link) = self.layout.links.get_mut(link_index) {
                link.rects.push(rect);
            }
        }
    }

    fn layout_flow(
        &mut self,
        nodes: &[HtmlNode],
        parent_style: &ComputedStyle,
        flow: &mut FlowCtx,
        inherited_align: Option<HtmlTextAlign>,
    ) {
        let mut inline_nodes: Vec<&HtmlNode> = Vec::new();
        for node in nodes {
            match node {
                HtmlNode::Element(element) if is_ignored_tag(&element.tag) => continue,
                HtmlNode::Element(element) if is_block_tag(&element.tag) => {
                    self.flush_inline(&inline_nodes, parent_style, flow, inherited_align);
                    inline_nodes.clear();
                    self.layout_block(element, parent_style, flow, inherited_align);
                }
                _ => inline_nodes.push(node),
            }
        }
        self.flush_inline(&inline_nodes, parent_style, flow, inherited_align);
    }

    fn flush_inline(
        &mut self,
        nodes: &[&HtmlNode],
        parent_style: &ComputedStyle,
        flow: &mut FlowCtx,
        inherited_align: Option<HtmlTextAlign>,
    ) {
        if nodes.is_empty() {
            return;
        }
        let blank = nodes.iter().all(|node| match node {
            HtmlNode::Text(text) => text
                .chars()
                .all(|ch| matches!(ch, ' ' | '\t' | '\r' | '\n' | '\u{000C}')),
            HtmlNode::Element(_) => false,
        });
        if blank {
            return;
        }
        self.layout_paragraph(
            nodes,
            parent_style,
            None,
            flow,
            Some("div"),
            inherited_align,
            None,
        );
    }

    fn layout_block(
        &mut self,
        element: &HtmlElement,
        parent_style: &ComputedStyle,
        flow: &mut FlowCtx,
        inherited_align: Option<HtmlTextAlign>,
    ) {
        if is_ignored_tag(&element.tag) {
            return;
        }
        let declared = self.declared(element);
        if declared.display_none {
            return;
        }
        if let Some(id) = element.attr("id") {
            let id = id.trim();
            if !id.is_empty() && element.tag != "a" {
                self.layout.anchors.push(HtmlAnchor {
                    name: id.to_owned(),
                    y: flow.y,
                });
            }
        }
        let style = compute_child_style(parent_style, element, &declared, self.link_color);
        match element.tag.as_str() {
            "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "pre" | "address" | "dt" | "dd"
            | "figcaption" => {
                let children: Vec<&HtmlNode> = element.children.iter().collect();
                let tag = element.tag.clone();
                self.layout_paragraph(
                    &children,
                    &style,
                    Some(element),
                    flow,
                    Some(&tag),
                    inherited_align,
                    None,
                );
            }
            "ul" | "ol" => {
                let ordered = element.tag == "ol";
                self.layout_list(element, &style, flow, inherited_align, ordered);
            }
            "li" => {
                let children: Vec<&HtmlNode> = element.children.iter().collect();
                self.layout_paragraph(
                    &children,
                    &style,
                    Some(element),
                    flow,
                    Some("li"),
                    inherited_align,
                    Some("•"),
                );
            }
            "table" => self.layout_table(element, &style, flow),
            "hr" => self.layout_hr(element, flow),
            "tr" | "td" | "th" | "thead" | "tbody" | "tfoot" => {
                self.layout_flow(&element.children, &style, flow, inherited_align);
            }
            _ => self.layout_container(element, &style, flow, inherited_align),
        }
    }

    fn layout_container(
        &mut self,
        element: &HtmlElement,
        style: &ComputedStyle,
        flow: &mut FlowCtx,
        inherited_align: Option<HtmlTextAlign>,
    ) {
        let tag = element.tag.as_str();
        let declared = self.declared(element);
        let decl = &declared;
        let has_block_children = element.children.iter().any(|node| {
            matches!(node, HtmlNode::Element(child) if is_block_tag(&child.tag) && !is_ignored_tag(&child.tag))
        });
        if !has_block_children && !matches!(tag, "blockquote" | "center" | "figure") {
            let children: Vec<&HtmlNode> = element.children.iter().collect();
            self.layout_paragraph(
                &children,
                style,
                Some(element),
                flow,
                Some("div"),
                inherited_align,
                None,
            );
            return;
        }
        let old_left = flow.left;
        let old_right = flow.right;
        let mut extra_left = pt_to_px(decl.margin_left_pt.unwrap_or(0.0), self.dpi).max(0);
        if matches!(tag, "blockquote" | "figure") {
            extra_left += 24;
        }
        let top = if matches!(tag, "blockquote" | "figure") {
            8
        } else {
            pt_to_px(decl.margin_top_pt.unwrap_or(0.0), self.dpi).max(0)
        };
        let padding_left = pt_to_px(decl.padding_left_pt.unwrap_or(0.0), self.dpi).max(0);
        let padding_right = pt_to_px(decl.padding_right_pt.unwrap_or(0.0), self.dpi).max(0);
        let padding_top = pt_to_px(decl.padding_top_pt.unwrap_or(0.0), self.dpi).max(0);
        let padding_bottom = pt_to_px(decl.padding_bottom_pt.unwrap_or(0.0), self.dpi).max(0);
        flow.y += top;
        let box_left = old_left + extra_left;
        let box_top = flow.y;
        let op_start = self.layout.ops.len();
        let mut box_right =
            old_right - pt_to_px(decl.margin_right_pt.unwrap_or(0.0), self.dpi).max(0);
        if let Some(width) = decl.width {
            let available = (old_right - box_left).max(20);
            let requested = resolve_length_px(width, available).max(20);
            box_right = box_right.min(box_left + requested);
        }
        flow.y += padding_top;
        flow.left = box_left + padding_left;
        flow.right = (box_right - padding_right).max(flow.left + 20);
        let align = if tag == "center" {
            Some(decl.text_align.unwrap_or(HtmlTextAlign::Center))
        } else {
            decl.text_align.or(inherited_align)
        };
        self.layout_flow(&element.children, style, flow, align);
        flow.left = old_left;
        flow.right = old_right;
        let content_bottom = flow
            .y
            .max(flow.float_box.map(|float| float.bottom).unwrap_or(flow.y));
        let box_rect = HtmlRect::new(
            box_left,
            box_top,
            (box_right - box_left).max(1),
            (content_bottom - box_top + padding_bottom).max(1),
        );
        insert_box_decoration(&mut self.layout.ops, op_start, box_rect, decl, self.dpi);
        flow.y = box_top + box_rect.h;
        if matches!(tag, "blockquote" | "figure") {
            flow.y += 8;
        }
        if let Some(bottom) = decl.margin_bottom_pt {
            flow.y += pt_to_px(bottom, self.dpi).max(0);
        }
    }

    fn layout_list(
        &mut self,
        element: &HtmlElement,
        style: &ComputedStyle,
        flow: &mut FlowCtx,
        inherited_align: Option<HtmlTextAlign>,
        ordered: bool,
    ) {
        let list_decl = self.declared(element);
        if list_decl.display_none {
            return;
        }
        flow.y += pt_to_px(list_decl.margin_top_pt.unwrap_or(0.0), self.dpi).max(0);
        let old_left = flow.left;
        flow.left = old_left + pt_to_px(list_decl.margin_left_pt.unwrap_or(0.0), self.dpi).max(0);
        let mut number = 1;
        for child in &element.children {
            let Some(item) = child.as_element() else {
                continue;
            };
            match item.tag.as_str() {
                "li" => {
                    let li_decl = self.declared(item);
                    let li_style = compute_child_style(style, item, &li_decl, self.link_color);
                    let marker = if ordered {
                        format!("{number}.")
                    } else {
                        "•".to_owned()
                    };
                    number += 1;
                    let has_block = item.children.iter().any(|node| {
                        matches!(node, HtmlNode::Element(child) if is_block_tag(&child.tag) && !is_ignored_tag(&child.tag))
                    });
                    if !has_block {
                        let children: Vec<&HtmlNode> = item.children.iter().collect();
                        self.layout_paragraph(
                            &children,
                            &li_style,
                            Some(item),
                            flow,
                            Some("li"),
                            inherited_align,
                            Some(&marker),
                        );
                    } else {
                        let mut pending: Vec<&HtmlNode> = Vec::new();
                        let mut first = true;
                        for node in &item.children {
                            let is_block = matches!(node, HtmlNode::Element(child) if is_block_tag(&child.tag) && !is_ignored_tag(&child.tag));
                            if is_block {
                                if !pending.is_empty() || first {
                                    let marker_ref =
                                        if first { Some(marker.as_str()) } else { None };
                                    self.layout_paragraph(
                                        &pending,
                                        &li_style,
                                        Some(item),
                                        flow,
                                        Some("li"),
                                        inherited_align,
                                        marker_ref,
                                    );
                                    pending.clear();
                                    first = false;
                                }
                                if let HtmlNode::Element(child) = node {
                                    let saved = flow.left;
                                    flow.left += 16;
                                    self.layout_block(child, &li_style, flow, inherited_align);
                                    flow.left = saved;
                                }
                            } else {
                                pending.push(node);
                            }
                        }
                        if !pending.is_empty() {
                            let marker_ref = if first { Some(marker.as_str()) } else { None };
                            self.layout_paragraph(
                                &pending,
                                &li_style,
                                Some(item),
                                flow,
                                Some("li"),
                                inherited_align,
                                marker_ref,
                            );
                        }
                    }
                }
                "ul" | "ol" => {
                    let saved = flow.left;
                    flow.left += 16;
                    self.layout_block(item, style, flow, inherited_align);
                    flow.left = saved;
                }
                _ => {}
            }
        }
        flow.left = old_left;
        flow.y += pt_to_px(list_decl.margin_bottom_pt.unwrap_or(0.0), self.dpi).max(0);
    }

    fn layout_hr(&mut self, element: &HtmlElement, flow: &mut FlowCtx) {
        let declared = self.declared(element);
        if declared.display_none {
            return;
        }
        flow.y += 8;
        let available = (flow.right - flow.left).max(1);
        let width = match element
            .attr("width")
            .and_then(parse_css_length)
            .or(declared.width)
        {
            Some(length) => resolve_length_px(length, available).clamp(1, available.max(1)),
            None => available,
        };
        let width = width.max(1);
        let align = element
            .attr("align")
            .and_then(parse_align)
            .or(declared.text_align);
        let left = match align {
            Some(HtmlTextAlign::Center) => flow.left + (available - width) / 2,
            Some(HtmlTextAlign::Right) => flow.right - width,
            _ => flow.left,
        };
        let thickness = parse_attr_px(element.attr("size"))
            .or_else(|| match declared.height {
                Some(HtmlLength::Px(value)) => Some(value.round() as i32),
                _ => None,
            })
            .unwrap_or(2)
            .clamp(1, 32);
        let color = declared.background.unwrap_or(0x80_8080);
        self.layout.ops.push(DrawOp::Fill {
            rect: HtmlRect::new(left, flow.y, width, thickness),
            color,
        });
        flow.y += thickness + 8;
    }

    fn layout_table(
        &mut self,
        element: &HtmlElement,
        parent_style: &ComputedStyle,
        flow: &mut FlowCtx,
    ) {
        let table_decl = self.declared(element);
        if table_decl.display_none {
            return;
        }
        let mut rows: Vec<Vec<&HtmlElement>> = Vec::new();
        collect_table_rows(&element.children, &mut rows);
        rows.retain(|row| !row.is_empty());
        if rows.is_empty() {
            let style = compute_child_style(parent_style, element, &table_decl, self.link_color);
            self.layout_flow(&element.children, &style, flow, None);
            return;
        }
        flow.y += pt_to_px(table_decl.margin_top_pt.unwrap_or(0.0), self.dpi).max(0);
        let table_left = flow.left;
        let available = (flow.right - flow.left).max(60);
        let attr_width = element.attr("width").and_then(|value| {
            let value = value.trim();
            if let Some(percent) = value.strip_suffix('%') {
                percent.trim().parse::<f32>().ok().map(HtmlLength::Percent)
            } else {
                parse_attr_px(Some(value)).map(|px| HtmlLength::Px(px as f32))
            }
        });
        let requested_width = table_decl
            .width
            .or(attr_width)
            .map(|length| resolve_length_px(length, available))
            .unwrap_or(available)
            .clamp(20, available.max(20) * 2);

        // Build the cell grid with colspan / rowspan occupancy.
        struct CellPlacement<'e> {
            cell: &'e HtmlElement,
            declared: HtmlStyle,
            row: usize,
            col: usize,
            rowspan: usize,
            colspan: usize,
        }
        let row_count = rows.len();
        let mut occupied: Vec<Vec<bool>> = vec![Vec::new(); row_count];
        let mut placements: Vec<CellPlacement> = Vec::new();
        let mut cols = 1usize;
        for (row_index, row) in rows.iter().enumerate() {
            let mut column = 0usize;
            for cell in row {
                while occupied
                    .get(row_index)
                    .and_then(|row_occupied| row_occupied.get(column))
                    .copied()
                    .unwrap_or(false)
                {
                    column += 1;
                }
                let declared = self.declared(cell);
                let colspan = cell
                    .attr("colspan")
                    .and_then(|value| value.trim().parse::<usize>().ok())
                    .unwrap_or(1)
                    .clamp(1, 64);
                let rowspan_raw = cell
                    .attr("rowspan")
                    .and_then(|value| value.trim().parse::<usize>().ok())
                    .unwrap_or(1);
                let rowspan = if rowspan_raw == 0 {
                    row_count - row_index
                } else {
                    rowspan_raw.clamp(1, row_count - row_index)
                };
                for rr in row_index..row_index + rowspan {
                    if occupied[rr].len() < column + colspan {
                        occupied[rr].resize(column + colspan, false);
                    }
                    for cc in column..column + colspan {
                        occupied[rr][cc] = true;
                    }
                }
                cols = cols.max(column + colspan);
                placements.push(CellPlacement {
                    cell,
                    declared,
                    row: row_index,
                    col: column,
                    rowspan,
                    colspan,
                });
                column += colspan;
            }
        }

        // Column widths: explicit cell width attributes / CSS widths first.
        let mut col_widths = vec![0i32; cols];
        let mut fixed = vec![false; cols];
        for placement in &placements {
            let cell_width = placement
                .declared
                .width
                .map(|length| resolve_length_px(length, requested_width))
                .or_else(|| {
                    placement.cell.attr("width").and_then(|value| {
                        let value = value.trim();
                        if let Some(percent) = value.strip_suffix('%') {
                            percent.trim().parse::<f32>().ok().map(|percent| {
                                ((requested_width as f32) * percent / 100.0).round() as i32
                            })
                        } else {
                            parse_attr_px(Some(value))
                        }
                    })
                });
            let Some(width) = cell_width.filter(|width| *width > 0) else {
                continue;
            };
            let end_col = (placement.col + placement.colspan).min(cols);
            if placement.colspan == 1 {
                if placement.col < cols && !fixed[placement.col] {
                    col_widths[placement.col] = width;
                    fixed[placement.col] = true;
                }
            } else if (placement.col..end_col).all(|column| !fixed[column]) {
                let per = (width / placement.colspan as i32).max(20);
                for column in placement.col..end_col {
                    col_widths[column] = per;
                    fixed[column] = true;
                }
            }
        }
        let fixed_total: i32 = col_widths.iter().sum();
        let unspecified = fixed.iter().filter(|value| !**value).count();
        let remaining = (requested_width - fixed_total).max(20 * unspecified as i32);
        let share = if unspecified > 0 {
            ((remaining as f32) / unspecified as f32).round() as i32
        } else {
            0
        };
        for column in 0..cols {
            if !fixed[column] {
                col_widths[column] = share.max(20);
            }
        }
        let table_width: i32 = col_widths.iter().sum::<i32>().max(20);
        let border_attr = element
            .attr("border")
            .and_then(|value| value.trim().parse::<i32>().ok())
            .unwrap_or(0);
        let css_table_border = pt_to_px(table_decl.border_width_pt.unwrap_or(0.0), self.dpi).max(0);
        let draw_borders = border_attr > 0
            || css_table_border > 0
            || placements.iter().any(|placement| {
                placement.declared.border_width_pt.unwrap_or(0.0) > 0.0
                    || placement
                        .cell
                        .attr("border")
                        .and_then(|value| value.trim().parse::<i32>().ok())
                        .unwrap_or(0)
                        > 0
            });
        let cellpadding = element
            .attr("cellpadding")
            .and_then(|value| value.trim().parse::<i32>().ok())
            .unwrap_or(4)
            .clamp(0, 32);
        let cellspacing = element
            .attr("cellspacing")
            .and_then(|value| value.trim().parse::<i32>().ok())
            .unwrap_or(if draw_borders || table_decl.border_collapse {
                0
            } else {
                1
            })
            .clamp(0, 16);
        let table_top = flow.y;
        let border_color = 0x80_8080u32;
        let mut col_x = vec![0i32; cols];
        {
            let mut x = table_left;
            for column in 0..cols {
                col_x[column] = x;
                x += col_widths[column] + cellspacing;
            }
        }

        struct CellRecord {
            cell_index: usize,
            fill_op: Option<usize>,
            border_op: Option<usize>,
        }
        let mut table_cells: Vec<HtmlTableCell> = Vec::new();
        let mut records: Vec<Option<CellRecord>> = (0..placements.len()).map(|_| None).collect();
        let mut required_bottoms = vec![0i32; placements.len()];
        let mut row_tops = vec![0i32; row_count];
        let mut row_heights = vec![0i32; row_count];
        let table_op_start = self.layout.ops.len();
        let mut table_bottom = table_top;
        let mut current_y = table_top;
        for row_index in 0..row_count {
            let row_top = current_y;
            row_tops[row_index] = row_top;
            let mut row_bottom = row_top;
            let starts: Vec<usize> = placements
                .iter()
                .enumerate()
                .filter(|(_, placement)| placement.row == row_index)
                .map(|(index, _)| index)
                .collect();
            for placement_index in starts {
                let placement = &placements[placement_index];
                let cell = placement.cell;
                let declared = &placement.declared;
                let cell_x = col_x[placement.col];
                let last_col = (placement.col + placement.colspan - 1).min(cols - 1);
                let cell_w = (col_x[last_col] + col_widths[last_col] - cell_x).max(1);
                let pad_left = declared
                    .padding_left_pt
                    .map(|value| pt_to_px(value, self.dpi))
                    .unwrap_or(cellpadding)
                    .max(0);
                let pad_right = declared
                    .padding_right_pt
                    .map(|value| pt_to_px(value, self.dpi))
                    .unwrap_or(cellpadding)
                    .max(0);
                let pad_top = declared
                    .padding_top_pt
                    .map(|value| pt_to_px(value, self.dpi))
                    .unwrap_or(cellpadding)
                    .max(0);
                let pad_bottom = declared
                    .padding_bottom_pt
                    .map(|value| pt_to_px(value, self.dpi))
                    .unwrap_or(cellpadding)
                    .max(0);
                let cell_style = compute_child_style(parent_style, cell, declared, self.link_color);
                let op_start = self.layout.ops.len();
                let mut cell_flow = FlowCtx {
                    left: cell_x + pad_left,
                    right: (cell_x + cell_w - pad_right).max(cell_x + pad_left + 8),
                    y: row_top + pad_top,
                    float_box: None,
                };
                let cell_align = declared.text_align.or(if cell.tag == "th" {
                    Some(HtmlTextAlign::Center)
                } else {
                    None
                });
                self.layout_flow(&cell.children, &cell_style, &mut cell_flow, cell_align);
                let content_bottom = cell_flow.y.max(
                    cell_flow
                        .float_box
                        .map(|float| float.bottom)
                        .unwrap_or(cell_flow.y),
                );
                let min_height = parse_attr_px(cell.attr("height"))
                    .or_else(|| match declared.height {
                        Some(HtmlLength::Px(value)) => Some(value.round() as i32),
                        _ => None,
                    })
                    .unwrap_or(0);
                let natural_height = (content_bottom - row_top + pad_bottom)
                    .max(min_height + pad_top + pad_bottom)
                    .max(20);
                let mut cell_text = String::new();
                for op in &self.layout.ops[op_start..] {
                    if let DrawOp::Text { text, .. } = op {
                        if !cell_text.is_empty() && !cell_text.ends_with(' ') {
                            cell_text.push(' ');
                        }
                        cell_text.push_str(text);
                    }
                }
                let cell_text = cell_text.split_whitespace().collect::<Vec<_>>().join(" ");
                let cell_rect = HtmlRect::new(cell_x, row_top, cell_w, natural_height);
                let (fill_op, mut border_op) = insert_box_decoration(
                    &mut self.layout.ops,
                    op_start,
                    cell_rect,
                    declared,
                    self.dpi,
                );
                let attr_border = cell
                    .attr("border")
                    .and_then(|value| value.trim().parse::<i32>().ok())
                    .unwrap_or(0)
                    > 0
                    || border_attr > 0;
                if border_op.is_none() && attr_border {
                    self.layout.ops.push(DrawOp::Border {
                        rect: cell_rect,
                        color: border_color,
                        width: 1,
                    });
                    border_op = Some(self.layout.ops.len() - 1);
                }
                let cell_index = table_cells.len();
                table_cells.push(HtmlTableCell {
                    row: placement.row,
                    col: placement.col,
                    rowspan: placement.rowspan,
                    colspan: placement.colspan,
                    header: cell.tag == "th",
                    rect: cell_rect,
                    text: cell_text,
                });
                required_bottoms[placement_index] = row_top + natural_height;
                records[placement_index] = Some(CellRecord {
                    cell_index,
                    fill_op,
                    border_op,
                });
                if placement.rowspan == 1 {
                    row_bottom = row_bottom.max(row_top + natural_height);
                }
            }
            let mut height = (row_bottom - row_top).max(1);
            for (placement_index, placement) in placements.iter().enumerate() {
                if placement.rowspan > 1
                    && placement.row + placement.rowspan - 1 == row_index
                    && records[placement_index].is_some()
                {
                    let required = required_bottoms[placement_index];
                    let bottom = row_top + height;
                    if bottom < required {
                        height += required - bottom;
                    }
                }
            }
            row_heights[row_index] = height;
            let row_bottom_abs = row_top + height;
            for (placement_index, placement) in placements.iter().enumerate() {
                if placement.row <= row_index && placement.row + placement.rowspan - 1 == row_index
                {
                    if let Some(record) = &records[placement_index] {
                        let top = row_tops[placement.row];
                        let mut rect = table_cells[record.cell_index].rect;
                        rect.h = (row_bottom_abs - top).max(1);
                        table_cells[record.cell_index].rect = rect;
                        if let Some(index) = record.fill_op {
                            update_op_rect(&mut self.layout.ops, index, rect);
                        }
                        if let Some(index) = record.border_op {
                            update_op_rect(&mut self.layout.ops, index, rect);
                        }
                    }
                }
            }
            current_y = row_bottom_abs + cellspacing;
            table_bottom = row_bottom_abs;
        }
        let table_rect = HtmlRect::new(
            table_left,
            table_top,
            table_width,
            (table_bottom - table_top).max(1),
        );
        // Table background goes underneath all cell operations; the table
        // border paints on top of the outer cell edges.
        if let Some(background) = table_decl.background {
            let index = table_op_start.min(self.layout.ops.len());
            self.layout.ops.insert(
                index,
                DrawOp::Fill {
                    rect: table_rect,
                    color: background,
                },
            );
        }
        if css_table_border > 0 {
            let color = table_decl.border_color.unwrap_or(border_color);
            self.layout.ops.push(DrawOp::Border {
                rect: table_rect,
                color,
                width: css_table_border,
            });
        } else if border_attr > 0 {
            self.layout.ops.push(DrawOp::Border {
                rect: table_rect,
                color: border_color,
                width: border_attr.clamp(1, 8),
            });
        }
        self.layout.tables.push(HtmlTable {
            rect: table_rect,
            rows: row_count,
            cols,
            cells: table_cells,
        });
        flow.y = table_bottom + cellspacing;
        flow.y += pt_to_px(table_decl.margin_bottom_pt.unwrap_or(0.0), self.dpi).max(0);
    }

    #[allow(clippy::too_many_arguments)]
    fn layout_paragraph(
        &mut self,
        nodes: &[&HtmlNode],
        base_style: &ComputedStyle,
        element: Option<&HtmlElement>,
        flow: &mut FlowCtx,
        tag: Option<&str>,
        inherited_align: Option<HtmlTextAlign>,
        marker: Option<&str>,
    ) {
        let resolved = element.map(|element| self.declared(element));
        let default_decl = HtmlStyle::default();
        let decl = resolved.as_ref().unwrap_or(&default_decl);
        if decl.display_none {
            return;
        }
        let tag = tag.unwrap_or("p");
        if let Some(float) = flow.float_box {
            if flow.y >= float.bottom {
                flow.float_box = None;
            }
        }
        let align = decl
            .text_align
            .or(inherited_align)
            .unwrap_or(HtmlTextAlign::Left);
        let margin_left_pt = decl
            .margin_left_pt
            .unwrap_or(if tag == "li" { 18.0 } else { 0.0 });
        let margin_left = pt_to_px(margin_left_pt, self.dpi).max(0);
        let margin_right = pt_to_px(decl.margin_right_pt.unwrap_or(0.0), self.dpi).max(0);
        let padding_left = pt_to_px(decl.padding_left_pt.unwrap_or(0.0), self.dpi).max(0);
        let padding_right = pt_to_px(decl.padding_right_pt.unwrap_or(0.0), self.dpi).max(0);
        let padding_top = pt_to_px(decl.padding_top_pt.unwrap_or(0.0), self.dpi).max(0);
        let padding_bottom = pt_to_px(decl.padding_bottom_pt.unwrap_or(0.0), self.dpi).max(0);
        let first_indent = pt_to_px(decl.text_indent_pt.unwrap_or(0.0), self.dpi);
        let (default_top, default_bottom) = match tag {
            "h1" | "h2" => (12.0, 6.0),
            "h3" => (10.0, 4.0),
            "h4" => (8.0, 4.0),
            "h5" | "h6" => (6.0, 4.0),
            "pre" => (8.0, 8.0),
            "li" => (0.0, 4.0),
            "div" => (0.0, 0.0),
            _ => (0.0, 8.0),
        };
        let margin_top = decl.margin_top_pt.unwrap_or(default_top);
        let margin_bottom = decl.margin_bottom_pt.unwrap_or(default_bottom);
        flow.y += pt_to_px(margin_top, self.dpi).max(0);
        let box_top = flow.y;
        let box_left = flow.left + margin_left;
        let mut box_right = (flow.right - margin_right).max(box_left + 20);
        if let Some(width) = decl.width {
            let available = (flow.right - flow.left - margin_left - margin_right).max(20);
            box_right = box_right.min(box_left + resolve_length_px(width, available).max(20));
        }
        let op_start = self.layout.ops.len();
        flow.y += padding_top;
        let block_top = flow.y;
        let para_left = box_left + padding_left;
        let para_right = (box_right - padding_right).max(para_left + 40);
        let mut pieces: Vec<InlinePiece> = Vec::new();
        let mut anchors_here: Vec<String> = Vec::new();
        let preserve_ws = tag == "pre";
        for node in nodes {
            self.collect_inline(
                node,
                base_style,
                None,
                preserve_ws,
                &mut pieces,
                &mut anchors_here,
            );
        }
        for name in anchors_here {
            self.layout.anchors.push(HtmlAnchor { name, y: block_top });
        }
        let fallback_font = font_key(base_style, self.dpi);
        let fallback_px = fallback_font.px;
        let mut ctx = ParagraphCtx {
            align,
            base_line_height: base_style.line_height.clamp(0.8, 3.5),
            fallback_px,
            para_left,
            para_right,
            first_indent: if tag == "li" { 0 } else { first_indent },
            stats: ParagraphStats::default(),
        };
        let mut line = ParagraphLineState::new(flow.y);
        let mut line_open = false;
        let mut line_left = para_left;
        let mut line_right = para_right;
        let mut line_is_first = true;
        let mut pending_space: Option<(ComputedStyle, Option<usize>)> = None;
        let mut placed_float = false;
        let mut had_line = false;
        for piece in pieces {
            match piece {
                InlinePiece::Break => {
                    if !line_open {
                        let bounds = open_paragraph_line(&mut line, flow, &ctx, line_is_first);
                        line_left = bounds.0;
                        line_right = bounds.1;
                    }
                    self.finish_current_line(&mut line, flow, &mut ctx, line_left, line_right);
                    had_line = true;
                    line_is_first = false;
                    line_open = false;
                }
                InlinePiece::Text {
                    text,
                    style,
                    link,
                    preserve_ws,
                } => {
                    let tokens = tokenize_text(&text, preserve_ws);
                    for token in tokens {
                        match token {
                            TextToken::Space => {
                                if line_open || preserve_ws {
                                    pending_space = Some((style.clone(), link));
                                }
                            }
                            TextToken::LineBreak => {
                                if !line_open {
                                    let bounds =
                                        open_paragraph_line(&mut line, flow, &ctx, line_is_first);
                                    line_left = bounds.0;
                                    line_right = bounds.1;
                                }
                                self.finish_current_line(
                                    &mut line, flow, &mut ctx, line_left, line_right,
                                );
                                had_line = true;
                                line_is_first = false;
                                line_open = false;
                            }
                            TextToken::Word(word) => {
                                let font = font_key(&style, self.dpi);
                                let width = self.fonts.measure(&font, &word);
                                if !line_open {
                                    let bounds =
                                        open_paragraph_line(&mut line, flow, &ctx, line_is_first);
                                    line_left = bounds.0;
                                    line_right = bounds.1;
                                    line_open = true;
                                }
                                if let Some((space_style, space_link)) = pending_space.take() {
                                    if line.has_content() || preserve_ws {
                                        let space_font = font_key(&space_style, self.dpi);
                                        let space_width = self.fonts.measure(&space_font, " ");
                                        if line.has_content()
                                            && line.used + space_width + width
                                                > line_right - line_left
                                        {
                                            self.finish_current_line(
                                                &mut line, flow, &mut ctx, line_left, line_right,
                                            );
                                            had_line = true;
                                            line_is_first = false;
                                            let bounds = open_paragraph_line(
                                                &mut line,
                                                flow,
                                                &ctx,
                                                line_is_first,
                                            );
                                            line_left = bounds.0;
                                            line_right = bounds.1;
                                        } else {
                                            push_line_segment(
                                                &mut line,
                                                " ",
                                                &space_style,
                                                &space_font,
                                                space_link,
                                                space_width,
                                                self.dpi,
                                            );
                                        }
                                    }
                                }
                                if line.has_content() && line.used + width > line_right - line_left
                                {
                                    self.finish_current_line(
                                        &mut line, flow, &mut ctx, line_left, line_right,
                                    );
                                    had_line = true;
                                    line_is_first = false;
                                    let bounds =
                                        open_paragraph_line(&mut line, flow, &ctx, line_is_first);
                                    line_left = bounds.0;
                                    line_right = bounds.1;
                                }
                                if line.used + width > line_right - line_left && !line.has_content()
                                {
                                    // Hard-break a single word wider than the line.
                                    let mut chunk = String::new();
                                    let mut chunk_width = 0;
                                    let mut single = String::new();
                                    for ch in word.chars() {
                                        single.clear();
                                        single.push(ch);
                                        let char_width = self.fonts.measure(&font, &single);
                                        if chunk_width + char_width > line_right - line_left
                                            && !chunk.is_empty()
                                        {
                                            push_line_segment(
                                                &mut line,
                                                &chunk,
                                                &style,
                                                &font,
                                                link,
                                                chunk_width,
                                                self.dpi,
                                            );
                                            self.finish_current_line(
                                                &mut line, flow, &mut ctx, line_left, line_right,
                                            );
                                            had_line = true;
                                            line_is_first = false;
                                            let bounds = open_paragraph_line(
                                                &mut line,
                                                flow,
                                                &ctx,
                                                line_is_first,
                                            );
                                            line_left = bounds.0;
                                            line_right = bounds.1;
                                            chunk.clear();
                                            chunk_width = 0;
                                        }
                                        chunk.push(ch);
                                        chunk_width += char_width;
                                    }
                                    if !chunk.is_empty() {
                                        push_line_segment(
                                            &mut line,
                                            &chunk,
                                            &style,
                                            &font,
                                            link,
                                            chunk_width,
                                            self.dpi,
                                        );
                                    }
                                } else {
                                    push_line_segment(
                                        &mut line, &word, &style, &font, link, width, self.dpi,
                                    );
                                }
                            }
                        }
                    }
                }
                InlinePiece::Image(placement) => {
                    if placement.align_left {
                        if line_open {
                            if line.has_content() {
                                self.finish_current_line(
                                    &mut line, flow, &mut ctx, line_left, line_right,
                                );
                                had_line = true;
                                line_is_first = false;
                            }
                            line_open = false;
                        }
                        if let Some(float) = flow.float_box {
                            if flow.y >= float.bottom {
                                flow.float_box = None;
                            }
                        }
                        let (w, h) = fit_image_size(
                            placement.w,
                            placement.h,
                            (para_right - flow.left).max(40),
                        );
                        let hspace = placement.hspace;
                        let vspace = placement.vspace;
                        let mut fx = flow.left;
                        let mut fy = flow.y + vspace;
                        if let Some(float) = flow.float_box {
                            let candidate = float.right + hspace;
                            if candidate + w <= para_right {
                                fx = candidate;
                                fy = float.top.max(flow.y + vspace);
                            } else {
                                fy = float.bottom + vspace;
                                fx = flow.left;
                                flow.float_box = None;
                            }
                        }
                        let rect = HtmlRect::new(fx, fy, w, h);
                        self.emit_image_op(placement.image_index, rect, placement.link);
                        let right = fx + w + hspace;
                        let bottom = fy + h + vspace;
                        flow.float_box = Some(match flow.float_box {
                            Some(float) => FloatBox {
                                x: float.x.min(fx),
                                right: float.right.max(right),
                                top: float.top.min(fy),
                                bottom: float.bottom.max(bottom),
                            },
                            None => FloatBox {
                                x: fx,
                                right,
                                top: fy,
                                bottom,
                            },
                        });
                        placed_float = true;
                        continue;
                    }
                    let (w, h) =
                        fit_image_size(placement.w, placement.h, (para_right - para_left).max(40));
                    if !line_open {
                        let bounds = open_paragraph_line(&mut line, flow, &ctx, line_is_first);
                        line_left = bounds.0;
                        line_right = bounds.1;
                        line_open = true;
                    }
                    if line.has_content() && line.used + w > line_right - line_left {
                        self.finish_current_line(&mut line, flow, &mut ctx, line_left, line_right);
                        had_line = true;
                        line_is_first = false;
                        let bounds = open_paragraph_line(&mut line, flow, &ctx, line_is_first);
                        line_left = bounds.0;
                        line_right = bounds.1;
                    }
                    let rel_x = line.used;
                    line.images.push(PlacedImageRel {
                        x: rel_x,
                        w,
                        h,
                        image: placement.image_index,
                        link: placement.link,
                    });
                    line.used += w;
                    line.max_image_h = line.max_image_h.max(h);
                }
            }
        }
        if line_open {
            if line.has_content() {
                self.finish_current_line(&mut line, flow, &mut ctx, line_left, line_right);
                had_line = true;
            }
            let _ = had_line;
        }
        let heading_tag = matches!(tag, "h1" | "h2" | "h3" | "h4" | "h5" | "h6");
        if (heading_tag || ctx.stats.max_size >= self.heading_threshold)
            && !ctx.stats.text.is_empty()
        {
            let size = if ctx.stats.max_size > 0.0 {
                ctx.stats.max_size
            } else {
                base_style.size_pt
            };
            let bold = ctx.stats.max_bold || heading_tag;
            let color = ctx.stats.max_color.or(Some(base_style.color));
            self.layout.headings.push(HtmlHeading {
                text: ctx.stats.text.clone(),
                size_pt: size,
                bold,
                color,
                tag: if heading_tag {
                    Some(tag.to_owned())
                } else {
                    None
                },
                y: block_top,
            });
        }
        if let Some(marker) = marker {
            if had_line {
                let marker_font = font_key(base_style, self.dpi);
                let (marker_height, _) = self.fonts.metrics(&marker_font);
                let line_h = ((fallback_px as f32) * ctx.base_line_height).ceil() as i32;
                let marker_x = (para_left - 16).max(2);
                let marker_y = block_top + ((line_h - marker_height).max(0)) / 2;
                let marker_width = self.fonts.measure(&marker_font, marker);
                self.layout.ops.push(DrawOp::Text {
                    x: marker_x,
                    y: marker_y,
                    text: marker.to_owned(),
                    font: marker_font.clone(),
                    color: base_style.color,
                    background: None,
                    link: None,
                    line_top: block_top,
                    line_h: line_h.max(1),
                    width: marker_width,
                });
            }
        }
        let _ = placed_float;
        let border_width = pt_to_px(decl.border_width_pt.unwrap_or(0.0), self.dpi).max(0);
        let decorated = padding_top > 0
            || padding_bottom > 0
            || padding_left > 0
            || padding_right > 0
            || decl.background.is_some()
            || border_width > 0;
        if decorated {
            let content_bottom = flow.y.max(block_top);
            let box_rect = HtmlRect::new(
                box_left,
                box_top,
                (box_right - box_left).max(1),
                (content_bottom - box_top + padding_bottom).max(1),
            );
            let border_color = decl.border_color;
            let fill = decl.background;
            let mut insert_at = op_start.min(self.layout.ops.len());
            if let Some(color) = fill {
                self.layout.ops.insert(
                    insert_at,
                    DrawOp::Fill {
                        rect: box_rect,
                        color,
                    },
                );
                insert_at += 1;
            }
            if border_width > 0 {
                self.layout.ops.insert(
                    insert_at,
                    DrawOp::Border {
                        rect: box_rect,
                        color: border_color.unwrap_or(0x80_8080),
                        width: border_width,
                    },
                );
            }
            flow.y = box_top + box_rect.h;
        }
        flow.y += pt_to_px(margin_bottom, self.dpi).max(0);
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_current_line(
        &mut self,
        line: &mut ParagraphLineState,
        flow: &mut FlowCtx,
        ctx: &mut ParagraphCtx,
        line_left: i32,
        line_right: i32,
    ) {
        let avail = (line_right - line_left).max(1);
        let line_h = if line.line_height_px > 0 || line.max_image_h > 0 {
            line.line_height_px.max(line.max_image_h)
        } else {
            ((ctx.fallback_px as f32) * ctx.base_line_height).ceil() as i32
        }
        .max(1);
        let offset = match ctx.align {
            HtmlTextAlign::Center => ((avail - line.used).max(0)) / 2,
            HtmlTextAlign::Right => (avail - line.used).max(0),
            _ => 0,
        };
        let line_top = line.line_top;
        let mut line_text = String::new();
        let mut link_bounds: Vec<(usize, i32, i32)> = Vec::new();
        for seg in &line.segs {
            let x = line_left + offset + seg.x;
            let (metrics_height, metrics_ascent) = self.fonts.metrics(&seg.font);
            let mut y = line_top + ((line_h - metrics_height).max(0)) / 2;
            if seg.style.sub {
                y += (seg.font.px as f32 * 0.22).round() as i32;
            }
            if seg.style.sup {
                y -= (seg.font.px as f32 * 0.35).round() as i32;
            }
            self.layout.ops.push(DrawOp::Text {
                x,
                y,
                text: seg.text.clone(),
                font: seg.font.clone(),
                color: seg.style.color,
                background: seg.style.background,
                link: seg.link,
                line_top,
                line_h,
                width: seg.width,
            });
            let _ = metrics_ascent;
            line_text.push_str(&seg.text);
            if let Some(link) = seg.link {
                let right = x + seg.width;
                if let Some(entry) = link_bounds.iter_mut().find(|(index, _, _)| *index == link) {
                    entry.1 = entry.1.min(x);
                    entry.2 = entry.2.max(right);
                } else {
                    link_bounds.push((link, x, right));
                }
            }
        }
        let images = std::mem::take(&mut line.images);
        for image in images {
            let x = line_left + offset + image.x;
            let rect = HtmlRect::new(x, line_top, image.w, image.h);
            // The link fragment rectangle (which may span text and image on
            // this line) is appended below once per line; do not add the
            // image-only rectangle here.
            self.emit_image_op(image.image, rect, None);
            if let Some(link) = image.link {
                if let Some(entry) = link_bounds.iter_mut().find(|(index, _, _)| *index == link) {
                    entry.1 = entry.1.min(rect.x);
                    entry.2 = entry.2.max(rect.right());
                } else {
                    link_bounds.push((link, rect.x, rect.right()));
                }
            }
        }
        for (link, left, right) in link_bounds {
            if let Some(definition) = self.layout.links.get_mut(link) {
                definition
                    .rects
                    .push(HtmlRect::new(left, line_top, (right - left).max(1), line_h));
                let mut part = String::new();
                for seg in &line.segs {
                    if seg.link == Some(link) {
                        part.push_str(&seg.text);
                    }
                }
                let trimmed = part.trim();
                if !trimmed.is_empty() {
                    if !definition.text.is_empty() {
                        definition.text.push(' ');
                    }
                    definition.text.push_str(trimmed);
                }
            }
        }
        let cleaned = line_text.replace('\u{00A0}', " ");
        let trimmed_line = cleaned.trim();
        if !trimmed_line.is_empty() {
            self.layout.lines_text.push(trimmed_line.to_owned());
            if !ctx.stats.text.is_empty() {
                ctx.stats.text.push(' ');
            }
            ctx.stats.text.push_str(trimmed_line);
        }
        if line.max_size > 0.0 {
            if line.max_size > ctx.stats.max_size + 0.05 {
                ctx.stats.max_size = line.max_size;
                ctx.stats.max_bold = line.max_bold;
                ctx.stats.max_color = line.max_color;
            } else if (line.max_size - ctx.stats.max_size).abs() <= 0.05 {
                ctx.stats.max_bold |= line.max_bold;
                if ctx.stats.max_color.is_none() {
                    ctx.stats.max_color = line.max_color;
                }
            }
        }
        flow.y = line_top + line_h;
        line.segs.clear();
        line.images.clear();
        line.used = 0;
        line.max_px = 0;
        line.line_height_px = 0;
        line.max_image_h = 0;
        line.max_size = 0.0;
        line.max_bold = false;
        line.max_color = None;
    }
}

fn build_layout(
    doc: &HtmlDocument,
    html_path: Option<&Path>,
    resources: &Resources,
    width: i32,
    fonts: &mut FontCache,
    image_cache: &mut HashMap<String, CachedImage>,
) -> DocumentLayout {
    let dpi = fonts.dpi;
    let page_bg = doc.bgcolor.unwrap_or(HTML_DEFAULT_PAGE_BG);
    let link_color = doc.link_color.unwrap_or(HTML_DEFAULT_LINK_COLOR);
    let text_color = doc.text_color.unwrap_or(HTML_DEFAULT_TEXT_COLOR);
    let width = width.max(120);
    let mut base_style = ComputedStyle::base(text_color);
    base_style.apply_declared(&doc.body_style);
    let heading_threshold = (base_style.size_pt * 1.3).max(16.0);
    let mut engine = LayoutEngine {
        fonts,
        image_cache,
        html_path,
        resources,
        rules: &doc.stylesheet,
        dpi,
        page_bg,
        link_color,
        heading_threshold,
        layout: DocumentLayout {
            content_width: width,
            page_bg,
            ..DocumentLayout::default()
        },
    };
    let mut flow = FlowCtx {
        left: HTML_PAGE_MARGIN_X,
        right: (width - HTML_PAGE_MARGIN_X).max(HTML_PAGE_MARGIN_X + 40),
        y: HTML_PAGE_MARGIN_TOP,
        float_box: None,
    };
    engine.layout_flow(&doc.root, &base_style, &mut flow, None);
    let mut content_bottom = flow.y;
    if let Some(float) = flow.float_box {
        content_bottom = content_bottom.max(float.bottom);
    }
    engine.layout.content_height = content_bottom + HTML_PAGE_PADDING_BOTTOM;
    engine.layout.width = width;
    engine.layout.page_bg = page_bg;
    let mut max_right = width;
    for op in &engine.layout.ops {
        match op {
            DrawOp::Text { x, width, .. } => {
                max_right = max_right.max(x + *width + HTML_PAGE_MARGIN_X);
            }
            DrawOp::Image { rect, .. }
            | DrawOp::Placeholder { rect, .. }
            | DrawOp::Fill { rect, .. }
            | DrawOp::Border { rect, .. } => {
                max_right = max_right.max(rect.right() + HTML_PAGE_MARGIN_X);
            }
        }
    }
    engine.layout.content_width = max_right;
    for link in &mut engine.layout.links {
        link.text = link.text.split_whitespace().collect::<Vec<_>>().join(" ");
        link.rects.retain(|rect| rect.w > 0 && rect.h > 0);
    }
    engine.layout
}

fn doc_has_visible_content(doc: &HtmlDocument) -> bool {
    fn walk(nodes: &[HtmlNode]) -> bool {
        for node in nodes {
            match node {
                HtmlNode::Text(text) => {
                    if text.chars().any(|ch| {
                        !ch.is_whitespace()
                            && ch != '\u{00A0}'
                            && ch != '\u{200B}'
                            && ch != '\u{FEFF}'
                    }) {
                        return true;
                    }
                }
                HtmlNode::Element(element) => {
                    if matches!(element.tag.as_str(), "img" | "hr" | "table") {
                        return true;
                    }
                    if walk(&element.children) {
                        return true;
                    }
                }
            }
        }
        false
    }
    walk(&doc.root)
}

fn document_from_plain_text(text: &str) -> HtmlDocument {
    let mut root = Vec::new();
    for line in text.split('\n') {
        let line = line.trim_end_matches('\r');
        let mut element = HtmlElement {
            tag: "p".to_owned(),
            ..HtmlElement::default()
        };
        element.style.margin_bottom_pt = Some(if line.trim().is_empty() { 2.0 } else { 6.0 });
        if !line.is_empty() {
            element.children.push(HtmlNode::Text(line.to_owned()));
        }
        root.push(HtmlNode::Element(element));
    }
    HtmlDocument {
        root,
        ..HtmlDocument::default()
    }
}

// ---------------------------------------------------------------------------
// Native content view: `$HTMLCONTENT` EDIT subclass painting the document
// ---------------------------------------------------------------------------

thread_local! {
    static VIEWS: RefCell<HashMap<isize, ViewState>> = RefCell::new(HashMap::new());
    static IN_SYNC_VIEW: Cell<bool> = const { Cell::new(false) };
}

struct ViewState {
    #[allow(dead_code)]
    hwnd: HWND,
    original_proc: isize,
    doc: Option<HtmlDocument>,
    html_path: Option<PathBuf>,
    resources: Resources,
    plain_text: String,
    kind: HtmlContentKind,
    layout: DocumentLayout,
    image_cache: HashMap<String, CachedImage>,
    fonts: FontCache,
    viewport_w: i32,
    viewport_h: i32,
    layout_width: i32,
    scroll_x: i32,
    scroll_y: i32,
    nav_scroll_y: i32,
    active_anchor: Option<String>,
    pending_link: Option<usize>,
    pending_external_url: Option<String>,
}

impl ViewState {
    fn new(hwnd: HWND, original_proc: isize) -> Self {
        let (width, height) = client_size(hwnd);
        Self {
            hwnd,
            original_proc,
            doc: None,
            html_path: None,
            resources: Resources::default(),
            plain_text: String::new(),
            kind: HtmlContentKind::Empty,
            layout: DocumentLayout::default(),
            image_cache: HashMap::new(),
            fonts: FontCache::new(),
            viewport_w: width.max(1),
            viewport_h: height.max(1),
            layout_width: 0,
            scroll_x: 0,
            scroll_y: 0,
            nav_scroll_y: 0,
            active_anchor: None,
            pending_link: None,
            pending_external_url: None,
        }
    }
}

type WndProcFn = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

fn client_size(hwnd: HWND) -> (i32, i32) {
    if hwnd.is_null() {
        return (0, 0);
    }
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    if unsafe { GetClientRect(hwnd, &mut rect) } == 0 {
        return (0, 0);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

fn rgb_to_colorref(rgb: u32) -> COLORREF {
    ((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF)
}

fn install_html_view(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    let already = VIEWS.with(|views| views.borrow().contains_key(&(hwnd as isize)));
    if already {
        return;
    }
    unsafe {
        SendMessageW(hwnd, EM_SETLIMITTEXT, 0, 0);
        let old = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, html_view_proc as *const () as isize);
        VIEWS.with(|views| {
            views
                .borrow_mut()
                .insert(hwnd as isize, ViewState::new(hwnd, old));
        });
    }
}

fn rebuild_state_layout(state: &mut ViewState, width: i32) {
    let width = width.max(120);
    let ViewState {
        doc,
        html_path,
        resources,
        fonts,
        image_cache,
        layout,
        layout_width,
        ..
    } = state;
    *layout_width = width;
    match doc.as_ref() {
        Some(doc) => {
            *layout = build_layout(
                doc,
                html_path.as_deref(),
                resources,
                width,
                fonts,
                image_cache,
            );
        }
        None => {
            *layout = DocumentLayout::default();
        }
    }
}

fn max_scroll_xy(state: &ViewState) -> (i32, i32) {
    (
        (state.layout.content_width - state.viewport_w).max(0),
        (state.layout.content_height - state.viewport_h).max(0),
    )
}

fn clamp_state_scroll(state: &mut ViewState) -> bool {
    let (max_x, max_y) = max_scroll_xy(state);
    let new_x = state.scroll_x.clamp(0, max_x);
    let new_y = state.scroll_y.clamp(0, max_y);
    let changed = new_x != state.scroll_x || new_y != state.scroll_y;
    state.scroll_x = new_x;
    state.scroll_y = new_y;
    changed
}

fn find_anchor<'a>(layout: &'a DocumentLayout, name: &str) -> Option<&'a HtmlAnchor> {
    let name = name.trim().trim_start_matches('#').trim();
    if name.is_empty() {
        return None;
    }
    layout
        .anchors
        .iter()
        .find(|anchor| anchor.name == name)
        .or_else(|| {
            layout
                .anchors
                .iter()
                .find(|anchor| anchor.name.eq_ignore_ascii_case(name))
        })
}

fn anchor_at_scroll(state: &ViewState) -> Option<String> {
    let limit = state.scroll_y + 16;
    let mut best: Option<&HtmlAnchor> = None;
    for anchor in &state.layout.anchors {
        if anchor.y <= limit {
            match best {
                Some(current) if anchor.y < current.y => {}
                _ => best = Some(anchor),
            }
        }
    }
    best.map(|anchor| format!("#{}", anchor.name))
}

fn update_active_anchor_state(state: &mut ViewState) {
    if state.scroll_y != state.nav_scroll_y {
        state.active_anchor = anchor_at_scroll(state);
    }
}

fn apply_scroll_info(hwnd: HWND, bar: i32, position: i32, content: i32, viewport: i32) {
    let max_position = (content - viewport).max(0);
    let mut info: SCROLLINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SCROLLINFO>() as u32;
    info.fMask = SIF_RANGE | SIF_PAGE | SIF_POS | SIF_DISABLENOSCROLL;
    info.nMin = 0;
    info.nMax = (content - 1).max(0);
    info.nPage = viewport.max(1) as u32;
    info.nPos = position.clamp(0, max_position);
    unsafe {
        SetScrollInfo(hwnd, bar, &info, 1);
    }
}

fn sync_view(hwnd: HWND) {
    if hwnd.is_null() || IN_SYNC_VIEW.with(|flag| flag.get()) {
        return;
    }
    IN_SYNC_VIEW.with(|flag| flag.set(true));
    loop {
        let (client_w, client_h) = client_size(hwnd);
        if client_w <= 0 || client_h <= 0 {
            break;
        }
        let again = VIEWS.with(|views| {
            let mut views = views.borrow_mut();
            let Some(state) = views.get_mut(&(hwnd as isize)) else {
                return false;
            };
            if state.viewport_w != client_w || state.viewport_h != client_h {
                state.viewport_w = client_w;
                state.viewport_h = client_h;
            }
            if state.layout_width != client_w && state.doc.is_some() {
                rebuild_state_layout(state, client_w);
            }
            clamp_state_scroll(state);
            update_active_anchor_state(state);
            apply_scroll_info(
                hwnd,
                SB_VERT,
                state.scroll_y,
                state.layout.content_height,
                state.viewport_h,
            );
            apply_scroll_info(
                hwnd,
                SB_HORZ,
                state.scroll_x,
                state.layout.content_width,
                state.viewport_w,
            );
            unsafe {
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            let (new_w, new_h) = client_size(hwnd);
            new_w != client_w || new_h != client_h
        });
        if !again {
            break;
        }
    }
    IN_SYNC_VIEW.with(|flag| flag.set(false));
}

fn commit_view_document(
    hwnd: HWND,
    doc: HtmlDocument,
    html_path: Option<PathBuf>,
    resources: &Resources,
    kind: HtmlContentKind,
    anchor: &str,
) -> (String, bool) {
    let (client_w, client_h) = client_size(hwnd);
    let client_w = if client_w > 0 { client_w } else { 600 };
    let client_h = if client_h > 0 { client_h } else { 440 };
    let result = VIEWS.with(|views| {
        let mut views = views.borrow_mut();
        let Some(state) = views.get_mut(&(hwnd as isize)) else {
            return (String::new(), false);
        };
        state.doc = Some(doc);
        state.html_path = html_path;
        state.resources = resources.clone();
        state.kind = kind;
        state.viewport_w = client_w;
        state.viewport_h = client_h;
        state.layout_width = 0;
        state.scroll_x = 0;
        state.scroll_y = 0;
        state.nav_scroll_y = 0;
        state.pending_link = None;
        state.pending_external_url = None;
        rebuild_state_layout(state, client_w);
        let anchor = anchor.trim().trim_start_matches('#').trim();
        let anchor_hit = find_anchor(&state.layout, anchor).map(|a| (a.name.clone(), a.y));
        let found = if anchor.is_empty() {
            state.scroll_x = 0;
            state.scroll_y = 0;
            state.nav_scroll_y = 0;
            state.active_anchor = anchor_at_scroll(state);
            false
        } else if let Some((name, y)) = anchor_hit {
            let (_, max_y) = max_scroll_xy(state);
            let target = y.clamp(0, max_y);
            state.scroll_x = 0;
            state.scroll_y = target;
            state.nav_scroll_y = target;
            state.active_anchor = Some(format!("#{name}"));
            true
        } else {
            state.scroll_x = 0;
            state.scroll_y = 0;
            state.nav_scroll_y = 0;
            state.active_anchor = anchor_at_scroll(state);
            false
        };
        let plain = state.layout.plain_text();
        state.plain_text = plain.clone();
        (plain, found)
    });
    sync_view(hwnd);
    result
}

fn scroll_view_to(hwnd: HWND, x: i32, y: i32) -> bool {
    let changed = VIEWS.with(|views| {
        let mut views = views.borrow_mut();
        let Some(state) = views.get_mut(&(hwnd as isize)) else {
            return false;
        };
        let (max_x, max_y) = max_scroll_xy(state);
        let new_x = x.clamp(0, max_x);
        let new_y = y.clamp(0, max_y);
        let changed = new_x != state.scroll_x || new_y != state.scroll_y;
        state.scroll_x = new_x;
        state.scroll_y = new_y;
        if changed {
            update_active_anchor_state(state);
        }
        changed
    });
    if changed {
        sync_view(hwnd);
    }
    changed
}

fn scroll_view_by(hwnd: HWND, dx: i32, dy: i32) -> bool {
    let current = VIEWS.with(|views| {
        views
            .borrow()
            .get(&(hwnd as isize))
            .map(|state| (state.scroll_x, state.scroll_y))
    });
    let Some((x, y)) = current else {
        return false;
    };
    scroll_view_to(hwnd, x + dx, y + dy)
}

fn scroll_state_to_anchor(state: &mut ViewState, anchor: &str) -> bool {
    let Some((name, y)) = find_anchor(&state.layout, anchor).map(|a| (a.name.clone(), a.y)) else {
        return false;
    };
    let (_, max_y) = max_scroll_xy(state);
    let target = y.clamp(0, max_y);
    state.scroll_x = 0;
    state.scroll_y = target;
    state.nav_scroll_y = target;
    state.active_anchor = Some(format!("#{name}"));
    true
}

fn view_key_scroll(hwnd: HWND, vk: u32) -> bool {
    let handled = matches!(
        vk,
        vk if vk == u32::from(VK_UP)
            || vk == u32::from(VK_DOWN)
            || vk == u32::from(VK_PRIOR)
            || vk == u32::from(VK_NEXT)
            || vk == u32::from(VK_HOME)
            || vk == u32::from(VK_END)
            || vk == u32::from(VK_LEFT)
            || vk == u32::from(VK_RIGHT)
            || vk == u32::from(VK_SPACE)
    );
    if !handled {
        return false;
    }
    VIEWS.with(|views| {
        let mut views = views.borrow_mut();
        let Some(state) = views.get_mut(&(hwnd as isize)) else {
            return;
        };
        let (max_x, max_y) = max_scroll_xy(state);
        let page_y = (state.viewport_h - 32).max(32);
        let page_x = (state.viewport_w - 32).max(32);
        let line = HTML_SCROLL_LINE_PX;
        let (mut x, mut y) = (state.scroll_x, state.scroll_y);
        if vk == u32::from(VK_UP) {
            y -= line;
        } else if vk == u32::from(VK_DOWN) {
            y += line;
        } else if vk == u32::from(VK_PRIOR) {
            y -= page_y;
        } else if vk == u32::from(VK_NEXT) || vk == u32::from(VK_SPACE) {
            y += page_y;
        } else if vk == u32::from(VK_HOME) {
            x = 0;
            y = 0;
        } else if vk == u32::from(VK_END) {
            y = max_y;
        } else if vk == u32::from(VK_LEFT) {
            x -= page_x.min(line);
        } else if vk == u32::from(VK_RIGHT) {
            x += page_x.min(line);
        }
        x = x.clamp(0, max_x);
        y = y.clamp(0, max_y);
        if x != state.scroll_x || y != state.scroll_y {
            state.scroll_x = x;
            state.scroll_y = y;
            update_active_anchor_state(state);
        }
    });
    sync_view(hwnd);
    true
}

fn on_view_scroll(hwnd: HWND, msg: u32, wparam: WPARAM) {
    let vertical = msg == WM_VSCROLL;
    let code = (wparam & 0xFFFF) as i32;
    VIEWS.with(|views| {
        let mut views = views.borrow_mut();
        let Some(state) = views.get_mut(&(hwnd as isize)) else {
            return;
        };
        let (max_x, max_y) = max_scroll_xy(state);
        let page = if vertical {
            (state.viewport_h - 32).max(32)
        } else {
            (state.viewport_w - 32).max(32)
        };
        let line = HTML_SCROLL_LINE_PX;
        let current = if vertical {
            state.scroll_y
        } else {
            state.scroll_x
        };
        let max = if vertical { max_y } else { max_x };
        let track_position = || -> i32 {
            let bar = if vertical { SB_VERT } else { SB_HORZ };
            let mut info: SCROLLINFO = unsafe { std::mem::zeroed() };
            info.cbSize = std::mem::size_of::<SCROLLINFO>() as u32;
            info.fMask = SIF_TRACKPOS;
            if unsafe { GetScrollInfo(hwnd, bar, &mut info) } != 0 {
                info.nTrackPos
            } else {
                ((wparam >> 16) & 0xFFFF) as i32
            }
        };
        let new_position = if code == SB_LINEUP || code == SB_LINELEFT {
            current - line
        } else if code == SB_LINEDOWN || code == SB_LINERIGHT {
            current + line
        } else if code == SB_PAGEUP || code == SB_PAGELEFT {
            current - page
        } else if code == SB_PAGEDOWN || code == SB_PAGERIGHT {
            current + page
        } else if code == SB_THUMBPOSITION || code == SB_THUMBTRACK {
            track_position()
        } else if code == SB_TOP {
            0
        } else if code == SB_BOTTOM {
            max
        } else {
            current
        };
        let clamped = new_position.clamp(0, max);
        let changed = if vertical {
            let changed = clamped != state.scroll_y;
            state.scroll_y = clamped;
            changed
        } else {
            let changed = clamped != state.scroll_x;
            state.scroll_x = clamped;
            changed
        };
        if changed {
            update_active_anchor_state(state);
        }
    });
    sync_view(hwnd);
}

fn on_view_wheel(hwnd: HWND, wparam: WPARAM) {
    let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16 as i32;
    let steps = delta as f32 / 120.0;
    let dy = -((steps * HTML_WHEEL_STEP_PX as f32).round() as i32);
    if dy != 0 {
        scroll_view_by(hwnd, 0, dy);
    }
}

fn on_view_click(hwnd: HWND, lparam: LPARAM) {
    let x = (lparam & 0xFFFF) as u16 as i16 as i32;
    let y = ((lparam >> 16) & 0xFFFF) as u16 as i16 as i32;
    let hit = VIEWS.with(|views| {
        let mut views = views.borrow_mut();
        let state = views.get_mut(&(hwnd as isize))?;
        let doc_x = x + state.scroll_x;
        let doc_y = y + state.scroll_y;
        let mut found = None;
        'outer: for (index, link) in state.layout.links.iter().enumerate() {
            for rect in &link.rects {
                if rect.contains(doc_x, doc_y) {
                    found = Some(index);
                    break 'outer;
                }
            }
        }
        state.pending_link = found;
        found
    });
    unsafe {
        SetFocus(hwnd);
        if hit.is_some() {
            let parent = GetParent(hwnd);
            if !parent.is_null() {
                let id = GetDlgCtrlID(hwnd).max(0) as usize;
                let wparam = ((HTML_LINK_NOTIFY_CODE as usize) << 16) | id;
                PostMessageW(parent, WM_COMMAND, wparam, hwnd as isize);
            }
        }
    }
}

fn paint_view(hwnd: HWND) {
    unsafe {
        let mut paint: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut paint);
        if hdc.is_null() {
            return;
        }
        let (width, height) = client_size(hwnd);
        if width > 0 && height > 0 {
            let memory = CreateCompatibleDC(hdc);
            let bitmap = CreateCompatibleBitmap(hdc, width, height);
            if !memory.is_null() && !bitmap.is_null() {
                let old = SelectObject(memory, bitmap);
                paint_to_dc(hwnd, memory, width, height);
                BitBlt(hdc, 0, 0, width, height, memory, 0, 0, SRCCOPY);
                SelectObject(memory, old);
            }
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            if !memory.is_null() {
                DeleteDC(memory);
            }
        }
        EndPaint(hwnd, &paint);
    }
}

fn shifted_rect(rect: HtmlRect, scroll_x: i32, scroll_y: i32) -> RECT {
    RECT {
        left: rect.x - scroll_x,
        top: rect.y - scroll_y,
        right: rect.right() - scroll_x,
        bottom: rect.bottom() - scroll_y,
    }
}

fn rect_intersects(rect: &RECT, width: i32, height: i32) -> bool {
    rect.right > 0 && rect.bottom > 0 && rect.left < width && rect.top < height
}

fn paint_to_dc(hwnd: HWND, hdc: HDC, width: i32, height: i32) {
    VIEWS.with(|views| {
        let mut views = views.borrow_mut();
        let Some(state) = views.get_mut(&(hwnd as isize)) else {
            return;
        };
        let page_bg = if state.doc.is_some() {
            state.layout.page_bg
        } else {
            HTML_DEFAULT_PAGE_BG
        };
        unsafe {
            let brush = CreateSolidBrush(rgb_to_colorref(page_bg));
            let rect = RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            };
            FillRect(hdc, &rect, brush);
            DeleteObject(brush as HGDIOBJ);
            SetBkMode(hdc, TRANSPARENT as i32);
            SetStretchBltMode(hdc, HALFTONE);
        }
        if state.doc.is_none() {
            return;
        }
        let scroll_x = state.scroll_x;
        let scroll_y = state.scroll_y;
        let ViewState { layout, fonts, .. } = state;
        for op in &layout.ops {
            match op {
                DrawOp::Fill { rect, color } => {
                    let shifted = shifted_rect(*rect, scroll_x, scroll_y);
                    if !rect_intersects(&shifted, width, height) {
                        continue;
                    }
                    unsafe {
                        let brush = CreateSolidBrush(rgb_to_colorref(*color));
                        FillRect(hdc, &shifted, brush);
                        DeleteObject(brush as HGDIOBJ);
                    }
                }
                DrawOp::Border {
                    rect,
                    color,
                    width: border_width,
                } => {
                    let shifted = shifted_rect(*rect, scroll_x, scroll_y);
                    if !rect_intersects(&shifted, width, height) {
                        continue;
                    }
                    let stroke = (*border_width)
                        .max(1)
                        .min(((shifted.right - shifted.left) / 2).max(1))
                        .min(((shifted.bottom - shifted.top) / 2).max(1));
                    let strips = [
                        (
                            shifted.left,
                            shifted.top,
                            shifted.right,
                            shifted.top + stroke,
                        ),
                        (
                            shifted.left,
                            shifted.bottom - stroke,
                            shifted.right,
                            shifted.bottom,
                        ),
                        (
                            shifted.left,
                            shifted.top + stroke,
                            shifted.left + stroke,
                            shifted.bottom - stroke,
                        ),
                        (
                            shifted.right - stroke,
                            shifted.top + stroke,
                            shifted.right,
                            shifted.bottom - stroke,
                        ),
                    ];
                    unsafe {
                        let brush = CreateSolidBrush(rgb_to_colorref(*color));
                        for (left, top, right, bottom) in strips {
                            if right > left && bottom > top {
                                let strip = RECT {
                                    left,
                                    top,
                                    right,
                                    bottom,
                                };
                                FillRect(hdc, &strip, brush);
                            }
                        }
                        DeleteObject(brush as HGDIOBJ);
                    }
                }
                DrawOp::Image { rect, image } => {
                    let shifted = shifted_rect(*rect, scroll_x, scroll_y);
                    if !rect_intersects(&shifted, width, height) {
                        continue;
                    }
                    if let Some(Some(bitmap)) = layout.image_pixels.get(*image) {
                        if bitmap.width == 0 || bitmap.height == 0 {
                            continue;
                        }
                        let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
                        info.bmiHeader = BITMAPINFOHEADER {
                            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                            biWidth: bitmap.width as i32,
                            biHeight: -(bitmap.height as i32),
                            biPlanes: 1,
                            biBitCount: 32,
                            biCompression: BI_RGB,
                            biSizeImage: 0,
                            biXPelsPerMeter: 0,
                            biYPelsPerMeter: 0,
                            biClrUsed: 0,
                            biClrImportant: 0,
                        };
                        unsafe {
                            StretchDIBits(
                                hdc,
                                shifted.left,
                                shifted.top,
                                shifted.right - shifted.left,
                                shifted.bottom - shifted.top,
                                0,
                                0,
                                bitmap.width as i32,
                                bitmap.height as i32,
                                bitmap.bgra.as_ptr() as *const c_void,
                                &info,
                                DIB_RGB_COLORS,
                                SRCCOPY,
                            );
                        }
                    }
                }
                DrawOp::Placeholder { rect, text } => {
                    let shifted = shifted_rect(*rect, scroll_x, scroll_y);
                    if !rect_intersects(&shifted, width, height) {
                        continue;
                    }
                    unsafe {
                        let background = CreateSolidBrush(rgb_to_colorref(0xEF_EFEF));
                        FillRect(hdc, &shifted, background);
                        DeleteObject(background as HGDIOBJ);
                        let border = CreateSolidBrush(rgb_to_colorref(0x90_9090));
                        FrameRect(hdc, &shifted, border);
                        DeleteObject(border as HGDIOBJ);
                    }
                    let key = FontKey::new("arial", 11, false, true, false, false);
                    if let Some((font, text_height, _)) = fonts.ensure(&key) {
                        unsafe {
                            let old = SelectObject(hdc, font as HGDIOBJ);
                            SetTextColor(hdc, rgb_to_colorref(0x50_5050));
                            let utf16 = wide(text);
                            let text_y = shifted.top
                                + ((shifted.bottom - shifted.top - text_height).max(0)) / 2;
                            TextOutW(
                                hdc,
                                shifted.left + 4,
                                text_y,
                                utf16.as_ptr(),
                                (utf16.len() - 1) as i32,
                            );
                            SelectObject(hdc, old);
                        }
                    }
                }
                DrawOp::Text {
                    x,
                    y,
                    text,
                    font,
                    color,
                    background,
                    line_top,
                    line_h,
                    width: text_width,
                    ..
                } => {
                    let draw_x = *x - scroll_x;
                    let draw_y = *y - scroll_y;
                    let top = *line_top - scroll_y;
                    if *text_width + draw_x < 0
                        || draw_x > width
                        || top + *line_h < 0
                        || top > height
                    {
                        continue;
                    }
                    if let Some(background) = background {
                        unsafe {
                            let brush = CreateSolidBrush(rgb_to_colorref(*background));
                            let rect = RECT {
                                left: draw_x,
                                top,
                                right: draw_x + *text_width,
                                bottom: top + *line_h,
                            };
                            FillRect(hdc, &rect, brush);
                            DeleteObject(brush as HGDIOBJ);
                        }
                    }
                    if let Some((font_handle, _, _)) = fonts.ensure(font) {
                        unsafe {
                            let old = SelectObject(hdc, font_handle as HGDIOBJ);
                            SetTextColor(hdc, rgb_to_colorref(*color));
                            let utf16 = wide(text);
                            TextOutW(
                                hdc,
                                draw_x,
                                draw_y,
                                utf16.as_ptr(),
                                (utf16.len() - 1) as i32,
                            );
                            SelectObject(hdc, old);
                        }
                    }
                }
            }
        }
    });
}

fn call_original_view_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let original = VIEWS.with(|views| {
        views
            .borrow()
            .get(&(hwnd as isize))
            .map(|state| state.original_proc)
    });
    match original.filter(|address| *address != 0) {
        Some(proc_address) => {
            let proc: WndProcFn = unsafe { std::mem::transmute(proc_address) };
            unsafe { CallWindowProcW(Some(proc), hwnd, msg, wparam, lparam) }
        }
        None => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe extern "system" fn html_view_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCDESTROY => {
            let original = VIEWS.with(|views| {
                views
                    .borrow_mut()
                    .remove(&(hwnd as isize))
                    .map(|state| state.original_proc)
            });
            if let Some(proc_address) = original.filter(|address| *address != 0) {
                let proc: WndProcFn = unsafe { std::mem::transmute(proc_address) };
                unsafe {
                    SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc_address);
                    return CallWindowProcW(Some(proc), hwnd, msg, wparam, lparam);
                }
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_PAINT => {
            paint_view(hwnd);
            0
        }
        // Paints the document into an arbitrary DC (PrintWindow/evidence).
        0x0318 /* WM_PRINTCLIENT */ => {
            let hdc = wparam as HDC;
            let (width, height) = client_size(hwnd);
            if !hdc.is_null() && width > 0 && height > 0 {
                paint_to_dc(hwnd, hdc, width, height);
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            sync_view(hwnd);
            0
        }
        WM_VSCROLL | WM_HSCROLL => {
            on_view_scroll(hwnd, msg, wparam);
            0
        }
        WM_MOUSEWHEEL => {
            on_view_wheel(hwnd, wparam);
            0
        }
        WM_KEYDOWN => {
            let _ = view_key_scroll(hwnd, wparam as u32);
            0
        }
        WM_CHAR => 0,
        WM_LBUTTONDOWN => {
            on_view_click(hwnd, lparam);
            0
        }
        WM_SETFOCUS | WM_KILLFOCUS => 0,
        WM_GETDLGCODE => (DLGC_WANTARROWS | DLGC_WANTCHARS) as LRESULT,
        _ => call_original_view_proc(hwnd, msg, wparam, lparam),
    }
}

// ---------------------------------------------------------------------------
// Panel
// ---------------------------------------------------------------------------

fn set_window_topmost(hwnd: HWND, topmost: bool) {
    if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
        return;
    }
    let insert_after = if topmost {
        HWND_TOPMOST
    } else {
        HWND_NOTOPMOST
    };
    unsafe {
        SetWindowPos(
            hwnd,
            insert_after,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        );
    }
}

/// Native F49 help panel (`INITHTML` + `SHOWHTML`/`HIDEHTML`/`CHECKHTML`).
/// The `$HTMLCONTENT` child is a read-only EDIT subclassed into the styled
/// HTML document view (see the module docs and [`HtmlPanel::content_kind`]).
pub struct HtmlPanel {
    pub form: NativeForm,
    pub lang: Lang,
    resources: Resources,
    help_on: bool,
    current_address: Option<String>,
    current_tag: String,
    back_stack: Vec<(String, String)>,
    forward_stack: Vec<(String, String)>,
    source: Option<HtmlContentSource>,
    skipped: &'static [SkippedInstance],
    options: HtmlPanelOptions,
}

impl HtmlPanel {
    /// `INITHTML($XPOS, $YPOS, $W, $H, $EXCLUSIVE)`: creates the hidden
    /// 24-control layered panel (24 = 23 generated rows + `$HTMLCONTENT`
    /// replacing the skipped `Obj`; 1 `Obj` row reported by
    /// [`HtmlPanel::skipped_obj`]).
    pub fn open(options: HtmlPanelOptions, resources: &Resources) -> Result<Self, String> {
        Self::open_with_owner(options, resources, None)
    }

    fn open_with_owner(
        options: HtmlPanelOptions,
        resources: &Resources,
        owner: Option<HWND>,
    ) -> Result<Self, String> {
        let width = options.width.unwrap_or(HTML_DEFAULT_WIDTH);
        let height = options.height.unwrap_or(HTML_DEFAULT_HEIGHT);
        let (editor_x, editor_y) = options.editor_origin.unwrap_or_else(centered_editor_origin);
        let x = options.x.unwrap_or(editor_x + (G_GUI_W - width) / 2);
        let y = options.y.unwrap_or(editor_y + (G_GUI_H - height) / 2);
        let window = html_window_spec(width, height);
        let form = NativeForm::create(
            &window,
            html_panel_controls(width, height),
            &[],
            resources,
            options.lang,
            CreateOptions {
                position: Some((x, y)),
                owner,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        // Subclass the read-only `$HTMLCONTENT` EDIT into the styled HTML
        // document view (F49-I0010 replacement).
        if let Some(content) = form.hwnd_by_var(HTML_CONTENT_VAR) {
            install_html_view(content);
        }
        Ok(Self {
            form,
            lang: options.lang,
            resources: resources.clone(),
            help_on: false,
            current_address: None,
            current_tag: String::new(),
            back_stack: Vec::new(),
            forward_stack: Vec::new(),
            source: None,
            skipped: form_spec().skipped,
            options,
        })
    }

    pub fn options(&self) -> HtmlPanelOptions {
        self.options
    }

    pub fn hwnd(&self) -> HWND {
        self.form.hwnd
    }

    pub fn is_visible(&self) -> bool {
        self.form.is_visible()
    }

    /// `$G_HELP_ON` (38494, 68439–68440, 68276).
    pub fn help_on(&self) -> bool {
        self.help_on
    }

    pub fn is_topmost(&self) -> bool {
        let exstyle = unsafe { GetWindowLongPtrW(self.form.hwnd, GWL_EXSTYLE) } as u32;
        (exstyle & WS_EX_TOPMOST) != 0
    }

    /// `WinSetOnTop($HTMLGUI, "", $EXCLUSIVE)` (68431–68435).
    pub fn set_topmost(&self, topmost: bool) {
        set_window_topmost(self.form.hwnd, topmost);
    }

    /// The skipped inventory rows of F49 (`F49-I0010` `Obj`, 68363).
    pub fn skipped_obj(&self) -> &'static [SkippedInstance] {
        self.skipped
    }

    /// Resolved help file for the panel language (`html/<lang>/modtool.htm`,
    /// fallback `ger`), or the expected path when the file is missing.
    pub fn home_path(&self) -> PathBuf {
        help_file_path(&self.resources, self.lang)
            .unwrap_or_else(|| expected_help_path(&self.resources, self.lang))
    }

    /// `$HTML_HOME` (38591 / 44225 / 52969): path of the current language's
    /// `modtool.htm` (whether or not it exists).
    pub fn home_address(&self) -> String {
        self.home_path().to_string_lossy().into_owned()
    }

    /// Text currently shown in `$HTMLCONTENT` (the full rendered document
    /// text for [`HtmlContentKind::StyledHtml`], the fallback notice for
    /// [`HtmlContentKind::Fallback`]).
    pub fn content_text(&self) -> String {
        self.form.text(HTML_CONTENT_VAR)
    }

    fn content_view_hwnd(&self) -> Option<HWND> {
        self.form.hwnd_by_var(HTML_CONTENT_VAR)
    }

    /// What the content view currently shows (styled HTML document, plain
    /// text fallback rows, honest missing-help fallback, or empty before the
    /// first navigation).
    pub fn content_kind(&self) -> HtmlContentKind {
        let Some(hwnd) = self.content_view_hwnd() else {
            return HtmlContentKind::Empty;
        };
        VIEWS.with(|views| {
            views
                .borrow()
                .get(&(hwnd as isize))
                .map(|state| state.kind)
                .unwrap_or(HtmlContentKind::Empty)
        })
    }

    /// `<title>` of the rendered document (empty when absent; the shipped
    /// Word help page has no `<title>`).
    pub fn document_title(&self) -> String {
        let Some(hwnd) = self.content_view_hwnd() else {
            return String::new();
        };
        VIEWS.with(|views| {
            views
                .borrow()
                .get(&(hwnd as isize))
                .and_then(|state| state.doc.as_ref())
                .map(|doc| doc.title.clone())
                .unwrap_or_default()
        })
    }

    /// Plain text of the rendered document (one line per visual line).
    pub fn document_text(&self) -> String {
        let Some(hwnd) = self.content_view_hwnd() else {
            return String::new();
        };
        VIEWS.with(|views| {
            views
                .borrow()
                .get(&(hwnd as isize))
                .map(|state| state.plain_text.clone())
                .unwrap_or_default()
        })
    }

    /// Alias of [`HtmlPanel::document_text`]: the text produced by the styled
    /// layout.
    pub fn rendered_text(&self) -> String {
        self.document_text()
    }

    /// Visual headings of the rendered document (`h1`–`h6` and paragraphs
    /// dominated by runs ≥ 16 pt, e.g. the shipped page's 24 pt editor
    /// titles and the red 18 pt notice).
    pub fn headings(&self) -> Vec<HtmlHeading> {
        let Some(hwnd) = self.content_view_hwnd() else {
            return Vec::new();
        };
        VIEWS.with(|views| {
            views
                .borrow()
                .get(&(hwnd as isize))
                .map(|state| state.layout.headings.clone())
                .unwrap_or_default()
        })
    }

    /// Links of the rendered document in layout order (text, href, kind,
    /// anchor and clickable line rectangles).
    pub fn links(&self) -> Vec<HtmlLink> {
        let Some(hwnd) = self.content_view_hwnd() else {
            return Vec::new();
        };
        VIEWS.with(|views| {
            views
                .borrow()
                .get(&(hwnd as isize))
                .map(|state| state.layout.links.clone())
                .unwrap_or_default()
        })
    }

    /// All clickable link rectangles flattened (document coordinates).
    pub fn link_rects(&self) -> Vec<HtmlRect> {
        self.links()
            .into_iter()
            .flat_map(|link| link.rects)
            .collect()
    }

    /// Rendered `<img>` occurrences with resolved path, sizes, status and
    /// document rectangle.
    pub fn images(&self) -> Vec<HtmlImage> {
        let Some(hwnd) = self.content_view_hwnd() else {
            return Vec::new();
        };
        VIEWS.with(|views| {
            views
                .borrow()
                .get(&(hwnd as isize))
                .map(|state| state.layout.images.clone())
                .unwrap_or_default()
        })
    }

    /// Placeholder boxes drawn for missing/undecodable images.
    pub fn image_placeholders(&self) -> Vec<HtmlPlaceholder> {
        let Some(hwnd) = self.content_view_hwnd() else {
            return Vec::new();
        };
        VIEWS.with(|views| {
            views
                .borrow()
                .get(&(hwnd as isize))
                .map(|state| state.layout.placeholders.clone())
                .unwrap_or_default()
        })
    }

    /// Named anchors of the rendered document with their document `y`.
    pub fn anchors(&self) -> Vec<HtmlAnchor> {
        let Some(hwnd) = self.content_view_hwnd() else {
            return Vec::new();
        };
        VIEWS.with(|views| {
            views
                .borrow()
                .get(&(hwnd as isize))
                .map(|state| state.layout.anchors.clone())
                .unwrap_or_default()
        })
    }

    /// Anchor names in document order.
    pub fn anchor_names(&self) -> Vec<String> {
        self.anchors()
            .into_iter()
            .map(|anchor| anchor.name)
            .collect()
    }

    /// Document `y` of a named anchor (case-insensitive fallback), `None`
    /// when the anchor does not exist in the current document.
    pub fn anchor_y(&self, name: &str) -> Option<i32> {
        let hwnd = self.content_view_hwnd()?;
        VIEWS.with(|views| {
            views
                .borrow()
                .get(&(hwnd as isize))
                .and_then(|state| find_anchor(&state.layout, name).map(|anchor| anchor.y))
        })
    }

    /// Anchor currently at the top of the viewport, or the anchor targeted by
    /// the last navigation while the view has not been scrolled since.
    pub fn active_anchor(&self) -> Option<String> {
        let hwnd = self.content_view_hwnd()?;
        VIEWS.with(|views| {
            views
                .borrow()
                .get(&(hwnd as isize))
                .and_then(|state| state.active_anchor.clone())
        })
    }

    /// Current scroll offset `(x, y)` in logical px.
    pub fn scroll_offset(&self) -> (i32, i32) {
        let Some(hwnd) = self.content_view_hwnd() else {
            return (0, 0);
        };
        VIEWS.with(|views| {
            views
                .borrow()
                .get(&(hwnd as isize))
                .map(|state| (state.scroll_x, state.scroll_y))
                .unwrap_or((0, 0))
        })
    }

    /// Maximum scroll offset `(x, y)` of the current layout.
    pub fn max_scroll(&self) -> (i32, i32) {
        let Some(hwnd) = self.content_view_hwnd() else {
            return (0, 0);
        };
        VIEWS.with(|views| {
            views
                .borrow()
                .get(&(hwnd as isize))
                .map(max_scroll_xy)
                .unwrap_or((0, 0))
        })
    }

    /// Client size of the content viewport (logical px; excludes the
    /// always-visible scrollbars).
    pub fn viewport_size(&self) -> (i32, i32) {
        let Some(hwnd) = self.content_view_hwnd() else {
            return (0, 0);
        };
        VIEWS.with(|views| {
            views
                .borrow()
                .get(&(hwnd as isize))
                .map(|state| (state.viewport_w, state.viewport_h))
                .unwrap_or((0, 0))
        })
    }

    /// Size of the scrollable document `(content_width, content_height)`.
    pub fn content_size(&self) -> (i32, i32) {
        let Some(hwnd) = self.content_view_hwnd() else {
            return (0, 0);
        };
        VIEWS.with(|views| {
            views
                .borrow()
                .get(&(hwnd as isize))
                .map(|state| (state.layout.content_width, state.layout.content_height))
                .unwrap_or((0, 0))
        })
    }

    /// Body background colour of the rendered document (`0xRRGGBB`).
    pub fn page_background(&self) -> u32 {
        let Some(hwnd) = self.content_view_hwnd() else {
            return HTML_DEFAULT_PAGE_BG;
        };
        VIEWS.with(|views| {
            views
                .borrow()
                .get(&(hwnd as isize))
                .map(|state| {
                    if state.doc.is_some() {
                        state.layout.page_bg
                    } else {
                        HTML_DEFAULT_PAGE_BG
                    }
                })
                .unwrap_or(HTML_DEFAULT_PAGE_BG)
        })
    }

    /// Styled text runs of the rendered document (text, face, size, weight,
    /// decorations, colours, link index and rectangle).
    pub fn text_runs(&self) -> Vec<HtmlTextRun> {
        let Some(hwnd) = self.content_view_hwnd() else {
            return Vec::new();
        };
        VIEWS.with(|views| {
            let views = views.borrow();
            let Some(state) = views.get(&(hwnd as isize)) else {
                return Vec::new();
            };
            if state.doc.is_none() {
                return Vec::new();
            }
            let dpi = state.fonts.dpi.max(1);
            let mut runs = Vec::new();
            for op in &state.layout.ops {
                if let DrawOp::Text {
                    x,
                    text,
                    font,
                    color,
                    background,
                    link,
                    line_top,
                    line_h,
                    width,
                    ..
                } = op
                {
                    runs.push(HtmlTextRun {
                        text: text.clone(),
                        face: font.face.clone(),
                        size_pt: font.px as f32 * 72.0 / dpi as f32,
                        bold: font.bold,
                        italic: font.italic,
                        underline: font.underline,
                        strike: font.strike,
                        color: *color,
                        background: *background,
                        link: *link,
                        rect: HtmlRect::new(*x, *line_top, *width, *line_h),
                    });
                }
            }
            runs
        })
    }

    /// Laid out tables of the current document.
    pub fn tables(&self) -> Vec<HtmlTable> {
        let Some(hwnd) = self.content_view_hwnd() else {
            return Vec::new();
        };
        VIEWS.with(|views| {
            views
                .borrow()
                .get(&(hwnd as isize))
                .map(|state| state.layout.tables.clone())
                .unwrap_or_default()
        })
    }

    /// External URL recorded by the last external link activation (consumed
    /// by [`HtmlPanel::open_website`]).
    pub fn pending_external_url(&self) -> Option<String> {
        let hwnd = self.content_view_hwnd()?;
        VIEWS.with(|views| {
            views
                .borrow()
                .get(&(hwnd as isize))
                .and_then(|state| state.pending_external_url.clone())
        })
    }

    fn set_pending_external_url(&self, url: Option<String>) {
        if let Some(hwnd) = self.content_view_hwnd() {
            VIEWS.with(|views| {
                if let Some(state) = views.borrow_mut().get_mut(&(hwnd as isize)) {
                    state.pending_external_url = url;
                }
            });
        }
    }

    /// Scroll the styled view to document coordinates `(x, y)` (clamped to
    /// the scrollable range). Returns whether the offset changed.
    pub fn scroll_to(&mut self, x: i32, y: i32) -> bool {
        let Some(hwnd) = self.content_view_hwnd() else {
            return false;
        };
        scroll_view_to(hwnd, x, y)
    }

    /// Scroll the styled view by `(dx, dy)` logical px.
    pub fn scroll_by(&mut self, dx: i32, dy: i32) -> bool {
        let Some(hwnd) = self.content_view_hwnd() else {
            return false;
        };
        scroll_view_by(hwnd, dx, dy)
    }

    /// Scroll to a named anchor of the current document without changing the
    /// history (the view reports it as [`HtmlPanel::active_anchor`]).
    pub fn scroll_to_anchor(&mut self, anchor: &str) -> bool {
        let Some(hwnd) = self.content_view_hwnd() else {
            return false;
        };
        let found = VIEWS.with(|views| {
            let mut views = views.borrow_mut();
            let Some(state) = views.get_mut(&(hwnd as isize)) else {
                return false;
            };
            let found = scroll_state_to_anchor(state, anchor);
            if found {
                clamp_state_scroll(state);
            }
            found
        });
        if found {
            sync_view(hwnd);
        }
        found
    }

    /// Feed a key press to the view's scrolling handler (PgUp/PgDn/Up/Down/
    /// Home/End/Left/Right/Space). Returns `true` when the key was handled.
    pub fn handle_view_key(&mut self, vk: u32) -> bool {
        let Some(hwnd) = self.content_view_hwnd() else {
            return false;
        };
        view_key_scroll(hwnd, vk)
    }

    fn take_pending_link_href(&self) -> Option<String> {
        let hwnd = self.content_view_hwnd()?;
        VIEWS.with(|views| {
            let mut views = views.borrow_mut();
            let state = views.get_mut(&(hwnd as isize))?;
            let index = state.pending_link.take()?;
            state.layout.links.get(index).map(|link| link.href.clone())
        })
    }

    /// Activate a rendered link by its [`HtmlPanel::links`] index.
    ///
    /// * `#anchor` → same-page anchor navigation (fresh history entry, scroll
    ///   to the anchor) returning [`HtmlCommand::Navigate`];
    /// * `http(s)`/`mailto` → records the URL as
    ///   [`HtmlPanel::pending_external_url`] and returns
    ///   [`HtmlCommand::Website`] (the caller launches the browser through
    ///   [`HtmlPanel::open_website`], never automatically);
    /// * other relative links → `None`.
    pub fn activate_link(&mut self, index: usize) -> Option<HtmlCommand> {
        let hwnd = self.content_view_hwnd()?;
        let href = VIEWS.with(|views| {
            views
                .borrow()
                .get(&(hwnd as isize))
                .and_then(|state| state.layout.links.get(index).map(|link| link.href.clone()))
        })?;
        self.activate_href(&href)
    }

    fn activate_href(&mut self, href: &str) -> Option<HtmlCommand> {
        let href = href.trim();
        if href.is_empty() {
            return None;
        }
        if let Some(fragment) = href.strip_prefix('#') {
            let anchor = fragment.trim();
            let tag = format!("#{anchor}");
            let address = self
                .current_address
                .clone()
                .unwrap_or_else(|| self.home_address());
            self.navigate_fresh(&address, &tag);
            return Some(HtmlCommand::Navigate { address, tag });
        }
        let lower = href.to_ascii_lowercase();
        if lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("mailto:")
        {
            self.set_pending_external_url(Some(href.to_owned()));
            return Some(HtmlCommand::Website);
        }
        None
    }

    /// The held help page text directly (`$HTMLCONTENT` content).
    pub fn source(&self) -> Option<&HtmlContentSource> {
        self.source.as_ref()
    }

    /// Whether the content area shows the honest missing-help fallback.
    pub fn content_is_fallback(&self) -> bool {
        matches!(self.source, Some(HtmlContentSource::Fallback { .. }))
    }

    /// Reason of the last fallback (`None` when real help text is shown).
    pub fn fallback_reason(&self) -> Option<&str> {
        match &self.source {
            Some(HtmlContentSource::Fallback { reason }) => Some(reason.as_str()),
            _ => None,
        }
    }

    /// Whether the requested anchor existed in the loaded help file
    /// (`None` before any navigation or when the fallback is shown).
    pub fn anchor_found(&self) -> Option<bool> {
        match &self.source {
            Some(HtmlContentSource::HelpFile { anchor_found, .. }) => Some(*anchor_found),
            _ => None,
        }
    }

    /// Address (file path) of the page currently shown.
    pub fn current_address(&self) -> Option<&str> {
        self.current_address.as_deref()
    }

    /// Fragment of the page currently shown (`"#producteditor"`, …).
    pub fn current_tag(&self) -> &str {
        &self.current_tag
    }

    /// `current_address + current_tag`.
    pub fn current_target(&self) -> String {
        format!(
            "{}{}",
            self.current_address.as_deref().unwrap_or(""),
            self.current_tag
        )
    }

    pub fn can_go_back(&self) -> bool {
        !self.back_stack.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.forward_stack.is_empty()
    }

    pub fn back_len(&self) -> usize {
        self.back_stack.len()
    }

    pub fn forward_len(&self) -> usize {
        self.forward_stack.len()
    }

    /// Load `address` + `tag` into `$HTMLCONTENT` (no history change): parse
    /// the help HTML, lay it out in the styled view, scroll to `tag` (missing
    /// anchor → top like IE) and mirror the rendered plain text into the
    /// read-only EDIT window text.
    fn load_target(&mut self, address: &str, tag: &str) {
        let path = PathBuf::from(address);
        let anchor = tag.trim().trim_start_matches('#').trim().to_owned();
        let content_hwnd = self.form.hwnd_by_var(HTML_CONTENT_VAR);
        let content = match fs::read(&path) {
            Ok(bytes) => {
                let html = decode_html_bytes(&bytes);
                let doc = parse_html(&html);
                if doc_has_visible_content(&doc) {
                    if let Some(hwnd) = content_hwnd {
                        let (plain, found) = commit_view_document(
                            hwnd,
                            doc,
                            Some(path.clone()),
                            &self.resources,
                            HtmlContentKind::StyledHtml,
                            &anchor,
                        );
                        self.source = Some(HtmlContentSource::HelpFile {
                            path: path.clone(),
                            anchor_found: found,
                        });
                        plain
                    } else {
                        let plain = html_to_plain_text(&html);
                        self.source = Some(HtmlContentSource::HelpFile {
                            path: path.clone(),
                            anchor_found: false,
                        });
                        plain
                    }
                } else {
                    // HTML parse produced nothing renderable: fall back to
                    // plain text, or to the honest fallback notice.
                    let plain_text = html_to_plain_text(&html);
                    if plain_text.trim().is_empty() {
                        let reason = format!("help page has no text: {}", path.display());
                        self.source = Some(HtmlContentSource::Fallback {
                            reason: reason.clone(),
                        });
                        let message = fallback_content(&reason);
                        if let Some(hwnd) = content_hwnd {
                            let doc = document_from_plain_text(&message);
                            let _ = commit_view_document(
                                hwnd,
                                doc,
                                Some(path.clone()),
                                &self.resources,
                                HtmlContentKind::Fallback,
                                "",
                            );
                        }
                        message
                    } else {
                        self.source = Some(HtmlContentSource::HelpFile {
                            path: path.clone(),
                            anchor_found: false,
                        });
                        if let Some(hwnd) = content_hwnd {
                            let doc = document_from_plain_text(&plain_text);
                            let _ = commit_view_document(
                                hwnd,
                                doc,
                                Some(path.clone()),
                                &self.resources,
                                HtmlContentKind::PlainText,
                                "",
                            );
                        }
                        plain_text
                    }
                }
            }
            Err(error) => {
                let reason = format!("cannot read {}: {error}", path.display());
                self.source = Some(HtmlContentSource::Fallback {
                    reason: reason.clone(),
                });
                let message = fallback_content(&reason);
                if let Some(hwnd) = content_hwnd {
                    let doc = document_from_plain_text(&message);
                    let _ = commit_view_document(
                        hwnd,
                        doc,
                        Some(path.clone()),
                        &self.resources,
                        HtmlContentKind::Fallback,
                        "",
                    );
                }
                message
            }
        };
        // Write the rendered text into the EDIT window text first, then
        // re-apply the view's scrollbars (the EDIT proc recalculates its own
        // scrollbars on WM_SETTEXT).
        self.form.set_text(HTML_CONTENT_VAR, &content);
        if let Some(hwnd) = content_hwnd {
            sync_view(hwnd);
        }
        self.current_address = Some(address.to_owned());
        self.current_tag = tag.to_owned();
    }

    /// Fresh navigation: pushes the previous page onto the back stack and
    /// clears the forward stack.
    fn navigate_fresh(&mut self, address: &str, tag: &str) {
        if let Some(previous) = self.current_address.clone() {
            if previous != address || self.current_tag != tag {
                let previous_tag = std::mem::take(&mut self.current_tag);
                self.back_stack.push((previous, previous_tag));
            }
        }
        self.forward_stack.clear();
        self.load_target(address, tag);
    }

    /// `SHOWHTML($ADDRESS = "", $TAG = "", $EXCLUSIVE = 1, $_X = -1, $_Y = -1)`
    /// (68423–68441).
    ///
    /// Sets the title label to `GUI_TRANSLATE("Help")`, sets topmost from
    /// `exclusive`, navigates to `address` + `tag` (empty `address` = the
    /// current language's `modtool.htm`), shows the hidden panel and sets
    /// `$G_HELP_ON = 1`. `$_X/$_Y` repositioning is available through
    /// [`HtmlPanel::move_to`].
    pub fn show_html(&mut self, address: &str, tag: &str, exclusive: bool) -> HtmlCommand {
        let address = if address.is_empty() {
            self.home_address()
        } else {
            address.to_owned()
        };
        let title = translate(self.lang, "Help");
        self.form.set_text("$LBHTMLTOP", &title);
        self.navigate_fresh(&address, tag);
        if !self.help_on {
            self.form.show();
            self.help_on = true;
        }
        // WinSetOnTop($HTMLGUI, "", $EXCLUSIVE) (68431–68435). Applied after
        // the first ShowWindow so WS_EX_TOPMOST is set on the visible window.
        self.set_topmost(exclusive);
        HtmlCommand::Navigate {
            address,
            tag: tag.to_owned(),
        }
    }

    /// `INFOBOX($TAG = "", $_X = -1, $_Y = -1)` (68268–68274): opens the local
    /// help page at the current language with `$TAG`, exclusive (topmost).
    pub fn info_box(&mut self, tag: &str) -> HtmlCommand {
        let address = self.home_address();
        self.show_html(&address, tag, true)
    }

    /// Complete `INFOBOX($TAG, $_X = -1, $_Y = -1)` (68268–68274): resolves
    /// `html/<lang>/modtool.htm` (fallback `html/ger/modtool.htm`, 68269–68272)
    /// and opens the native F49 popup showing `tag` exclusive (topmost) like
    /// `SHOWHTML($HELPFILE, $TAG, 1, -1, -1)` (68273, 68423–68441).
    ///
    /// The panel stays a separate top-level layered popup (never a child
    /// clipped inside the calling tool dialog); `parent` is only used as its
    /// Win32 owner when non-null. Positioning follows `INITHTML`'s default
    /// editor-relative centre (`$G_GUI_X + (1600-640)/2`, `$G_GUI_Y +
    /// (692-590)/2`). Returns `Err` when the help file is missing so callers
    /// can keep an honest notice (no browser fallback).
    pub fn open_info_box(
        resources: &Resources,
        lang: Lang,
        tag: &str,
        parent: HWND,
    ) -> Result<Self, String> {
        if help_file_path(resources, lang).is_none() {
            return Err(format!(
                "help file html/{}/modtool.htm (fallback html/ger/modtool.htm) not found",
                lang.suffix()
            ));
        }
        let options = HtmlPanelOptions {
            lang,
            ..HtmlPanelOptions::default()
        };
        let owner = (!parent.is_null()).then_some(parent);
        let mut panel = Self::open_with_owner(options, resources, owner)?;
        panel.info_box(tag);
        Ok(panel)
    }

    /// `WinMove($HTMLGUI, "", $_X, $_Y)` (68425–68427): move the panel to an
    /// explicit screen position.
    pub fn move_to(&self, x: i32, y: i32) {
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(self.form.hwnd, &mut rect);
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        unsafe {
            SetWindowPos(
                self.form.hwnd,
                std::ptr::null_mut(),
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOZORDER,
            );
        }
    }

    /// `HIDEHTML()` (68275–68278): `$G_HELP_ON = 0; GUISetState(@SW_HIDE,
    /// $HTMLGUI)` — the window stays alive and can be shown again.
    pub fn hide_html(&mut self) {
        self.help_on = false;
        self.form.hide();
    }

    /// `<<` / IE `back`: navigate to the previous page in the native history
    /// stack. Returns `true` when a history entry existed.
    pub fn go_back(&mut self) -> bool {
        let Some((address, tag)) = self.back_stack.pop() else {
            return false;
        };
        if let Some(current) = self.current_address.clone() {
            let current_tag = std::mem::take(&mut self.current_tag);
            self.forward_stack.push((current, current_tag));
        }
        self.load_target(&address, &tag);
        true
    }

    /// `>>` / IE `forward`. Returns `true` when a history entry existed.
    pub fn go_forward(&mut self) -> bool {
        let Some((address, tag)) = self.forward_stack.pop() else {
            return false;
        };
        if let Some(current) = self.current_address.clone() {
            let current_tag = std::mem::take(&mut self.current_tag);
            self.back_stack.push((current, current_tag));
        }
        self.load_target(&address, &tag);
        true
    }

    fn navigate_home_section(&mut self, tag: &str) -> HtmlCommand {
        let address = self.home_address();
        self.navigate_fresh(&address, tag);
        HtmlCommand::Navigate {
            address,
            tag: tag.to_owned(),
        }
    }

    /// `CHECKHTML($NMSG)` (68279–68340) for one control variable.
    ///
    /// Topic labels / Home / Content navigate the native content area; Back
    /// and Forward walk the native history stack; Exit hides the panel;
    /// Website returns [`HtmlCommand::Website`] (browser launch is left to
    /// the caller); Stop and the video-popup close are reported without side
    /// effects; anything else returns `None` (AutoIt returns 0/unset).
    pub fn check_html(&mut self, var: &str) -> Option<HtmlCommand> {
        match var {
            "$IDBUTTON_CONTENT" => Some(self.navigate_home_section(ANCHOR_CONTENT)),
            "$IDBUTTON_HOME" => Some(self.navigate_home_section(ANCHOR_TITLE)),
            "$IDBUTTON_BACK" => {
                self.go_back();
                Some(HtmlCommand::Back)
            }
            "$IDBUTTON_FORWARD" => {
                self.go_forward();
                Some(HtmlCommand::Forward)
            }
            "$IDBUTTON_STOP" => Some(HtmlCommand::Stop),
            "$IDBUTTON_EXIT" => {
                self.hide_html();
                Some(HtmlCommand::Hide)
            }
            "$IDBUTTON_VIDEOS" => {
                // The Website button opens `$WEBURL`, not a previously
                // clicked external document link.
                self.set_pending_external_url(None);
                Some(HtmlCommand::Website)
            }
            "$IDBUTTON_VIDEOSCLOSE" => Some(HtmlCommand::VideoClose),
            other => {
                let topic = HtmlTopic::from_var(other)?;
                Some(self.navigate_home_section(topic.anchor()))
            }
        }
    }

    /// Feed one native event to the panel (`CHECKHTML` dispatch + close
    /// handling + link notifications). Returns the handled [`HtmlCommand`],
    /// if any.
    pub fn handle_event(&mut self, event: UiEvent) -> Option<HtmlCommand> {
        match event {
            // A click on a rendered document link arrives as a `WM_COMMAND`
            // from the `$HTMLCONTENT` view with the custom notification code.
            UiEvent::Command { window, id, code }
                if window == self.form.hwnd as isize && code == HTML_LINK_NOTIFY_CODE =>
            {
                let content_id = self.form.control_id_for_var(HTML_CONTENT_VAR)?;
                if id != content_id {
                    return None;
                }
                let href = self.take_pending_link_href()?;
                self.activate_href(&href)
            }
            UiEvent::Command { window, id, code }
                if window == self.form.hwnd as isize && code == 0 =>
            {
                let var = self.form.var_by_control_id(id)?;
                self.check_html(var)
            }
            UiEvent::Close { window } if window == self.form.hwnd as isize => {
                self.hide_html();
                Some(HtmlCommand::Hide)
            }
            _ => None,
        }
    }

    /// `SHOWVIDEO(...)` (68341–68344): opens `$WEBURL` (Website button) or
    /// the external URL of the last clicked help-document link in the default
    /// browser via `ShellExecuteW`.
    pub fn open_website(&self) -> Result<(), String> {
        let url = if let Some(hwnd) = self.content_view_hwnd() {
            VIEWS.with(|views| {
                views
                    .borrow_mut()
                    .get_mut(&(hwnd as isize))
                    .and_then(|state| state.pending_external_url.take())
            })
        } else {
            None
        };
        match url {
            Some(url) => show_video(&url),
            None => show_video(HTML_WEB_URL),
        }
    }

    /// Destroy the panel (the source destroys `$HTMLGUI` in `SETLANG`
    /// 52970–52972; there is no dedicated AutoIt destroy helper otherwise).
    pub fn close(self) {
        drop(self);
    }
}

/// `INFOBOX($TAG = "", $_X = -1, $_Y = -1)` (68268–68274): open the native F49
/// help popup at `tag` (`#modmanager`, `#savemod`, …), exclusive (topmost),
/// owned by `parent` when non-null. Returns `Err` when the help HTML file is
/// missing (callers keep an honest notice; no browser fallback).
pub fn open_info_box(
    resources: &Resources,
    lang: Lang,
    tag: &str,
    parent: HWND,
) -> Result<HtmlPanel, String> {
    HtmlPanel::open_info_box(resources, lang, tag, parent)
}

/// Show `tag` in a dialog's `INFOBOX` panel slot, lazily creating the native
/// F49 panel ([`open_info_box`]) and reusing it for later anchors like the
/// AutoIt global `$HTMLGUI`. A language change drops and recreates the panel.
pub fn show_info_box(
    slot: &mut Option<HtmlPanel>,
    resources: &Resources,
    lang: Lang,
    tag: &str,
    parent: HWND,
) -> Result<(), String> {
    if let Some(panel) = slot.as_mut() {
        if panel.lang == lang {
            panel.info_box(tag);
            return Ok(());
        }
        if let Some(old) = slot.take() {
            old.close();
        }
    }
    *slot = Some(HtmlPanel::open_info_box(resources, lang, tag, parent)?);
    Ok(())
}

/// Feed one UI event to a dialog's `INFOBOX` panel slot (the `CHECKHTML`
/// loop): panel command/close/destroy events go through
/// [`HtmlPanel::handle_event`], `Website` opens the documented external URL,
/// `Hide`/close drops the panel, and `Esc` while visible hides it. Returns
/// `true` when the event was consumed by the help panel.
pub fn dispatch_info_box(slot: &mut Option<HtmlPanel>, event: UiEvent) -> bool {
    let Some(panel) = slot.as_mut() else {
        return false;
    };
    let hwnd = panel.hwnd() as isize;
    let belongs = matches!(
        event,
        UiEvent::Command { window, .. }
            | UiEvent::Close { window }
            | UiEvent::Destroyed { window }
            if window == hwnd
    );
    if belongs {
        let command = panel.handle_event(event);
        let website = matches!(command, Some(HtmlCommand::Website));
        let hide = matches!(command, Some(HtmlCommand::Hide))
            || matches!(event, UiEvent::Destroyed { .. });
        if website {
            let _ = panel.open_website();
        }
        if hide && let Some(panel) = slot.take() {
            panel.close();
        }
        return true;
    }
    if panel.is_visible() && matches!(event, UiEvent::Key { vk, .. } if vk == 0x1B) {
        if let Some(panel) = slot.take() {
            panel.close();
        }
        return true;
    }
    false
}

/// Hide and destroy the `INFOBOX` panel in `slot` (dialog close/drop).
pub fn close_info_box(slot: &mut Option<HtmlPanel>) {
    if let Some(panel) = slot.take() {
        panel.close();
    }
}

/// `SHOWVIDEO($S_URL)` (68341–68344): `ObjCreate("Shell.Application").Open`
/// is replaced by `ShellExecuteW("open", url)` (no COM). Returns an error when
/// the URL is empty or the shell cannot start.
pub fn show_video(url: &str) -> Result<(), String> {
    if url.trim().is_empty() {
        return Err("empty URL".to_owned());
    }
    let url_wide = wide(url);
    let verb = wide("open");
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            url_wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
    if result as isize <= 32 {
        return Err(format!(
            "ShellExecuteW failed for {url} (code {})",
            result as isize
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_1252_decoding_handles_umlauts_and_utf8() {
        assert_eq!(decode_html_bytes(b"Gr\xfc\xdfe"), "Grüße");
        assert_eq!(decode_html_bytes(b"Preis \x80 5"), "Preis € 5");
        assert_eq!(decode_html_bytes(&[0xEF, 0xBB, 0xBF, b'O', b'K']), "OK");
        assert_eq!(
            decode_html_bytes("schon UTF-8 äöü".as_bytes()),
            "schon UTF-8 äöü"
        );
    }

    #[test]
    fn html_to_plain_text_strips_markup_and_decodes_entities() {
        let html = "<html><head><style>p { color: red; }</style></head><body>\
            <!-- comment --><p class=MsoNormal><b>Hallo</b> &amp; <i>Welt</i>&nbsp;!</p>\
            <script>alert('x')</script><p>Zeile 2<br>Zeile 3</p>\
            <table><tr><td>A</td><td>B</td></tr></table></body></html>";
        let text = html_to_plain_text(html);
        assert!(text.contains("Hallo & Welt !"), "{text}");
        assert!(text.contains("Zeile 2\nZeile 3"), "{text}");
        assert!(text.contains("A\tB"), "{text}");
        assert!(!text.contains("alert"));
        assert!(!text.contains("color: red"));
        assert!(!text.contains("comment"));
    }

    #[test]
    fn anchor_extraction_respects_body_anchors_and_boundaries() {
        let html = "<html><head><a name=title>head</a></head><body>\
            <p><a name=welcome></a>Willkommen</p>\
            <p><a name=producteditor></a>Produkt-Editor Text</p>\
            <p><a name=producteditor_extra></a>Andere Sektion</p>\
            <p><a name=farmeditor></a>Farm-Editor Text</p></body></html>";
        let product = extract_anchor_text(html, "#producteditor", 1000).unwrap();
        assert!(product.starts_with("Produkt-Editor Text"), "{product}");
        assert!(!product.contains("Andere Sektion"));
        let farm = extract_anchor_text(html, "farmeditor", 1000).unwrap();
        assert!(farm.starts_with("Farm-Editor Text"), "{farm}");
        assert!(extract_anchor_text(html, "#missing", 1000).is_none());
        assert!(extract_anchor_text(html, "#", 1000).is_none());
        // #title only exists in <head> → not a body anchor (absent).
        assert!(extract_anchor_text(html, "#title", 1000).is_none());
        let start = extract_start_text(html, 1000);
        assert!(start.starts_with("Willkommen"), "{start}");
        assert!(!start.contains("head"));
    }

    #[test]
    fn truncation_is_char_safe() {
        let text = "äöü".repeat(10);
        let cut = truncate_text(&text, 10);
        assert!(cut.ends_with("\n..."));
        assert_eq!(cut.chars().count(), 10);
        assert_eq!(truncate_text("short", 10), "short");
    }

    #[test]
    fn topic_vars_and_anchors_match_checkhtml() {
        assert_eq!(
            HtmlTopic::from_var("$IDBUTTON_PRODUCT"),
            Some(HtmlTopic::Product)
        );
        assert_eq!(HtmlTopic::Product.anchor(), "#producteditor");
        assert_eq!(HtmlTopic::Research.anchor(), "#research");
        assert_eq!(HtmlTopic::from_var("$IDBUTTON_EXIT"), None);
    }

    #[test]
    fn parse_html_builds_tree_and_skips_comments_conditionals_and_style_blocks() {
        fn text_of(nodes: &[HtmlNode]) -> String {
            let mut out = String::new();
            for node in nodes {
                match node {
                    HtmlNode::Text(text) => out.push_str(text),
                    HtmlNode::Element(element) => out.push_str(&text_of(&element.children)),
                }
            }
            out
        }
        let html = "<html><head><title>T &amp; X</title><style>p { color: red; }</style></head>\
            <body bgcolor=\"#D8CDA4\" link=\"#0563C1\" text=\"#112233\">\
            <!-- comment <p>hidden</p> --><![if !vml]><p class=MsoNormal>\
            <a name=welcome></a><b>Hallo</b> &amp; Welt&nbsp;!<br>Zeile 2\
            <![if !supportLineBreakNewLine]><![endif]><o:p>&nbsp;</o:p>\
            <p>Zweiter Absatz<table border=1><tr><td>A</td><td>B</td></tr></table>\
            <img src=\"x.png\" width=10 height=20>\
            </body></html>";
        let doc = parse_html(html);
        assert_eq!(doc.title, "T & X");
        assert_eq!(doc.bgcolor, Some(0xD8CDA4));
        assert_eq!(doc.link_color, Some(0x0563C1));
        assert_eq!(doc.text_color, Some(0x112233));
        let tags: Vec<&str> = doc
            .root
            .iter()
            .map(|node| match node {
                HtmlNode::Element(element) => element.tag.as_str(),
                HtmlNode::Text(_) => "#text",
            })
            .collect();
        assert_eq!(tags, vec!["p", "p", "table", "img"], "{tags:?}");
        let first = doc.root[0].as_element().unwrap();
        let anchor = first
            .children
            .iter()
            .filter_map(HtmlNode::as_element)
            .find(|element| element.tag == "a")
            .unwrap();
        assert_eq!(anchor.attr("name"), Some("welcome"));
        assert!(anchor.attr("href").is_none());
        let text = text_of(&first.children);
        assert!(text.contains("Hallo & Welt\u{00A0}!"), "{text:?}");
        assert!(text.contains("Zeile 2"));
        assert!(!text.contains("supportLineBreakNewLine"));
        assert!(!text.contains("color: red"));
        let second = doc.root[1].as_element().unwrap();
        assert!(text_of(&second.children).contains("Zweiter Absatz"));
        let table = doc.root[2].as_element().unwrap();
        let row = table
            .children
            .iter()
            .filter_map(HtmlNode::as_element)
            .find(|element| element.tag == "tr")
            .unwrap();
        let cells: Vec<&HtmlElement> = row
            .children
            .iter()
            .filter_map(HtmlNode::as_element)
            .filter(|element| element.tag == "td")
            .collect();
        assert_eq!(cells.len(), 2);
        assert_eq!(text_of(&cells[0].children), "A");
        assert_eq!(text_of(&cells[1].children), "B");
        let image = doc.root[3].as_element().unwrap();
        assert_eq!(image.attr("src"), Some("x.png"));
        assert_eq!(image.attr("width"), Some("10"));
        assert_eq!(image.attr("height"), Some("20"));
    }

    #[test]
    fn inline_styles_colors_and_plain_documents_parse() {
        let style = parse_inline_style(
            "font-size:24.0pt;line-height:115%;font-family:\"Bookman Old Style\",serif;\
             color:red;mso-no-proof:yes",
        );
        assert_eq!(style.font_size_pt, Some(24.0));
        assert_eq!(style.line_height, Some(1.15));
        assert_eq!(
            style.font_family.as_deref(),
            Some("\"Bookman Old Style\",serif")
        );
        assert_eq!(style.color, Some(0xFF0000));
        let style = parse_inline_style(
            "font-weight:bold;font-style:italic;text-decoration:underline line-through;\
             text-align:justify;margin-left:14.2pt;text-indent:-18pt;vertical-align:sub;\
             display:none;background-color:#D8CDA4",
        );
        assert_eq!(style.bold, Some(true));
        assert_eq!(style.italic, Some(true));
        assert_eq!(style.underline, Some(true));
        assert_eq!(style.strike, Some(true));
        assert_eq!(style.text_align, Some(HtmlTextAlign::Justify));
        assert!((style.margin_left_pt.unwrap() - 14.2).abs() < 0.01);
        assert!((style.text_indent_pt.unwrap() + 18.0).abs() < 0.01);
        assert_eq!(style.sub, Some(true));
        assert!(style.display_none);
        assert_eq!(style.background, Some(0xD8CDA4));
        assert_eq!(parse_color("#D8CDA4"), Some(0xD8CDA4));
        assert_eq!(parse_color("#abc"), Some(0xAABBCC));
        assert_eq!(parse_color("rgb(1,2,3)"), Some(0x010203));
        assert_eq!(parse_color("windowtext"), Some(0x000000));
        assert_eq!(parse_color("bogus"), None);
        let plain = document_from_plain_text("eins\nzwei");
        assert_eq!(plain.root.len(), 2);
        assert!(doc_has_visible_content(&plain));
    }

    #[test]
    fn css_parser_cascade_font_shorthand_and_box_styles_parse() {
        let css = "/* comment */ <!-- @font-face { font-family: X; } \
            @page WordSection1 { margin: 2cm; } \
            p.MsoNormal, li.MsoNormal { margin: 0cm 0cm 8pt 0cm; line-height: 105%; \
                font-size: 11pt; font-family: \"Calibri\", sans-serif; } \
            a:link { color: #0563C1; text-decoration: underline; } \
            a:visited { color: #954F72; } \
            #lead { color: #C00000; } .note { color: #808080; } \
            p.note.wide { color: #0070C0; } \
            .desc .child { color: #FF00FF; } -->";
        let rules = parse_css(css);
        assert!(!rules.iter().any(|rule| rule.selector.contains("@page")));
        assert!(!rules.iter().any(|rule| rule.selector.contains("font-face")));
        let normal = rules
            .iter()
            .find(|rule| rule.selector == "p.MsoNormal")
            .unwrap();
        assert_eq!(normal.style.margin_top_pt, Some(0.0));
        assert_eq!(normal.style.margin_bottom_pt, Some(8.0));
        assert_eq!(normal.style.font_size_pt, Some(11.0));
        assert_eq!(normal.style.line_height, Some(1.05));
        assert_eq!(
            normal.style.font_family.as_deref(),
            Some("\"Calibri\", sans-serif")
        );
        assert_eq!(normal.compound.specificity, 11);
        let link = rules.iter().find(|rule| rule.selector == "a:link").unwrap();
        assert!(link.compound.link_pseudo && !link.compound.never_matches);
        assert_eq!(link.compound.specificity, 11);
        assert_eq!(link.style.color, Some(0x05_63C1));
        assert_eq!(link.style.underline, Some(true));
        let visited = rules
            .iter()
            .find(|rule| rule.selector == "a:visited")
            .unwrap();
        assert!(visited.compound.never_matches, "no visited-link tracking");
        let descendant = rules
            .iter()
            .find(|rule| rule.selector == ".desc .child")
            .unwrap();
        assert!(descendant.compound.never_matches, "combinators unsupported");

        // Cascade: tag < class < tag.class.class < id; later rule merges;
        // inline style overrides everything.
        let cascade = parse_css(
            "p { color: #112233; } .note { color: #808080; } \
             p.note.wide { color: #0070C0; } #lead { color: #C00000; } \
             #lead { font-weight: bold; }",
        );
        let mut element = HtmlElement {
            tag: "p".to_owned(),
            ..HtmlElement::default()
        };
        element
            .attrs
            .push(("class".to_owned(), "note wide".to_owned()));
        let style = resolve_element_style(&cascade, &element);
        assert_eq!(style.color, Some(0x00_70C0));
        element.attrs.push(("id".to_owned(), "lead".to_owned()));
        let style = resolve_element_style(&cascade, &element);
        assert_eq!(style.color, Some(0xC0_0000), "id beats classes and tag");
        assert_eq!(style.bold, Some(true), "later #lead rule merges");
        element.style.color = Some(0x12_3456);
        let style = resolve_element_style(&cascade, &element);
        assert_eq!(style.color, Some(0x12_3456), "inline style wins");

        // CSS `font` shorthand (used by Word's list bullet spacers).
        let font = parse_inline_style("font:7.0pt \"Times New Roman\"");
        assert_eq!(font.font_size_pt, Some(7.0));
        assert_eq!(font.font_family.as_deref(), Some("\"Times New Roman\""));
        assert_eq!(font.bold, Some(false));
        assert_eq!(font.italic, Some(false));
        let font = parse_inline_style("font: bold italic 12pt/1.2 Arial, sans-serif");
        assert_eq!(font.font_size_pt, Some(12.0));
        assert_eq!(font.line_height, Some(1.2));
        assert_eq!(font.bold, Some(true));
        assert_eq!(font.italic, Some(true));
        assert_eq!(font.font_family.as_deref(), Some("Arial, sans-serif"));

        // Padding / border / width / border-collapse declarations.
        let boxed = parse_inline_style(
            "padding: 4px 8px; border: 2px solid #804000; width: 50%; \
             border-collapse: collapse; margin-left: 20px; margin-right: 10px",
        );
        assert_eq!(boxed.padding_top_pt, Some(3.0), "4px = 3pt");
        assert_eq!(boxed.padding_left_pt, Some(6.0), "8px = 6pt");
        assert_eq!(boxed.border_width_pt, Some(1.5), "2px = 1.5pt");
        assert_eq!(boxed.border_color, Some(0x80_4000));
        assert_eq!(boxed.width, Some(HtmlLength::Percent(50.0)));
        assert!(boxed.border_collapse);
        assert_eq!(boxed.margin_left_pt, Some(15.0));
        assert_eq!(boxed.margin_right_pt, Some(7.5));
        let none_border = parse_inline_style("border: none");
        assert_eq!(none_border.border_width_pt, Some(0.0));

        // IE-like font-family resolution: missing named fonts fall through to
        // the generic family, finally Times New Roman.
        assert_eq!(
            resolve_font_face("\"Definitely Missing Font 123\",serif"),
            "times new roman"
        );
        assert_eq!(resolve_font_face("monospace"), "courier new");
        assert_eq!(resolve_font_face("Arial, sans-serif"), "arial");
        assert_eq!(resolve_font_face(""), "times new roman");
    }
}
