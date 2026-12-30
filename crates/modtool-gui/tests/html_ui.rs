//! Native F49 `INITHTML` help-panel tests: real Win32 form creation from the
//! dynamic AutoIt layout formulas, content extraction/navigation/fallback,
//! history, `CHECKHTML` event dispatch and the replaced `Obj` row.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::fs;
use std::path::Path;

use modtool_gui::form::Lang;
use modtool_gui::form_data_extra;
use modtool_gui::html_ui::{
    self, ANCHOR_CONTENT, ANCHOR_FARM, ANCHOR_PRODUCT, ANCHOR_RESEARCH, ANCHOR_TITLE,
    HTML_CONTENT_INSTANCE, HTML_CONTENT_VAR, HTML_DEFAULT_HEIGHT, HTML_DEFAULT_WIDTH,
    HTML_LINK_NOTIFY_CODE, HTML_WEB_URL, HtmlCommand, HtmlContentKind, HtmlContentSource,
    HtmlElement, HtmlImageStatus, HtmlLinkKind, HtmlNode, HtmlPanel, HtmlPanelOptions, HtmlTopic,
    MAX_CONTENT_CHARS, parse_html,
};
use modtool_gui::native::{UiEvent, drain_events, inspect, pump_messages};
use modtool_gui::resources::Resources;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_END, VK_HOME, VK_NEXT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, GetWindowTextW,
    IsWindow, IsWindowVisible, SB_LINEDOWN, SB_LINERIGHT, SM_CXSCREEN, SM_CYSCREEN, SendMessageW,
    WM_HSCROLL, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEWHEEL, WM_VSCROLL, WS_EX_LAYERED,
    WS_EX_TOPMOST,
};

const SYNTHETIC_HELP: &str = "<html><head><title>x</title><style>p { color: red; }</style></head><body>\
<p><a name=title></a><b>Handbuch</b></p><p>Willkommen im Handbuch.</p>\
<p><a name=producteditor></a><b>Produkt-Editor</b></p><p>Beschreibung Produkt.</p>\
<p><a name=farmeditor></a><b>Farm-Editor</b></p><p>Beschreibung Farm.</p>\
<p><a name=factoryeditor></a><b>Fabrik-Editor</b></p><p>Beschreibung Fabrik.</p>\
<p><a name=itemeditor></a><b>Item-Editor</b></p><p>Beschreibung Item.</p>\
<p><a name=shipeditor></a><b>Schiff-Editor</b></p><p>Beschreibung Schiff.</p>\
<p><a name=publiceditor></a><b>Public-Editor</b></p><p>Beschreibung Public.</p>\
<p><a name=docklands></a><b>Docklands</b></p><p>Beschreibung Docklands.</p>\
<p><a name=research></a><b>Forschung</b></p><p>Beschreibung Forschung.</p>\
<p><a name=content></a><b>Inhalt</b></p><p>Inhaltsverzeichnis.</p>\
</body></html>";

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

/// `show_html(..., exclusive = true)` / `info_box` set `HWND_TOPMOST`; running
/// several topmost toggles concurrently in the test process is racy on some
/// desktops, so the native-panel tests serialize on this lock.
static TOPMOST_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn topmost_guard() -> std::sync::MutexGuard<'static, ()> {
    TOPMOST_TEST_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}

fn resources_with_modtool_dir(dir: &Path) -> Resources {
    let mut res = resources();
    res.modtool_dir = Some(dir.to_path_buf());
    res
}

fn write_help(dir: &Path, suffix: &str, html: &str) {
    let html_dir = dir.join("html").join(suffix);
    fs::create_dir_all(&html_dir).unwrap();
    fs::write(html_dir.join("modtool.htm"), html.as_bytes()).unwrap();
}

fn write_help_file(dir: &Path, suffix: &str, name: &str, bytes: &[u8]) {
    let html_dir = dir.join("html").join(suffix);
    fs::create_dir_all(&html_dir).unwrap();
    fs::write(html_dir.join(name), bytes).unwrap();
}

/// 4×4 opaque red PNG generated with System.Drawing (125 bytes).
const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x04, 0x08, 0x06, 0x00, 0x00, 0x00, 0xA9, 0xF1, 0x9E,
    0x7E, 0x00, 0x00, 0x00, 0x01, 0x73, 0x52, 0x47, 0x42, 0x00, 0xAE, 0xCE, 0x1C, 0xE9, 0x00, 0x00,
    0x00, 0x04, 0x67, 0x41, 0x4D, 0x41, 0x00, 0x00, 0xB1, 0x8F, 0x0B, 0xFC, 0x61, 0x05, 0x00, 0x00,
    0x00, 0x09, 0x70, 0x48, 0x59, 0x73, 0x00, 0x00, 0x0E, 0xC3, 0x00, 0x00, 0x0E, 0xC3, 0x01, 0xC7,
    0x6F, 0xA8, 0x64, 0x00, 0x00, 0x00, 0x12, 0x49, 0x44, 0x41, 0x54, 0x18, 0x57, 0x63, 0x38, 0x21,
    0x27, 0xF7, 0x1F, 0x19, 0x33, 0x90, 0x2E, 0x00, 0x00, 0x41, 0xB8, 0x20, 0x31, 0x4E, 0xBE, 0x09,
    0x30, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn walk_elements<'a>(nodes: &'a [HtmlNode], visit: &mut impl FnMut(&'a HtmlElement)) {
    for node in nodes {
        if let HtmlNode::Element(element) = node {
            visit(element);
            walk_elements(&element.children, visit);
        }
    }
}

fn element_text(element: &HtmlElement) -> String {
    fn walk(nodes: &[HtmlNode], out: &mut String) {
        for node in nodes {
            match node {
                HtmlNode::Text(text) => out.push_str(text),
                HtmlNode::Element(element) => walk(&element.children, out),
            }
        }
    }
    let mut out = String::new();
    walk(&element.children, &mut out);
    out
}

fn window_rect(hwnd: HWND) -> (i32, i32, i32, i32) {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetWindowRect(hwnd, &mut rect);
    }
    (
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    )
}

fn relative_rect(form: &modtool_gui::native::NativeForm, hwnd: HWND) -> (i32, i32, i32, i32) {
    let (wx, wy, _, _) = window_rect(form.hwnd);
    let (x, y, w, h) = window_rect(hwnd);
    (x - wx, y - wy, w, h)
}

fn window_text(hwnd: HWND) -> String {
    let mut buffer = [0u16; 1024];
    let len = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..len.max(0) as usize])
}

fn exstyle(hwnd: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 }
}

fn style(hwnd: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 }
}

fn is_visible(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd) != 0 }
}

