//! Native Win32 tests for the `GUITRANSLATOR` panel (F56).

use std::cell::{Cell, RefCell};
use std::fs;
use std::time::{Duration, Instant};

use modtool_features::translation::{ControlEditOutcome, GuiTranslations};
use modtool_gui::program::resources::Resources;
use modtool_gui::ui::desaturate::{is_desaturated, set_test_setting};
use modtool_gui::ui::form::{Lang, WindowSpec};
use modtool_gui::ui::native::{CreateOptions, NativeForm, UiEvent, inspect};
use modtool_gui::windows::translator_ui::{TranslatorOptions, TranslatorUi, gui_translator};
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_CLICK, CreateWindowExW, EnumWindows, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW,
    GetDlgItem, GetSystemMetrics, GetWindow, GetWindowLongPtrW, GetWindowRect, PostMessageW,
    SendMessageW, WM_CLOSE, WS_CHILD, WS_VISIBLE,
};

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_LAYERED: u32 = 0x0008_0000;
const WM_KEYDOWN: u32 = 0x0100;
const VK_ESCAPE: usize = 0x1B;
const LVM_GETCOLUMNWIDTH: u32 = 0x101D;
const NM_DBLCLK: i32 = -3;

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn make_parent(title: &'static str) -> NativeForm {
    let window = WindowSpec {
        title,
        width: 400,
        height: 300,
        style: WS_POPUP,
        exstyle: 0,
        color_key: 0,
        background: 0x00DA_CFA7,
        function: "TRANSLATOR_TEST_PARENT",
        source_line: 0,
    };
    NativeForm::create(
        &window,
        &[],
        &[],
        &resources(),
        Lang::English,
        CreateOptions {
            position: Some((40, 40)),
            owner: None,
            manual_guid: false,
            hidden: false,
            initial_text: &[],
            owner_offset: None,
        },
    )
    .expect("parent window")
}

fn window_rect(hwnd: HWND) -> (i32, i32, i32, i32) {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetWindowRect(hwnd, &mut rect) };
    (
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    )
}

fn style_of(hwnd: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 }
}

fn exstyle_of(hwnd: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 }
}

fn window_text(hwnd: HWND) -> String {
    let len = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW(hwnd) };
    let mut buffer = vec![0u16; len.max(0) as usize + 1];
    let copied = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW(
            hwnd,
            buffer.as_mut_ptr(),
            buffer.len() as i32,
        )
    };
    String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
}

fn find_owned_dialog(parent: HWND) -> Option<HWND> {
    struct Search {
        parent: HWND,
        found: HWND,
    }
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> i32 {
        let search = unsafe { &mut *(lparam as *mut Search) };
        if unsafe { GetWindow(hwnd, GW_OWNER) } == search.parent {
            let mut class = [0u16; 64];
            let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
            let name = String::from_utf16_lossy(&class[..len.max(0) as usize]);
            if name == "ModToolNativeGui" {
                search.found = hwnd;
                return 0;
            }
        }
        1
    }
    let mut search = Search {
        parent,
        found: std::ptr::null_mut(),
    };
    unsafe {
        EnumWindows(Some(callback), &mut search as *mut Search as LPARAM);
    }
    if search.found.is_null() {
        None
    } else {
        Some(search.found)
    }
}

