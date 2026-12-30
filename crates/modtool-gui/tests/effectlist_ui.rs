//! Native Win32 tests for the `CREATEEFFECTLISTGUI` effect-list dialog (F48).

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use modtool_gui::desaturate::{is_desaturated, set_test_setting};
use modtool_gui::dialogs::{set_used_guids, used_guids};
use modtool_gui::effectlist_ui::{
    ADD_OBJECTS_FILTER, EFFECT_LISTS_FILTER, EffectListDialog, EffectListOptions,
    effect_list_dialog, peek_guids_choice, peek_list_rows, read_effect_targets, trace_guid_rows,
};
use modtool_gui::form::{Lang, WindowSpec};
use modtool_gui::loader::{LoadedCatalog, load_assets_file};
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent, inspect};
use modtool_gui::packaging::{LANGUAGE_TEXT_FILES, validate_export_modops};
use modtool_gui::resources::Resources;
use modtool_gui::texts::GameTexts;
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::MapWindowPoints;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetWindow,
    GetWindowLongPtrW, GetWindowRect, IsWindowVisible, PostMessageW, SendMessageW, WM_CLOSE,
    WM_KEYDOWN,
};

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_LAYERED: u32 = 0x0008_0000;
const LVM_GETCOLUMNWIDTH: u32 = 0x101D;
const LVM_GETITEMCOUNT: u32 = 0x1004;
const LVM_GETITEMTEXTW: u32 = 0x1073;
const LVM_GETEXTENDEDLISTVIEWSTYLE: u32 = 0x1037;
const LVIF_TEXT: u32 = 0x0001;
const LVS_EX_CHECKBOXES: u32 = 0x0000_0004;
const VK_ESCAPE: u32 = 0x1B;
const CATALOG_XML: &str = r#"<AssetList><Assets>
<Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>101</GUID><Name>Fireworker</Name></Standard><Item><Rarity>RarityCommon</Rarity></Item></Values></Asset>
<Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>202</GUID><Name>Another</Name></Standard><Item><Rarity>RarityRare</Rarity></Item></Values></Asset>
<Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>102</GUID><Name>Third</Name></Standard><Item><Rarity>RarityCommon</Rarity></Item></Values></Asset>
<Asset><Template>FarmBuilding</Template><Values><Standard><GUID>300</GUID><Name>Farm</Name></Standard><Building><AssociatedRegions>Moderate;Colony01</AssociatedRegions></Building></Values></Asset>
</Assets></AssetList>"#;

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
        function: "EFFECTLIST_TEST_PARENT",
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

fn load_catalog(dir: &Path) -> LoadedCatalog {
    let path = dir.join("catalog_assets.xml");
    fs::write(&path, CATALOG_XML).unwrap();
    load_assets_file(&path, &mut |_| {}).expect("catalog loads")
}