fn class_counts(hwnd: HWND) -> (BTreeMap<String, usize>, usize) {
    let children = inspect::children(hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    (by_class, children.len())
}

fn centered_editor_origin() -> (i32, i32) {
    let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    ((sw - 1600) / 2, (sh - 692) / 2)
}

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

#[test]
fn init_html_creates_f49_native_panel_layout_and_reports_skipped_obj() {
    let _topmost_guard = topmost_guard();
    let res = resources();
    let panel = HtmlPanel::open(HtmlPanelOptions::default(), &res).expect("F49 INITHTML panel");
    let hwnd = panel.hwnd();
    let (wx, wy, w, h) = window_rect(hwnd);
    assert_eq!((w, h), (HTML_DEFAULT_WIDTH, HTML_DEFAULT_HEIGHT));
    assert_eq!((w, h), (640, 590));
    let (editor_x, editor_y) = centered_editor_origin();
    assert_eq!(
        (wx, wy),
        (editor_x + (1600 - 640) / 2, editor_y + (692 - 590) / 2)
    );
    assert!(exstyle(hwnd) & WS_EX_LAYERED != 0, "F49 is WS_EX_LAYERED");
    assert!(!is_visible(hwnd), "INITHTML creates the window hidden");
    assert!(!panel.help_on());
    assert!(!panel.is_topmost());

    // 24 real children: 8 chrome pics + title + 8 topic labels = 17 Static,
    // 1 Edit ($HTMLCONTENT replacing the skipped Obj), 6 Buttons.
    let (classes, total) = class_counts(hwnd);
    assert_eq!(total, 24, "{classes:?}");
    assert_eq!(classes.get("Static").copied(), Some(17));
    assert_eq!(classes.get("Edit").copied(), Some(1));
    assert_eq!(classes.get("Button").copied(), Some(6));
    assert_eq!(classes.len(), 3);

    // $LBHTMLTOP: GUI_TRANSLATE("Help"), (16, 4, 532, 36), 20 pt / 800 Bookman.
    let title = panel.form.hwnd_by_var("$LBHTMLTOP").unwrap();
    assert_eq!(window_text(title), "Help");
    assert_eq!(relative_rect(&panel.form, title), (16, 4, 640 - 108, 36));
    let title_spec = panel
        .form
        .specs
        .iter()
        .find(|spec| spec.var == "$LBHTMLTOP")
        .unwrap();
    assert_eq!(title_spec.font.pt, 20.0);
    assert_eq!(title_spec.font.weight, 800);
    assert_eq!(title_spec.font.face, "Bookman Old Style");
    assert_eq!(title_spec.fg, html_ui::COL_YELLOW);
    assert_eq!(title_spec.bg, -2, "$GUI_BKCOLOR_TRANSPARENT");

    // $HTMLCONTENT: read-only multiline EDIT replacing GUICtrlCreateObj($OIE…).
    let content = panel.form.hwnd_by_var(HTML_CONTENT_VAR).unwrap();
    let content_spec = panel
        .form
        .specs
        .iter()
        .find(|spec| spec.var == HTML_CONTENT_VAR)
        .unwrap();
    assert_eq!(content_spec.instance, HTML_CONTENT_INSTANCE);
    assert_eq!(content_spec.instance, "F49-I0010");
    assert_eq!(content_spec.line, 68363);
    assert_eq!(content_spec.kind, modtool_gui::form::Kind::Edit);
    assert_eq!(
        relative_rect(&panel.form, content),
        (4, 64, 640 - 8, 590 - 112)
    );
    let content_style = style(content);
    assert!(content_style & 0x4 != 0, "ES_MULTILINE");
    assert!(content_style & 0x800 != 0, "ES_READONLY");
    assert!(content_style & 0x0020_0000 != 0, "WS_VSCROLL");
    assert!(content_style & 0x0010_0000 != 0, "WS_HSCROLL");
    assert_eq!(panel.content_text(), "", "content is blank until SHOWHTML");

    // Topic labels: DX = 5 + i*79, DY = 44, 75x24, SS_CENTER, 8pt/300 Bookman,
    // $COL_DBLUE on $COL_BACKCOLOR.
    let product = panel.form.hwnd_by_var("$IDBUTTON_PRODUCT").unwrap();
    assert_eq!(window_text(product), "Products");
    assert_eq!(relative_rect(&panel.form, product), (5, 44, 75, 24));
    let research = panel.form.hwnd_by_var("$IDBUTTON_RESEARCH").unwrap();
    assert_eq!(window_text(research), "Research");
    assert_eq!(relative_rect(&panel.form, research), (558, 44, 75, 24));
    let topic_spec = panel
        .form
        .specs
        .iter()
        .find(|spec| spec.var == "$IDBUTTON_PRODUCT")
        .unwrap();
    assert_eq!(topic_spec.font.pt, 8.0);
    assert_eq!(topic_spec.font.weight, 300);
    assert_eq!(topic_spec.font.face, "Bookman Old Style");
    assert_eq!(topic_spec.fg, html_ui::COL_DBLUE);
    assert_eq!(topic_spec.bg, html_ui::COL_BACKCOLOR);
    assert_eq!(topic_spec.tooltip_en, "Products");
    assert_eq!(topic_spec.tooltip_de, "Produkte");
    assert_eq!(style(product) & 0x1, 0x1, "SS_CENTER");
    assert_eq!(style(product) & 0x100, 0x100, "SS_NOTIFY for label clicks");

    // Bottom buttons: y = $GUIH - 34 = 556, 12pt/800 Bookman.
    for (var, text, rect) in [
        ("$IDBUTTON_BACK", "<<", (20, 556, 30, 24)),
        ("$IDBUTTON_FORWARD", ">>", (60, 556, 30, 24)),
        ("$IDBUTTON_HOME", "Home", (100, 556, 120, 24)),
        ("$IDBUTTON_CONTENT", "Content", (230, 556, 120, 24)),
        ("$IDBUTTON_VIDEOS", "Website", (360, 556, 120, 24)),
        ("$IDBUTTON_EXIT", "Close", (490, 556, 120, 24)),
    ] {
        let hwnd = panel
            .form
            .hwnd_by_var(var)
            .unwrap_or_else(|| panic!("{var}"));
        assert_eq!(window_text(hwnd), text, "{var}");
        assert_eq!(relative_rect(&panel.form, hwnd), rect, "{var}");
        let spec = panel
            .form
            .specs
            .iter()
            .find(|spec| spec.var == var)
            .unwrap();
        assert_eq!(spec.font.pt, 12.0, "{var}");
        assert_eq!(spec.font.weight, 800, "{var}");
        assert_eq!(spec.font.face, "Bookman Old Style", "{var}");
        assert_eq!(spec.bg, html_ui::COL_BACKCOLOR, "{var}");
    }
    let exit_spec = panel
        .form
        .specs
        .iter()
        .find(|spec| spec.var == "$IDBUTTON_EXIT")
        .unwrap();
    assert_eq!(exit_spec.tooltip_en, "Close");
    assert_eq!(exit_spec.tooltip_de, "Schließen");
    let back_spec = panel
        .form
        .specs
        .iter()
        .find(|spec| spec.var == "$IDBUTTON_BACK")
        .unwrap();
    assert_eq!(
        back_spec.tooltip_en, "",
        "BACK is GUICtrlCreateButton without tip"
    );

    // The skipped Obj row is reported honestly and accounted for in the table.
    let skipped = panel.skipped_obj();
    assert_eq!(skipped.len(), 1);
    assert_eq!(skipped[0].instance, "F49-I0010");
    assert_eq!(skipped[0].kind, "Obj");
    assert_eq!(html_ui::skipped_instances(), skipped);
    let table = form_data_extra::form("F49").expect("F49 table");
    assert_eq!(table.inventory_total, 24);
    assert_eq!(table.controls.len(), 23);
    assert_eq!(table.menus.len(), 0);
    assert_eq!(
        table.controls.len() + table.skipped.len(),
        table.inventory_total,
        "23 table controls + 1 skipped Obj = 24 inventory rows"
    );
    assert_eq!(panel.form.specs.len(), 24, "23 rows + replacement EDIT");

    // Arena / GDI cleanliness: closing destroys the hidden panel.
    panel.close();
    assert_eq!(unsafe { IsWindow(hwnd) }, 0);
}

#[test]
fn custom_size_position_and_german_captions_follow_autoit_formulas() {
    let _topmost_guard = topmost_guard();
    let res = resources();
    let panel = HtmlPanel::open(
        HtmlPanelOptions {
            lang: Lang::German,
            x: Some(10),
            y: Some(20),
            width: Some(800),
            height: Some(470),
            editor_origin: None,
        },
        &res,
    )
    .expect("F49 custom size");
    let hwnd = panel.hwnd();
    assert_eq!(window_rect(hwnd), (10, 20, 800, 470));
    let title = panel.form.hwnd_by_var("$LBHTMLTOP").unwrap();
    assert_eq!(window_text(title), "Hilfe");
    assert_eq!(relative_rect(&panel.form, title), (16, 4, 800 - 108, 36));
    let content = panel.form.hwnd_by_var(HTML_CONTENT_VAR).unwrap();
    assert_eq!(
        relative_rect(&panel.form, content),
        (4, 64, 800 - 8, 470 - 112)
    );
    let exit = panel.form.hwnd_by_var("$IDBUTTON_EXIT").unwrap();
    assert_eq!(window_text(exit), "Schließen");
    assert_eq!(relative_rect(&panel.form, exit), (490, 470 - 34, 120, 24));
    assert_eq!(panel.form.text("$IDBUTTON_PRODUCT"), "Produkte");
    assert_eq!(panel.form.text("$IDBUTTON_FARM"), "Farmen");
    assert_eq!(panel.form.text("$IDBUTTON_FACTORY"), "Fabriken");
    assert_eq!(panel.form.text("$IDBUTTON_ITEM"), "Items");
    assert_eq!(panel.form.text("$IDBUTTON_SHIP"), "Schiffe");
    assert_eq!(panel.form.text("$IDBUTTON_PUBLIC"), "Öffentlich");
    assert_eq!(panel.form.text("$IDBUTTON_DOCKLANDS"), "Speicherstadt");
    assert_eq!(panel.form.text("$IDBUTTON_RESEARCH"), "Forschung");
    assert_eq!(panel.form.text("$IDBUTTON_HOME"), "Startseite");
    assert_eq!(panel.form.text("$IDBUTTON_CONTENT"), "Inhalt");
    assert_eq!(panel.form.text("$IDBUTTON_VIDEOS"), "Website");
    // All 24 controls still created for the custom size.
    assert_eq!(class_counts(hwnd).1, 24);
    panel.close();

    // Centred on an explicit editor origin (100, 50): +480, +51.
    let centred = HtmlPanel::open(
        HtmlPanelOptions {
            editor_origin: Some((100, 50)),
            ..HtmlPanelOptions::default()
        },
        &res,
    )
    .unwrap();
    assert_eq!(
        window_rect(centred.hwnd()),
        (100 + (1600 - 640) / 2, 50 + (692 - 590) / 2, 640, 590)
    );
    centred.close();
}

// ---------------------------------------------------------------------------
// SHOWHTML / CHECKHTML / HIDEHTML
// ---------------------------------------------------------------------------

#[test]
fn show_html_navigation_content_history_and_commands() {
    let _topmost_guard = topmost_guard();
    let temp = tempfile::tempdir().unwrap();
    write_help(temp.path(), "eng", SYNTHETIC_HELP);
    let res = resources_with_modtool_dir(temp.path());
    let mut panel = HtmlPanel::open(HtmlPanelOptions::default(), &res).expect("F49 panel");
    let hwnd = panel.hwnd();
    assert!(!is_visible(hwnd));

    // INFOBOX/SHOWHTML: tab through the local help file (windows-1252/UTF-8).
    let command = panel.show_html("", ANCHOR_PRODUCT, true);
    let home = panel.home_address();
    assert_eq!(
        command,
        HtmlCommand::Navigate {
            address: home.clone(),
            tag: ANCHOR_PRODUCT.to_owned()
        }
    );
    assert!(is_visible(hwnd), "SHOWHTML shows the hidden panel");
    assert!(panel.help_on());
    assert!(panel.is_topmost(), "$EXCLUSIVE = 1 → WinSetOnTop 1");
    assert!(exstyle(hwnd) & WS_EX_TOPMOST != 0);
    assert_eq!(
        window_text(panel.form.hwnd_by_var("$LBHTMLTOP").unwrap()),
        "Help"
    );
    assert_eq!(panel.current_tag(), ANCHOR_PRODUCT);
    assert_eq!(panel.current_address(), Some(home.as_str()));
    assert!(
        panel
            .current_target()
            .ends_with("modtool.htm#producteditor")
    );
    assert!(!panel.content_is_fallback());
    assert_eq!(panel.anchor_found(), Some(true));
    assert_eq!(panel.content_kind(), HtmlContentKind::StyledHtml);
    let content = panel.content_text();
    assert!(content.contains("Produkt-Editor"), "{content}");
    assert!(content.contains("Beschreibung Produkt."), "{content}");
    // The styled view renders the whole document and scrolls to the anchor
    // (like IE); the old plain-text section extraction is gone.
    assert!(content.contains("Farm-Editor"), "{content}");
    assert!(!content.contains("color: red"), "style block stripped");
    assert_eq!(panel.active_anchor().as_deref(), Some("#producteditor"));
    let product_anchor_y = panel.anchor_y("#producteditor").expect("product anchor");
    assert!(product_anchor_y > 0);
    assert_eq!(
        panel.scroll_offset().1,
        product_anchor_y.min(panel.max_scroll().1)
    );
    assert!(matches!(
        panel.source(),
        Some(HtmlContentSource::HelpFile {
            anchor_found: true,
            ..
        })
    ));
    assert_eq!(panel.back_len(), 0);
    assert!(!panel.can_go_back());
    assert!(!panel.can_go_forward());

    // info_box("#farmeditor") → second page, history grows, topmost.
    let command = panel.info_box(ANCHOR_FARM);
    assert_eq!(
        command,
        HtmlCommand::Navigate {
            address: home.clone(),
            tag: ANCHOR_FARM.to_owned()
        }
    );
    assert!(panel.content_text().contains("Farm-Editor"));
    assert_eq!(panel.current_tag(), ANCHOR_FARM);
    assert_eq!(panel.active_anchor().as_deref(), Some("#farmeditor"));
    let farm_anchor_y = panel.anchor_y("#farmeditor").expect("farm anchor");
    assert_eq!(
        panel.scroll_offset().1,
        farm_anchor_y.min(panel.max_scroll().1)
    );
    assert_eq!(panel.back_len(), 1);
    assert!(panel.can_go_back());
    assert!(panel.is_topmost());

    // BACK / FORWARD walk the native history stack; empty stack is a no-op.
    assert_eq!(panel.check_html("$IDBUTTON_BACK"), Some(HtmlCommand::Back));
    assert!(panel.content_text().contains("Produkt-Editor"));
    assert_eq!(panel.current_tag(), ANCHOR_PRODUCT);
    assert_eq!(panel.active_anchor().as_deref(), Some("#producteditor"));
    assert!(panel.can_go_forward());
    assert_eq!(panel.forward_len(), 1);
    assert_eq!(panel.check_html("$IDBUTTON_BACK"), Some(HtmlCommand::Back));
    assert!(
        panel.content_text().contains("Produkt-Editor"),
        "empty back stack"
    );
    assert_eq!(
        panel.check_html("$IDBUTTON_FORWARD"),
        Some(HtmlCommand::Forward)
    );
    assert!(panel.content_text().contains("Farm-Editor"));
    assert!(!panel.can_go_forward());
    assert_eq!(panel.back_len(), 1);

    // A fresh navigation clears the forward stack.
    assert_eq!(panel.check_html("$IDBUTTON_BACK"), Some(HtmlCommand::Back));
    assert!(panel.can_go_forward());
    let home_command = panel.check_html("$IDBUTTON_HOME");
    assert_eq!(
        home_command,
        Some(HtmlCommand::Navigate {
            address: home.clone(),
            tag: ANCHOR_TITLE.to_owned()
        })
    );
    assert!(
        !panel.can_go_forward(),
        "fresh navigation clears forward history"
    );
    assert!(panel.content_text().contains("Handbuch"));
    assert!(panel.content_text().contains("Willkommen im Handbuch."));
    assert_eq!(panel.active_anchor().as_deref(), Some("#title"));

    let content_command = panel.check_html("$IDBUTTON_CONTENT");
    assert_eq!(
        content_command,
        Some(HtmlCommand::Navigate {
            address: home.clone(),
            tag: ANCHOR_CONTENT.to_owned()
        })
    );
    assert!(panel.content_text().contains("Inhaltsverzeichnis"));
    assert_eq!(panel.active_anchor().as_deref(), Some("#content"));

    // Every topic label navigates to its anchor (68279–68332).
    for topic in HtmlTopic::ALL {
        let before_target = panel.current_target();
        let command = panel.check_html(topic.var());
        assert_eq!(
            command,
            Some(HtmlCommand::Navigate {
                address: home.clone(),
                tag: topic.anchor().to_owned()
            }),
            "{}",
            topic.var()
        );
        assert_eq!(panel.current_tag(), topic.anchor());
        assert_ne!(panel.current_target(), before_target);
        assert!(!panel.content_text().trim().is_empty(), "{}", topic.var());
    }
    assert_eq!(HtmlTopic::Product.anchor(), "#producteditor");
    assert_eq!(HtmlTopic::Research.anchor(), ANCHOR_RESEARCH);

    // WEBSITE returns a command (no browser launched from the handler); STOP
    // / VIDEOSCLOSE are reported without side effects; unknown vars → None.
    let content_before = panel.content_text();
    assert_eq!(
        panel.check_html("$IDBUTTON_VIDEOS"),
        Some(HtmlCommand::Website)
    );
    assert_eq!(panel.content_text(), content_before);
    assert_eq!(HTML_WEB_URL, "https://annomodtool.wixsite.com/main");
    assert_eq!(panel.check_html("$IDBUTTON_STOP"), Some(HtmlCommand::Stop));
    assert_eq!(
        panel.check_html("$IDBUTTON_VIDEOSCLOSE"),
        Some(HtmlCommand::VideoClose)
    );
    assert_eq!(panel.check_html("$IDBUTTON_UNKNOWN"), None);

    // EXIT → HIDEHTML: hides, clears $G_HELP_ON, keeps the window alive.
    assert_eq!(panel.check_html("$IDBUTTON_EXIT"), Some(HtmlCommand::Hide));
    assert!(!panel.help_on());
    assert!(!is_visible(hwnd));
    assert_eq!(unsafe { IsWindow(hwnd) }, 1);
    // Showing again with $EXCLUSIVE = 0 clears topmost.
    let _ = panel.show_html("", "#content", false);
    assert!(is_visible(hwnd));
    assert!(panel.help_on());
    assert!(!panel.is_topmost());
    assert!(panel.content_text().contains("Inhaltsverzeichnis"));

    panel.close();
    assert_eq!(unsafe { IsWindow(hwnd) }, 0);
}

#[test]
fn handle_event_dispatches_button_clicks_and_close() {
    let _topmost_guard = topmost_guard();
    let temp = tempfile::tempdir().unwrap();
    write_help(temp.path(), "eng", SYNTHETIC_HELP);
    let res = resources_with_modtool_dir(temp.path());
    let mut panel = HtmlPanel::open(HtmlPanelOptions::default(), &res).unwrap();
    let hwnd = panel.hwnd();
    let hwnd_isize = hwnd as isize;
    let _ = panel.show_html("", ANCHOR_PRODUCT, true);
    assert!(panel.content_text().contains("Produkt-Editor"));

    // Click on the $IDBUTTON_FARM topic label (Static STN_CLICKED → code 0).
    let farm_id = panel.form.control_id_for_var("$IDBUTTON_FARM").unwrap();
    let command = panel.handle_event(UiEvent::Command {
        window: hwnd_isize,
        id: farm_id,
        code: 0,
    });
    assert_eq!(
        command,
        Some(HtmlCommand::Navigate {
            address: panel.home_address(),
            tag: ANCHOR_FARM.to_owned()
        })
    );
    assert!(panel.content_text().contains("Farm-Editor"));

    // Click on $IDBUTTON_PRODUCT, then $IDBUTTON_BACK button.
    let product_id = panel.form.control_id_for_var("$IDBUTTON_PRODUCT").unwrap();
    assert!(matches!(
        panel.handle_event(UiEvent::Command {
            window: hwnd_isize,
            id: product_id,
            code: 0,
        }),
        Some(HtmlCommand::Navigate { .. })
    ));
    let back_id = panel.form.control_id_for_var("$IDBUTTON_BACK").unwrap();
    assert_eq!(
        panel.handle_event(UiEvent::Command {
            window: hwnd_isize,
            id: back_id,
            code: 0,
        }),
        Some(HtmlCommand::Back)
    );
    assert!(panel.content_text().contains("Farm-Editor"));

    // Non-click notifications, foreign windows and other events are ignored.
    assert_eq!(
        panel.handle_event(UiEvent::Command {
            window: hwnd_isize,
            id: product_id,
            code: 1,
        }),
        None
    );
    assert_eq!(
        panel.handle_event(UiEvent::Command {
            window: 0,
            id: product_id,
            code: 0,
        }),
        None
    );
    assert_eq!(
        panel.handle_event(UiEvent::Command {
            window: hwnd_isize,
            id: 999_999,
            code: 0,
        }),
        None
    );
    assert_eq!(
        panel.handle_event(UiEvent::Key {
            vk: 0x1B,
            ctrl: false,
            window: hwnd_isize,
        }),
        None
    );

    // UiEvent::Close hides the panel (fixed defect; original only handled EXIT).
    assert_eq!(
        panel.handle_event(UiEvent::Close { window: hwnd_isize }),
        Some(HtmlCommand::Hide)
    );
    assert!(!panel.help_on());
    assert!(!is_visible(hwnd));
    assert_eq!(unsafe { IsWindow(hwnd) }, 1);
    panel.close();
}

// ---------------------------------------------------------------------------
// Fallbacks, anchors, encoding
// ---------------------------------------------------------------------------

#[test]
fn fallback_when_help_file_missing_and_missing_anchor_shows_document_start() {
    let _topmost_guard = topmost_guard();
    let empty = tempfile::tempdir().unwrap();
    let res = resources_with_modtool_dir(empty.path());
    let mut panel = HtmlPanel::open(HtmlPanelOptions::default(), &res).unwrap();
    let command = panel.show_html("", ANCHOR_PRODUCT, false);
    assert!(matches!(command, HtmlCommand::Navigate { .. }));
    assert!(is_visible(panel.hwnd()));
    assert!(!panel.is_topmost());
    assert!(panel.content_is_fallback());
    assert_eq!(panel.content_kind(), HtmlContentKind::Fallback);
    assert_eq!(panel.anchor_found(), None);
    assert!(panel.fallback_reason().is_some());
    assert!(matches!(
        panel.source(),
        Some(HtmlContentSource::Fallback { .. })
    ));
    let content = panel.content_text();
    assert!(content.contains("Help page not available:"), "{content}");
    assert!(content.contains("modtool.htm"), "{content}");
    assert!(
        panel
            .current_address()
            .is_some_and(|address| address.ends_with("modtool.htm"))
    );
    panel.close();

    // German title still translates in the fallback case.
    let mut german = HtmlPanel::open(
        HtmlPanelOptions {
            lang: Lang::German,
            ..HtmlPanelOptions::default()
        },
        &res,
    )
    .unwrap();
    let _ = german.info_box(ANCHOR_FARM);
    assert_eq!(
        window_text(german.form.hwnd_by_var("$LBHTMLTOP").unwrap()),
        "Hilfe"
    );
    assert!(german.content_is_fallback());
    assert!(german.fallback_reason().unwrap().contains("html"));
    assert_eq!(german.current_tag(), ANCHOR_FARM);
    german.close();

    // Valid file + unknown anchor → start of the document (like IE), not the
    // fallback.
    let temp = tempfile::tempdir().unwrap();
    write_help(temp.path(), "eng", SYNTHETIC_HELP);
    let res = resources_with_modtool_dir(temp.path());
    let mut panel = HtmlPanel::open(HtmlPanelOptions::default(), &res).unwrap();
    let _ = panel.show_html("", "#doesnotexist", true);
    assert!(!panel.content_is_fallback());
    assert_eq!(panel.content_kind(), HtmlContentKind::StyledHtml);
    assert_eq!(panel.anchor_found(), Some(false));
    assert_eq!(panel.scroll_offset(), (0, 0), "unknown anchor scrolls top");
    let content = panel.content_text();
    assert!(content.starts_with("Handbuch"), "{content}");
    assert!(content.contains("Willkommen im Handbuch."));
    assert!(matches!(
        panel.source(),
        Some(HtmlContentSource::HelpFile {
            anchor_found: false,
            ..
        })
    ));
    panel.close();
}

#[test]
fn windows_1252_help_file_is_decoded_in_panel() {
    let _topmost_guard = topmost_guard();
    let temp = tempfile::tempdir().unwrap();
    let html_dir = temp.path().join("html").join("ger");
    fs::create_dir_all(&html_dir).unwrap();
    let mut bytes = b"<html><body><p><a name=producteditor></a>Produkt-Editor Gr".to_vec();
    bytes.push(0xFC);
    bytes.extend_from_slice(b"\xdfe &amp; mehr.</p></body></html>");
    fs::write(html_dir.join("modtool.htm"), &bytes).unwrap();
    let res = resources_with_modtool_dir(temp.path());
    let mut panel = HtmlPanel::open(
        HtmlPanelOptions {
            lang: Lang::German,
            ..HtmlPanelOptions::default()
        },
        &res,
    )
    .unwrap();
    let _ = panel.show_html("", "#producteditor", true);
    assert_eq!(panel.content_kind(), HtmlContentKind::StyledHtml);
    assert_eq!(panel.content_text(), "Produkt-Editor Grüße & mehr.");
    assert_eq!(panel.document_text(), "Produkt-Editor Grüße & mehr.");
    assert_eq!(panel.anchor_found(), Some(true));
    panel.close();
}

#[test]
fn move_to_repositions_without_resizing() {
    let _topmost_guard = topmost_guard();
    let temp = tempfile::tempdir().unwrap();
    write_help(temp.path(), "eng", SYNTHETIC_HELP);
    let res = resources_with_modtool_dir(temp.path());
    let mut panel = HtmlPanel::open(
        HtmlPanelOptions {
            editor_origin: Some((0, 0)),
            ..HtmlPanelOptions::default()
        },
        &res,
    )
    .unwrap();
    let hwnd = panel.hwnd();
    panel.move_to(222, 111);
    assert_eq!(window_rect(hwnd), (222, 111, 640, 590));
    // SHOWHTML($_X, $_Y) path: WinMove to the INFOBOX-supplied position.
    panel.move_to(50, 60);
    let _ = panel.show_html("", ANCHOR_PRODUCT, true);
    let (_, _, w, h) = window_rect(hwnd);
    assert_eq!((w, h), (640, 590));
    if !modtool_gui::native::offscreen_ui_enabled() {
        assert_eq!(window_rect(hwnd), (50, 60, 640, 590));
    }
    panel.close();
}

#[test]
fn real_shipped_help_file_extracts_product_and_trigger_sections() {
    let _topmost_guard = topmost_guard();
    let res = resources();
    let Some(path) = html_ui::help_file_path(&res, Lang::German) else {
        eprintln!("SKIP: shipped html/Ger/modtool.htm not found");
        return;
    };
    assert!(path.is_file());
    assert_eq!(
        path.file_name().and_then(|name| name.to_str()),
        Some("modtool.htm")
    );
    // English has no shipped help HTML → German fallback page (INFOBOX 68271).
    let english = html_ui::help_file_path(&res, Lang::English);
    assert!(english.is_some(), "German fallback help must resolve");

    let mut panel = HtmlPanel::open(
        HtmlPanelOptions {
            lang: Lang::German,
            ..HtmlPanelOptions::default()
        },
        &res,
    )
    .expect("real F49 panel");
    let _ = panel.info_box("#producteditor");
    assert!(is_visible(panel.hwnd()));
    assert!(panel.is_topmost());
    assert!(!panel.content_is_fallback());
    assert_eq!(panel.anchor_found(), Some(true));
    let content = panel.content_text();
    let preview: String = content.chars().take(200).collect();
    assert!(content.contains("Produkt-Editor"), "{preview}");
    assert_eq!(panel.content_kind(), HtmlContentKind::StyledHtml);
    assert!(
        content.chars().count() > MAX_CONTENT_CHARS,
        "the whole help page is rendered, not a 16K plain-text section"
    );
    assert_eq!(panel.current_tag(), "#producteditor");
    assert_eq!(panel.active_anchor().as_deref(), Some("#producteditor"));
    let product_scroll = panel.scroll_offset();

    let _ = panel.info_box("#trigger");
    assert_eq!(panel.anchor_found(), Some(true));
    assert!(!panel.content_text().trim().is_empty());
    assert_eq!(panel.content_text(), content, "same full help page");
    assert_eq!(panel.current_tag(), "#trigger");
    assert_eq!(panel.active_anchor().as_deref(), Some("#trigger"));
    assert_ne!(panel.scroll_offset(), product_scroll);
    assert_eq!(
        panel.scroll_offset().1,
        panel
            .anchor_y("#trigger")
            .expect("trigger anchor")
            .min(panel.max_scroll().1)
    );
    panel.close();
}

// ---------------------------------------------------------------------------
// INFOBOX helper adoption (open_info_box / show_info_box / dispatch_info_box)
// ---------------------------------------------------------------------------

#[test]
fn infobox_helpers_create_topmost_panel_reuse_and_dispatch() {
    let _topmost_guard = topmost_guard();
    let temp = tempfile::tempdir().unwrap();
    write_help(temp.path(), "ger", SYNTHETIC_HELP);
    let res = resources_with_modtool_dir(temp.path());
    let mut slot: Option<HtmlPanel> = None;
    html_ui::show_info_box(
        &mut slot,
        &res,
        Lang::English,
        "#content",
        std::ptr::null_mut(),
    )
    .expect("native INFOBOX panel");
    let panel = slot.as_ref().unwrap();
    assert!(is_visible(panel.hwnd()));
    assert!(panel.help_on());
    assert!(panel.is_topmost());
    assert_eq!(panel.current_tag(), "#content");
    assert!(panel.content_text().contains("Inhaltsverzeichnis"));
    assert_eq!(
        panel.source(),
        Some(&HtmlContentSource::HelpFile {
            path: temp.path().join("html/ger/modtool.htm"),
            anchor_found: true,
        })
    );
    // Reusing the slot for another anchor keeps the same native window.
    let hwnd = panel.hwnd();
    html_ui::show_info_box(
        &mut slot,
        &res,
        Lang::English,
        "#farmeditor",
        std::ptr::null_mut(),
    )
    .unwrap();
    assert_eq!(slot.as_ref().unwrap().hwnd(), hwnd);
    assert_eq!(slot.as_ref().unwrap().current_tag(), "#farmeditor");
    assert_eq!(slot.as_ref().unwrap().back_len(), 1);
    assert!(
        slot.as_ref()
            .unwrap()
            .content_text()
            .contains("Beschreibung Farm.")
    );

    // Panel command events are consumed by dispatch_info_box; Close hides it.
    let exit_id = slot
        .as_ref()
        .unwrap()
        .form
        .control_id_for_var("$IDBUTTON_EXIT")
        .unwrap();
    assert!(html_ui::dispatch_info_box(
        &mut slot,
        UiEvent::Command {
            window: hwnd as isize,
            id: exit_id,
            code: 0,
        }
    ));
    assert!(slot.is_none());

    // Esc closes a visible panel; unrelated events are not consumed.
    let mut slot = Some(
        HtmlPanel::open_info_box(&res, Lang::English, "#title", std::ptr::null_mut())
            .expect("open_info_box"),
    );
    assert!(is_visible(slot.as_ref().unwrap().hwnd()));
    assert!(slot.as_ref().unwrap().is_topmost());
    assert!(!html_ui::dispatch_info_box(
        &mut slot,
        UiEvent::Command {
            window: 0,
            id: 0,
            code: 0,
        }
    ));
    assert!(html_ui::dispatch_info_box(
        &mut slot,
        UiEvent::Key {
            vk: 0x1B,
            ctrl: false,
            window: 0,
        }
    ));
    assert!(slot.is_none());

    // Website button: returned as a command and the panel stays open (the
    // documented external URL launch is explicit, never on INFOBOX open).
    let mut slot = Some(
        HtmlPanel::open_info_box(&res, Lang::English, "#producteditor", std::ptr::null_mut())
            .unwrap(),
    );
    let hwnd = slot.as_ref().unwrap().hwnd();
    let website_id = slot
        .as_ref()
        .unwrap()
        .form
        .control_id_for_var("$IDBUTTON_VIDEOS")
        .unwrap();
    // Do not call open_info_box website from this test (would launch browser);
    // check_html() reports Website without side effects.
    assert_eq!(
        slot.as_mut().unwrap().check_html("$IDBUTTON_VIDEOS"),
        Some(HtmlCommand::Website)
    );
    assert!(!slot.as_ref().unwrap().form.hwnd.is_null());
    let _ = (hwnd, website_id);
    html_ui::close_info_box(&mut slot);
    assert!(slot.is_none());

    // Missing help file: Err (callers keep an honest notice, no window).
    let missing = resources_with_modtool_dir(&temp.path().join("missing_root"));
    let error =
        match html_ui::open_info_box(&missing, Lang::English, "#title", std::ptr::null_mut()) {
            Err(error) => error,
            Ok(_) => panic!("missing help file must not open a panel"),
        };
    assert!(error.contains("not found"), "{error}");
}

// ---------------------------------------------------------------------------
// Styled HTML parser / rendered view
// ---------------------------------------------------------------------------

static HELP_PANEL_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn help_panel_guard() -> std::sync::MutexGuard<'static, ()> {
    HELP_PANEL_TEST_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}