fn wait_modal_dialog(parent: HWND) -> HWND {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(dialog) = find_owned_dialog(parent)
            && unsafe { IsWindowEnabled(parent) } == 0
        {
            return dialog;
        }
        assert!(Instant::now() < deadline, "dialog did not appear");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn translator_window_layout_and_population() {
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("translator-layout");
    let options = TranslatorOptions::new(temp.path());
    let dialog = TranslatorUi::open(parent.hwnd, Lang::English, &resources, &options)
        .expect("GUITRANSLATOR panel is created");
    let form = &dialog.form;
    assert!(form.is_visible());

    // Position: `$GX = parent_x + 1600` decremented until `$GX + 400 <=
    // @DesktopWidth`; y = parent_y; 400 x 692 (74597–74612).
    let (px, py, _, _) = window_rect(parent.hwnd);
    let screen_w = unsafe { GetSystemMetrics(0) };
    let mut expected_x = px + 1600;
    while expected_x + 400 > screen_w {
        expected_x -= 1;
    }
    let (x, y, w, h) = window_rect(form.hwnd);
    assert_eq!((x, y), (expected_x, py));
    assert_eq!((w, h), (400, 692));
    assert_eq!(style_of(form.hwnd) & WS_POPUP, WS_POPUP);
    assert_ne!(exstyle_of(form.hwnd) & WS_EX_LAYERED, 0);

    // 11 controls + ListView header: 8 chrome pics + 2 buttons + ListView.
    let children = inspect::children(form.hwnd);
    let count = |class: &str| children.iter().filter(|child| child.class == class).count();
    assert_eq!(count("Static"), 8, "CREATEWINDOW chrome pictures");
    assert_eq!(count("Button"), 2, "$RELOAD + $CLOSESAVE");
    assert_eq!(count("SysListView32"), 1, "$LTRANS");
    assert_eq!(count("SysHeader32"), 1, "ListView header");
    assert_eq!(children.len(), 12);

    let ctl = |instance: &str| form.hwnd_by_instance(instance).unwrap();
    let rect = |instance: &str| {
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetWindowRect(ctl(instance), &mut rect) };
        (
            rect.left - x,
            rect.top - y,
            rect.right - rect.left,
            rect.bottom - rect.top,
        )
    };
    // Buttons created before CREATEWINDOW (74613–74617).
    assert_eq!(rect("F56-I0001"), (55, 652, 90, 24)); // $RELOAD
    assert_eq!(rect("F56-I0002"), (255, 652, 90, 24)); // $CLOSESAVE
    assert_eq!(rect("F56-I0003"), (0, 0, 400, 40)); // top_clear.bmp
    assert_eq!(rect("F56-I0004"), (0, 40, 4, 652)); // back_w.bmp
    assert_eq!(rect("F56-I0005"), (396, 40, 4, 652)); // back_e.bmp
    assert_eq!(rect("F56-I0006"), (0, 688, 400, 4)); // back_s.bmp
    assert_eq!(rect("F56-I0007"), (0, 676, 16, 16)); // back_sw.bmp
    assert_eq!(rect("F56-I0008"), (384, 676, 16, 16)); // back_se.bmp
    assert_eq!(rect("F56-I0009"), (0, 0, 16, 16)); // back_nw.bmp
    assert_eq!(rect("F56-I0010"), (384, 0, 16, 16)); // back_ne.bmp
    assert_eq!(rect("F56-I0011"), (8, 48, 384, 596)); // $LTRANS

    assert_eq!(window_text(ctl("F56-I0001")), "Reset");
    assert_eq!(window_text(ctl("F56-I0002")), "Close");
    assert_eq!(form.text("$RELOAD"), "Reset");
    assert_eq!(form.text("$CLOSESAVE"), "Close");
    assert!(form.is_enabled_var("$RELOAD") && form.is_enabled_var("$CLOSESAVE"));

    // 11 pt Bookman buttons and ListView (74614/74616/74619).
    for instance in ["F56-I0001", "F56-I0002", "F56-I0011"] {
        let (face, height) = inspect::font_face(ctl(instance)).unwrap();
        assert_eq!(
            (face.as_str(), height),
            ("Bookman Old Style", -14),
            "{instance}"
        );
    }
    let lv = form.hwnd_by_var("$LTRANS").unwrap();
    let lv_style = style_of(lv);
    assert_eq!(lv_style & 0x9, 0x9, "LVS_REPORT | LVS_SHOWSELALWAYS");
    assert_eq!(lv_style & 0x10, 0, "no LVS_SORTASCENDING");
    assert_eq!(style_of(lv) & 0x1, 0x1);
    let width0 = unsafe { SendMessageW(lv, LVM_GETCOLUMNWIDTH, 0, 0) };
    let width1 = unsafe { SendMessageW(lv, LVM_GETCOLUMNWIDTH, 1, 0) };
    assert_eq!((width0, width1), (192, 192), "columns 192/192");
    assert!(!form.listview_cell("$LTRANS", 0, 0).is_empty());

    // Tooltip specs (`_GUICTRLCREATEBUTTONTIP`, 74613/74615).
    let spec = |var: &str| form.specs.iter().find(|s| s.var == var).unwrap();
    assert_eq!(spec("$RELOAD").tooltip_en, "Reset");
    assert_eq!(spec("$CLOSESAVE").tooltip_en, "Close");
    assert_eq!(spec("$CLOSESAVE").tooltip_de, "Schließen");
    assert_eq!(
        (
            spec("$LTRANS").bg,
            spec("$LTRANS").font.pt,
            spec("$LTRANS").font.weight
        ),
        (14_340_007, 11.0, 400)
    );

    // CREATELANGXML + REFRESHTRANSLIST: local/trans_eng.xml seeded from
    // res/trans_ger.xml; ListView matches the file rows.
    let local = temp.path().join("local").join("trans_eng.xml");
    assert!(local.is_file(), "CREATELANGXML created {}", local.display());
    assert_eq!(dialog.local_file, local);
    let loaded = GuiTranslations::load(&local).unwrap();
    let rows = loaded.translation_rows();
    assert!(rows.len() > 50, "seeded translation rows ({})", rows.len());
    assert_eq!(dialog.rows, rows);
    assert_eq!(form.listview_count("$LTRANS"), rows.len());
    assert_eq!(form.listview_cell("$LTRANS", 0, 0), rows[0].0);
    assert_eq!(form.listview_cell("$LTRANS", 0, 1), rows[0].1);
    assert_eq!(rows[0].0, rows[0].1, "fresh skeleton trans = gui");
    assert!(!dialog.changed);
    assert!(!dialog.done);
}