fn write_effect_list(editor_files: &Path, folder: &str, file: &str, targets: &[&str]) {
    let dir = editor_files.join(folder);
    fs::create_dir_all(&dir).unwrap();
    let items: String = targets
        .iter()
        .map(|guid| format!("<Item><GUID>{guid}</GUID></Item>"))
        .collect();
    let xml = format!(
        "<ModOps><ModOp GUID=\"6000018\" Type=\"AddNextSibling\"><Asset><Template>ItemEffectTargetPool</Template><Values><Standard><GUID>{}</GUID></Standard><ItemEffectTargetPool><EffectTargetGUIDs>{items}</EffectTargetGUIDs></ItemEffectTargetPool></Values></Asset></ModOp></ModOps>",
        file.split(' ').next().unwrap_or("0")
    );
    fs::write(dir.join(file), xml).unwrap();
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

fn client_rect(dialog: HWND, child: HWND) -> (i32, i32, i32, i32) {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetWindowRect(child, &mut rect) };
    let mut points = [
        POINT {
            x: rect.left,
            y: rect.top,
        },
        POINT {
            x: rect.right,
            y: rect.bottom,
        },
    ];
    unsafe { MapWindowPoints(std::ptr::null_mut(), dialog, points.as_mut_ptr(), 2) };
    (
        points[0].x,
        points[0].y,
        points[1].x - points[0].x,
        points[1].y - points[0].y,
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
    unsafe { EnumWindows(Some(callback), &mut search as *mut Search as LPARAM) };
    if search.found.is_null() {
        None
    } else {
        Some(search.found)
    }
}

fn wait_modal_dialog(parent: HWND) -> HWND {
    let deadline = Instant::now() + Duration::from_secs(5);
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
fn effect_list_window_layout_texts_fonts_and_tooltips() {
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("effectlist-layout");
    let texts = GameTexts::default();
    let editor_files = temp.path().join("EditorFiles");
    fs::create_dir_all(&editor_files).unwrap();
    let options = EffectListOptions {
        editor_files: Some(&editor_files),
        ..EffectListOptions::new(&texts)
    };
    let dialog = EffectListDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    let form = &dialog.form;
    assert!(form.is_visible());

    // 362 x 362 at the main-shell centre: (1600-362)/2 = 619, (692-362)/2 = 165.
    let (px, py, _, _) = window_rect(parent.hwnd);
    let (x, y, w, h) = window_rect(form.hwnd);
    assert_eq!((x - px, y - py), (619, 165));
    assert_eq!((w, h), (362, 362));
    assert_eq!(style_of(form.hwnd) & WS_POPUP, WS_POPUP);
    assert_ne!(exstyle_of(form.hwnd) & WS_EX_LAYERED, 0);

    // 19 controls + ListView header: Static 10 (8 CREATEWINDOW chrome + extra
    // top_clear 68130 + label), Button 8 (7 icon buttons + Close), ListView.
    let children = inspect::children(form.hwnd);
    let count = |class: &str| children.iter().filter(|child| child.class == class).count();
    assert_eq!(count("Static"), 10);
    assert_eq!(count("Button"), 8);
    assert_eq!(count("SysListView32"), 1);
    assert_eq!(count("SysHeader32"), 1);
    assert_eq!(children.len(), 20);

    let ctl = |instance: &str| form.hwnd_by_instance(instance).unwrap();
    let rect = |instance: &str| client_rect(form.hwnd, ctl(instance));
    assert_eq!(rect("F48-I0001"), (0, 0, 362, 40)); // CREATEWINDOW top_clear
    assert_eq!(rect("F48-I0002"), (0, 40, 4, 322));
    assert_eq!(rect("F48-I0003"), (358, 40, 4, 322));
    assert_eq!(rect("F48-I0004"), (0, 358, 362, 4));
    assert_eq!(rect("F48-I0005"), (0, 346, 16, 16));
    assert_eq!(rect("F48-I0006"), (346, 346, 16, 16));
    assert_eq!(rect("F48-I0007"), (0, 0, 16, 16));
    assert_eq!(rect("F48-I0008"), (346, 0, 16, 16));
    assert_eq!(rect("F48-I0009"), (0, 0, 312, 40)); // second top_clear (68130)
    assert_eq!(rect("F48-I0010"), (16, 4, 254, 36)); // label
    assert_eq!(rect("F48-I0011"), (16, 322, 24, 24)); // $BTADDTOLIST
    assert_eq!(rect("F48-I0012"), (46, 322, 24, 24)); // $BTADDLIST
    assert_eq!(rect("F48-I0013"), (76, 322, 24, 24)); // $BTLOADLIST
    assert_eq!(rect("F48-I0014"), (106, 322, 24, 24)); // $BTSAVELIST
    assert_eq!(rect("F48-I0015"), (160, 322, 24, 24)); // $BTPEEKLIST
    assert_eq!(rect("F48-I0016"), (212, 322, 24, 24)); // $BTDELFROMLIST
    assert_eq!(rect("F48-I0017"), (242, 322, 24, 24)); // $BTCLEARLIST
    assert_eq!(rect("F48-I0018"), (270, 322, 76, 25)); // $BTCLOSELIST
    assert_eq!(rect("F48-I0019"), (16, 56, 330, 264)); // $LVITEMLIST

    assert_eq!(window_text(ctl("F48-I0010")), "New Effect List");
    assert_eq!(window_text(ctl("F48-I0018")), "Close");
    assert_eq!(form.text("$BTCLOSELIST"), "Close");
    // Fixed: Close is a text button, not a caption-less BS_BITMAP button.
    assert_eq!(style_of(ctl("F48-I0018")) & 0xF, 0, "BS_PUSHBUTTON");
    for instance in [
        "F48-I0011",
        "F48-I0012",
        "F48-I0013",
        "F48-I0014",
        "F48-I0015",
        "F48-I0016",
        "F48-I0017",
    ] {
        assert_ne!(style_of(ctl(instance)) & 0x80, 0, "BS_BITMAP {instance}");
    }
    assert_eq!(
        style_of(ctl("F48-I0018")) & 0x80,
        0,
        "Close is not BS_BITMAP"
    );
    assert_eq!(style_of(ctl("F48-I0018")) & 0x10000, 0x10000, "WS_TABSTOP");

    // Fonts: label 20 pt bold (-26), Close/ListView 9 pt (-12), icon buttons
    // 8.5 pt default (-11).
    let (face, height) = inspect::font_face(ctl("F48-I0010")).unwrap();
    assert_eq!((face.as_str(), height), ("Bookman Old Style", -26));
    let (face, height) = inspect::font_face(ctl("F48-I0018")).unwrap();
    assert_eq!((face.as_str(), height), ("Bookman Old Style", -12));
    let lv = form.hwnd_by_var("$LVITEMLIST").unwrap();
    let (face, height) = inspect::font_face(lv).unwrap();
    assert_eq!((face.as_str(), height), ("Bookman Old Style", -12));
    let (face, height) = inspect::font_face(ctl("F48-I0011")).unwrap();
    assert_eq!((face.as_str(), height), ("MS Shell Dlg", -11));

    // ListView: LVS_REPORT | LVS_SHOWSELALWAYS | LVS_SORTASCENDING, col 0 = 200,
    // columns Name|Type|GUID.
    let lv_style = style_of(lv);
    assert_eq!(lv_style & 0x19, 0x19, "REPORT|SHOWSELALWAYS|SORTASCENDING");
    assert_eq!(unsafe { SendMessageW(lv, LVM_GETCOLUMNWIDTH, 0, 0) }, 200);
    let lv_spec = form
        .specs
        .iter()
        .find(|spec| spec.var == "$LVITEMLIST")
        .unwrap();
    assert_eq!(lv_spec.text_en, "Name|Type|GUID");
    assert_eq!(lv_spec.bg, 14_340_007);

    // Tooltips (68137–68160) and images (68136–68155).
    let spec = |var: &str| form.specs.iter().find(|s| s.var == var).unwrap();
    assert_eq!(spec("$BTADDTOLIST").tooltip_en, "Add oject to current list");
    assert_eq!(
        spec("$BTADDTOLIST").tooltip_de,
        "Objekt zur Liste hinzufügen"
    );
    assert_eq!(spec("$BTADDTOLIST").image, "bt_add.bmp");
    assert_eq!(spec("$BTADDLIST").tooltip_en, "Add another list");
    assert_eq!(spec("$BTADDLIST").image, "bt_add_group.bmp");
    assert_eq!(spec("$BTLOADLIST").tooltip_en, "Load another list");
    assert_eq!(spec("$BTLOADLIST").image, "bt_load.bmp");
    assert_eq!(spec("$BTSAVELIST").tooltip_en, "Save list to separate mod");
    assert_eq!(spec("$BTSAVELIST").image, "bt_save.bmp");
    assert_eq!(
        spec("$BTPEEKLIST").tooltip_en,
        "Show contents of lists. May take a few seconds with more lists..."
    );
    assert_eq!(spec("$BTPEEKLIST").image, "bt_peek.bmp");
    assert_eq!(spec("$BTDELFROMLIST").tooltip_en, "Delete selected");
    assert_eq!(spec("$BTDELFROMLIST").image, "bt_delete.bmp");
    assert_eq!(spec("$BTCLEARLIST").tooltip_en, "Clear all");
    assert_eq!(spec("$BTCLEARLIST").image, "bt_clear.bmp");
    assert_eq!(spec("$BTCLOSELIST").tooltip_en, "Close");
    assert_eq!(spec("$BTCLOSELIST").tooltip_de, "Schließen");
    let label_spec = form
        .specs
        .iter()
        .find(|s| s.instance == "F48-I0010")
        .unwrap();
    assert_eq!((label_spec.fg, label_spec.bg), (15_843_084, -2));
    assert!(dialog.rows.is_empty());
    assert_eq!(dialog.result, None);
    assert!(!dialog.done);

    // German captions from the generated table / trans_ger.xml.
    let german = EffectListDialog::open(parent.hwnd, Lang::German, &resources, &options).unwrap();
    assert_eq!(
        window_text(german.form.hwnd_by_instance("F48-I0010").unwrap()),
        "Neue Effekt-Liste"
    );
    assert_eq!(german.form.text("$BTCLOSELIST"), "Schließen");
    let peek_spec = german
        .form
        .specs
        .iter()
        .find(|s| s.var == "$BTPEEKLIST")
        .unwrap();
    assert_eq!(peek_spec.tooltip_de, peek_spec.tooltip_en);
    drop(german);
    drop(dialog);
}

#[test]
fn effect_list_add_load_peek_delete_and_clear() {
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("effectlist-rows");
    let loaded = load_catalog(temp.path());
    let editor_files = temp.path().join("EditorFiles");
    fs::create_dir_all(&editor_files).unwrap();
    write_effect_list(
        &editor_files,
        "_lEffects",
        "500 [Fire Farm].xml",
        &["101", "202"],
    );
    write_effect_list(
        &editor_files,
        "_lEffectsMODs",
        "600 [Mod List].xml",
        &["101"],
    );
    write_effect_list(
        &editor_files,
        "_lEffects",
        "800 [Outer].xml",
        &["500", "101"],
    );
    write_effect_list(&editor_files, "_lEffects", "900 [Cycle].xml", &["900"]);
    let texts = GameTexts::default();

    let calls: RefCell<Vec<(String, i32, i32)>> = RefCell::new(Vec::new());
    let peeked: RefCell<Vec<Vec<String>>> = RefCell::new(Vec::new());
    let quickload = |filter: &str, tag: i32, mode: i32| -> Option<String> {
        calls.borrow_mut().push((filter.to_owned(), tag, mode));
        if filter == ADD_OBJECTS_FILTER {
            Some("Dummy->300;Other->101".to_owned())
        } else if filter == EFFECT_LISTS_FILTER && tag == 1 && mode == 1 {
            Some("List->500;Missing->999".to_owned())
        } else if filter == EFFECT_LISTS_FILTER && tag == -1 && mode == 0 {
            Some("500".to_owned())
        } else {
            None
        }
    };
    let on_peek = |guids: &[String]| peeked.borrow_mut().push(guids.to_vec());
    let options = EffectListOptions {
        loaded: Some(&loaded),
        editor_files: Some(&editor_files),
        quickload: Some(&quickload),
        on_peek: Some(&on_peek),
        ..EffectListOptions::new(&texts)
    };
    let mut dialog =
        EffectListDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    let hwnd = dialog.form.hwnd as isize;
    let command = |dialog: &mut EffectListDialog<'_>, var: &str| -> bool {
        let id = dialog.form.control_id_for_var(var).unwrap();
        dialog.handle_event(UiEvent::Command {
            window: hwnd,
            id,
            code: 0,
        })
    };

    // $BTADDTOLIST: QUICKLOAD("", ADD_OBJECTS_FILTER, 1, 1, …).
    assert!(!command(&mut dialog, "$BTADDTOLIST"));
    assert_eq!(
        calls.borrow().last().cloned(),
        Some((ADD_OBJECTS_FILTER.to_owned(), 1, 1))
    );
    assert_eq!(
        dialog.rows,
        vec![
            ("101".to_owned(), "LIST".to_owned(), "101".to_owned()),
            (
                "300".to_owned(),
                "Moderate, Colony01".to_owned(),
                "300".to_owned()
            ),
        ]
    );
    assert_eq!(dialog.form.listview_count("$LVITEMLIST"), 2);

    // $BTADDLIST: only existing effect-list files become rows (999 skipped).
    assert!(!command(&mut dialog, "$BTADDLIST"));
    assert_eq!(
        calls.borrow().last().cloned(),
        Some((EFFECT_LISTS_FILTER.to_owned(), 1, 1))
    );
    assert!(
        dialog
            .rows
            .iter()
            .any(|row| row == &("500".to_owned(), "LIST".to_owned(), "500".to_owned()))
    );
    assert!(!dialog.rows.iter().any(|row| row.2 == "999"));

    // $BTLOADLIST: targets 101/202 of file 500 -> rarity column (or LIST).
    let before_load = dialog.rows.len();
    assert!(!command(&mut dialog, "$BTLOADLIST"));
    assert_eq!(
        calls.borrow().last().cloned(),
        Some((EFFECT_LISTS_FILTER.to_owned(), -1, 0))
    );
    assert_eq!(dialog.rows.len(), before_load + 2);
    assert!(dialog.rows.iter().any(|row| row
        == &(
            "101".to_owned(),
            "RarityCommon".to_owned(),
            "101".to_owned()
        )));
    assert!(
        dialog
            .rows
            .iter()
            .any(|row| row == &("202".to_owned(), "RarityRare".to_owned(), "202".to_owned()))
    );

    // $BTPEEKLIST with the 500 row selected: TRACELISTFROMLV traces the list
    // file to its leaves.
    let row_500 = dialog.rows.iter().position(|row| row.2 == "500").unwrap();
    dialog.form.listview_select("$LVITEMLIST", row_500);
    assert!(!command(&mut dialog, "$BTPEEKLIST"));
    assert_eq!(
        peeked.borrow().last().unwrap(),
        &vec!["101".to_owned(), "202".to_owned()]
    );

    // Nested list 800 (targets 500 and 101) traces through 500
    // (TRACELISTRECURSE: 101, 202, then the leaf 101).
    let quickload_800 = |filter: &str, tag: i32, mode: i32| -> Option<String> {
        if filter == EFFECT_LISTS_FILTER && tag == 1 && mode == 1 {
            Some("Outer->800".to_owned())
        } else {
            None
        }
    };
    let options_800 = EffectListOptions {
        loaded: Some(&loaded),
        editor_files: Some(&editor_files),
        quickload: Some(&quickload_800),
        on_peek: Some(&on_peek),
        ..EffectListOptions::new(&texts)
    };
    let mut nested =
        EffectListDialog::open(parent.hwnd, Lang::English, &resources, &options_800).unwrap();
    let nested_hwnd = nested.form.hwnd as isize;
    let add_id = nested.form.control_id_for_var("$BTADDLIST").unwrap();
    nested.handle_event(UiEvent::Command {
        window: nested_hwnd,
        id: add_id,
        code: 0,
    });
    assert_eq!(
        nested.rows,
        vec![("800".to_owned(), "LIST".to_owned(), "800".to_owned())]
    );
    nested.form.listview_select("$LVITEMLIST", 0);
    let peek_id = nested.form.control_id_for_var("$BTPEEKLIST").unwrap();
    nested.handle_event(UiEvent::Command {
        window: nested_hwnd,
        id: peek_id,
        code: 0,
    });
    assert_eq!(
        peeked.borrow().last().unwrap(),
        &vec!["101".to_owned(), "202".to_owned(), "101".to_owned()]
    );

    // Cyclic list 900: trace stops without hanging and shows nothing.
    let peeks_before = peeked.borrow().len();
    let quickload_900 = |filter: &str, tag: i32, mode: i32| -> Option<String> {
        if filter == EFFECT_LISTS_FILTER && tag == -1 && mode == 0 {
            Some("900".to_owned())
        } else {
            None
        }
    };
    let options_900 = EffectListOptions {
        loaded: Some(&loaded),
        editor_files: Some(&editor_files),
        quickload: Some(&quickload_900),
        on_peek: Some(&on_peek),
        ..EffectListOptions::new(&texts)
    };
    let mut cyclic =
        EffectListDialog::open(parent.hwnd, Lang::English, &resources, &options_900).unwrap();
    let cyclic_hwnd = cyclic.form.hwnd as isize;
    let load_id = cyclic.form.control_id_for_var("$BTLOADLIST").unwrap();
    cyclic.handle_event(UiEvent::Command {
        window: cyclic_hwnd,
        id: load_id,
        code: 0,
    });
    assert_eq!(cyclic.rows.len(), 1);
    assert_eq!(cyclic.peek_guids(), Vec::<String>::new());
    let peek_id = cyclic.form.control_id_for_var("$BTPEEKLIST").unwrap();
    assert!(!cyclic.handle_event(UiEvent::Command {
        window: cyclic_hwnd,
        id: peek_id,
        code: 0,
    }));
    assert_eq!(
        peeked.borrow().len(),
        peeks_before,
        "empty trace shows nothing"
    );

    // $BTDELFROMLIST removes the selected row; $BTCLEARLIST empties the list.
    let rows_before = dialog.rows.len();
    let row_202 = dialog.rows.iter().position(|row| row.2 == "202").unwrap();
    dialog.form.listview_select("$LVITEMLIST", row_202);
    assert!(!command(&mut dialog, "$BTDELFROMLIST"));
    assert_eq!(dialog.rows.len(), rows_before - 1);
    assert!(!dialog.rows.iter().any(|row| row.2 == "202"));
    assert!(!command(&mut dialog, "$BTCLEARLIST"));
    assert!(dialog.rows.is_empty());
    assert_eq!(dialog.form.listview_count("$LVITEMLIST"), 0);
    // Esc closes with no result (fixed: source had no close/Esc handling).
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: hwnd,
    }));
    assert!(dialog.done);
    assert_eq!(dialog.result, None);
}