#[test]
fn parse_shipped_help_document_extracts_anchors_links_images_and_styles() {
    let res = resources();
    let Some(path) = html_ui::help_file_path(&res, Lang::German) else {
        eprintln!("SKIP: shipped html/Ger/modtool.htm not found");
        return;
    };
    // Only html/Ger ships; English requests resolve to the German fallback.
    let english = html_ui::help_file_path(&res, Lang::English).expect("German fallback help");
    assert!(
        english
            .to_string_lossy()
            .replace('\\', "/")
            .to_lowercase()
            .ends_with("html/ger/modtool.htm"),
        "{}",
        english.display()
    );

    let bytes = fs::read(&path).expect("read shipped help");
    let html = html_ui::decode_html_bytes(&bytes);
    let doc = parse_html(&html);
    assert_eq!(doc.title, "", "the shipped Word page has no <title>");
    assert_eq!(doc.bgcolor, Some(0xD8_CDA4), "beige body bgcolor");
    assert_eq!(doc.link_color, Some(0x05_63C1), "body link colour");
    assert_eq!(doc.text_color, None, "default black text colour");

    // In-document Word CSS from the real <style> blocks: p.MsoNormal,
    // list paragraph classes, a:link, span.MsoHyperlink, table style.
    assert!(
        doc.stylesheet.len() >= 30,
        "CSS rules parsed: {}",
        doc.stylesheet.len()
    );
    let css_rule = |selector: &str| {
        doc.stylesheet
            .iter()
            .find(|rule| rule.selector == selector)
            .unwrap_or_else(|| panic!("missing CSS rule {selector}"))
    };
    let normal = css_rule("p.MsoNormal");
    assert_eq!(normal.style.margin_top_pt, Some(0.0));
    assert_eq!(normal.style.margin_bottom_pt, Some(8.0));
    assert_eq!(normal.style.margin_left_pt, Some(0.0));
    assert_eq!(normal.style.line_height, Some(1.05));
    assert_eq!(normal.style.font_size_pt, Some(11.0));
    assert_eq!(
        normal.style.font_family.as_deref(),
        Some("\"Calibri\",sans-serif")
    );
    assert_eq!(normal.compound.specificity, 11);
    let list_first = css_rule("p.MsoListParagraphCxSpFirst");
    assert_eq!(list_first.style.margin_left_pt, Some(36.0));
    assert_eq!(list_first.style.margin_bottom_pt, Some(0.0));
    assert_eq!(
        css_rule("p.MsoListParagraphCxSpMiddle")
            .style
            .margin_bottom_pt,
        Some(0.0)
    );
    assert_eq!(
        css_rule("p.MsoListParagraphCxSpLast")
            .style
            .margin_bottom_pt,
        Some(8.0)
    );
    let link_rule = css_rule("a:link");
    assert!(link_rule.compound.link_pseudo);
    assert_eq!(link_rule.style.color, Some(0x05_63C1));
    assert_eq!(link_rule.style.underline, Some(true));
    assert!(
        css_rule("a:visited").compound.never_matches,
        "no visited state"
    );
    let hyperlink = css_rule("span.MsoHyperlink");
    assert_eq!(hyperlink.style.color, Some(0x05_63C1));
    assert_eq!(hyperlink.style.underline, Some(true));
    // Word-only conditional-comment style blocks are hidden from IE (the VML
    // behavior block inside <!--[if !mso]> and table.MsoNormalTable inside
    // <!--[if gte mso 10]>), while the main CSS block is inside a plain
    // <style><!-- … --></style> wrapper and therefore applies.
    assert!(
        !doc.stylesheet.iter().any(|rule| rule.selector == ".shape"),
        "the VML behavior <style> is inside an IE conditional comment"
    );
    assert!(
        !doc.stylesheet
            .iter()
            .any(|rule| rule.selector == "table.MsoNormalTable"),
        "table.MsoNormalTable is inside <!--[if gte mso 10]> (Word-only)"
    );

    let mut anchors: Vec<String> = Vec::new();
    let mut hrefs: Vec<String> = Vec::new();
    let mut image_count = 0usize;
    let mut image_sizes_ok = true;
    let mut large_runs = 0usize;
    let mut red_runs = 0usize;
    let mut blue_runs = 0usize;
    let mut red_notice = false;
    walk_elements(&doc.root, &mut |element| {
        if element.tag == "a" {
            if let Some(name) = element.attr("name") {
                anchors.push(name.to_owned());
            }
            if let Some(href) = element.attr("href") {
                hrefs.push(href.to_owned());
            }
        }
        if element.tag == "img" {
            image_count += 1;
            let src = element.attr("src").unwrap_or("");
            let width = element.attr("width").and_then(|v| v.parse::<i32>().ok());
            let height = element.attr("height").and_then(|v| v.parse::<i32>().ok());
            if !src.starts_with("modtool-Dateien/image") || width.is_none() || height.is_none() {
                image_sizes_ok = false;
            }
        }
        if element.style.font_size_pt == Some(24.0) {
            large_runs += 1;
        }
        if element.style.color == Some(0xFF_0000) {
            red_runs += 1;
            if element.style.font_size_pt == Some(18.0)
                && element_text(element).contains("Bitte lesen!")
            {
                red_notice = true;
            }
        }
        if element.style.color == Some(0x00_70C0) {
            blue_runs += 1;
        }
    });

    assert!(anchors.len() >= 60, "anchors: {}", anchors.len());
    for expected in [
        "welcome",
        "title",
        "producteditor",
        "farmeditor",
        "factoryeditor",
        "itemeditor",
        "shipeditor",
        "publiceditor",
        "docklands",
        "research",
        "content",
        "sessioneditor",
        "guids",
        "trigger",
        "settings",
        "modmanager",
        "modcomposer",
        "tutorials",
        "emergency_trigger",
        "changeinput",
    ] {
        assert!(
            anchors.iter().any(|a| a == expected),
            "missing #{expected} in {anchors:?}"
        );
    }
    assert!(
        anchors.iter().any(|a| a.eq_ignore_ascii_case("Region")),
        "mixed-case anchor Region"
    );

    assert!(hrefs.len() >= 120, "links: {}", hrefs.len());
    let internal = hrefs.iter().filter(|href| href.starts_with('#')).count();
    let external: Vec<&String> = hrefs
        .iter()
        .filter(|href| href.starts_with("http://") || href.starts_with("https://"))
        .collect();
    let other: Vec<&String> = hrefs
        .iter()
        .filter(|href| !href.starts_with('#') && !href.starts_with("http"))
        .collect();
    assert!(internal >= 115, "internal links: {internal}");
    assert_eq!(
        external,
        vec![
            &"https://github.com/xforce/anno1800-mod-loader/releases".to_owned(),
            &"https://github.com/Miraak7000/AssetViewer/releases".to_owned(),
        ]
    );
    assert_eq!(other, vec![&"ModTool.svg".to_owned()]);
    for expected in [
        "#welcome",
        "#producteditor",
        "#guids",
        "#trigger",
        "#settings",
    ] {
        assert!(
            hrefs.iter().any(|href| href == expected),
            "missing {expected}"
        );
    }

    assert_eq!(image_count, 60, "shipped page embeds 60 images");
    assert!(image_sizes_ok, "every <img> has src + width + height");
    assert!(large_runs >= 50, "24pt spans: {large_runs}");
    assert!(red_runs >= 7, "red spans: {red_runs}");
    assert!(blue_runs >= 4, "#0070C0 spans: {blue_runs}");
    assert!(red_notice, "18pt red 'Bitte lesen!' notice");
}