#[test]
fn translator_double_click_edit_persists_and_notifies() {
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("translator-edit");
    // 0 = accept, 1 = empty result, 2 = cancel.
    let mode = Cell::new(0usize);
    let prompts: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let set_lang_calls = Cell::new(0usize);
    let edit_prompt = |old: &str| -> Option<String> {
        prompts.borrow_mut().push(old.to_owned());
        match mode.get() {
            0 => Some("Neue Übersetzung".to_owned()),
            1 => Some(String::new()),
            _ => None,
        }
    };
    let set_lang = || set_lang_calls.set(set_lang_calls.get() + 1);
    let options = TranslatorOptions {
        app_dir: temp.path(),
        res_dir: None,
        edit_prompt: Some(&edit_prompt),
        set_lang: Some(&set_lang),
    };
    let mut dialog = TranslatorUi::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    let local = temp.path().join("local").join("trans_eng.xml");
    let gui = dialog.rows[0].0.clone();
    let old = dialog.rows[0].1.clone();
    dialog.form.listview_select("$LTRANS", 0);
    let hwnd = dialog.form.hwnd as isize;
    let lv_id = dialog.form.control_id_for_var("$LTRANS").unwrap();

    // Notify with a wrong id / code is ignored.
    assert!(!dialog.handle_event(UiEvent::Notify {
        window: hwnd,
        id: lv_id + 1,
        code: NM_DBLCLK as u32,
    }));
    assert!(!dialog.handle_event(UiEvent::Notify {
        window: hwnd,
        id: lv_id,
        code: (-100i32) as u32,
    }));
    assert!(prompts.borrow().is_empty());

    // Double-click -> NM_DBLCLK (-3) -> prompt -> cell + XML + SETLANG.
    assert!(!dialog.handle_event(UiEvent::Notify {
        window: hwnd,
        id: lv_id,
        code: NM_DBLCLK as u32,
    }));
    assert_eq!(prompts.borrow().as_slice(), std::slice::from_ref(&old));
    assert_eq!(
        dialog.form.listview_cell("$LTRANS", 0, 1),
        "Neue Übersetzung"
    );
    assert_eq!(dialog.rows[0].1, "Neue Übersetzung");
    assert!(dialog.changed);
    assert_eq!(set_lang_calls.get(), 1);
    let reloaded = GuiTranslations::load(&local).unwrap();
    assert_eq!(reloaded.get(&gui), Some("Neue Übersetzung"));

    // Empty result (NOTEMPTY($NEW) guard, 74639) and cancel leave the row.
    mode.set(1);
    dialog.handle_event(UiEvent::Notify {
        window: hwnd,
        id: lv_id,
        code: NM_DBLCLK as u32,
    });
    assert_eq!(
        dialog.form.listview_cell("$LTRANS", 0, 1),
        "Neue Übersetzung"
    );
    assert_eq!(set_lang_calls.get(), 1);
    mode.set(2);
    dialog.handle_event(UiEvent::Notify {
        window: hwnd,
        id: lv_id,
        code: NM_DBLCLK as u32,
    });
    assert_eq!(prompts.borrow().len(), 3);
    assert_eq!(set_lang_calls.get(), 1);
    assert_eq!(
        GuiTranslations::load(&local).unwrap().get(&gui),
        Some("Neue Übersetzung")
    );

    // Fixed: double-click without a selected row does not prompt/edit.
    let mut fresh = TranslatorUi::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    let prompts_before = prompts.borrow().len();
    let fresh_hwnd = fresh.form.hwnd as isize;
    let fresh_lv = fresh.form.control_id_for_var("$LTRANS").unwrap();
    fresh.handle_event(UiEvent::Notify {
        window: fresh_hwnd,
        id: fresh_lv,
        code: NM_DBLCLK as u32,
    });
    assert_eq!(prompts.borrow().len(), prompts_before);
    assert!(!fresh.changed);
    drop(fresh);
    drop(dialog);
}