#[test]
fn effect_list_save_writes_validated_packaged_mod() {
    let resources = resources();
    set_used_guids(&[]);
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("effectlist-save");
    let loaded = load_catalog(temp.path());
    let editor_files = temp.path().join("EditorFiles");
    fs::create_dir_all(&editor_files).unwrap();
    write_effect_list(
        &editor_files,
        "_lEffects",
        "500 [Fire Farm].xml",
        &["101", "202"],
    );
    let mods_root = temp.path().join("new_mods");
    let texts = GameTexts::default();
    let quickload = |filter: &str, tag: i32, mode: i32| -> Option<String> {
        if filter == EFFECT_LISTS_FILTER && tag == 1 && mode == 1 {
            Some("List->500".to_owned())
        } else {
            None
        }
    };
    let names = RefCell::new(vec![Some("My List".to_owned())]);
    let name_prompt = || -> Option<String> { names.borrow_mut().pop().flatten() };
    let guid_calls = Cell::new(0usize);
    let free_guid = || -> String {
        guid_calls.set(guid_calls.get() + 1);
        "1400000077".to_owned()
    };
    let options = EffectListOptions {
        loaded: Some(&loaded),
        editor_files: Some(&editor_files),
        mods_root: Some(&mods_root),
        quickload: Some(&quickload),
        name_prompt: Some(&name_prompt),
        free_guid: Some(&free_guid),
        ..EffectListOptions::new(&texts)
    };
    let mut dialog =
        EffectListDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    let hwnd = dialog.form.hwnd as isize;
    // Saving an empty list does nothing (68249).
    let save_id = dialog.form.control_id_for_var("$BTSAVELIST").unwrap();
    assert!(!dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: save_id,
        code: 0,
    }));
    assert!(!dialog.done);
    assert_eq!(guid_calls.get(), 0);

    // Add the effect list 500 row and save.
    let add_id = dialog.form.control_id_for_var("$BTADDLIST").unwrap();
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: add_id,
        code: 0,
    });
    assert_eq!(dialog.rows.len(), 1);
    assert!(dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: save_id,
        code: 0,
    }));
    assert!(dialog.done);
    assert_eq!(dialog.result.as_deref(), Some("1400000077"));
    assert_eq!(guid_calls.get(), 1);
    assert!(used_guids().is_empty(), "callback allocator used");

    // Package layout: lst_my_list with assets.xml, modtool.tag and 11 texts.
    let folder = mods_root.join("_lst_my_list");
    assert!(folder.is_dir(), "mod folder {}", folder.display());
    let assets_xml =
        fs::read_to_string(folder.join("data/config/export/main/asset/assets.xml")).unwrap();
    assert!(assets_xml.contains("<ModOp GUID=\"6000018\" Type=\"AddNextSibling\">"));
    assert!(assets_xml.contains("<Template>ItemEffectTargetPool</Template>"));
    assert!(assets_xml.contains("<GUID>1400000077</GUID>"));
    assert!(assets_xml.contains("<Name>my_list</Name>"));
    assert!(assets_xml.contains(
        "<IconFilename>data/ui/2kimages/main/icons/icon_arrowpoint_right.png</IconFilename>"
    ));
    assert!(assets_xml.contains("<Text>Effect List</Text>"));
    assert!(assets_xml.contains("<LineID>15231</LineID>"));
    // The list contained the effect-list GUID 500 (added via $BTADDLIST).
    let one_line: String = assets_xml.split_whitespace().collect();
    assert!(
        one_line.contains("<EffectTargetGUIDs><Item><GUID>500</GUID></Item></EffectTargetGUIDs>")
    );
    // Authoritative ModOps validation accepts the generated file.
    assert!(validate_export_modops(&assets_xml).is_ok());
    let modops = modtool_mods::ModOpsDocument::parse(&assets_xml).unwrap();
    assert!(!modops.has_errors());
    assert!(modops.errors().next().is_none());

    let tag = fs::read_to_string(folder.join("modtool.tag")).unwrap();
    assert_eq!(tag, "[ModTool]\r\nEffect list\r\n");
    for cache in ["_lEffectsMODs", "_lEffects", "_tAll"] {
        let copy = editor_files.join(cache).join("1400000077 [my_list_MOD].xml");
        assert_eq!(fs::read_to_string(copy).unwrap(), assets_xml, "{cache}");
    }
    assert_eq!(texts.text_for_id("1400000077"), "My List");
    for file in LANGUAGE_TEXT_FILES {
        let text_xml = fs::read_to_string(folder.join("data/config/gui").join(file)).unwrap();
        assert!(text_xml.contains("<GUID>1400000077</GUID>"));
        assert!(text_xml.contains("<Text>My List</Text>"));
    }
    assert!(!folder.join("modinfo.json").exists());

    // The pickers, the next window and the editor find the list.
    for folder in ["_tAll", "_lEffectsMODs"] {
        let file = editor_files
            .join(folder)
            .join("1400000077 [my_list_MOD].xml");
        assert_eq!(read_effect_targets(&file).unwrap(), ["500"]);
    }
    assert_eq!(texts.text_for_id("1400000077"), "My List");

    // Saving the same list again replaces the mod.
    let second = dialog
        .create_effect_list("My List", &["101".to_owned()])
        .unwrap();
    assert_eq!(second, "1400000077");
    let assets_xml =
        fs::read_to_string(folder.join("data/config/export/main/asset/assets.xml")).unwrap();
    assert!(assets_xml.contains("<Item><GUID>101</GUID></Item></EffectTargetGUIDs>"));
    set_used_guids(&[]);
}