#[test]
fn shipped_help_renders_styled_view_with_headings_links_images_anchors() {
    let _guard = help_panel_guard();
    let _topmost_guard = topmost_guard();
    let res = resources();
    if html_ui::help_file_path(&res, Lang::German).is_none() {
        eprintln!("SKIP: shipped html/Ger/modtool.htm not found");
        return;
    }
    let mut panel = HtmlPanel::open(
        HtmlPanelOptions {
            lang: Lang::German,
            ..HtmlPanelOptions::default()
        },
        &res,
    )
    .expect("real F49 panel");
    let _ = panel.info_box("#producteditor");
    assert_eq!(panel.content_kind(), HtmlContentKind::StyledHtml);
    assert_eq!(panel.page_background(), 0xD8_CDA4, "beige page background");
    assert_eq!(panel.document_title(), "");
    assert_eq!(panel.active_anchor().as_deref(), Some("#producteditor"));
    assert_eq!(panel.anchor_found(), Some(true));
    let (viewport_w, viewport_h) = panel.viewport_size();
    assert!(
        viewport_w > 400 && viewport_h > 300,
        "{viewport_w}x{viewport_h}"
    );
    let (content_w, content_h) = panel.content_size();
    assert!(content_h > viewport_h, "document scrolls: {content_h}");
    assert!(content_w >= viewport_w);
    assert!(panel.max_scroll().1 > 0);

    // Line wrapping matches the live reference screenshots word-for-word:
    // IE fell back from the uninstalled "Bookman Old Style" to generic serif
    // (Times New Roman), and the resolver reproduces that fallback.
    let doc_text = panel.document_text();
    let lines: Vec<&str> = doc_text.lines().collect();
    assert_eq!(
        &lines[..10],
        &[
            "Anno 1800 ModTool",
            "Bitte lesen!",
            "Neuerungen in dieser Version:",
            "24.10.2022",
            "Diverse Bugs behoben, unter anderem:",
            "• Forschung: Werte wurden nicht gespeichert",
            "• Radius der Handelskammer u.ä. mit aktiver Palastaufwertung",
            "Im Import-Dialog lässt sich jetzt auswählen, ob global nach importierbaren Objekten gesucht werden",
            "soll, oder lokal in der aktuellen Liste.",
            "Ich habe eine spezielle Eigenschaft bei den Items hinzugefügt.",
        ],
        "reference r51 first-screen line breaks"
    );
    let product_line = lines
        .iter()
        .position(|line| line.starts_with("Als Produkte werden hier"))
        .expect("Produkt-Editor paragraph");
    assert_eq!(
        &lines[product_line..product_line + 7],
        &[
            "Als Produkte werden hier die Waren bezeichnet, also Rum, Zigarren, usw. bezeichnet. Es gibt",
            "diese Produkt-Kategorien: Baumaterial, Rohstoffe, Zwischenprodukte, Grundbedürfnisse und",
            "Luxusbedürfnisse.",
            "Importiere Bienenwachs über den Import-Button. Oben links steht die momentane GUID. Über",
            "den [Klonen] Button „klonst“ du Bienenwachs, du erhältst eine neue, ungenutzte GUID. Das",
            "Produkt wird genauso heißen und aussehen wie das Original, aber aufgrund der neuen GUID im",
            "Spiel noch nicht benutzt. Wähle ein neues Icon und ändere Namen und Beschreibung. Dann legen",
        ],
        "reference r60 line breaks"
    );

    // Headings: the Word page's 24pt bold editor titles + 18pt red notice.
    let headings = panel.headings();
    assert!(headings.len() >= 40, "headings: {}", headings.len());
    let product = headings
        .iter()
        .find(|h| h.text == "Produkt-Editor")
        .expect("Produkt-Editor heading");
    assert!((product.size_pt - 24.0).abs() < 0.01);
    assert!(product.bold);
    assert_eq!(product.color, Some(0x00_0000));
    assert_eq!(product.tag, None, "visual heading from a 24pt paragraph");
    assert_eq!(product.y, panel.anchor_y("#producteditor").unwrap());
    let notice = headings
        .iter()
        .find(|h| h.text == "Bitte lesen!")
        .expect("red notice heading");
    assert!((notice.size_pt - 18.0).abs() < 0.01);
    assert!(notice.bold);
    assert_eq!(notice.color, Some(0xFF_0000));
    assert!(headings.iter().any(|h| h.text == "Anno 1800 ModTool"));

    // Anchors and their vertical positions.
    let anchors = panel.anchors();
    assert!(anchors.len() >= 60, "anchors: {}", anchors.len());
    let welcome_y = panel.anchor_y("#welcome").expect("#welcome");
    let trigger_y = panel.anchor_y("#trigger").expect("#trigger");
    assert!(trigger_y > panel.anchor_y("#producteditor").unwrap());
    assert!(welcome_y < panel.anchor_y("#producteditor").unwrap());
    assert!(panel.anchor_y("#guids").is_some());
    assert!(panel.anchor_y("#content").is_some());
    assert!(
        panel.anchor_y("#Region").is_some(),
        "case-insensitive anchor"
    );
    for name in ["welcome", "content", "research", "guids", "modmanager"] {
        assert!(panel.anchor_names().iter().any(|n| n == name), "{name}");
    }

    // Links: internal anchors, external URLs and the inert relative link.
    let links = panel.links();
    assert!(links.len() >= 100, "links: {}", links.len());
    let guid_links: Vec<_> = links.iter().filter(|link| link.href == "#guids").collect();
    assert!(!guid_links.is_empty());
    assert_eq!(guid_links[0].kind, HtmlLinkKind::Anchor);
    assert_eq!(guid_links[0].anchor.as_deref(), Some("#guids"));
    assert!(
        guid_links.iter().any(|link| link.text == "GUID"),
        "link texts: {:?}",
        guid_links.iter().map(|link| &link.text).collect::<Vec<_>>()
    );
    assert!(!guid_links[0].rects.is_empty());
    let external: Vec<_> = links
        .iter()
        .filter(|link| link.kind == HtmlLinkKind::External)
        .collect();
    assert_eq!(external.len(), 2);
    assert!(
        external
            .iter()
            .any(|link| link.href == "https://github.com/xforce/anno1800-mod-loader/releases")
    );
    assert!(external.iter().all(|link| link.anchor.is_none()));
    let relative: Vec<_> = links
        .iter()
        .filter(|link| link.kind == HtmlLinkKind::Other)
        .collect();
    assert_eq!(relative.len(), 1);
    assert_eq!(relative[0].href, "ModTool.svg");
    assert!(links.iter().all(|link| !link.rects.is_empty()));
    assert!(!panel.link_rects().is_empty());

    // Images: all 60 shipped images decode and are drawn; wide ones are
    // scaled down to fit the viewport.
    let images = panel.images();
    assert_eq!(images.len(), 60);
    assert!(
        images
            .iter()
            .all(|image| image.status == HtmlImageStatus::Loaded),
        "missing shipped images: {:?}",
        images
            .iter()
            .filter(|image| image.status != HtmlImageStatus::Loaded)
            .map(|image| (&image.src, image.status, &image.error))
            .collect::<Vec<_>>()
    );
    assert!(
        images
            .iter()
            .all(|image| image.rect.w > 0 && image.rect.h > 0)
    );
    assert!(
        images.iter().all(|image| image.rect.w <= viewport_w),
        "images scaled to fit the content width"
    );
    assert!(panel.image_placeholders().is_empty());
    let first = images
        .iter()
        .find(|image| image.src.ends_with("image064.png"))
        .expect("image064");
    assert_eq!(first.declared_size, Some((373, 106)));
    assert_eq!(first.decoded_size, Some((373, 106)));
    assert_eq!((first.rect.w, first.rect.h), (373, 106));
    assert!(
        first
            .resolved_path
            .as_ref()
            .is_some_and(|path| path.is_file())
    );
    let wide = images
        .iter()
        .find(|image| image.src.ends_with("image066.jpg"))
        .expect("image066");
    assert_eq!(wide.declared_size, Some((849, 367)));
    assert!(
        wide.rect.w < 849,
        "849px image scaled down: {}",
        wide.rect.w
    );
    assert!(wide.rect.w >= 400 && wide.rect.h >= 200, "{:?}", wide.rect);
    assert!(panel.tables().is_empty(), "shipped page has no tables");

    // Styled runs (rendered view styles, not plain text).
    let runs = panel.text_runs();
    let product_run = runs
        .iter()
        .find(|run| run.text == "Produkt-Editor" && run.size_pt > 20.0)
        .expect("24pt Produkt-Editor heading run");
    assert!(product_run.bold);
    assert!(
        (product_run.size_pt - 24.0).abs() < 0.6,
        "{}",
        product_run.size_pt
    );
    assert_eq!(
        product_run.face, "times new roman",
        "IE falls back from uninstalled Bookman Old Style to generic serif"
    );
    assert_eq!(product_run.color, 0x00_0000);
    assert_eq!(product_run.rect.y, product.y);
    let notice_run = runs
        .iter()
        .find(|run| run.text == "Bitte lesen!")
        .expect("notice run");
    assert!(notice_run.bold);
    assert!((notice_run.size_pt - 18.0).abs() < 0.6);
    assert_eq!(notice_run.color, 0xFF_0000);
    let link_run = runs
        .iter()
        .find(|run| run.text == "GUID" && run.link.is_some())
        .expect("GUID link run");
    assert!(link_run.underline);
    assert_eq!(link_run.color, 0x05_63C1);
    assert!(
        runs.iter()
            .any(|run| run.text.contains("Bienenwachs") && run.italic),
        "italic run from <i>Bienenwachs</i>"
    );

    // Word CSS list paragraph (MsoListParagraphCxSpFirst):
    // margin-left 36pt + text-indent -18pt → Symbol bullet at 11 + 48 - 24 =
    // 35 px, continuation lines at 11 + 48 = 59 px; the 8-nbsp spacer after
    // the bullet uses the `font:7.0pt "Times New Roman"` shorthand.
    let bullet = runs
        .iter()
        .find(|run| run.text == "·")
        .expect("Symbol list bullet");
    assert_eq!(bullet.face, "symbol");
    assert_eq!(
        bullet.rect.x, 35,
        "CSS list indent 36pt - 18pt + 11px margin"
    );
    let list_text = runs
        .iter()
        .find(|run| run.text.starts_with("Erhebliche Veränderungen"))
        .expect("list item text");
    assert!(
        list_text.rect.x > 50,
        "text after bullet + 8 nbsp: {}",
        list_text.rect.x
    );
    let continuation = runs
        .iter()
        .find(|run| run.text == "nicht gelöscht.")
        .expect("wrapped list continuation");
    assert_eq!(
        continuation.rect.x, 59,
        "continuation line at margin-left 36pt (11 + 48)"
    );
    let spacer = runs
        .iter()
        .find(|run| run.text.starts_with('\u{00A0}') && run.rect.x == 43)
        .expect("7pt spacer run after bullet");
    assert_eq!(spacer.face, "times new roman");
    assert!(
        (spacer.size_pt - 7.0).abs() < 0.6,
        "font:7.0pt shorthand → {}pt",
        spacer.size_pt
    );
    let body_run = runs
        .iter()
        .find(|run| run.text.starts_with("Als Produkte werden hier"))
        .expect("body run");
    assert_eq!(body_run.face, "times new roman");
    assert!((body_run.size_pt - 12.0).abs() < 0.1);
    assert_eq!(body_run.rect.x, 11, "page margin");

    // Navigating to another anchor scrolls the same styled page.
    let product_scroll = panel.scroll_offset();
    let _ = panel.info_box("#guids");
    assert_eq!(panel.active_anchor().as_deref(), Some("#guids"));
    assert_ne!(panel.scroll_offset(), product_scroll);
    assert_eq!(
        panel.scroll_offset().1,
        panel.anchor_y("#guids").unwrap().min(panel.max_scroll().1)
    );
    panel.close();
}

