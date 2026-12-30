//! Real Win32 tests for the native modal/input additions in `native.rs`
//! (P2 #15 + planned AutoIt helpers):
//!
//! * modal input routing (`ModalScope`, `should_drop_pump_message`,
//!   `pump_messages_for`, `pump_modal_messages`, `ModalParentGuard`): input
//!   addressed to a disabled owner/parent or a window outside the active modal
//!   scope is dropped (no parent-input bleed), while the owned dialog and its
//!   controls keep receiving keys; `pump_modal_messages` intercepts shortcut
//!   keys and runs `IsDialogMessageW` for the rest;
//! * owned-dialog cleanup: dropping the owner destroys owned popups, their
//!   ListView colours/icon image lists, tooltip registrations and paint/drag
//!   subclass state; dropping the stale dialog afterwards is panic-free and
//!   frees its dynamic bitmaps;
//! * `INPUTPOS1` (`focus_and_home` / `focus_control_home`): EDIT caret to 0
//!   verified through `EM_GETSEL`;
//! * `SCALEFILETOHBITMAP` (`scale_file_to_hbitmap`): PNG/BMP/JPEG decode,
//!   non-square resize, pixel checks, tracked HBITMAP lifetime;
//! * `LOADGLOBALIMAGES` menu bitmaps (`global_menu_bitmap_pairs`,
//!   `set_menu_item_bitmaps`, `clear_menu_item_bitmaps`, `menu_item_bitmap`).
//!
//! All fixtures live under `target/tmp/native-modal/` (nothing in `%TEMP%`);
//! forms are created off-screen (`MODTOOL_OFFSCREEN_UI=1`) and no blocking
//! modal loop or `TrackPopupMenu` is entered.

#![allow(clippy::field_reassign_with_default)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use image::{ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use modtool_gui::form::{
    Condition, ControlSpec, FontSpec, Kind, Lang, MenuItemSpec, MenuSpec, Rect, WindowSpec,
};
use modtool_gui::native::{
    BUILD_MENU_BITMAP_FILES, CreateOptions, GLOBAL_MENU_IMAGE_FILES, ModalParentGuard, ModalScope,
    NativeForm, SESSION_MENU_BITMAP_FILES, UiEvent, active_modal_window, clear_menu_item_bitmaps,
    close_window, delete_tracked_bitmap, drain_events, edit_selection, focus_control_home,
    global_menu_bitmap_pairs, inspect, load_global_image_bitmaps, pump_messages, pump_messages_for,
    pump_modal_messages, scale_file_to_hbitmap, set_menu_item_bitmaps, should_drop_pump_message,
    window_belongs_to, window_input_enabled,
};
use modtool_gui::resources::Resources;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{BITMAP, GetObjectW, HGDIOBJ};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus, VK_RETURN, VK_TAB};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IsWindow, PostMessageW, SendMessageW, WM_CHAR, WM_COMMAND, WM_KEYDOWN, WM_PAINT,
};

const OWNER_WINDOW: WindowSpec = WindowSpec {
    title: "Modal Owner",
    width: 560,
    height: 380,
    style: 0x8000_0000, // WS_POPUP
    exstyle: 0,
    color_key: 0,
    background: 0x00DA_CFA7,
    function: "TEST_NATIVE_MODAL_INPUT",
    source_line: 1,
};

const DIALOG_WINDOW: WindowSpec = WindowSpec {
    title: "Modal Dialog",
    width: 380,
    height: 240,
    style: 0x8000_0000, // WS_POPUP
    exstyle: 0,
    color_key: 0,
    background: 0x00DA_CFA7,
    function: "TEST_NATIVE_MODAL_INPUT",
    source_line: 1,
};