#[test]
fn translator_reset_close_and_german_seed_copy() {
    let resources = resources();
    let parent = make_parent("translator-reset");
    // --- English: edit then Reset regenerates the skeleton.
    let temp = tempfile::tempdir().unwrap();
    let options = TranslatorOptions::new(temp.path());
    let mut dialog = TranslatorUi::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    let local = temp.path().join("local").join("trans_eng.xml");
    let gui = dialog.rows[0].0.clone();
    assert!(dialog.edit_row(0, "Custom text").unwrap());
    assert_eq!(
        GuiTranslations::load(&local).unwrap().get(&gui),
        Some("Custom text")
    );
    assert!(dialog.changed);
    let hwnd = dialog.form.hwnd as isize;
    let reload_id = dialog.form.control_id_for_var("$RELOAD").unwrap();
    assert!(!dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: reload_id,
        code: 0,
    }));
    assert!(!dialog.done);
    assert_eq!(dialog.resets, 1);
    assert_eq!(dialog.rows[0].1, gui, "Reset restored the seeded skeleton");
    assert_eq!(dialog.form.listview_cell("$LTRANS", 0, 1), gui);
    assert_eq!(
        GuiTranslations::load(&local).unwrap().get(&gui),
        Some(gui.as_str())
    );
    // Close button finishes and runs the SETLANG hook.
    let close_id = dialog.form.control_id_for_var("$CLOSESAVE").unwrap();
    assert!(dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: close_id,
        code: 0,
    }));
    assert!(dialog.done);

    // --- German: local/trans_ger.xml; Reset copies res/trans_ger.xml bytes.
    let temp_de = tempfile::tempdir().unwrap();
    let options_de = TranslatorOptions::new(temp_de.path());
    let mut dialog_de =
        TranslatorUi::open(parent.hwnd, Lang::German, &resources, &options_de).unwrap();
    let local_de = temp_de.path().join("local").join("trans_ger.xml");
    assert_eq!(dialog_de.local_file, local_de);
    assert_eq!(dialog_de.form.text("$CLOSESAVE"), "Schließen");
    assert_eq!(dialog_de.form.text("$RELOAD"), "Reset");
    let spec = dialog_de
        .form
        .specs
        .iter()
        .find(|s| s.var == "$CLOSESAVE")
        .unwrap();
    assert_eq!(spec.tooltip_de, "Schließen");
    let rows_before = dialog_de.rows.len();
    assert!(rows_before > 50);
    assert!(dialog_de.edit_row(0, "Geändert").unwrap());
    let changed_file = fs::read(&local_de).unwrap();
    let seed_file = fs::read(resources.res_file("trans_ger.xml").unwrap()).unwrap();
    assert_ne!(changed_file, seed_file);
    let hwnd_de = dialog_de.form.hwnd as isize;
    let reload_id = dialog_de.form.control_id_for_var("$RELOAD").unwrap();
    dialog_de.handle_event(UiEvent::Command {
        window: hwnd_de,
        id: reload_id,
        code: 0,
    });
    assert_eq!(dialog_de.resets, 1);
    assert!(
        dialog_de.rows.len() > 50,
        "raw German seed has its own row count ({rows_before} skeleton rows)"
    );
    assert_eq!(
        dialog_de.form.listview_count("$LTRANS"),
        dialog_de.rows.len()
    );
    assert_eq!(
        fs::read(&local_de).unwrap(),
        seed_file,
        "German Reset copies res/trans_ger.xml byte-for-byte"
    );
    let reloaded_de = GuiTranslations::load(&local_de).unwrap().translation_rows();
    assert_eq!(dialog_de.rows, reloaded_de, "German seed rows reloaded");

    // Esc and window close finish the panel too (added; see module doc).
    let mut escaped = TranslatorUi::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    let escaped_hwnd = escaped.form.hwnd as isize;
    assert!(escaped.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: escaped_hwnd,
    }));
    assert!(escaped.done);
    let mut closed = TranslatorUi::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    let closed_hwnd = closed.form.hwnd as isize;
    assert!(closed.handle_event(UiEvent::Close {
        window: closed_hwnd,
    }));
    assert!(closed.done);
    assert!(!dialog.rows.is_empty());
    assert!(closed.form.listview_count("$LTRANS") > 50);
}