const STYLED_SYNTHETIC_HELP: &str = "<html><head><title>Styled Help</title>\
<style>p { color: red; }</style></head>\
<body bgcolor=\"#D8CDA4\" link=\"#FF0000\" text=\"#112233\">\
<h1 id=\"top\">Main <i>Title</i></h1>\
<p align=\"center\"><b>Bold</b> <u>Under</u> <font color=\"#0070C0\">Blue</font> \
<a name=\"sec1\"></a><a href=\"#sec2\">Jump</a> \
<a href=\"https://example.org/docs\">External</a></p>\
<p><span style=\"background-color:#FFFF00\">Marked</span> <s>Struck</s> \
<font face=\"Courier New\">Mono</font></p>\
<hr>\
<ul><li>First item</li><li>Second <b>item</b></li></ul>\
<ol><li>One</li></ol>\
<table border=\"1\" width=\"300\">\
<tr><th>Head A</th><th>Head B</th></tr>\
<tr><td>Cell 1</td><td><a href=\"#top\">Top link</a></td></tr>\
</table>\
<p><img src=\"pic.png\" width=\"40\" height=\"20\" alt=\"Tiny\"></p>\
<p><img src=\"missing.png\" width=\"100\" height=\"30\" alt=\"Gone\"></p>\
<p><a name=\"sec2\"></a>Second section body text.</p>\
<h2>Sub heading</h2>\
<p>Closing paragraph.</p>\
</body></html>";