const EM_SETSEL: u32 = 0x00B1;

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn control(
    instance: &'static str,
    kind: Kind,
    var: &'static str,
    text: &'static str,
    style_value: i32,
    exstyle_value: i32,
    rect: Rect,
) -> ControlSpec {
    ControlSpec {
        instance,
        line: 1,
        function: "TEST_NATIVE_MODAL_INPUT",
        kind,
        var,
        text_key: "",
        text_en: text,
        text_de: text,
        rect,
        style_value,
        style_expr: "",
        exstyle_value,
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

fn create_form(
    window: &WindowSpec,
    items: Vec<ControlSpec>,
    menus: &'static [MenuSpec],
    options: CreateOptions,
) -> NativeForm {
    let resources = resources();
    let specs: &'static [ControlSpec] = Box::leak(items.into_boxed_slice());
    NativeForm::create(window, specs, menus, &resources, Lang::English, options)
        .expect("test form is created")
}

fn shown_owner(items: Vec<ControlSpec>) -> NativeForm {
    let form = create_form(
        &OWNER_WINDOW,
        items,
        &[],
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    );
    form.show();
    form
}

fn shown_dialog(owner: HWND, items: Vec<ControlSpec>) -> NativeForm {
    let form = create_form(
        &DIALOG_WINDOW,
        items,
        &[],
        CreateOptions {
            hidden: true,
            owner: Some(owner),
            owner_offset: Some((20, 20)),
            ..CreateOptions::default()
        },
    );
    form.show();
    form
}

fn post_key(hwnd: HWND, vk: u32) {
    unsafe {
        PostMessageW(hwnd, WM_KEYDOWN, vk as usize, 0);
    }
}

fn bitmap_valid(handle: isize) -> bool {
    if handle == 0 {
        return false;
    }
    let mut bitmap: BITMAP = unsafe { std::mem::zeroed() };
    let got = unsafe {
        GetObjectW(
            handle as HGDIOBJ,
            std::mem::size_of::<BITMAP>() as i32,
            &mut bitmap as *mut BITMAP as *mut core::ffi::c_void,
        )
    };
    got > 0 && bitmap.bmWidth > 0 && bitmap.bmHeight != 0
}

/// Fixture directory under `target/tmp/native-modal/` (never `%TEMP%`).
fn scratch_dir(name: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join("tmp")
        .join("native-modal");
    let dir = root.join(format!(
        "{name}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("scratch dir under target/tmp/native-modal");
    dir
}

// ---------------------------------------------------------------------------
// 1. Pure routing decisions + modal stack
// ---------------------------------------------------------------------------

#[test]
fn modal_routing_helpers_and_scope_stack() {
    let owner = shown_owner(vec![control(
        "I0001",
        Kind::Edit,
        "$OWNEREDIT",
        "",
        -1,
        -1,
        Rect::new(8, 8, 160, 24),
    )]);
    let dialog = shown_dialog(
        owner.hwnd,
        vec![control(
            "I0001",
            Kind::Edit,
            "$DLGEDIT",
            "",
            -1,
            -1,
            Rect::new(8, 8, 160, 24),
        )],
    );
    let owner_edit = owner.hwnd_by_var("$OWNEREDIT").unwrap();
    let dialog_edit = dialog.hwnd_by_var("$DLGEDIT").unwrap();

    // Hierarchy: child -> dialog -> owner.
    assert!(window_belongs_to(dialog.hwnd, dialog_edit));
    assert!(window_belongs_to(dialog.hwnd, dialog.hwnd));
    assert!(!window_belongs_to(dialog.hwnd, owner_edit));
    assert!(!window_belongs_to(dialog.hwnd, owner.hwnd));
    assert!(!window_belongs_to(dialog.hwnd, std::ptr::null_mut()));
    // Walking up from the owned dialog reaches the owner, but the active
    // modal is always the stack top (the dialog), never the owner.
    assert!(window_belongs_to(owner.hwnd, dialog_edit));

    // No modal scope: enabled windows accept input, disabled ones do not.
    assert!(window_input_enabled(dialog_edit));
    assert!(!should_drop_pump_message(None, dialog_edit, WM_KEYDOWN));
    assert!(!should_drop_pump_message(None, dialog_edit, WM_CHAR));
    // Non-input messages are never dropped (even when the window is disabled).
    assert!(!should_drop_pump_message(
        Some(dialog.hwnd),
        dialog.hwnd,
        WM_COMMAND
    ));
    assert!(!should_drop_pump_message(None, dialog.hwnd, WM_PAINT));

    // Modal scope: input outside the active dialog's hierarchy is dropped,
    // including an enabled owner (the disabled-owner check is separate).
    assert!(!should_drop_pump_message(
        Some(dialog.hwnd),
        dialog_edit,
        WM_KEYDOWN
    ));
    assert!(!should_drop_pump_message(
        Some(dialog.hwnd),
        dialog.hwnd,
        WM_KEYDOWN
    ));
    assert!(should_drop_pump_message(
        Some(dialog.hwnd),
        owner_edit,
        WM_KEYDOWN
    ));
    assert!(should_drop_pump_message(
        Some(dialog.hwnd),
        owner.hwnd,
        WM_CHAR
    ));
    assert!(should_drop_pump_message(
        Some(dialog.hwnd),
        owner.hwnd,
        0x0201 /* WM_LBUTTONDOWN */
    ));

    // Modal stack: nested scopes, out-of-order drops, dead windows pruned.
    assert_eq!(active_modal_window(), None);
    assert_eq!(inspect::modal_scope_depth(), 0);
    let outer = ModalScope::enter(owner.hwnd);
    assert_eq!(outer.hwnd(), owner.hwnd);
    assert_eq!(active_modal_window(), Some(owner.hwnd));
    let inner = ModalScope::enter(dialog.hwnd);
    assert_eq!(active_modal_window(), Some(dialog.hwnd));
    assert_eq!(inspect::modal_scope_depth(), 2);
    // Dropping the outer scope out of order leaves the inner one active.
    drop(outer);
    assert_eq!(active_modal_window(), Some(dialog.hwnd));
    assert_eq!(inspect::modal_scope_depth(), 1);
    drop(inner);
    assert_eq!(active_modal_window(), None);
    assert_eq!(inspect::modal_scope_depth(), 0);

    // A dead/null window scope is a no-op; a scope whose window dies is
    // pruned automatically by `active_modal_window`.
    let noop = ModalScope::enter(std::ptr::null_mut());
    assert!(noop.hwnd().is_null());
    assert_eq!(inspect::modal_scope_depth(), 0);
    drop(noop);
    let temp_hwnd = dialog.hwnd;
    let dead_scope = ModalScope::enter(temp_hwnd);
    assert_eq!(active_modal_window(), Some(temp_hwnd));
    drop(dialog);
    assert_eq!(unsafe { IsWindow(temp_hwnd) }, 0);
    assert_eq!(active_modal_window(), None);
    drop(dead_scope);
    assert_eq!(inspect::modal_scope_depth(), 0);
    drop(owner);
}

// ---------------------------------------------------------------------------
// 2. Real message routing: no parent-input bleed, disabled parents, dialog pump
// ---------------------------------------------------------------------------

#[test]
fn modal_pump_filters_owner_input_and_routes_active_dialog() {
    let _ = drain_events();
    let owner = shown_owner(vec![control(
        "I0001",
        Kind::Edit,
        "$OWNEREDIT",
        "",
        -1,
        -1,
        Rect::new(8, 8, 160, 24),
    )]);
    let dialog = shown_dialog(
        owner.hwnd,
        vec![
            control(
                "I0001",
                Kind::Input,
                "$DLGEDIT",
                "",
                -1,
                -1,
                Rect::new(8, 8, 160, 24),
            ),
            control(
                "I0002",
                Kind::Button,
                "$BTN",
                "OK",
                -1,
                -1,
                Rect::new(180, 8, 80, 24),
            ),
        ],
    );
    let owner_edit = owner.hwnd_by_var("$OWNEREDIT").unwrap();
    let dialog_edit = dialog.hwnd_by_var("$DLGEDIT").unwrap();
    let dialog_btn = dialog.hwnd_by_var("$BTN").unwrap();

    let _ = drain_events();
    // While the dialog is the active modal scope, a key posted to the owner's
    // EDIT is dropped: no UiEvent::Key and no forwarded WM_CHAR (text stays
    // empty), even though the owner has not been disabled yet.
    post_key(owner_edit, b'A' as u32);
    assert!(pump_messages_for(dialog.hwnd, 0));
    let events = drain_events();
    assert!(events.is_empty(), "owner input leaked: {events:?}");
    assert_eq!(owner.text("$OWNEREDIT"), "");

    // A key posted to the dialog's EDIT is delivered as UiEvent::Key with the
    // EDIT HWND and forwarded to the control (typing works).
    post_key(dialog_edit, b'B' as u32);
    assert!(pump_messages_for(dialog.hwnd, 0));
    let events = drain_events();
    assert!(
        events.iter().any(|event| matches!(
            event,
            UiEvent::Key { vk, window, .. }
                if *vk == b'B' as u32 && *window == dialog_edit as isize
        )),
        "dialog key event missing: {events:?}"
    );
    assert_eq!(dialog.text("$DLGEDIT").to_ascii_lowercase(), "b");

    // ModalParentGuard disables the owner and restores it on drop.
    let mut parent_guard = ModalParentGuard::disable(owner.hwnd);
    assert_eq!(parent_guard.parent(), owner.hwnd);
    assert!(!owner.is_enabled());
    assert_ne!(unsafe { IsWindow(owner_edit) }, 0);
    assert!(!window_input_enabled(owner_edit));
    assert!(!window_input_enabled(owner.hwnd));
    // The owned dialog is still enabled even though its owner is disabled:
    // the disabled-owner check stops at the dialog's top-level boundary.
    assert!(window_input_enabled(dialog_edit));
    let _ = drain_events();
    // Plain pump_messages (no modal scope) still drops keys addressed to the
    // disabled owner's EDIT chain, but accepts keys for the owned dialog.
    post_key(owner_edit, b'C' as u32);
    post_key(dialog_edit, b'D' as u32);
    assert!(pump_messages(0));
    let events = drain_events();
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, UiEvent::Key { vk, .. } if *vk == b'C' as u32)),
        "disabled owner key leaked: {events:?}"
    );
    assert!(events.iter().any(|event| matches!(
        event,
        UiEvent::Key { vk, .. } if *vk == b'D' as u32
    )));
    assert_eq!(owner.text("$OWNEREDIT"), "");
    assert_eq!(dialog.text("$DLGEDIT").to_ascii_lowercase(), "bd");
    // `restore()` is idempotent and Drop is then a no-op.
    parent_guard.restore();
    assert!(owner.is_enabled());
    drop(parent_guard);
    assert!(owner.is_enabled());
    // A guard around a dead/null parent does not enable anything.
    let dead_guard = ModalParentGuard::disable(std::ptr::null_mut());
    assert!(dead_guard.parent().is_null());
    drop(dead_guard);

    // pump_modal_messages: shortcut keys in `intercept` are returned as
    // UiEvent::Key and NOT dispatched (no BN_CLICKED from the focused button
    // on Enter), while normal typing reaches the EDIT.
    let _ = drain_events();
    post_key(dialog_btn, b'E' as u32);
    post_key(dialog_btn, VK_RETURN as u32);
    let (keep_going, events) = pump_modal_messages(dialog.hwnd, &[VK_RETURN as u32], 0);
    assert!(keep_going);
    assert!(
        events
            .iter()
            .any(|event| matches!(event, UiEvent::Key { vk, .. } if *vk == VK_RETURN as u32)),
        "intercepted Enter missing: {events:?}"
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, UiEvent::Command { .. })),
        "intercepted Enter must not click the default button: {events:?}"
    );
    // Typing into the dialog EDIT through the dialog-aware pump: the EDIT is
    // focused and receives the translated character; it is not an intercepted
    // key event.
    assert!(focus_control_home(dialog_edit));
    let _ = drain_events();
    post_key(dialog_edit, b'F' as u32);
    let (keep_going, events) = pump_modal_messages(dialog.hwnd, &[VK_RETURN as u32], 0);
    assert!(keep_going);
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, UiEvent::Key { .. })),
        "typed characters are not shortcut events: {events:?}"
    );
    // `focus_control_home` put the caret at position 0, so F is inserted
    // before the existing text.
    assert_eq!(dialog.text("$DLGEDIT").to_ascii_lowercase(), "fbd");

    // Tab through IsDialogMessageW moves focus off the EDIT (dialog
    // navigation); the message is consumed by IsDialogMessageW, so the EDIT
    // receives no tab character.
    unsafe {
        SetFocus(dialog_edit);
    }
    assert_eq!(unsafe { GetFocus() }, dialog_edit);
    post_key(dialog_edit, VK_TAB as u32);
    let (keep_going, _events) = pump_modal_messages(dialog.hwnd, &[], 0);
    assert!(keep_going);
    let focused = unsafe { GetFocus() };
    assert_eq!(
        focused, dialog_btn,
        "IsDialogMessageW handles Tab navigation in pump_modal_messages"
    );
    assert!(!dialog.text("$DLGEDIT").contains('\t'));
    drop(dialog);
    drop(owner);
}