#[test]
fn effect_list_save_cancel_missing_root_and_legacy_guid_sequence() {
    let resources = resources();
    set_used_guids(&[]);
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("effectlist-save-errors");
    let loaded = load_catalog(temp.path());
    let editor_files = temp.path().join("EditorFiles");
    fs::create_dir_all(&editor_files).unwrap();
    write_effect_list(&editor_files, "_lEffects", "500 [Fire Farm].xml", &["101"]);
    let mods_root = temp.path().join("new_mods");
    let texts = GameTexts::default();
    let quickload = |filter: &str, tag: i32, mode: i32| -> Option<String> {
        if filter == EFFECT_LISTS_FILTER && tag == 1 && mode == 1 {
            Some("List->500".to_owned())
        } else {
            None
        }
    };

    // No mods root -> notice, dialog stays open.
    let options_no_root = EffectListOptions {
        loaded: Some(&loaded),
        editor_files: Some(&editor_files),
        quickload: Some(&quickload),
        name_prompt: Some(&|| Some("My List".to_owned())),
        ..EffectListOptions::new(&texts)
    };
    let mut dialog =
        EffectListDialog::open(parent.hwnd, Lang::English, &resources, &options_no_root).unwrap();
    let hwnd = dialog.form.hwnd as isize;
    let add_id = dialog.form.control_id_for_var("$BTADDLIST").unwrap();
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: add_id,
        code: 0,
    });
    let save_id = dialog.form.control_id_for_var("$BTSAVELIST").unwrap();
    assert!(!dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: save_id,
        code: 0,
    }));
    assert!(!dialog.done);
    assert_eq!(dialog.result, None);
    let notice = dialog.take_notice().expect("save error notice");
    assert!(notice.contains("Illegal name"), "{notice}");
    drop(dialog);

    // Name prompt cancelled or empty -> stays open without writing.
    let answers: RefCell<Vec<Option<String>>> = RefCell::new(vec![
        None,
        Some(String::new()),
        Some("First List".to_owned()),
        Some("Second<List>".to_owned()),
    ]);
    let name_prompt = || -> Option<String> { answers.borrow_mut().remove(0) };
    let options = EffectListOptions {
        loaded: Some(&loaded),
        editor_files: Some(&editor_files),
        mods_root: Some(&mods_root),
        quickload: Some(&quickload),
        name_prompt: Some(&name_prompt),
        ..EffectListOptions::new(&texts)
    };
    let mut dialog =
        EffectListDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    let hwnd = dialog.form.hwnd as isize;
    let add_id = dialog.form.control_id_for_var("$BTADDLIST").unwrap();
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: add_id,
        code: 0,
    });
    let save_id = dialog.form.control_id_for_var("$BTSAVELIST").unwrap();
    for _ in 0..2 {
        assert!(!dialog.handle_event(UiEvent::Command {
            window: hwnd,
            id: save_id,
            code: 0,
        }));
        assert!(!dialog.done);
        assert!(!mods_root.exists());
    }
    // Legacy $G_BASEGUID allocation: 1400000000, then 1400000001.
    assert!(dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: save_id,
        code: 0,
    }));
    assert_eq!(dialog.result.as_deref(), Some("1400000000"));
    assert_eq!(used_guids(), vec![1_400_000_000]);
    assert!(mods_root.join("_lst_first_list").is_dir());
    let mut second =
        EffectListDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    let second_hwnd = second.form.hwnd as isize;
    let add_id = second.form.control_id_for_var("$BTADDLIST").unwrap();
    second.handle_event(UiEvent::Command {
        window: second_hwnd,
        id: add_id,
        code: 0,
    });
    let save_id = second.form.control_id_for_var("$BTSAVELIST").unwrap();
    assert!(second.handle_event(UiEvent::Command {
        window: second_hwnd,
        id: save_id,
        code: 0,
    }));
    assert_eq!(second.result.as_deref(), Some("1400000001"));
    assert_eq!(used_guids(), vec![1_400_000_000, 1_400_000_001]);
    // CLEANSTRING removes '<' and '>' -> "secondlist" -> folder lst_secondlist.
    let folder = mods_root.join("_lst_secondlist");
    assert!(folder.is_dir(), "cleaned folder {}", folder.display());
    let assets_xml =
        fs::read_to_string(folder.join("data/config/export/main/asset/assets.xml")).unwrap();
    assert!(assets_xml.contains("<GUID>1400000001</GUID>"));
    assert!(assets_xml.contains("<Name>secondlist</Name>"));
    // The uncleaned list name goes into the SAVELANGUAGES texts XML (escaped).
    let texts_xml = fs::read_to_string(folder.join("data/config/gui/texts_english.xml")).unwrap();
    assert!(texts_xml.contains("<GUID>1400000001</GUID>"));
    assert!(texts_xml.contains("<Text>Second&lt;List&gt;</Text>"));
    set_used_guids(&[]);
}

