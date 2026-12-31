//! Real Win32 tests for the native modal/input additions in `native/mod.rs`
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
//! * pictures in front of menu items.

#![allow(clippy::field_reassign_with_default)]

use image::{Rgba, RgbaImage};
use modtool_gui::program::resources::Resources;
use modtool_gui::ui::form::{
    Condition, ControlSpec, FontSpec, Kind, Lang, MenuItemSpec, MenuSpec, Rect, WindowSpec,
};
use modtool_gui::ui::native::{
    CreateOptions, ModalParentGuard, ModalScope, NativeForm, UiEvent, active_modal_window,
    close_window, drain_events, edit_selection, focus_control_home, inspect, pump_messages,
    pump_messages_for, pump_modal_messages, should_drop_pump_message, window_belongs_to,
    window_input_enabled,
};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{BITMAP, GetObjectW, HGDIOBJ};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus, VK_RETURN, VK_TAB};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IsWindow, PostMessageW, SendMessageW, WM_ACTIVATE, WM_CHAR, WM_COMMAND, WM_KEYDOWN, WM_PAINT,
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

    // The dialog that opened, not its owner, gets the keyboard.
    assert!(pump_messages_for(dialog.hwnd, 0));
    assert_eq!(unsafe { GetFocus() }, dialog_edit);
    let events = drain_events();
    assert!(events.is_empty(), "keyboard reported: {events:?}");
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

    // Give the owned dialog every per-form resource tracked by native/mod.rs:
    // ListView row colour + small icon image list, dynamic HBITMAP, tooltip.
    dialog.listview_add_row("$LV", &["Row 0".to_owned(), "0".to_owned()]);
    dialog.listview_set_row_color("$LV", 0, 0x11_22_33);
    assert!(dialog.listview_enable_icon_images("$LV", 16));
    assert!(dialog.ensure_tip("$BTN", "button tip"));
    let icon = RgbaImage::from_pixel(4, 4, Rgba([10, 20, 30, 255]));
    assert!(dialog.set_image_rgba("$PIC", &icon));
    let dyn_handle = dialog.image_bitmap_handle("$PIC").expect("dynamic bitmap");
    assert!(bitmap_valid(dyn_handle));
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

    // Dropping the stale dialog afterwards must not double-destroy the window
    // or tooltip and must free the dynamic bitmap.
    destructure_drop(dialog);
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
// 5. Pictures in menus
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
            var: "$M_BM_DELETE",
            text_en: "Delete",
            text_de: "Löschen",
            line: 76783,
            separator: false,
            disabled: false,
        },
    ],
}];

/// Like in the original a window gives the keyboard to its first control and
/// later to the one that had it before.
#[test]
fn a_window_hands_the_keyboard_to_a_control() {
    let button = |instance, var, x| {
        let rect = Rect::new(x, 8, 80, 24);
        control(instance, Kind::Button, var, "Button", -1, -1, rect)
    };
    let form = create_form(
        &OWNER_WINDOW,
        vec![button("I0001", "$FIRST", 8), button("I0002", "$SECOND", 98)],
        &[],
        CreateOptions::default(),
    );
    let (first, second) = (
        form.hwnd_by_var("$FIRST").unwrap(),
        form.hwnd_by_var("$SECOND").unwrap(),
    );
    let enter = || unsafe {
        SetFocus(form.hwnd);
        pump_messages(20);
        GetFocus()
    };
    form.set_enabled_var("$FIRST", false);
    assert_eq!(enter(), second);
    form.set_enabled_var("$FIRST", true);
    form.set_focus_var("$FIRST");
    unsafe { SendMessageW(form.hwnd, WM_ACTIVATE, 0, 0) };
    assert_eq!(enter(), first);
    form.set_focus_var("$SECOND");
    unsafe { SendMessageW(form.hwnd, WM_ACTIVATE, 0, 0) };
    assert_eq!(enter(), second);
}

/// Enter presses the button that Tab comes back to after a mouse click
/// elsewhere (Help in the fertility window).
#[test]
fn enter_works_on_a_button_that_tab_comes_back_to() {
    let make = |instance, kind, var, x| {
        let rect = Rect::new(x, 8, 80, 24);
        control(instance, kind, var, "Text", -1, -1, rect)
    };
    let form = create_form(
        &OWNER_WINDOW,
        vec![
            make("I0001", Kind::Button, "$BTN", 8),
            make("I0002", Kind::Checkbox, "$BOX", 98),
        ],
        &[],
        CreateOptions::default(),
    );
    let button = form.hwnd_by_var("$BTN").unwrap();
    unsafe { SetFocus(form.hwnd) };
    pump_messages(20);
    assert_eq!(unsafe { GetFocus() }, button);
    form.set_focus_var("$BOX");
    post_key(form.hwnd_by_var("$BOX").unwrap(), 0x09);
    pump_messages(20);
    assert_eq!(unsafe { GetFocus() }, button);
    drain_events();
    post_key(button, 0x0D);
    pump_messages(20);
    let id = form.control_id_for_var("$BTN").unwrap();
    let pressed = |event: &UiEvent| matches!(event, UiEvent::Command { id: from, code: 0, .. } if *from == id);
    let events = drain_events();
    assert!(events.iter().any(pressed), "{events:?}");
}

#[test]
fn menu_items_show_their_picture() {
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
    let shown = |var: &str| form.menu_item_bitmap("$MSESSIONCONTEXT", form.menu_items[var]);
    let file = resources().res_file("flag_moderate.bmp").unwrap();
    form.set_menu_picture("$M_BM_ADDMODERATE", Some(&file));
    form.set_menu_picture("$M_BM_ADDCOLONY", Some(&file));
    form.set_menu_picture("$M_BM_ADDCOLONY", None);
    let flag = shown("$M_BM_ADDMODERATE").unwrap();
    form.set_menu_item("$MSESSIONCONTEXT", "$M_BM_ADDMODERATE", "Other text", false);
    assert_eq!(shown("$M_BM_ADDMODERATE"), Some(flag));
    assert_eq!(inspect::bitmap_dimensions(flag), Some((32, 32)));
    assert_eq!(shown("$M_BM_ADDCOLONY"), None);
    assert_eq!(shown("$M_BM_DELETE"), None);
    drop(form);
    assert!(!bitmap_valid(flag));
}

// ---------------------------------------------------------------------------
// 6. Closing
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

/// Like AutoIt: only an input that was changed reports that it was left.
#[test]
fn only_a_changed_input_reports_the_end_of_its_focus() {
    let form = shown_owner(vec![
        control(
            "I0001",
            Kind::Input,
            "$A",
            "",
            -1,
            -1,
            Rect::new(8, 8, 80, 24),
        ),
        control(
            "I0002",
            Kind::Input,
            "$B",
            "",
            -1,
            -1,
            Rect::new(100, 8, 80, 24),
        ),
    ]);
    let (a, b) = (
        form.hwnd_by_var("$A").unwrap(),
        form.hwnd_by_var("$B").unwrap(),
    );
    let focus = |hwnd| unsafe { SetFocus(hwnd) };
    focus(a);
    focus(b);
    pump_messages(20);
    let events = drain_events();
    assert!(events.is_empty(), "{events:?}");

    focus(a);
    form.set_text("$A", "5");
    let _ = drain_events(); // EN_CHANGE
    focus(b);
    let events = drain_events();
    assert!(
        matches!(events[..], [UiEvent::Command { code: 0x0200, .. }]),
        "{events:?}"
    );
}