// ---------------------------------------------------------------------------
// 3. Owned-dialog cleanup when the owner is destroyed
// ---------------------------------------------------------------------------

#[test]
fn owned_dialog_cleanup_when_owner_destroyed() {
    let baseline = inspect::dynamic_image_count();
    let owner = create_form(
        &OWNER_WINDOW,
        vec![control(
            "I0001",
            Kind::Button,
            "$OWNERBTN",
            "Owner",
            -1,
            -1,
            Rect::new(8, 8, 80, 24),
        )],
        &[],
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    );
    let dialog = create_form(
        &DIALOG_WINDOW,
        vec![
            control(
                "I0001",
                Kind::ListView,
                "$LV",
                "Name|Value",
                -1,
                -1,
                Rect::new(8, 8, 240, 120),
            ),
            control(
                "I0002",
                Kind::Button,
                "$BTN",
                "OK",
                -1,
                -1,
                Rect::new(8, 140, 80, 24),
            ),
            control(
                "I0003",
                Kind::Pic,
                "$PIC",
                "",
                -1,
                -1,
                Rect::new(100, 140, 32, 32),
            ),
            control(
                "I0004",
                Kind::Pic,
                "$DRAG",
                "",
                -1,
                0x0010_0000, /* $GUI_WS_EX_PARENTDRAG */
                Rect::new(0, 0, 200, 16),
            ),
        ],
        &[],
        CreateOptions {
            hidden: true,
            owner: Some(owner.hwnd),
            owner_offset: Some((20, 20)),
            ..CreateOptions::default()
        },
    );
    let owner_hwnd = owner.hwnd;
    let dialog_hwnd = dialog.hwnd;
    let tooltip_hwnd = dialog.tooltip_hwnd();
    assert!(!tooltip_hwnd.is_null());

    // Give the owned dialog every per-form resource tracked by native.rs:
    // ListView row colour + small icon image list, dynamic HBITMAP, tooltip.
    dialog.listview_add_row("$LV", &["Row 0".to_owned(), "0".to_owned()]);
    dialog.listview_set_row_color("$LV", 0, 0x11_22_33);
    assert!(dialog.listview_enable_icon_images("$LV", 16));
    assert!(dialog.ensure_tip("$BTN", "button tip"));
    let icon = RgbaImage::from_pixel(4, 4, Rgba([10, 20, 30, 255]));
    assert!(dialog.set_image_rgba("$PIC", &icon));
    let dyn_handle = dialog.image_bitmap_handle("$PIC").expect("dynamic bitmap");
    assert!(bitmap_valid(dyn_handle));
    assert_eq!(inspect::dynamic_image_count(), baseline + 1);
    assert_eq!(inspect::colored_listview_count(), 1);
    assert_eq!(inspect::icon_listview_count(), 1);
    assert!(inspect::paint_info_count() > 0);
    assert_eq!(inspect::drag_subclass_count(), 1);

    // Destroying the owner also destroys the owned popup (Win32 owned-window
    // semantics); the dialog's WM_DESTROY drops its per-form state.
    drop(owner);
    assert_eq!(unsafe { IsWindow(owner_hwnd) }, 0);
    assert_eq!(
        unsafe { IsWindow(dialog_hwnd) },
        0,
        "owned dialog closed deterministically with its owner"
    );
    assert_eq!(unsafe { IsWindow(tooltip_hwnd) }, 0);
    assert!(!dialog.is_alive());
    assert_eq!(inspect::colored_listview_count(), 0);
    assert_eq!(inspect::icon_listview_count(), 0);
    assert_eq!(inspect::paint_info_count(), 0);
    assert_eq!(inspect::drag_subclass_count(), 0);
    // The stale NativeForm still owns its dynamic HBITMAP until dropped.
    assert_eq!(inspect::dynamic_image_count(), baseline + 1);

    // Dropping the stale dialog afterwards must not double-destroy the window
    // or tooltip and must free the dynamic bitmap.
    destructure_drop(dialog);
    assert_eq!(inspect::dynamic_image_count(), baseline);
    assert!(!bitmap_valid(dyn_handle));
    // close()/close_window() on dead handles are guarded no-ops.
    close_window(dialog_hwnd);
    close_window(std::ptr::null_mut());
}