#[test]
fn read_effect_targets_and_blocking_dialog_close() {
    let temp = tempfile::tempdir().unwrap();
    let editor_files = temp.path().join("EditorFiles");
    write_effect_list(
        &editor_files,
        "_lEffects",
        "123 [Test].xml",
        &["11", "22", "33"],
    );
    let targets =
        read_effect_targets(&editor_files.join("_lEffects").join("123 [Test].xml")).unwrap();
    assert_eq!(targets, vec!["11", "22", "33"]);

    // Blocking helper: parent disabled while open, WM_CLOSE returns None,
    // parent re-enabled and dialog destroyed. $G_DESATURATE_VALUE = -50:
    // DESATURATEGUI_ON($PARENT, -50, -25) (68127).
    let resources = resources();
    let parent = make_parent("effectlist-blocking");
    let parent_raw = parent.hwnd as isize;
    let texts = GameTexts::default();
    set_test_setting(Some(-50));
    let driver = std::thread::spawn(move || {
        let parent = parent_raw as HWND;
        let dialog = wait_modal_dialog(parent);
        assert_eq!(unsafe { IsWindowEnabled(parent) }, 0);
        assert!(is_desaturated(parent));
        assert_ne!(unsafe { IsWindowVisible(dialog) }, 0);
        unsafe {
            PostMessageW(dialog, WM_CLOSE, 0, 0);
        }
    });
    let options = EffectListOptions {
        editor_files: Some(&editor_files),
        ..EffectListOptions::new(&texts)
    };
    let result = effect_list_dialog(parent.hwnd, Lang::English, &resources, &options);
    driver.join().unwrap();
    assert_eq!(result, None);
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    assert!(!is_desaturated(parent.hwnd));
    assert!(find_owned_dialog(parent.hwnd).is_none());

    // $G_DESATURATE_VALUE = 0 makes DESATURATEGUI_ON a no-op (74560) even for
    // the fixed -50/-25 call site; the parent is still disabled by the modal
    // fallback.
    set_test_setting(Some(0));
    let parent_raw = parent.hwnd as isize;
    let driver = std::thread::spawn(move || {
        let parent = parent_raw as HWND;
        let dialog = wait_modal_dialog(parent);
        assert_eq!(unsafe { IsWindowEnabled(parent) }, 0);
        assert!(!is_desaturated(parent));
        unsafe {
            PostMessageW(dialog, WM_CLOSE, 0, 0);
        }
    });
    let result = effect_list_dialog(parent.hwnd, Lang::English, &resources, &options);
    driver.join().unwrap();
    assert_eq!(result, None);
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    assert!(find_owned_dialog(parent.hwnd).is_none());
    set_test_setting(None);
}