#[test]
fn styled_html_view_renders_fonts_lists_tables_images_and_links() {
    let _guard = help_panel_guard();
    let _topmost_guard = topmost_guard();
    let temp = tempfile::tempdir().unwrap();
    write_help(temp.path(), "eng", STYLED_SYNTHETIC_HELP);
    write_help_file(temp.path(), "eng", "pic.png", TINY_PNG);
    let res = resources_with_modtool_dir(temp.path());
    let mut panel = HtmlPanel::open(
        HtmlPanelOptions {
            lang: Lang::English,
            ..HtmlPanelOptions::default()
        },
        &res,
    )
    .expect("F49 panel");
    let _ = panel.show_html("", "#sec1", true);

    assert_eq!(panel.content_kind(), HtmlContentKind::StyledHtml);
    assert_eq!(panel.document_title(), "Styled Help");
    assert_eq!(panel.page_background(), 0xD8_CDA4);
    let text = panel.document_text();
    let edit_text = panel.content_text();
    assert_eq!(panel.rendered_text(), text);
    for expected in [
        "Main Title",
        "Bold Under Blue Jump External",
        "Marked Struck Mono",
        "First item",
        "Second item",
        "One",
        "Head A",
        "Cell 1",
        "Top link",
        "Second section body text.",
        "Sub heading",
        "Closing paragraph.",
    ] {
        assert!(text.contains(expected), "missing {expected:?} in:\n{text}");
        assert!(
            edit_text.contains(expected),
            "missing {expected:?} in EDIT text"
        );
    }
    assert!(!text.contains("color: red"), "style block ignored");

    // Headings from real h1/h2 elements.
    let headings = panel.headings();
    let h1 = headings
        .iter()
        .find(|heading| heading.text == "Main Title")
        .expect("h1 heading");
    assert_eq!(h1.tag.as_deref(), Some("h1"));
    assert!((h1.size_pt - 24.0).abs() < 0.01);
    assert!(h1.bold);
    let h2 = headings
        .iter()
        .find(|heading| heading.text == "Sub heading")
        .expect("h2 heading");
    assert_eq!(h2.tag.as_deref(), Some("h2"));
    assert!((h2.size_pt - 18.0).abs() < 0.01);
    assert!(h2.bold);
    assert!(h2.y > h1.y);

    // Anchors and initial scroll.
    let top_y = panel.anchor_y("#top").unwrap();
    let sec1_y = panel.anchor_y("#sec1").unwrap();
    let sec2_y = panel.anchor_y("#sec2").unwrap();
    assert!(
        top_y < sec1_y && sec1_y < sec2_y,
        "{top_y} {sec1_y} {sec2_y}"
    );
    assert_eq!(panel.active_anchor().as_deref(), Some("#sec1"));
    assert_eq!(panel.scroll_offset().1, sec1_y.min(panel.max_scroll().1));

    // Links: internal anchor, external URL and a link inside a table cell.
    let links = panel.links();
    let jump = links
        .iter()
        .find(|link| link.text == "Jump")
        .expect("Jump link");
    assert_eq!(jump.href, "#sec2");
    assert_eq!(jump.kind, HtmlLinkKind::Anchor);
    assert_eq!(jump.anchor.as_deref(), Some("#sec2"));
    assert!(!jump.rects.is_empty());
    let external = links
        .iter()
        .find(|link| link.text == "External")
        .expect("External link");
    assert_eq!(external.href, "https://example.org/docs");
    assert_eq!(external.kind, HtmlLinkKind::External);
    assert!(external.anchor.is_none());
    let top_link = links
        .iter()
        .find(|link| link.text == "Top link")
        .expect("Top link");
    assert_eq!(top_link.kind, HtmlLinkKind::Anchor);
    assert_eq!(top_link.anchor.as_deref(), Some("#top"));
    assert!(!top_link.rects.is_empty());
    assert_eq!(links.len(), 3);
    assert_eq!(
        panel.link_rects().len(),
        links.iter().map(|link| link.rects.len()).sum::<usize>()
    );

    // Table: 2×2 with header styling, borders, widths and cell text.
    let tables = panel.tables();
    assert_eq!(tables.len(), 1);
    let table = &tables[0];
    assert_eq!((table.rows, table.cols), (2, 2));
    assert_eq!(table.cells.len(), 4);
    assert_eq!(table.rect.w, 300);
    assert!(table.rect.h > 20);
    let cell = |row, col| {
        table
            .cells
            .iter()
            .find(|cell| cell.row == row && cell.col == col)
            .unwrap()
    };
    assert!(cell(0, 0).header && cell(0, 1).header);
    assert!(!cell(1, 0).header && !cell(1, 1).header);
    assert_eq!(cell(0, 0).text, "Head A");
    assert_eq!(cell(0, 1).text, "Head B");
    assert_eq!(cell(1, 0).text, "Cell 1");
    assert_eq!(cell(1, 1).text, "Top link");
    assert_eq!(cell(0, 0).rect.w, 150);
    assert_eq!(cell(0, 1).rect.x, cell(0, 0).rect.right());
    assert_eq!(cell(1, 0).rect.y, cell(0, 0).rect.bottom());
    assert!(top_link.rects[0].x >= cell(1, 1).rect.x);
    assert!(top_link.rects[0].y >= cell(1, 1).rect.y);

    // Images: decoded tiny PNG with declared display size, missing
    // placeholder with alt text.
    let images = panel.images();
    assert_eq!(images.len(), 2);
    let tiny = &images[0];
    assert_eq!(tiny.src, "pic.png");
    assert_eq!(tiny.status, HtmlImageStatus::Loaded);
    assert_eq!(tiny.declared_size, Some((40, 20)));
    assert_eq!(tiny.decoded_size, Some((4, 4)));
    assert_eq!((tiny.rect.w, tiny.rect.h), (40, 20));
    assert_eq!(tiny.alt, "Tiny");
    assert!(
        tiny.resolved_path
            .as_ref()
            .is_some_and(|path| path.ends_with("pic.png") && path.is_file())
    );
    let missing = &images[1];
    assert_eq!(missing.src, "missing.png");
    assert_eq!(missing.status, HtmlImageStatus::Missing);
    assert_eq!(missing.declared_size, Some((100, 30)));
    assert_eq!(missing.decoded_size, None);
    assert_eq!((missing.rect.w, missing.rect.h), (100, 30));
    assert!(
        missing
            .error
            .as_ref()
            .is_some_and(|error| error.contains("missing.png"))
    );
    let placeholders = panel.image_placeholders();
    assert_eq!(placeholders.len(), 1);
    assert_eq!(placeholders[0].rect, missing.rect);
    assert!(
        placeholders[0].text.contains("Gone"),
        "alt text in placeholder: {}",
        placeholders[0].text
    );

    // Styled runs: bold/italic/underline/strike/colours/background/fonts.
    let runs = panel.text_runs();
    let run = |text: &str| {
        runs.iter().find(|run| run.text == text).unwrap_or_else(|| {
            panic!(
                "missing run {text:?} in {:?}",
                runs.iter().map(|r| &r.text).collect::<Vec<_>>()
            )
        })
    };
    let bold = run("Bold");
    assert!(bold.bold);
    // The document's `<style>p { color: red; }</style>` rule now applies
    // through the stylesheet cascade (body text=`#112233` is overridden).
    assert_eq!(bold.color, 0xFF_0000, "p {{ color: red }} stylesheet rule");
    assert!(bold.rect.x > 20, "centered paragraph: x={}", bold.rect.x);
    let under = run("Under");
    assert!(under.underline);
    let blue = run("Blue");
    assert_eq!(blue.color, 0x00_70C0);
    let marked = run("Marked");
    assert_eq!(marked.background, Some(0xFF_FF00));
    let struck = run("Struck");
    assert!(struck.strike);
    let mono = run("Mono");
    assert!(mono.face.contains("courier new"), "{}", mono.face);
    let title_run = runs
        .iter()
        .find(|run| run.text.contains("Title") && run.rect.y < 200 && run.size_pt > 20.0)
        .expect("h1 italic Title run");
    assert!(title_run.italic && title_run.bold);
    assert!((title_run.size_pt - 24.0).abs() < 0.6);
    let jump_run = run("Jump");
    assert!(jump_run.underline);
    assert_eq!(jump_run.color, 0xFF_0000, "body link colour");
    let jump_index = links.iter().position(|link| link.text == "Jump").unwrap();
    assert_eq!(jump_run.link, Some(jump_index));
    assert!(
        runs.iter().any(|run| run.text == "•"),
        "unordered list bullet marker"
    );
    assert!(
        runs.iter().any(|run| run.text == "1."),
        "ordered list number marker"
    );
    let bullet_x = run("•").rect.x;
    assert!(run("First item").rect.x > bullet_x);
    panel.close();
}

fn long_help_html() -> String {
    let mut html = String::from("<html><head><title>Long Help</title></head><body>");
    html.push_str(
        "<p><a name=\"top\"></a><a href=\"#middle\">Go middle</a> \
         <a href=\"https://example.org/help\">Web</a></p>",
    );
    for i in 0..40 {
        html.push_str(&format!(
            "<p>Intro filler paragraph number {i} with enough words to wrap across a couple of lines in the help view.</p>"
        ));
    }
    html.push_str("<h2 id=\"middle\">Middle heading</h2><p>Middle text.</p>");
    for i in 0..40 {
        html.push_str(&format!(
            "<p>Body filler paragraph number {i} with enough words to wrap across a couple of lines in the help view.</p>"
        ));
    }
    html.push_str(
        "<table border=\"1\" width=\"900\"><tr><td>Wide cell</td><td>Second wide cell</td></tr></table>",
    );
    for i in 0..20 {
        html.push_str(&format!("<p>Tail filler paragraph number {i}.</p>"));
    }
    html.push_str("<h2 id=\"bottom\">Bottom heading</h2><p>Bottom paragraph.</p></body></html>");
    html
}

fn send_message(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    unsafe { SendMessageW(hwnd, msg, wparam, lparam) }
}

fn command_events_for_panel(panel: &HtmlPanel) -> Vec<UiEvent> {
    let hwnd = panel.hwnd() as isize;
    let content_id = panel.form.control_id_for_var(HTML_CONTENT_VAR).unwrap();
    let _ = content_id;
    drain_events()
        .into_iter()
        .filter(|event| {
            matches!(
                event,
                UiEvent::Command { window, code, .. }
                    if *window == hwnd && *code == HTML_LINK_NOTIFY_CODE
            )
        })
        .collect()
}

#[test]
fn anchor_scrolling_keys_wheel_scrollbar_and_link_activation() {
    let _guard = help_panel_guard();
    let _topmost_guard = topmost_guard();
    let temp = tempfile::tempdir().unwrap();
    write_help(temp.path(), "eng", &long_help_html());
    let res = resources_with_modtool_dir(temp.path());
    let mut panel = HtmlPanel::open(HtmlPanelOptions::default(), &res).expect("F49 panel");
    let home = panel.home_address();
    let content = panel.form.hwnd_by_var(HTML_CONTENT_VAR).unwrap();
    let _ = panel.show_html("", "#middle", true);
    let (_, viewport_h) = panel.viewport_size();
    let (max_x, max_y) = panel.max_scroll();
    assert!(max_y > 400, "long document scrolls: max_y={max_y}");
    assert!(
        max_x > 0,
        "wide table overflows horizontally: max_x={max_x}"
    );
    let middle_y = panel.anchor_y("#middle").expect("#middle");
    assert!(middle_y > 0);
    assert_eq!(panel.active_anchor().as_deref(), Some("#middle"));
    assert_eq!(panel.scroll_offset(), (0, middle_y.min(max_y)));

    // info_box("#bottom") → clamped bottom anchor + active anchor.
    let _ = panel.info_box("#bottom");
    assert_eq!(panel.anchor_found(), Some(true));
    assert_eq!(panel.active_anchor().as_deref(), Some("#bottom"));
    assert_eq!(panel.scroll_offset().1, max_y);
    assert_eq!(
        panel.scroll_offset().1,
        panel.anchor_y("#bottom").unwrap().min(max_y)
    );

    // info_box("#top") → top anchor.
    let _ = panel.info_box("#top");
    assert_eq!(panel.active_anchor().as_deref(), Some("#top"));
    let top_y = panel.anchor_y("#top").unwrap();
    assert_eq!(panel.scroll_offset(), (0, top_y));

    // Unknown anchor → document top, anchor_found = false (IE behaviour).
    let _ = panel.show_html("", "#does-not-exist", true);
    assert_eq!(panel.anchor_found(), Some(false));
    assert_eq!(panel.scroll_offset(), (0, 0));

    // Keyboard PgDn/End/Home/Down through the real content window subclass.
    send_message(content, WM_KEYDOWN, VK_NEXT as usize, 0);
    let after_pgdn = panel.scroll_offset().1;
    assert!(after_pgdn > 0, "PgDn scrolls: {after_pgdn}");
    assert_eq!(after_pgdn, (viewport_h - 32).max(32));
    send_message(content, WM_KEYDOWN, VK_END as usize, 0);
    assert_eq!(panel.scroll_offset().1, max_y, "End → bottom");
    send_message(content, WM_KEYDOWN, VK_HOME as usize, 0);
    assert_eq!(panel.scroll_offset(), (0, 0), "Home → top");
    send_message(content, WM_KEYDOWN, VK_DOWN as usize, 0);
    assert_eq!(panel.scroll_offset().1, 24, "Down → one line");
    assert!(panel.handle_view_key(VK_NEXT as u32));
    let after_method_pgdn = panel.scroll_offset().1;
    assert_eq!(after_method_pgdn, 24 + (viewport_h - 32).max(32));
    assert_eq!(panel.scroll_offset(), panel.scroll_offset());

    // Mouse wheel (one notch = 60 px) through the real content window.
    send_message(content, WM_KEYDOWN, VK_END as usize, 0);
    assert_eq!(panel.scroll_offset().1, max_y);
    send_message(content, WM_MOUSEWHEEL, (120usize) << 16, 0);
    assert_eq!(panel.scroll_offset().1, max_y - 60, "wheel up");
    send_message(content, WM_MOUSEWHEEL, ((0x10000usize) - 120) << 16, 0);
    assert_eq!(panel.scroll_offset().1, max_y, "wheel down");

    // Scrollbar messages (WM_VSCROLL / WM_HSCROLL).
    send_message(content, WM_KEYDOWN, VK_HOME as usize, 0);
    assert_eq!(panel.scroll_offset(), (0, 0));
    send_message(content, WM_VSCROLL, SB_LINEDOWN as usize, 0);
    assert_eq!(panel.scroll_offset().1, 24, "vertical line scroll");
    send_message(content, WM_VSCROLL, 3 /* SB_PAGEDOWN */, 0);
    assert_eq!(panel.scroll_offset().1, 24 + (viewport_h - 32).max(32));
    send_message(content, WM_HSCROLL, SB_LINERIGHT as usize, 0);
    assert_eq!(panel.scroll_offset().0, 24, "horizontal line scroll");
    assert!(panel.scroll_by(100_000, 0));
    assert_eq!(panel.scroll_offset().0, max_x);
    assert!(panel.scroll_to(0, 0));
    assert_eq!(panel.scroll_offset(), (0, 0));
    assert!(panel.scroll_by(0, 100_000));
    assert_eq!(panel.scroll_offset().1, max_y);
    assert!(panel.scroll_by(0, -100_000));
    assert_eq!(panel.scroll_offset().1, 0);

    // Internal anchor link activation: navigates the same page, pushes a
    // history entry and scrolls.
    let _ = panel.info_box("#top");
    let links = panel.links();
    let jump_index = links
        .iter()
        .position(|link| link.href == "#middle" && link.kind == HtmlLinkKind::Anchor)
        .expect("#middle link");
    let web_index = links
        .iter()
        .position(|link| link.href == "https://example.org/help")
        .expect("external link");
    let back_before = panel.back_len();
    let command = panel.activate_link(jump_index);
    assert_eq!(
        command,
        Some(HtmlCommand::Navigate {
            address: home.clone(),
            tag: "#middle".to_owned()
        })
    );
    assert_eq!(panel.current_tag(), "#middle");
    assert_eq!(panel.active_anchor().as_deref(), Some("#middle"));
    assert_eq!(panel.back_len(), back_before + 1);
    assert!(panel.can_go_back());
    assert_eq!(
        panel.scroll_offset().1,
        panel.anchor_y("#middle").unwrap().min(max_y)
    );
    assert!(panel.go_back());
    assert_eq!(panel.current_tag(), "#top");
    assert_eq!(panel.active_anchor().as_deref(), Some("#top"));

    // External link activation returns Website + records the URL; the
    // Website button clears it again (no browser is launched in tests).
    let back_before = panel.back_len();
    let tag_before = panel.current_tag().to_owned();
    assert_eq!(panel.activate_link(web_index), Some(HtmlCommand::Website));
    assert_eq!(
        panel.pending_external_url().as_deref(),
        Some("https://example.org/help")
    );
    assert_eq!(panel.current_tag(), tag_before);
    assert_eq!(panel.back_len(), back_before);
    assert_eq!(
        panel.check_html("$IDBUTTON_VIDEOS"),
        Some(HtmlCommand::Website)
    );
    assert_eq!(panel.pending_external_url(), None);

    // Real mouse click on the internal link: WM_LBUTTONDOWN posts the custom
    // WM_COMMAND notification which handle_event turns into navigation.
    let _ = panel.info_box("#top");
    let _ = drain_events();
    let jump_rect = panel
        .links()
        .into_iter()
        .find(|link| link.href == "#middle")
        .expect("jump link")
        .rects[0];
    let (scroll_x, scroll_y) = panel.scroll_offset();
    let click_x = jump_rect.x + jump_rect.w / 2 - scroll_x;
    let click_y = jump_rect.y + jump_rect.h / 2 - scroll_y;
    let (viewport_w, viewport_h) = panel.viewport_size();
    assert!(
        (0..viewport_w).contains(&click_x) && (0..viewport_h).contains(&click_y),
        "click ({click_x},{click_y}) inside viewport {viewport_w}x{viewport_h}"
    );
    let lparam = (((click_y as u16) as usize) << 16) | (click_x as u16) as usize;
    send_message(content, WM_LBUTTONDOWN, 0, lparam as isize);
    assert!(pump_messages(20));
    let events = command_events_for_panel(&panel);
    assert_eq!(events.len(), 1, "one link notification: {events:?}");
    let command = panel.handle_event(events[0]);
    assert!(
        matches!(&command, Some(HtmlCommand::Navigate { tag, .. }) if tag == "#middle"),
        "{command:?}"
    );
    assert_eq!(panel.current_tag(), "#middle");
    assert_eq!(panel.active_anchor().as_deref(), Some("#middle"));

    // Real mouse click on the external link → Website + pending URL.
    let _ = panel.info_box("#top");
    let _ = drain_events();
    let web_rect = panel
        .links()
        .into_iter()
        .find(|link| link.href == "https://example.org/help")
        .expect("web link")
        .rects[0];
    let (scroll_x, scroll_y) = panel.scroll_offset();
    let click_x = web_rect.x + web_rect.w / 2 - scroll_x;
    let click_y = web_rect.y + web_rect.h / 2 - scroll_y;
    let (viewport_w, viewport_h) = panel.viewport_size();
    assert!(
        (0..viewport_w).contains(&click_x) && (0..viewport_h).contains(&click_y),
        "click ({click_x},{click_y}) inside viewport {viewport_w}x{viewport_h}"
    );
    let lparam = (((click_y as u16) as usize) << 16) | (click_x as u16) as usize;
    send_message(content, WM_LBUTTONDOWN, 0, lparam as isize);
    assert!(pump_messages(20));
    let events = command_events_for_panel(&panel);
    assert_eq!(events.len(), 1, "one link notification: {events:?}");
    let command = panel.handle_event(events[0]);
    assert_eq!(command, Some(HtmlCommand::Website));
    assert_eq!(
        panel.pending_external_url().as_deref(),
        Some("https://example.org/help")
    );
    assert_eq!(panel.current_tag(), "#top");
    panel.close();
}