/// Drop helper so the test body reads as a single ownership transfer.
fn destructure_drop(form: NativeForm) {
    drop(form);
}

// ---------------------------------------------------------------------------
// 4. INPUTPOS1
// ---------------------------------------------------------------------------

#[test]
fn inputpos1_focus_and_home_moves_edit_caret_to_zero() {
    let form = create_form(
        &OWNER_WINDOW,
        vec![
            control(
                "I0001",
                Kind::Input,
                "$EDIT",
                "Hello World",
                -1,
                -1,
                Rect::new(8, 8, 200, 24),
            ),
            control(
                "I0002",
                Kind::Button,
                "$BTN",
                "OK",
                -1,
                -1,
                Rect::new(8, 40, 80, 24),
            ),
        ],
        &[],
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    );
    form.show();
    let edit = form.hwnd_by_instance("I0001").unwrap();
    let button = form.hwnd_by_instance("I0002").unwrap();
    form.set_text("$EDIT", "Hello World");

    // Put the caret/selection in the middle of the text first.
    unsafe {
        SendMessageW(edit, EM_SETSEL, 3, 8);
    }
    assert_eq!(edit_selection(edit), Some((3, 8)));
    assert_eq!(edit_selection(button), None);

    // INPUTPOS1: ControlFocus + {HOME} → SetFocus + EM_SETSEL(0, 0).
    assert!(form.focus_and_home("I0001"));
    assert_eq!(unsafe { GetFocus() }, edit);
    assert_eq!(edit_selection(edit), Some((0, 0)));
    assert_eq!(form.text("$EDIT"), "Hello World");

    // Free helper works on the raw HWND; non-EDIT, unknown, disabled and dead
    // controls are rejected without touching the selection.
    unsafe {
        SendMessageW(edit, EM_SETSEL, 2, 4);
    }
    assert!(focus_control_home(edit));
    assert_eq!(edit_selection(edit), Some((0, 0)));
    assert!(!focus_control_home(button));
    assert!(!form.focus_and_home("I0002"));
    assert!(!form.focus_and_home("I9999"));
    form.set_enabled_var("$EDIT", false);
    assert!(!form.focus_and_home("I0001"));
    form.set_enabled_var("$EDIT", true);
    drop(form);
    assert!(!focus_control_home(edit));
    assert_eq!(edit_selection(edit), None);
}