// ---------------------------------------------------------------------------
// Standalone peek helpers: trace_guid_rows / peek_guids_choice / peek_list_rows
// ---------------------------------------------------------------------------

/// Minimal `LVITEMW` layout (comctl32) for `LVM_GETITEMTEXTW` (same process).
#[repr(C)]
struct LvItemW {
    mask: u32,
    i_item: i32,
    i_sub_item: i32,
    state: u32,
    state_mask: u32,
    psz_text: *mut u16,
    cch_text_max: i32,
    i_image: i32,
    l_param: isize,
    i_indent: i32,
    i_group_id: i32,
    c_columns: u32,
    pu_columns: *mut u32,
    pi_col_fmt: *mut i32,
    i_group: i32,
}

fn class_name(hwnd: HWND) -> String {
    let mut class = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    String::from_utf16_lossy(&class[..len.max(0) as usize])
}

fn child_windows(parent: HWND) -> Vec<HWND> {
    struct Search {
        found: Vec<HWND>,
    }
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> i32 {
        let search = unsafe { &mut *(lparam as *mut Search) };
        search.found.push(hwnd);
        1
    }
    let mut search = Search { found: Vec::new() };
    unsafe { EnumChildWindows(parent, Some(callback), &mut search as *mut Search as LPARAM) };
    search.found
}

fn listview_text(lv: HWND, row: usize, column: usize) -> String {
    let mut buffer = [0u16; 128];
    let mut item = LvItemW {
        mask: LVIF_TEXT,
        i_item: row as i32,
        i_sub_item: column as i32,
        state: 0,
        state_mask: 0,
        psz_text: buffer.as_mut_ptr(),
        cch_text_max: buffer.len() as i32,
        i_image: 0,
        l_param: 0,
        i_indent: 0,
        i_group_id: 0,
        c_columns: 0,
        pu_columns: std::ptr::null_mut(),
        pi_col_fmt: std::ptr::null_mut(),
        i_group: 0,
    };
    let copied = unsafe {
        SendMessageW(
            lv,
            LVM_GETITEMTEXTW,
            row,
            &mut item as *mut LvItemW as isize,
        )
    };
    let len = (copied.max(0) as usize).min(buffer.len());
    String::from_utf16_lossy(&buffer[..len])
}

struct ChoiceSnapshot {
    visible: bool,
    owner_enabled: bool,
    labels: Vec<String>,
    buttons: Vec<String>,
    rows: Vec<(String, String)>,
    style: u32,
    ext_style: u32,
    size: (i32, i32),
}