#[test]
fn translator_control_click_edit_paths() {
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("translator-controls");
    let edit_prompt = |_old: &str| Some("Wirklich?".to_owned());
    let options = TranslatorOptions {
        app_dir: temp.path(),
        res_dir: None,
        edit_prompt: Some(&edit_prompt),
        set_lang: None,
    };
    let mut dialog = TranslatorUi::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    let local = temp.path().join("local").join("trans_eng.xml");

    // Branch order of `apply_control_edit` (74679–74701):
    // Added for an unknown control text.
    let outcome = dialog
        .control_clicked("Unmapped control text", "Neu")
        .unwrap();
    assert_eq!(outcome, ControlEditOutcome::Added);
    assert!(dialog.changed);
    assert_eq!(
        GuiTranslations::load(&local)
            .unwrap()
            .get("Unmapped control text"),
        Some("Neu")
    );
    assert!(
        dialog
            .rows
            .iter()
            .any(|(gui, trans)| gui == "Unmapped control text" && trans == "Neu")
    );

    // UpdatedByGui when the clicked text is a GUI key.
    let outcome = dialog
        .control_clicked("Unmapped control text", "Andere")
        .unwrap();
    assert_eq!(outcome, ControlEditOutcome::UpdatedByGui(1));
    assert_eq!(
        GuiTranslations::load(&local)
            .unwrap()
            .get("Unmapped control text"),
        Some("Andere")
    );

    // UpdatedByTranslation when the clicked text matches a current
    // translation value.
    let outcome = dialog.control_clicked("Andere", "Dritter").unwrap();
    assert_eq!(outcome, ControlEditOutcome::UpdatedByTranslation(1));
    assert_eq!(
        GuiTranslations::load(&local)
            .unwrap()
            .get("Unmapped control text"),
        Some("Dritter")
    );

    // Empty input is ignored.
    let outcome = dialog.control_clicked("", "x").unwrap();
    assert_eq!(outcome, ControlEditOutcome::EmptyInput);

    // prompt_and_edit_control prompts for the clicked text.
    let outcome = dialog
        .prompt_and_edit_control("Unmapped control text")
        .expect("prompt returned text")
        .unwrap();
    assert_eq!(outcome, ControlEditOutcome::UpdatedByGui(1));
    assert_eq!(
        GuiTranslations::load(&local)
            .unwrap()
            .get("Unmapped control text"),
        Some("Wirklich?")
    );
    assert!(
        dialog
            .rows
            .iter()
            .any(|(gui, trans)| gui == "Unmapped control text" && trans == "Wirklich?")
    );
}