// ---------------------------------------------------------------------------
// 5. SCALEFILETOHBITMAP
// ---------------------------------------------------------------------------

#[test]
fn scale_file_to_hbitmap_decodes_resizes_and_tracks() {
    let dir = scratch_dir("scale");
    let baseline = inspect::dynamic_image_count();

    // 4×4 PNG with solid colour quadrants: red | green / blue | white.
    let mut quadrants = RgbaImage::new(4, 4);
    for (xs, ys, px) in [
        (0..2, 0..2, Rgba([255, 0, 0, 255])),
        (2..4, 0..2, Rgba([0, 255, 0, 255])),
        (0..2, 2..4, Rgba([0, 0, 255, 255])),
        (2..4, 2..4, Rgba([255, 255, 255, 255])),
    ] {
        for y in ys {
            for x in xs.clone() {
                quadrants.put_pixel(x, y, px);
            }
        }
    }
    let png_path = dir.join("quadrants.png");
    quadrants
        .save_with_format(&png_path, ImageFormat::Png)
        .expect("write PNG fixture");

    // Uniform 4×4 PNG: resizing to 2×2 keeps the exact colour (no boundary
    // bleed); the handle is tracked and freed with `delete_tracked_bitmap`.
    let solid = RgbaImage::from_pixel(4, 4, Rgba([255, 0, 0, 255]));
    let solid_path = dir.join("solid.png");
    solid
        .save_with_format(&solid_path, ImageFormat::Png)
        .expect("write solid PNG fixture");
    let handle = scale_file_to_hbitmap(&solid_path, 2, 2).expect("PNG scaled");
    let raw = handle as isize;
    assert!(bitmap_valid(raw));
    assert_eq!(inspect::bitmap_dimensions(raw), Some((2, 2)));
    assert!(inspect::is_tracked_bitmap(raw));
    assert_eq!(inspect::dynamic_image_count(), baseline + 1);
    assert_eq!(inspect::bitmap_pixel(raw, 0, 0), Some([255, 0, 0, 255]));
    assert_eq!(inspect::bitmap_pixel(raw, 1, 0), Some([255, 0, 0, 255]));
    assert_eq!(inspect::bitmap_pixel(raw, 0, 1), Some([255, 0, 0, 255]));
    assert_eq!(inspect::bitmap_pixel(raw, 1, 1), Some([255, 0, 0, 255]));
    assert_eq!(inspect::bitmap_pixel(raw, 2, 0), None);
    assert_eq!(inspect::bitmap_pixel(raw, 0, 2), None);
    assert!(delete_tracked_bitmap(handle));
    assert!(!bitmap_valid(raw));
    assert!(!inspect::is_tracked_bitmap(raw));
    assert_eq!(inspect::bitmap_dimensions(raw), None);
    assert_eq!(inspect::dynamic_image_count(), baseline);
    assert!(!delete_tracked_bitmap(handle), "second delete fails");
    assert!(!delete_tracked_bitmap(std::ptr::null_mut()));

    // Exact-size image: no resampling, quadrant pixels stay exact.
    let handle = scale_file_to_hbitmap(&png_path, 4, 4).expect("exact PNG") as isize;
    assert_eq!(inspect::bitmap_dimensions(handle), Some((4, 4)));
    assert_eq!(inspect::bitmap_pixel(handle, 0, 0), Some([255, 0, 0, 255]));
    assert_eq!(inspect::bitmap_pixel(handle, 3, 0), Some([0, 255, 0, 255]));
    assert_eq!(inspect::bitmap_pixel(handle, 0, 3), Some([0, 0, 255, 255]));
    assert_eq!(
        inspect::bitmap_pixel(handle, 3, 3),
        Some([255, 255, 255, 255])
    );
    assert!(delete_tracked_bitmap(handle as _));

    // Upscale 4×4 quadrants to 16×16: each corner keeps its quadrant's
    // dominant colour (Triangle filter only blends near the quadrant seams).
    let handle = scale_file_to_hbitmap(&png_path, 16, 16).expect("upscaled PNG") as isize;
    assert_eq!(inspect::bitmap_dimensions(handle), Some((16, 16)));
    let red = inspect::bitmap_pixel(handle, 1, 1).expect("top-left");
    assert!(red[0] > 200 && red[3] == 255, "{red:?}");
    let green = inspect::bitmap_pixel(handle, 14, 1).expect("top-right");
    assert!(green[1] > 200 && green[3] == 255, "{green:?}");
    let blue = inspect::bitmap_pixel(handle, 1, 14).expect("bottom-left");
    assert!(blue[2] > 200 && blue[3] == 255, "{blue:?}");
    let white = inspect::bitmap_pixel(handle, 14, 14).expect("bottom-right");
    assert!(
        white[0] > 200 && white[1] > 200 && white[2] > 200,
        "{white:?}"
    );
    assert!(delete_tracked_bitmap(handle as _));

    // Non-square BMP 2×1 → 5×3.
    let mut bmp_img = RgbaImage::new(2, 1);
    bmp_img.put_pixel(0, 0, Rgba([10, 20, 30, 255]));
    bmp_img.put_pixel(1, 0, Rgba([200, 100, 50, 255]));
    let bmp_path = dir.join("strip.bmp");
    bmp_img
        .save_with_format(&bmp_path, ImageFormat::Bmp)
        .expect("write BMP fixture");
    let handle = scale_file_to_hbitmap(&bmp_path, 5, 3).expect("BMP scaled");
    let raw = handle as isize;
    assert_eq!(inspect::bitmap_dimensions(raw), Some((5, 3)));
    assert_eq!(inspect::bitmap_pixel(raw, 0, 0), Some([10, 20, 30, 255]));
    assert_eq!(inspect::bitmap_pixel(raw, 4, 0), Some([200, 100, 50, 255]));
    assert_eq!(inspect::bitmap_pixel(raw, 0, 2), Some([10, 20, 30, 255]));
    assert_eq!(inspect::bitmap_pixel(raw, 4, 2), Some([200, 100, 50, 255]));
    assert!(delete_tracked_bitmap(handle));

    // JPEG 8×4 solid colour → 12×6 (lossy: compare with tolerance).
    let jpeg_img = RgbImage::from_pixel(8, 4, Rgb([200, 40, 10]));
    let jpeg_path = dir.join("solid.jpg");
    jpeg_img
        .save_with_format(&jpeg_path, ImageFormat::Jpeg)
        .expect("write JPEG fixture");
    let handle = scale_file_to_hbitmap(&jpeg_path, 12, 6).expect("JPEG scaled");
    let raw = handle as isize;
    assert_eq!(inspect::bitmap_dimensions(raw), Some((12, 6)));
    let pixel = inspect::bitmap_pixel(raw, 6, 3).expect("JPEG pixel");
    assert!((i32::from(pixel[0]) - 200).abs() <= 12, "{pixel:?}");
    assert!((i32::from(pixel[1]) - 40).abs() <= 12, "{pixel:?}");
    assert!((i32::from(pixel[2]) - 10).abs() <= 12, "{pixel:?}");
    assert_eq!(pixel[3], 255);
    assert!(delete_tracked_bitmap(handle));

    // Failures return None and never register a tracked bitmap.
    let missing = dir.join("missing.png");
    let garbage = dir.join("garbage.png");
    fs::write(&garbage, b"not an image").unwrap();
    assert!(scale_file_to_hbitmap(&missing, 16, 16).is_none());
    assert!(scale_file_to_hbitmap(&garbage, 16, 16).is_none());
    for (w, h) in [(0, 16), (16, 0), (-1, 16), (16, -1), (8193, 16), (16, 8193)] {
        assert!(
            scale_file_to_hbitmap(&png_path, w, h).is_none(),
            "invalid size {w}x{h}"
        );
    }
    assert_eq!(inspect::dynamic_image_count(), baseline);

    let _ = fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// 6. LOADGLOBALIMAGES / menu item bitmaps
// ---------------------------------------------------------------------------

const TEST_MENUS: &[MenuSpec] = &[MenuSpec {
    var: "$MSESSIONCONTEXT",
    owner: "$BTN",
    line: 76772,
    items: &[
        MenuItemSpec {
            var: "$M_BM_ADDMODERATE",
            text_en: "Add Old World session here...",
            text_de: "Erstelle 'Alte Welt'-Session...",
            line: 76774,
            separator: false,
            disabled: false,
        },
        MenuItemSpec {
            var: "$M_BM_ADDCOLONY",
            text_en: "Add New World session here...",
            text_de: "Erstelle 'Neue Welt'-Session...",
            line: 76776,
            separator: false,
            disabled: false,
        },
        MenuItemSpec {
            var: "$M_BM_ADDARCTIC",
            text_en: "Add Arctic session here...",
            text_de: "Erstelle 'Arktis'-Session...",
            line: 76778,
            separator: false,
            disabled: false,
        },
        MenuItemSpec {
            var: "$M_BM_ADDAFRICA",
            text_en: "Add Enbesian session here...",
            text_de: "Erstelle 'Enbesa'-Session...",
            line: 76780,
            separator: false,
            disabled: true,
        },
        MenuItemSpec {
            var: "$M_BM_DELETE",
            text_en: "Delete",
            text_de: "Löschen",
            line: 76783,
            separator: false,
            disabled: false,
        },
        MenuItemSpec {
            var: "$M_BM_RENAME",
            text_en: "Rename",
            text_de: "Umbenennen",
            line: 76784,
            separator: false,
            disabled: false,
        },
    ],
}];

#[test]
fn global_menu_bitmaps_apply_inspect_and_clean_up() {
    let res = resources();
    let baseline = inspect::dynamic_image_count();
    let form = create_form(
        &OWNER_WINDOW,
        vec![control(
            "I0001",
            Kind::Button,
            "$BTN",
            "Menu",
            -1,
            -1,
            Rect::new(8, 8, 80, 24),
        )],
        TEST_MENUS,
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    );

    // The source lists agree with startup's LOADGLOBALIMAGES path list.
    assert_eq!(
        GLOBAL_MENU_IMAGE_FILES,
        modtool_gui::startup::GLOBAL_IMAGE_FILES
    );
    assert_eq!(
        BUILD_MENU_BITMAP_FILES,
        [
            ("$M_BM_ADDSUBMENU", "bt_newmenu_cm.png"),
            ("$M_BM_ADDPRODCHAIN", "bt_newmenu_cp.png"),
        ]
    );

    // LOADGLOBALIMAGES: six tracked 32×32 handles in source order.
    let all = load_global_image_bitmaps(&res);
    assert_eq!(all.len(), 6, "all shipped global image files resolve");
    assert_eq!(
        all.iter().map(|(file, _)| *file).collect::<Vec<_>>(),
        GLOBAL_MENU_IMAGE_FILES.to_vec()
    );
    assert_eq!(inspect::dynamic_image_count(), baseline + 6);
    for (file, handle) in &all {
        let raw = *handle as isize;
        assert!(bitmap_valid(raw), "{file}");
        assert!(inspect::is_tracked_bitmap(raw), "{file}");
        assert_eq!(inspect::bitmap_dimensions(raw), Some((32, 32)), "{file}");
        assert!(inspect::bitmap_pixel(raw, 16, 16).is_some(), "{file}");
    }
    for (_, handle) in all {
        assert!(delete_tracked_bitmap(handle));
    }
    assert_eq!(inspect::dynamic_image_count(), baseline);

    // $MSESSIONCONTEXT flag pairs (76775–76781): 4 items mapped to command ids.
    let pairs = global_menu_bitmap_pairs(&res, &form, &SESSION_MENU_BITMAP_FILES, 32, 32);
    assert_eq!(pairs.len(), 4);
    assert_eq!(inspect::dynamic_image_count(), baseline + 4);
    let expected_vars = [
        "$M_BM_ADDMODERATE",
        "$M_BM_ADDCOLONY",
        "$M_BM_ADDARCTIC",
        "$M_BM_ADDAFRICA",
    ];
    for ((item_id, handle), var) in pairs.iter().zip(expected_vars) {
        let raw = *handle as isize;
        assert_eq!(*item_id, form.menu_items[var], "{var}");
        assert!(bitmap_valid(raw));
        assert!(inspect::is_tracked_bitmap(raw));
        assert_eq!(inspect::bitmap_dimensions(raw), Some((32, 32)));
    }

    // `_GUICTRLMENU_SETITEMBMP`: SetMenuItemBitmaps by command id; inspectable
    // through GetMenuItemInfoW(MIIM_BITMAP) / NativeForm::menu_item_bitmap.
    let menu = form.menu_for_var("$MSESSIONCONTEXT").expect("menu");
    assert_eq!(set_menu_item_bitmaps(menu, &pairs), 4);
    for (item_id, handle) in &pairs {
        assert_eq!(
            form.menu_item_bitmap("$MSESSIONCONTEXT", *item_id),
            Some(*handle as isize)
        );
    }
    // Items without a bitmap (Delete/Rename) stay None.
    assert_eq!(
        form.menu_item_bitmap("$MSESSIONCONTEXT", form.menu_items["$M_BM_DELETE"]),
        None
    );
    // Null handles / null menu are skipped without panicking.
    assert_eq!(
        set_menu_item_bitmaps(menu, &[(12345, std::ptr::null_mut())]),
        0
    );
    assert_eq!(set_menu_item_bitmaps(std::ptr::null_mut(), &pairs), 0);

    // Clear + delete after "menu close": item bitmaps are cleared before the
    // HBITMAPs are freed, so the menu never references a deleted handle.
    clear_menu_item_bitmaps(menu, &pairs);
    for (item_id, _) in &pairs {
        assert_eq!(form.menu_item_bitmap("$MSESSIONCONTEXT", *item_id), None);
    }
    for (_, handle) in &pairs {
        assert!(delete_tracked_bitmap(*handle));
    }
    assert_eq!(inspect::dynamic_image_count(), baseline);

    // Missing vars/files are skipped without leaking a handle.
    let skipped = global_menu_bitmap_pairs(
        &res,
        &form,
        &[
            ("$NO_SUCH_ITEM", "flag_moderate.bmp"),
            ("$M_BM_ADDMODERATE", "no_such_flag.bmp"),
        ],
        32,
        32,
    );
    assert!(skipped.is_empty());
    assert_eq!(inspect::dynamic_image_count(), baseline);
    // An unresolvable menu cleanup path deletes the supplied handles.
    let orphan =
        scale_file_to_hbitmap(&res.res_file("flag_moderate.bmp").unwrap(), 32, 32).expect("flag");
    let orphan_raw = orphan as isize;
    assert_eq!(inspect::dynamic_image_count(), baseline + 1);
    let orphan_pairs = [(form.menu_items["$M_BM_ADDMODERATE"], orphan)];
    assert!(
        form.show_menu_at_with_bitmaps("$NO_SUCH_OWNER", true, &orphan_pairs)
            .is_none()
    );
    assert_eq!(inspect::dynamic_image_count(), baseline);
    assert!(!bitmap_valid(orphan_raw));

    drop(form);
    assert_eq!(inspect::dynamic_image_count(), baseline);
}

// ---------------------------------------------------------------------------
// 7. Killed helper: unused DestroyWindow import check removed
// ---------------------------------------------------------------------------

#[test]
fn close_window_guards_stale_and_live_handles() {
    let form = create_form(
        &OWNER_WINDOW,
        vec![control(
            "I0001",
            Kind::Button,
            "$BTN",
            "Close",
            -1,
            -1,
            Rect::new(8, 8, 80, 24),
        )],
        &[],
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    );
    let hwnd = form.hwnd;
    close_window(hwnd);
    let (keep_going, events) = pump_modal_messages(hwnd, &[], 0);
    assert!(keep_going);
    assert!(
        events
            .iter()
            .any(|event| matches!(event, UiEvent::Close { window } if *window == hwnd as isize)),
        "live handle receives WM_CLOSE: {events:?}"
    );
    let live = hwnd;
    drop(form);
    assert_eq!(unsafe { IsWindow(live) }, 0);
    close_window(live);
    close_window(std::ptr::null_mut());
}