fn snapshot_choice_dialog(owner: HWND, dialog: HWND) -> ChoiceSnapshot {
    let mut labels = Vec::new();
    let mut buttons = Vec::new();
    let mut listview = std::ptr::null_mut();
    for child in child_windows(dialog) {
        match class_name(child).as_str() {
            "Static" => labels.push(window_text(child)),
            "Button" => buttons.push(window_text(child)),
            "SysListView32" => listview = child,
            _ => {}
        }
    }
    let mut rows = Vec::new();
    let mut style = 0;
    let mut ext_style = 0;
    if !listview.is_null() {
        style = unsafe { GetWindowLongPtrW(listview, GWL_STYLE) as u32 };
        ext_style = unsafe { SendMessageW(listview, LVM_GETEXTENDEDLISTVIEWSTYLE, 0, 0) as u32 };
        let count = unsafe { SendMessageW(listview, LVM_GETITEMCOUNT, 0, 0) }.max(0) as usize;
        for row in 0..count {
            rows.push((
                listview_text(listview, row, 0),
                listview_text(listview, row, 1),
            ));
        }
    }
    let (_, _, width, height) = window_rect(dialog);
    ChoiceSnapshot {
        visible: unsafe { IsWindowVisible(dialog) != 0 },
        owner_enabled: unsafe { IsWindowEnabled(owner) != 0 },
        labels,
        buttons,
        rows,
        style,
        ext_style,
        size: (width, height),
    }
}

/// Thread driver for blocking peek helpers: wait for the owned `QuickChoice`
/// while the owner is disabled, inspect it, then close it with `Esc`.
fn spawn_escape_driver(
    owner_raw: isize,
    check: impl FnOnce(&ChoiceSnapshot) + Send + 'static,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let owner = owner_raw as HWND;
        let dialog = wait_modal_dialog(owner);
        let snapshot = snapshot_choice_dialog(owner, dialog);
        assert!(snapshot.visible, "QUICKCHOICE dialog is visible");
        assert!(
            !snapshot.owner_enabled,
            "owner disabled while the dialog is open"
        );
        check(&snapshot);
        unsafe {
            PostMessageW(dialog, WM_KEYDOWN, VK_ESCAPE as usize, 0);
        }
    })
}

#[test]
fn trace_guid_rows_follows_lists_cycles_and_order() {
    let temp = tempfile::tempdir().unwrap();
    let editor_files = temp.path().join("EditorFiles");
    write_effect_list(
        &editor_files,
        "_lEffects",
        "500 [Fire Farm].xml",
        &["101", "202"],
    );
    write_effect_list(
        &editor_files,
        "_lEffectsMODs",
        "600 [Mod List].xml",
        &["101"],
    );
    write_effect_list(
        &editor_files,
        "_lEffects",
        "800 [Outer].xml",
        &["500", "101"],
    );
    write_effect_list(&editor_files, "_lEffects", "900 [Cycle].xml", &["900"]);
    // Mutual cycle 910 -> 911 -> 910 with a leaf on each side.
    write_effect_list(&editor_files, "_lEffects", "910 [A].xml", &["911", "101"]);
    write_effect_list(&editor_files, "_lEffects", "911 [B].xml", &["910", "202"]);
    // Existing list with no targets (`_XMLGETVALUE` returns -1 -> nothing).
    write_effect_list(&editor_files, "_lEffects", "920 [Empty].xml", &[]);
    // Unreadable list file acts as a leaf (deviation 4): the parser rejects
    // DTD/entity declarations, so `read_effect_targets` returns `Err`.
    fs::write(
        editor_files.join("_lEffects").join("930 [Bad].xml"),
        "<!DOCTYPE ModOps [<!ENTITY a \"b\">]><ModOps/>",
    )
    .unwrap();
    let rows =
        |items: &[&str]| -> Vec<String> { items.iter().map(|item| (*item).to_owned()).collect() };
    let files = Some(editor_files.as_path());

    // Without EditorFiles the GUIDs are leaves; rows are trimmed, empty rows skipped.
    assert_eq!(
        trace_guid_rows(&rows(&[" 101 ", "", "   ", "202"]), None),
        rows(&["101", "202"])
    );
    // List 500 expands to its leaf targets.
    assert_eq!(
        trace_guid_rows(&rows(&["500"]), files),
        rows(&["101", "202"])
    );
    // 800 -> 500 (101, 202) then direct leaf 101: duplicates kept in trace order.
    assert_eq!(
        trace_guid_rows(&rows(&["800", "202"]), files),
        rows(&["101", "202", "101", "202"])
    );
    // `_lEffects` is searched before the `_lEffectsMODs` fallback (600 only there).
    assert_eq!(trace_guid_rows(&rows(&["600"]), files), rows(&["101"]));
    // Self cycle 900 emits nothing (source recursed forever; fixed cycle guard).
    assert_eq!(
        trace_guid_rows(&rows(&["900"]), files),
        Vec::<String>::new()
    );
    // Mutual cycle: the back-edge is skipped, non-cyclic leaves stay in order.
    assert_eq!(
        trace_guid_rows(&rows(&["910"]), files),
        rows(&["202", "101"])
    );
    // Existing list without targets traces nothing; unreadable file is a leaf.
    assert_eq!(
        trace_guid_rows(&rows(&["920"]), files),
        Vec::<String>::new()
    );
    assert_eq!(trace_guid_rows(&rows(&["930"]), files), rows(&["930"]));
}

#[test]
fn peek_guids_choice_empty_list_opens_no_dialog() {
    let resources = resources();
    let parent = make_parent("effectlist-peek-empty");
    let texts = GameTexts::default();
    let started = Instant::now();
    assert!(!peek_guids_choice(
        parent.hwnd,
        Lang::English,
        &resources,
        &texts,
        "Target list",
        "Contents",
        &[]
    ));
    let blanks = ["  ".to_owned(), String::new()];
    assert!(!peek_guids_choice(
        parent.hwnd,
        Lang::English,
        &resources,
        &texts,
        "Target list",
        "Contents",
        &blanks
    ));
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "empty list must not block in a modal dialog"
    );
    assert!(find_owned_dialog(parent.hwnd).is_none());
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
}

