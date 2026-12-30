//! Real Win32 tests for the two runtime capabilities in `native/mod.rs`:
//!
//! * dynamic control text foreground colour (`NativeForm::set_fg_color_var` /
//!   `fg_color_var`): the form's `WM_CTLCOLORSTATIC` / `WM_CTLCOLOREDIT` /
//!   `WM_CTLCOLORBTN` handler answers with the new `SetTextColor` value, and
//!   `None` restores the native default;
//! * runtime tooltip registration (`NativeForm::ensure_tip` / `update_tip` /
//!   `has_tip` / `tip_text` / `tooltip_hwnd`): controls created without a
//!   `ControlSpec` tooltip gain a real `TTF_IDISHWND | TTF_SUBCLASS` tool on
//!   the form's `tooltips_class32` window, inspectable through
//!   `TTM_GETTOOLCOUNT` / `TTM_GETTOOLINFOW`, and are torn down cleanly.

#![allow(clippy::field_reassign_with_default)]

use modtool_gui::program::resources::Resources;
use modtool_gui::ui::form::{Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WindowSpec};
use modtool_gui::ui::native::{CreateOptions, NativeForm};
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::Graphics::Gdi::{GetDC, GetTextColor, HDC, ReleaseDC, SetTextColor};
use windows_sys::Win32::UI::Controls::{
    TTM_GETMAXTIPWIDTH, TTM_GETTOOLCOUNT, TTM_GETTOOLINFOW, TTTOOLINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SendMessageW, WM_CTLCOLORBTN, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC,
};