#[test]
fn painted_view_draws_background_text_and_images_to_dc() {
    let _guard = help_panel_guard();
    let _topmost_guard = topmost_guard();
    let temp = tempfile::tempdir().unwrap();
    write_help(temp.path(), "eng", STYLED_SYNTHETIC_HELP);
    write_help_file(temp.path(), "eng", "pic.png", TINY_PNG);
    let res = resources_with_modtool_dir(temp.path());
    let mut panel = HtmlPanel::open(
        HtmlPanelOptions {
            lang: Lang::English,
            ..HtmlPanelOptions::default()
        },
        &res,
    )
    .unwrap();
    let _ = panel.show_html("", "#top", true);
    let content = panel.form.hwnd_by_var(HTML_CONTENT_VAR).unwrap();
    let (width, height) = panel.viewport_size();
    assert!(width > 100 && height > 100, "{width}x{height}");
    let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width,
        biHeight: -height,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        biSizeImage: 0,
        biXPelsPerMeter: 0,
        biYPelsPerMeter: 0,
        biClrUsed: 0,
        biClrImportant: 0,
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    let screen = unsafe { GetDC(std::ptr::null_mut()) };
    let memory = unsafe { CreateCompatibleDC(screen) };
    let dib = unsafe {
        CreateDIBSection(
            screen,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        )
    };
    assert!(!screen.is_null() && !memory.is_null() && !dib.is_null() && !bits.is_null());
    let old = unsafe { SelectObject(memory, dib) };
    // WM_PRINTCLIENT (0x0318), PRF_CLIENT (4): paints the styled document
    // into the DIB through the same code path as WM_PAINT.
    send_message(content, 0x0318, memory as usize, 4);
    let pixels =
        unsafe { std::slice::from_raw_parts(bits as *const u8, (width * height * 4) as usize) };
    let mut beige = 0usize;
    let mut red = 0usize;
    let mut dark = 0usize;
    for pixel in pixels.as_chunks::<4>().0 {
        let (blue, green, red_channel) = (
            i32::from(pixel[0]),
            i32::from(pixel[1]),
            i32::from(pixel[2]),
        );
        if (red_channel - 0xD8).abs() <= 3 && (green - 0xCD).abs() <= 3 && (blue - 0xA4).abs() <= 3
        {
            beige += 1;
        } else if red_channel > 160 && green < 90 && blue < 90 {
            red += 1;
        } else if red_channel < 80 && green < 80 && blue < 80 {
            dark += 1;
        }
    }
    unsafe {
        SelectObject(memory, old);
        DeleteObject(dib);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);
    }
    let total = (width * height) as usize;
    assert!(
        beige * 2 > total,
        "beige page background dominates: {beige}/{total}"
    );
    assert!(red > 400, "red PNG pixels painted: {red}");
    assert!(dark > 200, "dark text pixels painted: {dark}");
    panel.close();
}

#[test]
fn english_german_help_files_and_plain_text_fallbacks() {
    let _guard = help_panel_guard();
    let _topmost_guard = topmost_guard();
    let temp = tempfile::tempdir().unwrap();
    write_help(
        temp.path(),
        "eng",
        "<html><head><title>English Help</title></head><body>\
         <h1>English Heading</h1><p><a name=\"welcome\"></a>English body text.</p></body></html>",
    );
    write_help(
        temp.path(),
        "ger",
        "<html><head><title>Deutsche Hilfe</title></head><body>\
         <h1>Deutscher Titel</h1><p><a name=\"welcome\"></a>Deutscher Text.</p></body></html>",
    );
    let res = resources_with_modtool_dir(temp.path());
    let mut slot: Option<HtmlPanel> = None;
    html_ui::show_info_box(
        &mut slot,
        &res,
        Lang::English,
        "#welcome",
        std::ptr::null_mut(),
    )
    .expect("English INFOBOX");
    {
        let panel = slot.as_ref().unwrap();
        assert_eq!(panel.lang, Lang::English);
        assert_eq!(panel.form.text("$LBHTMLTOP"), "Help");
        assert_eq!(panel.content_kind(), HtmlContentKind::StyledHtml);
        assert_eq!(panel.document_title(), "English Help");
        assert!(panel.content_text().contains("English body text."));
        assert_eq!(panel.headings()[0].text, "English Heading");
        assert_eq!(panel.active_anchor().as_deref(), Some("#welcome"));
    }
    let old_hwnd = slot.as_ref().unwrap().hwnd();
    html_ui::show_info_box(
        &mut slot,
        &res,
        Lang::German,
        "#welcome",
        std::ptr::null_mut(),
    )
    .expect("German INFOBOX after language switch");
    assert_eq!(
        unsafe { IsWindow(old_hwnd) },
        0,
        "language switch drops panel"
    );
    {
        let panel = slot.as_ref().unwrap();
        assert_eq!(panel.lang, Lang::German);
        assert_eq!(panel.form.text("$LBHTMLTOP"), "Hilfe");
        assert_eq!(panel.document_title(), "Deutsche Hilfe");
        assert!(panel.content_text().contains("Deutscher Text."));
        assert_eq!(panel.headings()[0].text, "Deutscher Titel");
    }
    html_ui::close_info_box(&mut slot);
    assert!(slot.is_none());

    // HTML parse yields nothing renderable but plain-text extraction finds
    // text → PlainText fallback rows (not the missing-help notice).
    let plain_dir = tempfile::tempdir().unwrap();
    write_help(
        plain_dir.path(),
        "eng",
        "<html><head><title>Only Title</title><style>p { color: red; }</style></head><body></body></html>",
    );
    let plain_res = resources_with_modtool_dir(plain_dir.path());
    let mut panel = HtmlPanel::open(HtmlPanelOptions::default(), &plain_res).unwrap();
    let _ = panel.show_html("", "", true);
    assert_eq!(panel.content_kind(), HtmlContentKind::PlainText);
    assert!(!panel.content_is_fallback());
    assert_eq!(panel.anchor_found(), Some(false));
    assert!(
        panel.content_text().contains("Only Title"),
        "{}",
        panel.content_text()
    );

    // HTML parse yields nothing and no plain text exists → honest fallback.
    let empty_dir = tempfile::tempdir().unwrap();
    write_help(
        empty_dir.path(),
        "eng",
        "<!-- nothing here --><html><head><style>p { color: red; }</style></head><body></body></html>",
    );
    let empty_res = resources_with_modtool_dir(empty_dir.path());
    let mut empty = HtmlPanel::open(HtmlPanelOptions::default(), &empty_res).unwrap();
    let _ = empty.show_html("", "#welcome", true);
    assert_eq!(empty.content_kind(), HtmlContentKind::Fallback);
    assert!(empty.content_is_fallback());
    assert_eq!(empty.anchor_found(), None);
    assert_eq!(empty.scroll_offset(), (0, 0));
    assert!(empty.content_text().contains("Help page not available:"));
    assert!(empty.content_text().contains("help page has no text"));
    assert!(
        empty
            .fallback_reason()
            .is_some_and(|reason| reason.contains("help page has no text"))
    );
    empty.close();

    // Missing help file → Fallback view kind as well.
    let missing = resources_with_modtool_dir(&plain_dir.path().join("missing_root"));
    let mut missing_panel = HtmlPanel::open(HtmlPanelOptions::default(), &missing).unwrap();
    let _ = missing_panel.show_html("", "#welcome", false);
    assert_eq!(missing_panel.content_kind(), HtmlContentKind::Fallback);
    assert!(
        missing_panel
            .content_text()
            .contains("Help page not available:")
    );
    missing_panel.close();
    panel.close();
}

const TABLE_SPAN_HELP: &str = "<html><body>\
<table border=\"1\" width=\"300\">\
<tr><td width=\"100\">A</td><td>B</td><td>C</td></tr>\
<tr><td colspan=\"2\">Wide AB</td><td rowspan=\"2\">Tall C</td></tr>\
<tr><td>D</td><td>E</td></tr>\
</table>\
</body></html>";