#[test]
fn peek_guids_choice_opens_read_only_quickchoice_and_escape_closes() {
    let resources = resources();
    let parent = make_parent("effectlist-peek-choice");
    let texts = GameTexts::default();
    let guids: Vec<String> = ["101", "202", "1400000007"]
        .iter()
        .map(|guid| (*guid).to_owned())
        .collect();
    let driver = spawn_escape_driver(parent.hwnd as isize, |snapshot| {
        assert!(
            snapshot.labels.iter().any(|label| label == "Target list"),
            "{:?}",
            snapshot.labels
        );
        assert!(
            snapshot.labels.iter().any(|label| label == "Contents"),
            "{:?}",
            snapshot.labels
        );
        // Read-only mode (`$NUMSEL <= 0`): visible "OK" is the legacy $CANCEL
        // button and the off-screen $OK carries "Close".
        assert!(
            snapshot.buttons.iter().any(|button| button == "OK"),
            "{:?}",
            snapshot.buttons
        );
        assert!(
            snapshot.buttons.iter().any(|button| button == "Close"),
            "{:?}",
            snapshot.buttons
        );
        // LVS_REPORT | LVS_SHOWSELALWAYS, no LVS_SORTASCENDING, no checkboxes.
        assert_eq!(snapshot.style & 0x19, 0x9, "style {:#x}", snapshot.style);
        assert_eq!(snapshot.ext_style & LVS_EX_CHECKBOXES, 0);
        assert_eq!(snapshot.size, (400, 300));
        assert_eq!(
            snapshot.rows,
            vec![
                ("101".to_owned(), "101".to_owned()),
                ("202".to_owned(), "202".to_owned()),
                ("1400000007".to_owned(), "1400000007".to_owned()),
            ]
        );
    });
    let opened = peek_guids_choice(
        parent.hwnd,
        Lang::English,
        &resources,
        &texts,
        "Target list",
        "Contents",
        &guids,
    );
    driver.join().unwrap();
    assert!(
        opened,
        "returns true once the QuickChoice dialog was opened"
    );
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    assert!(find_owned_dialog(parent.hwnd).is_none());
}

#[test]
fn peek_list_rows_traces_and_uses_translated_default_titles() {
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let editor_files = temp.path().join("EditorFiles");
    write_effect_list(
        &editor_files,
        "_lEffects",
        "500 [Fire Farm].xml",
        &["101", "202"],
    );
    write_effect_list(&editor_files, "_lEffects", "900 [Cycle].xml", &["900"]);
    let parent = make_parent("effectlist-peek-list");
    let texts = GameTexts::default();
    // 500 traces to 101, 202; 303 is a leaf without a list file; 900 is a
    // self-cycle and emits nothing.
    let rows: Vec<String> = ["500", "303", "900"]
        .iter()
        .map(|guid| (*guid).to_owned())
        .collect();
    let driver = spawn_escape_driver(parent.hwnd as isize, |snapshot| {
        assert!(
            snapshot
                .labels
                .iter()
                .any(|label| label == "Target-Liste (Ziele)"),
            "{:?}",
            snapshot.labels
        );
        assert!(
            snapshot.labels.iter().any(|label| label == "Inhalt"),
            "{:?}",
            snapshot.labels
        );
        assert_eq!(
            snapshot.rows,
            vec![
                ("101".to_owned(), "101".to_owned()),
                ("202".to_owned(), "202".to_owned()),
                ("303".to_owned(), "303".to_owned()),
            ]
        );
    });
    let opened = peek_list_rows(
        parent.hwnd,
        Lang::German,
        &resources,
        &texts,
        &rows,
        Some(editor_files.as_path()),
    );
    driver.join().unwrap();
    assert!(opened);
    assert!(find_owned_dialog(parent.hwnd).is_none());
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);

    // Empty or cycle-only traces open no dialog and return false.
    assert!(!peek_list_rows(
        parent.hwnd,
        Lang::English,
        &resources,
        &texts,
        &[],
        Some(editor_files.as_path())
    ));
    let cycle = ["900".to_owned()];
    assert!(!peek_list_rows(
        parent.hwnd,
        Lang::English,
        &resources,
        &texts,
        &cycle,
        Some(editor_files.as_path())
    ));
    assert!(find_owned_dialog(parent.hwnd).is_none());
}

#[test]
fn effect_list_peek_delegates_to_shared_helper() {
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("effectlist-peek-delegate");
    let editor_files = temp.path().join("EditorFiles");
    write_effect_list(
        &editor_files,
        "_lEffects",
        "500 [Fire Farm].xml",
        &["101", "202"],
    );
    let texts = GameTexts::default();
    let quickload = |filter: &str, tag: i32, mode: i32| -> Option<String> {
        if filter == EFFECT_LISTS_FILTER && tag == 1 && mode == 1 {
            Some("List->500".to_owned())
        } else {
            None
        }
    };
    let options = EffectListOptions {
        editor_files: Some(&editor_files),
        quickload: Some(&quickload),
        ..EffectListOptions::new(&texts)
    };
    let mut dialog =
        EffectListDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    let hwnd = dialog.form.hwnd as isize;
    let add_id = dialog.form.control_id_for_var("$BTADDLIST").unwrap();
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: add_id,
        code: 0,
    });
    assert_eq!(
        dialog.rows,
        vec![("500".to_owned(), "LIST".to_owned(), "500".to_owned())]
    );
    dialog.form.listview_select("$LVITEMLIST", 0);
    // No `on_peek` hook: peek() opens the shared read-only QUICKCHOICE owned by
    // the F48 dialog; Esc closes only that dialog (the F48 dialog stays open).
    let driver = spawn_escape_driver(hwnd, |snapshot| {
        assert!(
            snapshot.labels.iter().any(|label| label == "Target list"),
            "{:?}",
            snapshot.labels
        );
        assert!(
            snapshot.labels.iter().any(|label| label == "Contents"),
            "{:?}",
            snapshot.labels
        );
        assert_eq!(
            snapshot.rows,
            vec![
                ("101".to_owned(), "101".to_owned()),
                ("202".to_owned(), "202".to_owned()),
            ]
        );
    });
    let opened = dialog.peek();
    driver.join().unwrap();
    assert!(
        opened,
        "peek() returns true when the contents dialog was opened"
    );
    assert!(find_owned_dialog(dialog.form.hwnd).is_none());
    assert_ne!(
        unsafe { IsWindowEnabled(dialog.form.hwnd) },
        0,
        "F48 dialog re-enabled after the peek dialog closes"
    );
    assert!(
        !dialog.done,
        "effect list dialog stays open after closing the peek dialog"
    );
    assert_eq!(dialog.result, None);
}