#[test]
fn blocking_gui_translator_disables_parent_and_pumps_real_messages() {
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("translator-blocking");
    let parent_raw = parent.hwnd as isize;
    let app_dir = temp.path().to_path_buf();
    let expected_local = app_dir.join("local").join("trans_eng.xml");
    // GUITRANSLATOR dims unconditionally (74593–74611), independent of
    // $G_DESATURATE_VALUE = 0.
    set_test_setting(Some(0));

    let driver = std::thread::spawn(move || {
        let parent = parent_raw as HWND;
        let dialog = wait_modal_dialog(parent);
        assert_eq!(unsafe { IsWindowEnabled(parent) }, 0, "parent disabled");
        assert!(is_desaturated(parent));
        // Click Reset ($RELOAD = first control -> id 1000) with BM_CLICK.
        let reload = unsafe { GetDlgItem(dialog, 1000) };
        assert!(!reload.is_null(), "$RELOAD button exists");
        unsafe {
            SendMessageW(reload, BM_CLICK, 0, 0);
        }
        std::thread::sleep(Duration::from_millis(30));
        unsafe {
            PostMessageW(dialog, WM_CLOSE, 0, 0);
        }
    });

    let options = TranslatorOptions::new(&app_dir);
    let outcome = gui_translator(parent.hwnd, Lang::English, &resources, &options)
        .expect("GUITRANSLATOR opens");
    driver.join().unwrap();
    assert!(outcome.changed, "Reset marked the panel changed");
    assert_eq!(outcome.resets, 1, "BM_CLICK on Reset ran the reset branch");
    assert_eq!(outcome.file, expected_local);
    assert_ne!(
        unsafe { IsWindowEnabled(parent.hwnd) },
        0,
        "parent re-enabled"
    );
    assert!(!is_desaturated(parent.hwnd));
    assert!(find_owned_dialog(parent.hwnd).is_none(), "panel destroyed");
    let local_text = fs::read_to_string(&expected_local).unwrap();
    assert!(local_text.contains("<Translations>"));
    assert!(local_text.contains("<Item>"));

    // Esc posted as WM_KEYDOWN cancels the blocking loop as well.
    let driver = std::thread::spawn(move || {
        let parent = parent_raw as HWND;
        let dialog = wait_modal_dialog(parent);
        assert!(is_desaturated(parent));
        unsafe {
            PostMessageW(dialog, WM_KEYDOWN, VK_ESCAPE, 0);
        }
    });
    let outcome = gui_translator(parent.hwnd, Lang::English, &resources, &options).unwrap();
    driver.join().unwrap();
    assert_eq!(outcome.resets, 0);
    assert!(!outcome.changed);
    assert!(!is_desaturated(parent.hwnd));
    assert!(find_owned_dialog(parent.hwnd).is_none());
    set_test_setting(None);
}

#[test]
fn a_click_on_the_editor_translates_the_control_below_the_mouse() {
    let folder = tempfile::tempdir().unwrap();
    let resources = resources();
    let editor = make_parent("editor");
    let label = |text: &str, x: i32| {
        let class: Vec<u16> = "Static\0".encode_utf16().collect();
        let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
        unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                text.as_ptr(),
                WS_CHILD | WS_VISIBLE,
                x,
                10,
                80,
                20,
                editor.hwnd,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        }
    };
    let known = label("Trigger", 10);
    let name = label("Sheep farm of my own", 110);
    let asked = Cell::new(0);
    let answer = |old: &str| {
        asked.set(asked.get() + 1);
        assert_eq!(old, "Trigger");
        Some("Unlock rules".to_owned())
    };
    let options = TranslatorOptions {
        edit_prompt: Some(&answer),
        ..TranslatorOptions::new(folder.path())
    };
    let mut panel = TranslatorUi::open(editor.hwnd, Lang::English, &resources, &options).unwrap();
    // The editor's window is at (40, 40).
    assert!(!panel.click_editor(POINT { x: 160, y: 60 }), "a name");
    assert!(!panel.click_editor(POINT { x: 60, y: 200 }), "no control");
    assert_eq!(asked.get(), 0);
    assert!(panel.click_editor(POINT { x: 60, y: 60 }));
    assert_eq!(window_text(known), "Unlock rules");
    assert_eq!(window_text(name), "Sheep farm of my own");
    assert!(panel.changed);
    let saved = GuiTranslations::load(&panel.local_file).unwrap();
    assert!(
        saved
            .translation_rows()
            .contains(&("Trigger".to_owned(), "Unlock rules".to_owned()))
    );
}