const TEST_WINDOW: WindowSpec = WindowSpec {
    title: "Runtime FG + Tips",
    width: 520,
    height: 360,
    style: 0x8000_0000, // WS_POPUP
    exstyle: 0,
    color_key: 0,
    background: 0x00DA_CFA7,
    function: "TEST_RUNTIME_FG_TIPS",
    source_line: 1,
};

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn control(
    instance: &'static str,
    kind: Kind,
    var: &'static str,
    text: &'static str,
    rect: Rect,
) -> ControlSpec {
    ControlSpec {
        instance,
        line: 1,
        function: "TEST_RUNTIME_FG_TIPS",
        kind,
        var,
        text_key: "",
        text_en: text,
        text_de: text,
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
        font: FontSpec::new(10.0, 400, "Bookman Old Style"),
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

fn create_form(items: Vec<ControlSpec>) -> NativeForm {
    let resources = resources();
    let specs: &'static [ControlSpec] = Box::leak(items.into_boxed_slice());
    NativeForm::create(
        &TEST_WINDOW,
        specs,
        &[],
        &resources,
        Lang::English,
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    )
    .expect("test form is created")
}

/// `0x00RRGGBB` (API convention) -> Win32 `COLORREF` `0x00BBGGRR`.
fn colorref(rgb: u32) -> u32 {
    ((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF)
}

const SENTINEL: u32 = 0x0012_3456;

/// Ask the form's `WM_CTLCOLOR*` handler for `control`'s colours on `hdc` and
/// return the resulting DC text colour. The DC starts at `SENTINEL` so a
/// handler that does not call `SetTextColor` leaves it untouched.
fn ctlcolor_text(form: &NativeForm, control: &str, msg: u32, hdc: HDC) -> u32 {
    let child = form.hwnd_by_var(control).expect("control exists");
    unsafe {
        SetTextColor(hdc, SENTINEL);
        let brush = SendMessageW(form.hwnd, msg, hdc as usize, child as LPARAM);
        assert_ne!(brush, 0, "WM_CTLCOLOR* returns a brush for {control}");
        GetTextColor(hdc) as u32
    }
}

fn tool_count(tooltip: HWND) -> usize {
    unsafe { SendMessageW(tooltip, TTM_GETTOOLCOUNT, 0, 0) as usize }
}

fn get_tool_text(form: &NativeForm, control_hwnd: HWND) -> Option<String> {
    let tooltip = form.tooltip_hwnd();
    assert!(!tooltip.is_null(), "form owns a tooltips_class32 window");
    let mut buffer = vec![0u16; 1024];
    let mut info: TTTOOLINFOW = unsafe { std::mem::zeroed() };
    // `TTM_GETTOOLINFOW` expects the pre-WinXP `TOOLINFO` size (without the
    // trailing `lpReserved` field); 72 bytes fails with FALSE.
    info.cbSize = std::mem::offset_of!(TTTOOLINFOW, lpReserved) as u32;
    info.hwnd = form.hwnd;
    info.uId = control_hwnd as usize;
    info.lpszText = buffer.as_mut_ptr();
    let found = unsafe {
        SendMessageW(
            tooltip,
            TTM_GETTOOLINFOW,
            0,
            &info as *const TTTOOLINFOW as LPARAM,
        )
    };
    if found == 0 {
        return None;
    }
    let len = buffer.iter().position(|&unit| unit == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&buffer[..len]))
}

// ---------------------------------------------------------------------------
// 1. Dynamic foreground colour
// ---------------------------------------------------------------------------

#[test]
fn dynamic_fg_color_drives_ctlcolor_and_restores_default() {
    let label = control(
        "I0001",
        Kind::Label,
        "$LBL",
        "Status: idle",
        Rect::new(10, 10, 160, 20),
    );
    let input = control("I0002", Kind::Input, "$INP", "", Rect::new(10, 40, 200, 24));
    let checkbox = control(
        "I0003",
        Kind::Checkbox,
        "$CHK",
        "Enabled",
        Rect::new(10, 70, 160, 22),
    );
    let button = control(
        "I0004",
        Kind::Button,
        "$BTN",
        "Run",
        Rect::new(10, 100, 100, 26),
    );
    // A control whose creation-time `ControlSpec::fg` is already explicit.
    let mut gray = control(
        "I0005",
        Kind::Label,
        "$GRAY",
        "Grey hint",
        Rect::new(10, 130, 160, 20),
    );
    gray.fg = 0x0080_8080;

    let form = create_form(vec![label, input, checkbox, button, gray]);
    let form_hwnd = form.hwnd;
    let lbl_hwnd = form.hwnd_by_var("$LBL").unwrap();
    let inp_hwnd = form.hwnd_by_var("$INP").unwrap();
    let chk_hwnd = form.hwnd_by_var("$CHK").unwrap();
    let btn_hwnd = form.hwnd_by_var("$BTN").unwrap();

    // Creation-time state: only `$GRAY` has an explicit foreground colour.
    assert_eq!(form.fg_color_var("$LBL"), None);
    assert_eq!(form.fg_color_var("$INP"), None);
    assert_eq!(form.fg_color_var("$CHK"), None);
    assert_eq!(form.fg_color_var("$BTN"), None);
    assert_eq!(form.fg_color_var("$GRAY"), Some(0x0080_8080));
    assert_eq!(form.fg_color_var("$MISSING"), None);

    let hdc = unsafe { GetDC(form_hwnd) };
    assert!(!hdc.is_null(), "form DC acquired");
    assert_eq!(
        ctlcolor_text(&form, "$LBL", WM_CTLCOLORSTATIC, hdc),
        SENTINEL,
        "uncoloured label leaves the default DC text colour alone"
    );
    assert_eq!(
        ctlcolor_text(&form, "$INP", WM_CTLCOLOREDIT, hdc),
        SENTINEL,
        "uncoloured edit leaves the default DC text colour alone"
    );
    assert_eq!(
        ctlcolor_text(&form, "$CHK", WM_CTLCOLORBTN, hdc),
        SENTINEL,
        "uncoloured checkbox leaves the default DC text colour alone"
    );
    assert_eq!(
        ctlcolor_text(&form, "$GRAY", WM_CTLCOLORSTATIC, hdc),
        colorref(0x0080_8080),
        "creation-time spec.fg is applied as a COLORREF"
    );

    // Runtime colour changes: RGB API -> COLORREF on the paint DC.
    form.set_fg_color_var("$LBL", Some(0x00FF_0000)); // pure red
    form.set_fg_color_var("$INP", Some(0x0000_00FF)); // pure blue
    form.set_fg_color_var("$CHK", Some(0x0000_8000)); // dark green
    form.set_fg_color_var("$BTN", Some(0x0012_3456));
    assert_eq!(form.fg_color_var("$LBL"), Some(0x00FF_0000));
    assert_eq!(form.fg_color_var("$INP"), Some(0x0000_00FF));
    assert_eq!(form.fg_color_var("$CHK"), Some(0x0000_8000));
    assert_eq!(form.fg_color_var("$BTN"), Some(0x0012_3456));
    assert_eq!(
        ctlcolor_text(&form, "$LBL", WM_CTLCOLORSTATIC, hdc),
        colorref(0x00FF_0000),
        "WM_CTLCOLORSTATIC returns the updated red foreground"
    );
    assert_eq!(
        ctlcolor_text(&form, "$INP", WM_CTLCOLOREDIT, hdc),
        colorref(0x0000_00FF),
        "WM_CTLCOLOREDIT returns the updated blue foreground"
    );
    assert_eq!(
        ctlcolor_text(&form, "$CHK", WM_CTLCOLORBTN, hdc),
        colorref(0x0000_8000),
        "WM_CTLCOLORBTN returns the updated green foreground"
    );
    assert_eq!(
        ctlcolor_text(&form, "$BTN", WM_CTLCOLORBTN, hdc),
        colorref(0x0012_3456)
    );

    // Changing one control never leaks into its siblings.
    form.set_fg_color_var("$LBL", Some(0x0000_00FF));
    assert_eq!(
        ctlcolor_text(&form, "$LBL", WM_CTLCOLORSTATIC, hdc),
        colorref(0x0000_00FF)
    );
    assert_eq!(
        ctlcolor_text(&form, "$INP", WM_CTLCOLOREDIT, hdc),
        colorref(0x0000_00FF),
        "$INP keeps its own colour"
    );
    assert_eq!(form.fg_color_var("$CHK"), Some(0x0000_8000));

    // `None` restores the native default: the DC text colour is untouched.
    form.set_fg_color_var("$LBL", None);
    form.set_fg_color_var("$INP", None);
    assert_eq!(form.fg_color_var("$LBL"), None);
    assert_eq!(form.fg_color_var("$INP"), None);
    assert_eq!(
        ctlcolor_text(&form, "$LBL", WM_CTLCOLORSTATIC, hdc),
        SENTINEL,
        "cleared label falls back to the native default"
    );
    assert_eq!(
        ctlcolor_text(&form, "$INP", WM_CTLCOLOREDIT, hdc),
        SENTINEL,
        "cleared edit falls back to the native default"
    );
    // Other controls keep their runtime colours.
    assert_eq!(
        ctlcolor_text(&form, "$CHK", WM_CTLCOLORBTN, hdc),
        colorref(0x0000_8000)
    );

    // A creation-coloured control can be overridden and then returned to the
    // native default (`None`) like `set_bk_color_var`.
    form.set_fg_color_var("$GRAY", Some(0x0000_FF00));
    assert_eq!(
        ctlcolor_text(&form, "$GRAY", WM_CTLCOLORSTATIC, hdc),
        colorref(0x0000_FF00)
    );
    form.set_fg_color_var("$GRAY", None);
    assert_eq!(form.fg_color_var("$GRAY"), None);
    assert_eq!(
        ctlcolor_text(&form, "$GRAY", WM_CTLCOLORSTATIC, hdc),
        SENTINEL
    );

    // Unknown variables are ignored and never panic.
    form.set_fg_color_var("$MISSING", Some(0x00FF_00FF));
    assert_eq!(form.fg_color_var("$MISSING"), None);

    unsafe {
        ReleaseDC(form_hwnd, hdc);
    }
    drop(form);
    unsafe {
        assert_eq!(
            windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(form_hwnd),
            0
        );
        assert_eq!(
            windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(lbl_hwnd),
            0
        );
        assert_eq!(
            windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(inp_hwnd),
            0
        );
        assert_eq!(
            windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(chk_hwnd),
            0
        );
        assert_eq!(
            windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(btn_hwnd),
            0
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Runtime tooltip registration
// ---------------------------------------------------------------------------

#[test]
fn runtime_tooltips_register_on_untipped_controls_and_clean_up() {
    let mut spec_tip = control(
        "I0001",
        Kind::Label,
        "$LBLTIP",
        "Has a spec tip",
        Rect::new(10, 10, 160, 20),
    );
    spec_tip.tooltip_key = "TIP_SPEC";
    spec_tip.tooltip_en = "Spec tip";
    spec_tip.tooltip_de = "Spec-Tipp";
    let label = control(
        "I0002",
        Kind::Label,
        "$LBLNEW",
        "No initial tip",
        Rect::new(10, 40, 160, 20),
    );
    let input = control(
        "I0003",
        Kind::Input,
        "$INPNEW",
        "",
        Rect::new(10, 70, 200, 24),
    );
    let checkbox = control(
        "I0004",
        Kind::Checkbox,
        "$CHKNEW",
        "No initial tip",
        Rect::new(10, 100, 160, 22),
    );
    // Inactive control (no Win32 window): runtime tips must fail cleanly.
    let mut inactive = control(
        "I0005",
        Kind::Label,
        "$INACTIVE",
        "",
        Rect::new(10, 130, 160, 20),
    );
    inactive.condition = Condition::ManualGuidInput;

    let form = create_form(vec![spec_tip, label, input, checkbox, inactive]);
    let form_hwnd = form.hwnd;
    let tooltip = form.tooltip_hwnd();
    assert!(!tooltip.is_null(), "form owns a tooltips_class32 window");
    assert!(unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(tooltip) } != 0);
    assert_eq!(
        unsafe { SendMessageW(tooltip, TTM_GETMAXTIPWIDTH, 0, 0) },
        420,
        "the form tooltip keeps its 420px wrap width for long runtime text"
    );

    // Only the spec-tooltipped control is registered at creation.
    assert_eq!(tool_count(tooltip), 1);
    assert!(form.has_tip("$LBLTIP"));
    assert_eq!(form.tip_text("$LBLTIP").as_deref(), Some("Spec tip"));
    let spec_hwnd = form.hwnd_by_var("$LBLTIP").unwrap();
    assert_eq!(get_tool_text(&form, spec_hwnd).as_deref(), Some("Spec tip"));
    for var in ["$LBLNEW", "$INPNEW", "$CHKNEW"] {
        assert!(!form.has_tip(var), "{var} starts without a tool");
        assert_eq!(form.tip_text(var), None, "{var} has no stored tool text");
    }
    let label_hwnd = form.hwnd_by_var("$LBLNEW").unwrap();
    assert_eq!(get_tool_text(&form, label_hwnd), None);

    // Runtime registration on a control created without a spec tooltip.
    assert!(form.ensure_tip("$LBLNEW", "Dynamic label tip"));
    assert!(form.has_tip("$LBLNEW"));
    assert_eq!(
        form.tip_text("$LBLNEW").as_deref(),
        Some("Dynamic label tip")
    );
    assert_eq!(
        get_tool_text(&form, label_hwnd).as_deref(),
        Some("Dynamic label tip")
    );
    assert_eq!(tool_count(tooltip), 2);

    // `ensure_tip` on an already registered control updates instead of
    // adding a duplicate tool.
    assert!(form.ensure_tip("$LBLNEW", "Updated label tip"));
    assert_eq!(tool_count(tooltip), 2);
    assert_eq!(
        form.tip_text("$LBLNEW").as_deref(),
        Some("Updated label tip")
    );

    // Multi-line/long text on an Input control survives round-trip.
    let long_tip = "First line of a long runtime tooltip\r\nSecond line with details";
    assert!(form.ensure_tip("$INPNEW", long_tip));
    assert_eq!(tool_count(tooltip), 3);
    assert_eq!(form.tip_text("$INPNEW").as_deref(), Some(long_tip));
    let input_hwnd = form.hwnd_by_var("$INPNEW").unwrap();
    assert_eq!(get_tool_text(&form, input_hwnd).as_deref(), Some(long_tip));

    // `update_tip` also registers a tool on demand and then updates it.
    form.update_tip("$CHKNEW", "Tip via update_tip");
    assert!(form.has_tip("$CHKNEW"));
    assert_eq!(
        form.tip_text("$CHKNEW").as_deref(),
        Some("Tip via update_tip")
    );
    assert_eq!(tool_count(tooltip), 4);
    form.update_tip("$CHKNEW", "Second text via update_tip");
    assert_eq!(tool_count(tooltip), 4);
    assert_eq!(
        form.tip_text("$CHKNEW").as_deref(),
        Some("Second text via update_tip")
    );
    let checkbox_hwnd = form.hwnd_by_var("$CHKNEW").unwrap();
    assert_eq!(
        get_tool_text(&form, checkbox_hwnd).as_deref(),
        Some("Second text via update_tip")
    );

    // Existing spec-tooltipped controls keep working through `update_tip`
    // and `ensure_tip` without gaining duplicate entries.
    form.update_tip("$LBLTIP", "Spec tip updated");
    assert_eq!(tool_count(tooltip), 4);
    assert_eq!(
        form.tip_text("$LBLTIP").as_deref(),
        Some("Spec tip updated")
    );
    assert_eq!(
        get_tool_text(&form, spec_hwnd).as_deref(),
        Some("Spec tip updated")
    );
    assert!(form.ensure_tip("$LBLTIP", "Spec tip again"));
    assert_eq!(tool_count(tooltip), 4);
    assert_eq!(form.tip_text("$LBLTIP").as_deref(), Some("Spec tip again"));

    // Unknown or inactive controls return false / stay untracked.
    assert!(!form.ensure_tip("$MISSING", "nope"));
    assert!(!form.has_tip("$MISSING"));
    assert_eq!(form.tip_text("$MISSING"), None);
    form.update_tip("$MISSING", "nope");
    assert!(!form.ensure_tip("$INACTIVE", "no window"));
    assert!(!form.has_tip("$INACTIVE"));
    assert_eq!(tool_count(tooltip), 4);

    let children = [spec_hwnd, label_hwnd, input_hwnd, checkbox_hwnd];
    drop(form);
    unsafe {
        assert_eq!(
            windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(tooltip),
            0,
            "tooltip window destroyed with the form"
        );
        assert_eq!(
            windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(form_hwnd),
            0
        );
        for child in children {
            assert_eq!(
                windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(child),
                0,
                "control destroyed with the form"
            );
        }
    }

    // A fresh form starts from a clean tooltip registry (no stale bookkeeping
    // from the destroyed form).
    let fresh = create_form(vec![
        control(
            "I0001",
            Kind::Label,
            "$LBLTIP",
            "Fresh",
            Rect::new(10, 10, 160, 20),
        ),
        control(
            "I0002",
            Kind::Label,
            "$LBLNEW",
            "Fresh new",
            Rect::new(10, 40, 160, 20),
        ),
    ]);
    let fresh_tip = fresh.tooltip_hwnd();
    assert!(!fresh_tip.is_null());
    assert_eq!(
        tool_count(fresh_tip),
        0,
        "no spec tooltips on the fresh form"
    );
    assert!(!fresh.has_tip("$LBLNEW"));
    assert_eq!(fresh.tip_text("$LBLNEW"), None);
    assert!(fresh.ensure_tip("$LBLNEW", "Fresh runtime tip"));
    assert_eq!(tool_count(fresh_tip), 1);
    assert_eq!(
        fresh.tip_text("$LBLNEW").as_deref(),
        Some("Fresh runtime tip")
    );
    let fresh_hwnd = fresh.hwnd;
    drop(fresh);
    unsafe {
        assert_eq!(
            windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(fresh_tip),
            0
        );
        assert_eq!(
            windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(fresh_hwnd),
            0
        );
    }
}