#[test]
fn table_colspan_rowspan_geometry_is_laid_out_on_grid() {
    let _guard = help_panel_guard();
    let _topmost_guard = topmost_guard();
    let temp = tempfile::tempdir().unwrap();
    write_help(temp.path(), "eng", TABLE_SPAN_HELP);
    let res = resources_with_modtool_dir(temp.path());
    let mut panel = HtmlPanel::open(HtmlPanelOptions::default(), &res).unwrap();
    let _ = panel.show_html("", "", true);
    let tables = panel.tables();
    assert_eq!(tables.len(), 1);
    let table = &tables[0];
    assert_eq!((table.rows, table.cols), (3, 3));
    assert_eq!(table.rect.w, 300);
    assert_eq!(table.cells.len(), 7);
    let cell = |text: &str| {
        table
            .cells
            .iter()
            .find(|cell| cell.text == text)
            .unwrap_or_else(|| {
                panic!(
                    "missing cell {text:?} in {:?}",
                    table.cells.iter().map(|c| &c.text).collect::<Vec<_>>()
                )
            })
    };
    let a = cell("A");
    let b = cell("B");
    let c = cell("C");
    let wide = cell("Wide AB");
    let tall = cell("Tall C");
    let d = cell("D");
    let e = cell("E");
    assert_eq!((a.row, a.col, a.rowspan, a.colspan), (0, 0, 1, 1));
    assert_eq!((b.row, b.col, b.rowspan, b.colspan), (0, 1, 1, 1));
    assert_eq!((c.row, c.col, c.rowspan, c.colspan), (0, 2, 1, 1));
    assert_eq!(
        (wide.row, wide.col, wide.rowspan, wide.colspan),
        (1, 0, 1, 2)
    );
    assert_eq!(
        (tall.row, tall.col, tall.rowspan, tall.colspan),
        (1, 2, 2, 1)
    );
    assert_eq!((d.row, d.col, d.rowspan, d.colspan), (2, 0, 1, 1));
    assert_eq!(
        (e.row, e.col, e.rowspan, e.colspan),
        (2, 1, 1, 1),
        "E skips the column occupied by the rowspan cell"
    );
    assert_eq!((a.rect.w, b.rect.w, c.rect.w), (100, 100, 100));
    assert_eq!(a.rect.x, table.rect.x);
    assert_eq!(b.rect.x, a.rect.right());
    assert_eq!(c.rect.x, b.rect.right());
    assert_eq!(wide.rect.x, a.rect.x);
    assert_eq!(wide.rect.w, 200, "colspan=2 spans columns 0+1");
    assert_eq!(tall.rect.x, c.rect.x, "rowspan cell stays in column 2");
    assert_eq!(e.rect.x, b.rect.x, "E sits in column 1");
    assert_eq!(wide.rect.y, a.rect.bottom());
    assert_eq!(d.rect.y, wide.rect.bottom());
    assert_eq!(tall.rect.y, wide.rect.y);
    assert_eq!(tall.rect.bottom(), e.rect.bottom());
    assert_eq!(tall.rect.h, d.rect.bottom() - wide.rect.y);
    assert!(
        tall.rect.h > e.rect.h,
        "rowspan cell is taller than one row: {} vs {}",
        tall.rect.h,
        e.rect.h
    );
    assert_eq!(e.rect.y, d.rect.y);
    // Text runs of a colspan cell lie inside its widened rectangle.
    let wide_run = panel
        .text_runs()
        .into_iter()
        .find(|run| run.text == "Wide AB")
        .expect("Wide AB run");
    assert!(wide_run.rect.x >= wide.rect.x);
    assert!(wide_run.rect.x < wide.rect.x + wide.rect.w);
    panel.close();
}

const CSS_SYNTHETIC_HELP: &str = "<html><head><title>CSS</title><style>\
/* comment */ @page Section1 { size: 21cm; } @font-face { font-family: X; }\
p { color: #112233; }\
#note { background-color: #FFFFE0; border: 2px solid #804000; padding: 6px; margin-left: 20px; width: 200px; }\
table.grid { width: 240px; border-collapse: collapse; border: 2px solid #804000; background-color: #FAFAFA; }\
.cell { padding: 8px; border: 1px solid #0070C0; background-color: #FFFFE0; }\
th.head { background-color: #D8CDA4; color: #112233; }\
.never .child { color: #FF00FF; }\
</style></head>\
<body bgcolor=\"#D8CDA4\" link=\"#0563C1\">\
<table class=\"grid\">\
<tr><th class=\"head\">H1</th><th class=\"head\">H2</th></tr>\
<tr><td class=\"cell\">C1</td><td class=\"cell\">C2</td></tr>\
</table>\
<p id=\"note\" class=\"never child\">Boxed note</p>\
<hr width=\"50%\" align=\"center\" size=\"4\" style=\"background-color:#FF0000\">\
</body></html>";

fn paint_view_pixels(panel: &HtmlPanel) -> (i32, i32, Vec<u8>) {
    let content = panel.form.hwnd_by_var(HTML_CONTENT_VAR).unwrap();
    let (width, height) = panel.viewport_size();
    assert!(width > 100 && height > 100, "{width}x{height}");
    let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width,
        biHeight: -height,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        biSizeImage: 0,
        biXPelsPerMeter: 0,
        biYPelsPerMeter: 0,
        biClrUsed: 0,
        biClrImportant: 0,
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    let screen = unsafe { GetDC(std::ptr::null_mut()) };
    let memory = unsafe { CreateCompatibleDC(screen) };
    let dib = unsafe {
        CreateDIBSection(
            screen,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        )
    };
    assert!(!screen.is_null() && !memory.is_null() && !dib.is_null() && !bits.is_null());
    let old = unsafe { SelectObject(memory, dib) };
    send_message(content, 0x0318, memory as usize, 4);
    let pixels =
        unsafe { std::slice::from_raw_parts(bits as *const u8, (width * height * 4) as usize) }
            .to_vec();
    unsafe {
        SelectObject(memory, old);
        DeleteObject(dib);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);
    }
    (width, height, pixels)
}

fn bgr_at(width: i32, pixels: &[u8], x: i32, y: i32) -> (u8, u8, u8) {
    assert!(x >= 0 && y >= 0, "probe ({x},{y})");
    let index = ((y * width + x) * 4) as usize;
    assert!(index + 3 < pixels.len(), "probe ({x},{y}) outside bitmap");
    // pixels are BGRA; return (R, G, B) for readability.
    (pixels[index + 2], pixels[index + 1], pixels[index])
}

fn color_near(actual: (u8, u8, u8), expected: (u8, u8, u8)) -> bool {
    (i32::from(actual.0) - i32::from(expected.0)).abs() <= 3
        && (i32::from(actual.1) - i32::from(expected.1)).abs() <= 3
        && (i32::from(actual.2) - i32::from(expected.2)).abs() <= 3
}

#[test]
fn css_selectors_box_styles_table_css_and_hr_attrs_render() {
    let _guard = help_panel_guard();
    let _topmost_guard = topmost_guard();
    let temp = tempfile::tempdir().unwrap();
    write_help(temp.path(), "eng", CSS_SYNTHETIC_HELP);
    let res = resources_with_modtool_dir(temp.path());
    let html =
        html_ui::decode_html_bytes(&fs::read(temp.path().join("html/eng/modtool.htm")).unwrap());
    let doc = parse_html(&html);
    assert!(
        doc.stylesheet
            .iter()
            .any(|rule| rule.selector == "table.grid")
    );
    assert!(doc.stylesheet.iter().any(|rule| rule.selector == ".cell"));
    assert!(doc.stylesheet.iter().any(|rule| rule.selector == "th.head"));
    assert!(
        doc.stylesheet
            .iter()
            .find(|rule| rule.selector == ".never .child")
            .unwrap()
            .compound
            .never_matches,
        "descendant combinators are parsed but inert"
    );
    assert!(
        !doc.stylesheet
            .iter()
            .any(|rule| rule.selector.contains("@page") || rule.selector.contains("font-face"))
    );

    let mut panel = HtmlPanel::open(HtmlPanelOptions::default(), &res).unwrap();
    let _ = panel.show_html("", "", true);
    let tables = panel.tables();
    assert_eq!(tables.len(), 1);
    let table = &tables[0];
    assert_eq!(table.rect.w, 240, "CSS table width");
    assert_eq!((table.rows, table.cols), (2, 2));
    let cell = |text: &str| table.cells.iter().find(|cell| cell.text == text).unwrap();
    let h1 = cell("H1");
    let h2 = cell("H2");
    let c1 = cell("C1");
    let c2 = cell("C2");
    assert_eq!(
        (h1.rect.w, h2.rect.w, c1.rect.w, c2.rect.w),
        (120, 120, 120, 120)
    );
    assert_eq!(h2.rect.x, table.rect.x + 120);
    assert_eq!(c1.rect.y, h1.rect.bottom());
    assert_eq!(c2.rect.x, c1.rect.right());

    let runs = panel.text_runs();
    let run = |text: &str| {
        runs.iter()
            .find(|run| run.text == text)
            .unwrap_or_else(|| panic!("missing run {text:?}"))
    };
    let h1_run = run("H1");
    assert!(h1_run.bold, "th is bold");
    assert_eq!(h1_run.color, 0x11_2233, "th.head CSS colour");
    // th defaults to centered text inside the default 4px cell padding.
    let h1_inner_left = h1.rect.x + 4;
    let h1_inner_width = h1.rect.w - 8;
    let h1_centered = h1_inner_left + (h1_inner_width - h1_run.rect.w) / 2;
    assert!(
        (h1_run.rect.x - h1_centered).abs() <= 1,
        "centered th text: {} vs {}",
        h1_run.rect.x,
        h1_centered
    );
    let c1_run = run("C1");
    assert_eq!(
        c1_run.color, 0x00_0000,
        "p rule does not match td; default black text"
    );
    assert_eq!(c1_run.rect.x, c1.rect.x + 8, ".cell padding: 8px");
    let note_run = run("Boxed note");
    assert_eq!(note_run.color, 0x11_2233, "p rule colour");
    assert_eq!(
        note_run.rect.x,
        11 + 20 + 6,
        "page margin + #note margin-left 20px + padding 6px"
    );
    assert!(
        !runs.iter().any(|run| run.color == 0xFF_00FF),
        "unsupported descendant selector .never .child must not match"
    );

    // Painted pixels: CSS borders/backgrounds, table CSS, #note box, <hr>.
    let (width, height, pixels) = paint_view_pixels(&panel);
    let beige = (0xD8, 0xCD, 0xA4);
    // Header cell th.head background (#D8CDA4) inside the top-left table edge.
    let header_px = bgr_at(width, &pixels, h2.rect.x + 4, h2.rect.y + 4);
    assert!(
        color_near(header_px, beige),
        "th.head background: {header_px:?}"
    );
    // .cell background #FFFFE0 inside cell C1 (away from its 1px border).
    let cell_px = bgr_at(width, &pixels, c1.rect.x + 4, c1.rect.y + 4);
    assert!(
        color_near(cell_px, (0xFF, 0xFF, 0xE0)),
        ".cell background: {cell_px:?}"
    );
    // .cell 1px border #0070C0 at C2's non-outer left edge.
    let cell_border = bgr_at(width, &pixels, c2.rect.x, c2.rect.y + 10);
    assert!(
        color_near(cell_border, (0x00, 0x70, 0xC0)),
        ".cell border: {cell_border:?}"
    );
    // Table CSS border 2px #804000 at the outer left edge.
    let table_border = bgr_at(width, &pixels, table.rect.x + 1, table.rect.y + 20);
    assert!(
        color_near(table_border, (0x80, 0x40, 0x00)),
        "table.grid border: {table_border:?}"
    );
    // #note box: 2px #804000 border, #FFFFE0 background, 200px width.
    let note_y = note_run.rect.y + 4;
    let note_bg = bgr_at(width, &pixels, note_run.rect.x - 3, note_y);
    assert!(
        color_near(note_bg, (0xFF, 0xFF, 0xE0)),
        "#note background left padding: {note_bg:?}"
    );
    let note_border = bgr_at(width, &pixels, note_run.rect.x - 5, note_y);
    assert!(
        color_near(note_border, (0x80, 0x40, 0x00)),
        "#note border: {note_border:?}"
    );
    let note_right_bg = bgr_at(width, &pixels, 11 + 20 + 200 - 3, note_y);
    assert!(
        color_near(note_right_bg, (0xFF, 0xFF, 0xE0)),
        "#note background right padding (width 200px): {note_right_bg:?}"
    );
    let outside_note = bgr_at(width, &pixels, 11 + 20 + 200 + 6, note_y);
    assert!(
        color_near(outside_note, beige),
        "page background outside #note width: {outside_note:?}"
    );

    // <hr width="50%" align="center" size="4" style="background-color:#FF0000">
    let mut red_min_x = i32::MAX;
    let mut red_max_x = -1;
    let mut red_min_y = i32::MAX;
    let mut red_max_y = -1;
    let mut red_count = 0usize;
    for y in 0..height {
        for x in 0..width {
            let (r, g, b) = bgr_at(width, &pixels, x, y);
            if r > 240 && g < 15 && b < 15 {
                red_count += 1;
                red_min_x = red_min_x.min(x);
                red_max_x = red_max_x.max(x);
                red_min_y = red_min_y.min(y);
                red_max_y = red_max_y.max(y);
            }
        }
    }
    assert!(red_count > 200, "red <hr> pixels painted: {red_count}");
    let rule_width = red_max_x - red_min_x + 1;
    let rule_height = red_max_y - red_min_y + 1;
    let available = width - 2 * 11;
    assert_eq!(rule_height, 4, "size=4 thickness");
    assert!(
        (rule_width - available / 2).abs() <= 2,
        "50% width: {rule_width} vs {available}/2"
    );
    let left_gap = red_min_x - 11;
    let right_gap = (width - 11) - (red_max_x + 1);
    assert!(
        (left_gap - right_gap).abs() <= 2,
        "centered rule: gaps {left_gap} vs {right_gap}"
    );
    assert!(red_min_y > note_run.rect.y);
    panel.close();
}
