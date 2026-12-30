//! QUICKLOAD dialog tests: real native 780x640 dialog, source-cache expansion
//! (`EditorFiles/_pProducts*`, `_lList*`, `_lExpedition*`), local search,
//! tag buttons, category switching, count button, OK/Cancel and double-click.

use std::cell::Cell;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use modtool_gui::form::{Lang, WindowSpec};
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent};
use modtool_gui::quickload::{
    QuickLoad, QuickLoadEnv, pick_import_object_preview_with, pick_import_object_with,
    pick_quickload_preview_with, pick_quickload_with, quickload_filter_list_path, quickload_memory,
    quickload_work_root, reset_quickload_memory,
};
use modtool_gui::resources::Resources;
use modtool_gui::texts::GameTexts;
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::UI::Controls::{LVITEMW, LVM_SETITEMSTATE};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_CLICK, EnumWindows, GW_OWNER, GWL_STYLE, GetClassNameW, GetDlgItem, GetWindow,
    GetWindowLongPtrW, GetWindowRect, IsWindow, SendMessageW, SetWindowLongPtrW,
};

const WS_POPUP: u32 = 0x8000_0000;
const BMP_GETIMAGE: u32 = 0x00F6;
const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const F1: u32 = 0x70;
const F2: u32 = 0x71;
const F3: u32 = 0x72;
const F4: u32 = 0x73;
const F5: u32 = 0x74;
const F6: u32 = 0x75;
const F7: u32 = 0x76;

fn texts(dir: &std::path::Path) -> GameTexts {
    let path = dir.join("texts_english.xml");
    fs::write(
        &path,
        "<TextExport><Texts>
          <Text><GUID>11702</GUID><Text>Resource</Text></Text>
          <Text><GUID>1010200</GUID><Text>Fish</Text></Text>
          <Text><GUID>1010203</GUID><Text>Soap</Text></Text>
          <Text><GUID>1010002</GUID><Text>Champagne</Text></Text>
          <Text><GUID>501954</GUID><Text>All Goods</Text></Text>
          <Text><GUID>3924</GUID><Text>Medicine</Text></Text>
          <Text><GUID>12260</GUID><Text>Jack of All Traits</Text></Text>
        </Texts></TextExport>",
    )
    .unwrap();
    GameTexts::load(&path).unwrap()
}

fn editor_files(dir: &std::path::Path) -> std::path::PathBuf {
    let root = dir.join("EditorFiles");
    fs::create_dir_all(root.join("_pProductsBasics")).unwrap();
    fs::create_dir_all(root.join("_pProductsLuxury")).unwrap();
    fs::create_dir_all(root.join("_pProductsAll")).unwrap();
    fs::create_dir_all(root.join("_lListModerate")).unwrap();
    fs::create_dir_all(root.join("_lExpeditionAbilities")).unwrap();
    fs::create_dir_all(root.join("_lExpeditionAll")).unwrap();
    fs::write(
        root.join("_pProductsBasics/xml.list"),
        "1010200 [Fische].xml\n1010203 [Seife].xml\n",
    )
    .unwrap();
    fs::write(
        root.join("_pProductsLuxury/xml.list"),
        "1010002 [Sekt].xml\n",
    )
    .unwrap();
    fs::write(
        root.join("_pProductsAll/xml.list"),
        "1010200 [Fische].xml\n1010203 [Seife].xml\n1010002 [Sekt].xml\n",
    )
    .unwrap();
    fs::write(
        root.join("_lListModerate/xml.list"),
        "501954 [AllGoods].xml\n",
    )
    .unwrap();
    fs::write(
        root.join("_lExpeditionAbilities/xml.list"),
        "3924 [Medicine].xml\n12260 [PerkJackOfAllTraits].xml\n",
    )
    .unwrap();
    fs::write(
        root.join("_lExpeditionAll/xml.list"),
        "3924 [Medicine].xml\n12260 [PerkJackOfAllTraits].xml\n",
    )
    .unwrap();
    // `_tAll` wrappers (`MODGETTEMPLATE`): the three product fixtures are
    // Product-template assets so Global Search (`EDITORFROMTEMPLATE`) keeps
    // them; 501954/3924/12260 intentionally have no wrapper (not editor
    // templates) and are therefore filtered out of Global Search.
    fs::create_dir_all(root.join("_tAll")).unwrap();
    for (guid, name) in [
        ("1010200", "Fische"),
        ("1010203", "Seife"),
        ("1010002", "Sekt"),
    ] {
        fs::write(
            root.join("_tAll").join(format!("{guid} [{name}].xml")),
            format!(
                "<ModOps><ModOp Type=\"replace\" GUID=\"{guid}\"><Asset><Template>Product</Template>\
                 <Values><Standard><GUID>{guid}</GUID></Standard></Values></Asset></ModOp></ModOps>"
            ),
        )
        .unwrap();
    }
    root
}

fn env<'a>(resources: &'a Resources, texts: &'a GameTexts) -> QuickLoadEnv<'a> {
    QuickLoadEnv {
        resources,
        loaded: None,
        texts,
    }
}

fn open(dir: &std::path::Path, filter: &str, tag: i32, mode: i32, texts: &GameTexts) -> QuickLoad {
    let files = dir.join("EditorFiles");
    let resources = Resources::default();
    let env = QuickLoadEnv {
        resources: &resources,
        loaded: None,
        texts,
    };
    let mut ql = QuickLoad::open(
        std::ptr::null_mut(),
        Lang::English,
        filter,
        tag,
        mode,
        "",
        &resources,
        Some(&files),
        None,
        texts,
    )
    .expect("QuickLoad opens");
    // Refresh once with a proper environment (open already refreshed with
    // editor_files; this also documents the refresh entry point).
    ql.refresh(&env);
    ql
}

fn click(ql: &mut QuickLoad, var: &str, env: &QuickLoadEnv<'_>) -> bool {
    let id = ql.form.control_id_for_var(var).expect("control exists");
    let window = ql.form.hwnd as isize;
    ql.handle_event(
        UiEvent::Command {
            window,
            id,
            code: 0,
        },
        env,
    )
}

fn open_files(
    editor_files: &Path,
    filter: &str,
    tag: i32,
    mode: i32,
    texts: &GameTexts,
    resources: &Resources,
) -> QuickLoad {
    QuickLoad::open(
        std::ptr::null_mut(),
        Lang::English,
        filter,
        tag,
        mode,
        "",
        resources,
        Some(editor_files),
        None,
        texts,
    )
    .expect("QuickLoad opens")
}

fn open_with(
    dir: &Path,
    filter: &str,
    tag: i32,
    mode: i32,
    texts: &GameTexts,
    resources: &Resources,
) -> QuickLoad {
    open_files(
        &dir.join("EditorFiles"),
        filter,
        tag,
        mode,
        texts,
        resources,
    )
}

fn key_event(vk: u32) -> UiEvent {
    UiEvent::Key {
        vk,
        ctrl: false,
        window: 0,
    }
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
        function: "QUICKLOAD_TEST_PARENT",
        source_line: 0,
    };
    NativeForm::create(
        &window,
        &[],
        &[],
        &Resources::default(),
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

fn mod_assets_xml(guid: &str) -> String {
    format!(
        "<ModOps><ModOp Type=\"replace\" GUID=\"{guid}\"><Asset><Template>Product</Template><Values><Standard><GUID>{guid}</GUID></Standard></Values></Asset></ModOp></ModOps>"
    )
}

fn preview_item_xml(
    guid: &str,
    name: &str,
    template: &str,
    rarity: Option<&str>,
    allocation: &str,
    effects: &[&str],
) -> String {
    let item = match rarity {
        Some(rarity) => {
            format!("<Item><Rarity>{rarity}</Rarity><Allocation>{allocation}</Allocation></Item>")
        }
        None => format!("<Item><Allocation>{allocation}</Allocation></Item>"),
    };
    let effect_xml = if effects.is_empty() {
        String::new()
    } else {
        let targets: String = effects
            .iter()
            .map(|guid| format!("<Item><GUID>{guid}</GUID></Item>"))
            .collect();
        format!("<ItemEffect><EffectTargets>{targets}</EffectTargets></ItemEffect>")
    };
    format!(
        "<ModOps><ModOp GUID=\"1\" Type=\"replace\" Path=\"/\"><Asset><Template>{template}</Template>\
         <Values><Standard><GUID>{guid}</GUID><Name>{name}</Name></Standard>{item}{effect_xml}</Values></Asset></ModOp></ModOps>"
    )
}

fn preview_fixture(dir: &Path) -> (std::path::PathBuf, Resources, GameTexts) {
    let app = dir.join("app");
    let files = app.join("EditorFiles");
    let t_all = files.join("_tAll");
    fs::create_dir_all(files.join("_pProductsMODs")).unwrap();
    fs::create_dir_all(files.join("_pProductsNewMODs")).unwrap();
    fs::create_dir_all(&t_all).unwrap();
    fs::write(
        files.join("_pProductsMODs/xml.list"),
        "1500000999 [NoWrapper].xml\n1400000101 [Other Item].xml\n1400000100 [Test Item].xml\n",
    )
    .unwrap();
    fs::write(
        files.join("_pProductsNewMODs/xml.list"),
        "1400000100 [Test Item].xml\n",
    )
    .unwrap();
    fs::write(
        t_all.join("1400000100 [Test Item].xml"),
        preview_item_xml(
            "1400000100",
            "Test Item",
            "GuildhouseItem",
            Some("Rare"),
            "Guildhouse",
            &["1010192", "1010207"],
        ),
    )
    .unwrap();
    fs::write(
        t_all.join("1400000101 [Other Item].xml"),
        preview_item_xml(
            "1400000101",
            "Other Item",
            "TownhallItem",
            Some("Uncommon"),
            "Townhall",
            &[],
        ),
    )
    .unwrap();
    let texts_dir = dir.join("texts");
    fs::create_dir_all(&texts_dir).unwrap();
    fs::write(
        texts_dir.join("texts_english.xml"),
        "<TextExport><Texts>\
         <Text><GUID>1010200</GUID><Text>Fish</Text></Text>\
         <Text><GUID>1010203</GUID><Text>Soap</Text></Text>\
         <Text><GUID>1010002</GUID><Text>Champagne</Text></Text>\
         <Text><GUID>1400000100</GUID><Text>Test Item</Text></Text>\
         <Text><GUID>1400000101</GUID><Text>Other Item</Text></Text>\
         <Text><GUID>1010192</GUID><Text>Brick</Text></Text>\
         <Text><GUID>1010207</GUID><Text>Clay</Text></Text>\
         </Texts></TextExport>",
    )
    .unwrap();
    let shipped_res = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool/res");
    let mut resources = Resources::discover(
        None,
        Some(&shipped_res),
        Some(&files),
        Some(&texts_dir),
        Some(&app),
    );
    resources.workspace_root = Some(dir.to_path_buf());
    let texts = resources.load_texts(Lang::English).expect("preview texts");
    (files, resources, texts)
}

fn window_rect(hwnd: HWND) -> (i32, i32, i32, i32) {
    let mut rect = RECT::default();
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

fn select_row(ql: &mut QuickLoad, row: usize, env: &QuickLoadEnv<'_>) {
    ql.form.listview_select("$QPICKLIST1", row);
    let id = ql.form.control_id_for_var("$QPICKLIST1").unwrap();
    let window = ql.form.hwnd as isize;
    ql.handle_event(
        UiEvent::Notify {
            window,
            id,
            code: (-101i32) as u32, // LVN_ITEMCHANGED
        },
        env,
    );
}

fn select_rows(ql: &QuickLoad, rows: &[usize]) {
    let hwnd = ql.form.hwnd_by_var("$QPICKLIST1").expect("pick list");
    const LVS_SINGLESEL: isize = 0x4;
    unsafe {
        // The real list uses LVS_SINGLESEL (0x4D); temporarily drop it so the
        // test can exercise the source's multi-selection loop.
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        SetWindowLongPtrW(hwnd, GWL_STYLE, style & !LVS_SINGLESEL);
        let mut clear: LVITEMW = std::mem::zeroed();
        clear.stateMask = 0x2; // LVIS_SELECTED
        clear.state = 0;
        SendMessageW(
            hwnd,
            LVM_SETITEMSTATE,
            usize::MAX,
            &clear as *const LVITEMW as isize,
        );
        for &row in rows {
            let mut item: LVITEMW = std::mem::zeroed();
            item.stateMask = 0x2;
            item.state = 0x2;
            SendMessageW(
                hwnd,
                LVM_SETITEMSTATE,
                row,
                &item as *const LVITEMW as isize,
            );
        }
        SetWindowLongPtrW(hwnd, GWL_STYLE, style);
    }
    assert_eq!(
        ql.form.listview_selected_rows("$QPICKLIST1"),
        rows,
        "programmatic multi-selection"
    );
}

fn editor_dirs(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().is_dir())
                .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

#[test]
fn quickload_expands_product_folders_tags_and_list_cache() {
    reset_quickload_memory();
    let dir = tempfile::tempdir().unwrap();
    let texts = texts(dir.path());
    let _files = editor_files(dir.path());
    let mut resources = Resources::default();
    // Sandbox root for the Global Search `_gFilterObjects/xml.list` write.
    resources.workspace_root = Some(dir.path().to_path_buf());
    let env = env(&resources, &texts);
    let mut ql = open(dir.path(), "#_pProducts", 1, 0, &texts);
    // QREFRESHLIST: `_pProducts*` folders except `_pProductsAll`, sorted, tags
    // 1..n; tag 1 = Basics (2 items: Fish, Soap sorted by name).
    assert_eq!(ql.folders, vec!["_pProductsBasics", "_pProductsLuxury"]);
    assert_eq!(ql.folder_labels, vec!["Basics", "Luxury"]);
    assert!(!ql.topmenu, "explicit # filter hides category buttons");
    assert_eq!(ql.items.len(), 2);
    assert_eq!(ql.items[0].guid, "1010200");
    assert_eq!(ql.items[0].name, "Fish");
    assert_eq!(ql.items[1].guid, "1010203");
    assert_eq!(ql.items[1].name, "Soap");
    assert_eq!(ql.form.listview_count("$QPICKLIST1"), 2);
    assert_eq!(ql.form.text("$QLCOUNT"), "2 Objects");
    assert_eq!(ql.form.text("$QL_BTN[0]"), "All");
    assert_eq!(ql.form.text("$QL_BTN[1]"), "Basics");
    assert_eq!(ql.form.text("$QL_BTN[2]"), "Luxury");
    assert!(ql.form.is_visible_var("$QL_BTN[2]"));
    // Category buttons exist but are hidden when TOPMENU=0.
    assert!(!ql.form.is_visible_var("$QLCATBTNS[0]"));

    // Tag 2 -> Luxury folder (Champagne).
    assert!(!click(&mut ql, "$QL_BTN[2]", &env));
    assert_eq!(ql.tag, 2);
    assert_eq!(ql.items.len(), 1);
    assert_eq!(ql.items[0].name, "Champagne");
    assert_eq!(ql.form.text("$QLCOUNT"), "1 Objects");

    // Tag 0 = "All": union of every folder (deduplicated, sorted).
    assert!(!click(&mut ql, "$QL_BTN[0]", &env));
    assert_eq!(ql.tag, 0);
    assert_eq!(ql.items.len(), 3);
    let names: Vec<&str> = ql.items.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(names, vec!["Champagne", "Fish", "Soap"]);

    // Local Search filters the current list by name or GUID (QUICKLOAD 46740-46790).
    ql.search = "soap".to_owned();
    ql.refresh(&env);
    assert_eq!(ql.items.len(), 1);
    assert_eq!(ql.items[0].guid, "1010203");
    assert_eq!(ql.form.text("$QLCOUNT"), "1 Objects");
    ql.search = "1010002".to_owned();
    ql.refresh(&env);
    assert_eq!(ql.items.len(), 1);
    assert_eq!(ql.items[0].name, "Champagne");
    // BTCLEAR resets the search and the list.
    assert!(!click(&mut ql, "$BTCLEAR", &env));
    assert!(ql.search.is_empty());
    assert_eq!(ql.items.len(), 3);

    // Search mode defaults to Global Search ($G_QUICK_SEARCH_MODE = 1,
    // 39698; live dumps r74/r87b/r91 show "Global Search"/"Globale Suche").
    // First toggle -> Local Search, second toggle -> Global Search.
    assert!(ql.global_search);
    assert_eq!(ql.form.text("$BTSEARCHMODE"), "Global Search");
    assert!(!click(&mut ql, "$BTSEARCHMODE", &env));
    assert!(!ql.global_search);
    assert_eq!(ql.form.text("$BTSEARCHMODE"), "Local Search");
    assert!(!click(&mut ql, "$BTSEARCHMODE", &env));
    assert!(ql.global_search);
    assert_eq!(ql.form.text("$BTSEARCHMODE"), "Global Search");

    // Count button toggles $G_HIDE_UNSUPPORTED (yellow); with no catalog all
    // cache items count as supported, so the list stays the same.
    assert!(!click(&mut ql, "$QLCOUNT", &env));
    assert!(ql.hide_unsupported);
    assert_eq!(ql.items.len(), 3);
    assert!(!click(&mut ql, "$QLCOUNT", &env));
    assert!(!ql.hide_unsupported);

    // Unknown category cache (#_tFarms without folders) yields an empty list.
    assert!(!click(&mut ql, "$QLCATBTNS[1]", &env));
    assert_eq!(ql.category, 1);
    assert_eq!(ql.items.len(), 0);
    assert_eq!(ql.form.text("$QLCOUNT"), "0 Objects");
}

#[test]
fn quickload_ok_cancel_double_click_and_warehouse_mode() {
    reset_quickload_memory();
    let dir = tempfile::tempdir().unwrap();
    let texts = texts(dir.path());
    let _files = editor_files(dir.path());
    let resources = Resources::default();
    let env = env(&resources, &texts);

    // OK returns the selected GUID (MODE=0). Default selection is row 0.
    let mut ql = open(dir.path(), "#_pProducts", 1, 0, &texts);
    assert_eq!(ql.selected_guid.as_deref(), Some("1010200"));
    assert!(click(&mut ql, "$OK", &env));
    assert!(ql.done && ql.accepted);
    assert_eq!(ql.result.as_ref().map(|r| r.text.as_str()), Some("1010200"));

    // Select row 1 (Soap) and double-click the ListView -> accept that row.
    let mut ql = open(dir.path(), "#_pProducts", 1, 0, &texts);
    ql.form.listview_select("$QPICKLIST1", 1);
    let env2 = QuickLoadEnv {
        resources: &resources,
        loaded: None,
        texts: &texts,
    };
    // Selection notification updates the selected GUID.
    let list_id = ql.form.control_id_for_var("$QPICKLIST1").unwrap();
    let window = ql.form.hwnd as isize;
    ql.handle_event(
        UiEvent::Notify {
            window,
            id: list_id,
            code: (-101i32) as u32, // LVN_ITEMCHANGED
        },
        &env2,
    );
    assert_eq!(ql.selected_guid.as_deref(), Some("1010203"));
    assert!(ql.handle_event(
        UiEvent::Notify {
            window,
            id: list_id,
            code: (-3i32) as u32, // NM_DBLCLK
        },
        &env2,
    ));
    assert_eq!(ql.result.as_ref().map(|r| r.text.as_str()), Some("1010203"));

    // Cancel closes without a result.
    let mut ql = open(dir.path(), "#_pProducts", 1, 0, &texts);
    assert!(click(&mut ql, "$CANCEL", &env));
    assert!(ql.done && !ql.accepted && ql.result.is_none());

    // Escape with an empty search cancels; Enter accepts.
    let mut ql = open(dir.path(), "#_pProducts", 1, 0, &texts);
    assert!(ql.handle_event(
        UiEvent::Key {
            vk: 0x1B,
            ctrl: false,
            window: 0,
        },
        &env
    ));
    assert!(!ql.accepted);
    let mut ql = open(dir.path(), "#_pProducts", 1, 0, &texts);
    assert!(ql.handle_event(
        UiEvent::Key {
            vk: 0x0D,
            ctrl: false,
            window: 0,
        },
        &env
    ));
    assert!(ql.accepted);
    assert_eq!(ql.result.as_ref().map(|r| r.text.as_str()), Some("1010200"));

    // Warehouse list Add: QUICKLOAD("Choose", "_lListModerate;...", -1, 1)
    // returns "name->guid" (MODE=1).
    let mut ql = open(dir.path(), "_lListModerate", -1, 1, &texts);
    assert_eq!(ql.folders, vec!["_lListModerate"]);
    assert_eq!(ql.folder_labels, vec!["Moderate"]);
    assert_eq!(ql.tag, 1, "-1 resolves to the first list");
    assert_eq!(ql.items.len(), 1);
    assert_eq!(ql.items[0].name, "All Goods");
    assert!(click(&mut ql, "$OK", &env));
    assert_eq!(
        ql.result.as_ref().map(|r| r.text.as_str()),
        Some("All Goods->501954")
    );

    // Expedition bonus picker: QUICKLOAD("", "#_lExpedition", 0, 0).
    let mut ql = open(dir.path(), "#_lExpedition", 0, 0, &texts);
    assert_eq!(ql.folders, vec!["_lExpeditionAbilities"]);
    let names: Vec<&str> = ql.items.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(names, vec!["Jack of All Traits", "Medicine"]);
    // Select "Medicine" (row 1) and accept.
    ql.form.listview_select("$QPICKLIST1", 1);
    assert!(click(&mut ql, "$OK", &env));
    assert_eq!(ql.result.as_ref().map(|r| r.text.as_str()), Some("3924"));
}

#[test]
fn quickload_topmenu_import_shows_categories_and_starts_at_tag_2() {
    reset_quickload_memory();
    let dir = tempfile::tempdir().unwrap();
    let texts = texts(dir.path());
    let _files = editor_files(dir.path());
    let resources = Resources::default();
    let env = env(&resources, &texts);
    // IMPORTOBJECT: QUICKLOAD("", "*", 2, 0, $PARENT) -> #_pProducts, TOPMENU=1,
    // tag 2 -> second folder (Luxury) -> Champagne.
    let mut ql = open(dir.path(), "*", 2, 0, &texts);
    assert!(ql.topmenu);
    assert_eq!(ql.category, 0);
    assert_eq!(ql.folders, vec!["_pProductsBasics", "_pProductsLuxury"]);
    assert!(ql.form.is_visible_var("$QLCATBTNS[0]"));
    assert!(ql.form.is_visible_var("$QLCATBTNS[5]"));
    assert_eq!(ql.tag, 2);
    assert_eq!(ql.items.len(), 1);
    assert_eq!(ql.items[0].name, "Champagne");
    // Window geometry: 780x640, framed by the original CREATEWINDOW pictures.
    let mut rect = windows_sys::Win32::Foundation::RECT::default();
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(ql.form.hwnd, &mut rect);
    }
    assert_eq!((rect.right - rect.left, rect.bottom - rect.top), (780, 640));
    // 43 native children (8 chrome + 6 categories + list + shade + title +
    // icon + 12 tag buttons + count + OK + Cancel + 3 mod buttons + 6 bottom).
    let children = modtool_gui::native::inspect::children(ql.form.hwnd);
    let list_children = children
        .iter()
        .filter(|c| c.class == "SysListView32")
        .count();
    assert_eq!(list_children, 1);
    assert_eq!(ql.form.text("$QTOP"), "Choose Object");
    assert_eq!(ql.form.text("$OK"), "OK");
    assert_eq!(ql.form.text("$CANCEL"), "Cancel");
    assert_eq!(ql.form.text("$BTSEARCHMODE"), "Global Search");
    assert!(!click(&mut ql, "$QLCATBTNS[2]", &env));
    assert_eq!(ql.category, 2);
    assert_eq!(ql.form.text("$QLCOUNT"), "0 Objects");
}

#[test]
fn quickload_f_keys_categories_and_model_viewer_toggle() {
    reset_quickload_memory();
    let dir = tempfile::tempdir().unwrap();
    let texts = texts(dir.path());
    let _files = editor_files(dir.path());
    let resources = Resources::discover(None, None, None, None, None);
    let env = env(&resources, &texts);

    // F1-F6 map to $QLCATBTNS[0..5] (CHECKKEYBOARD 52147-52163): F1 Products,
    // F2 Farms, F3 Factories, F4 Items, F5 Vehicles, F6 Public. Category
    // clicks store the current tag in $DEFCATELEMARR[$LASTCAT] and reload with
    // $DEFCATELEMARR[$T] (46669-46685), so F1 on the current Products
    // category keeps the current tag (2 = Luxury -> Champagne).
    let mut ql = open_with(dir.path(), "*", 2, 0, &texts, &resources);
    assert_eq!(ql.category, 0);
    assert_eq!(ql.items.len(), 1, "tag 2 = Luxury -> Champagne");
    assert!(!ql.handle_event(key_event(F1), &env));
    assert_eq!(ql.category, 0);
    assert_eq!(ql.tag, 2);
    assert_eq!(ql.items.len(), 1);
    assert_eq!(quickload_memory().category_tags[0], 2);
    // First Farms/Factories/Items/Vehicles/Public clicks use the source
    // defaults [3, 1, 1, 5, 3, 7]; with no such folders in the fixture the
    // port clamps out-of-range tags to All.
    for (vk, category) in [(F2, 1usize), (F3, 2), (F4, 3), (F5, 4), (F6, 5)] {
        assert!(!ql.handle_event(key_event(vk), &env));
        assert_eq!(ql.category, category, "vk {vk:#x}");
        assert_eq!(ql.tag, 0);
        assert_eq!(ql.items.len(), 0);
        assert_eq!(ql.form.text("$QLCOUNT"), "0 Objects");
    }
    assert!(!ql.handle_event(key_event(F1), &env));
    assert_eq!(ql.category, 0);
    assert_eq!(ql.tag, 2);
    assert_eq!(ql.items.len(), 1);

    // F7 toggles the native in-process ModelViewer for the selected item.
    // Reset the per-thread tag memory so the explicit tag 1 (Basics -> Fish)
    // is not overridden by the remembered tag 2 recorded above.
    reset_quickload_memory();
    let mut ql = open_with(dir.path(), "#_pProducts", 1, 0, &texts, &resources);
    assert_eq!(ql.selected_guid.as_deref(), Some("1010200"));
    let button = ql
        .form
        .hwnd_by_var("$Q_TOGGLE_MODEL")
        .expect("model toggle button");
    let off_image = unsafe { SendMessageW(button, BMP_GETIMAGE, 0, 0) };
    assert_ne!(off_image, 0, "initial disabled bitmap is loaded");
    assert_eq!(ql.toggle_model_button_image(), "bt_modelview_d.bmp");
    assert!(!ql.model_viewer_active());
    assert!(!ql.handle_event(key_event(F7), &env));
    assert!(!ql.done);
    assert!(ql.model_viewer_active());
    assert_eq!(ql.toggle_model_button_image(), "bt_modelview.bmp");
    let viewer_hwnd = {
        let viewer = ql.model_viewer.as_ref().expect("model viewer open");
        assert!(viewer.is_visible());
        assert_eq!(viewer.model_guid, "1010200");
        assert_eq!(viewer.model_name, "Fish");
        viewer.hwnd()
    };
    let on_image = unsafe { SendMessageW(button, BMP_GETIMAGE, 0, 0) };
    assert_ne!(on_image, 0);
    assert_ne!(on_image, off_image, "button bitmap switches to active");
    // F7 again closes the viewer.
    assert!(!ql.handle_event(key_event(F7), &env));
    assert!(!ql.model_viewer_active());
    assert!(ql.model_viewer.is_none());
    assert_eq!(unsafe { IsWindow(viewer_hwnd) }, 0);
    assert_eq!(ql.toggle_model_button_image(), "bt_modelview_d.bmp");
    let off_again = unsafe { SendMessageW(button, BMP_GETIMAGE, 0, 0) };
    assert_ne!(off_again, 0);
    assert_ne!(off_again, on_image);

    // $Q_TOGGLE_MODEL click opens; a Close event addressed to the viewer
    // window is forwarded and does not finish QuickLoad.
    assert!(!click(&mut ql, "$Q_TOGGLE_MODEL", &env));
    assert!(ql.model_viewer_active());
    let viewer_hwnd = ql.model_viewer.as_ref().expect("viewer").hwnd();
    assert!(!ql.handle_event(
        UiEvent::Close {
            window: viewer_hwnd as isize,
        },
        &env
    ));
    assert!(ql.model_viewer.is_none());
    assert!(!ql.done);
    assert_eq!(ql.toggle_model_button_image(), "bt_modelview_d.bmp");

    // Cancel closes an open viewer together with QuickLoad.
    assert!(!click(&mut ql, "$Q_TOGGLE_MODEL", &env));
    let viewer_hwnd = ql.model_viewer.as_ref().expect("viewer").hwnd();
    assert!(click(&mut ql, "$CANCEL", &env));
    assert!(ql.done && !ql.accepted);
    assert!(ql.model_viewer.is_none());
    assert_eq!(unsafe { IsWindow(viewer_hwnd) }, 0);

    // Dropping QuickLoad closes a still-open viewer.
    let mut ql = open_with(dir.path(), "#_pProducts", 1, 0, &texts, &resources);
    assert!(!ql.handle_event(key_event(F7), &env));
    let viewer_hwnd = ql.model_viewer.as_ref().expect("viewer").hwnd();
    drop(ql);
    assert_eq!(unsafe { IsWindow(viewer_hwnd) }, 0);
}

#[test]
fn quickload_btsearch_opens_native_filterxml_and_returns_results() {
    reset_quickload_memory();
    let dir = tempfile::tempdir().unwrap();
    let texts = texts(dir.path());
    let _files = editor_files(dir.path());
    let mut resources = Resources::discover(None, None, None, None, None);
    resources.workspace_root = Some(dir.path().to_path_buf());
    // Pre-create the writable F54 preset copies used by $BTSEARCH.
    let work = quickload_work_root(&resources);
    let preset_dir = work.join("filterxml");
    fs::create_dir_all(&preset_dir).unwrap();
    let presets = ";Product\nStorageLevel;StorageLevel;text\n;Item\nG;G;bool\n";
    fs::write(preset_dir.join("filter_all.txt"), presets).unwrap();
    fs::write(preset_dir.join("filter_all.Backup"), presets).unwrap();
    let env = env(&resources, &texts);

    // Cancel in F54 closes QuickLoad with no result (`FILTERXML()` 0 -> "").
    let mut ql = open_with(dir.path(), "#_pProducts", 1, 0, &texts, &resources);
    // An open model viewer is closed before the search dialog opens.
    assert!(!ql.handle_event(key_event(F7), &env));
    let viewer_hwnd = ql.model_viewer.as_ref().expect("viewer").hwnd();
    let ql_hwnd = ql.form.hwnd;
    let ql_raw = ql_hwnd as isize;
    let driver = std::thread::spawn(move || {
        let ql_hwnd = ql_raw as HWND;
        let dialog = wait_modal_dialog(ql_hwnd);
        assert_eq!(unsafe { IsWindowEnabled(ql_hwnd) }, 0);
        let cancel = unsafe { GetDlgItem(dialog, 1010) }; // $BTCANCEL (FX-10)
        assert!(!cancel.is_null(), "F54 Cancel button exists");
        unsafe {
            SendMessageW(cancel, BM_CLICK, 0, 0);
        }
    });
    let finished = click(&mut ql, "$BTSEARCH", &env);
    driver.join().unwrap();
    assert!(finished);
    assert!(ql.done && !ql.accepted && ql.result.is_none());
    assert!(ql.model_viewer.is_none());
    assert_eq!(unsafe { IsWindow(viewer_hwnd) }, 0);
    assert_eq!(unsafe { IsWindowEnabled(ql_hwnd) }, 1, "parent re-enabled");
    assert!(
        ql.notices
            .iter()
            .all(|notice| !notice.contains("not ported")),
        "no not-ported notice: {:?}",
        ql.notices
    );

    // $BTQUICK (Import) in F54 closes QuickLoad with no result; no notice box.
    let mut ql = open_with(dir.path(), "#_pProducts", 1, 0, &texts, &resources);
    let ql_hwnd = ql.form.hwnd;
    let ql_raw = ql_hwnd as isize;
    let driver = std::thread::spawn(move || {
        let dialog = wait_modal_dialog(ql_raw as HWND);
        let quick = unsafe { GetDlgItem(dialog, 1012) }; // $BTQUICK (FX-12)
        assert!(!quick.is_null(), "F54 Import arrow exists");
        unsafe {
            SendMessageW(quick, BM_CLICK, 0, 0);
        }
    });
    let finished = click(&mut ql, "$BTSEARCH", &env);
    driver.join().unwrap();
    assert!(finished);
    assert!(ql.done && !ql.accepted && ql.result.is_none());
    assert!(ql.notices.is_empty());
    assert_eq!(unsafe { IsWindowEnabled(ql_hwnd) }, 1);
}

#[test]
fn quickload_delete_selected_mod_in_sandbox_and_guards_shipped_tree() {
    reset_quickload_memory();
    let dir = tempfile::tempdir().unwrap();
    let texts = texts(dir.path());
    let mut resources = Resources::discover(None, None, None, None, None);
    resources.workspace_root = Some(dir.path().to_path_buf());
    let work = quickload_work_root(&resources);
    let sandbox_editor = work.join("EditorFiles");
    let new_mods = work.join("new_mods");
    let anno_mods = modtool_gui::paths::game_mods_dir(&resources);

    // Sandbox library: Basics (original Fish) + MODs (mod GUID 1500000099).
    fs::create_dir_all(sandbox_editor.join("_pProductsBasics")).unwrap();
    fs::create_dir_all(sandbox_editor.join("_pProductsMODs")).unwrap();
    fs::write(
        sandbox_editor.join("_pProductsBasics/xml.list"),
        "1010200 [Fische].xml\n",
    )
    .unwrap();
    fs::write(
        sandbox_editor.join("_pProductsMODs/xml.list"),
        "1500000099 [TestMod].xml\n",
    )
    .unwrap();
    let mod_wrapper = sandbox_editor.join("1500000099 [TestMod_MOD].xml");
    let original_wrapper = sandbox_editor.join("1500000099 [TestMod].xml");
    let other_wrapper = sandbox_editor.join("1500000100 [Other_MOD].xml");
    fs::write(&mod_wrapper, mod_assets_xml("1500000099")).unwrap();
    fs::write(&original_wrapper, mod_assets_xml("1500000099")).unwrap();
    fs::write(&other_wrapper, mod_assets_xml("1500000100")).unwrap();

    // Read-only decoy outside the sandbox: must never be touched.
    let decoy_editor = dir.path().join("shipped-like/EditorFiles");
    fs::create_dir_all(&decoy_editor).unwrap();
    let decoy_wrapper = decoy_editor.join("1500000099 [TestMod_MOD].xml");
    fs::write(&decoy_wrapper, mod_assets_xml("1500000099")).unwrap();
    resources.editor_files = Some(decoy_editor.clone());
    resources.modtool_dir = Some(dir.path().join("shipped-like"));

    // Sandbox mod folders: new_mods/TestModFolder + mods/TestModFolder (MODFIND
    // matches the first Standard/GUID) and a BuildMenu mod removed by
    // mod_delete(from_anno = true).
    let assets_rel = "data/config/export/main/asset/assets.xml";
    for root in [&new_mods, &anno_mods] {
        let folder = root.join("TestModFolder");
        fs::create_dir_all(folder.join("data/config/export/main/asset")).unwrap();
        fs::write(folder.join(assets_rel), mod_assets_xml("1500000099")).unwrap();
    }
    let build_menu_mod = anno_mods.join("BuildMenuMod");
    fs::create_dir_all(build_menu_mod.join("data/config/export/main/asset")).unwrap();
    fs::write(
        build_menu_mod.join("modtool.tag"),
        "BuildMenuMod\nBuildMenu\n",
    )
    .unwrap();
    fs::write(
        build_menu_mod.join(assets_rel),
        mod_assets_xml("1500000099"),
    )
    .unwrap();

    let env = env(&resources, &texts);
    let mut ql = open_files(&sandbox_editor, "#_pProducts", 2, 0, &texts, &resources);
    assert_eq!(ql.items.len(), 1);
    assert_eq!(ql.items[0].guid, "1500000099");
    assert!(ql.items[0].is_mod);
    assert!(ql.items[0].name.contains("(MOD)"));
    ql.suppress_dialogs = true;

    // Cancel keeps all files and records the question.
    ql.queued_confirm = Some(false);
    assert!(!click(&mut ql, "$Q_BT_DELETE_SELECTED", &env));
    assert!(mod_wrapper.is_file());
    assert!(
        ql.last_question
            .as_deref()
            .is_some_and(|q| q.contains("Really delete mod from library?")),
        "{:?}",
        ql.last_question
    );

    // Library-only delete removes the sandbox *_MOD].xml wrapper, not original
    // wrappers, other GUIDs, mod folders or the decoy outside the sandbox.
    ql.queued_confirm = Some(true);
    assert!(!click(&mut ql, "$Q_BT_DELETE_SELECTED", &env));
    assert!(!mod_wrapper.exists(), "sandbox MOD wrapper deleted");
    assert!(original_wrapper.is_file(), "original wrapper kept");
    assert!(other_wrapper.is_file(), "other GUID wrapper kept");
    assert!(decoy_wrapper.is_file(), "shipped-like decoy untouched");
    assert!(
        new_mods.join("TestModFolder").is_dir(),
        "library-only keeps mods"
    );
    assert!(anno_mods.join("TestModFolder").is_dir());
    assert!(build_menu_mod.is_dir());
    assert_eq!(unsafe { IsWindowEnabled(ql.form.hwnd) }, 1);
    assert!(!ql.done);

    // Second library-only delete finds nothing -> "No mods found.".
    ql.notices.clear();
    ql.queued_confirm = Some(true);
    assert!(!click(&mut ql, "$Q_BT_DELETE_SELECTED", &env));
    assert!(
        ql.notices.iter().any(|notice| notice == "No mods found."),
        "{:?}",
        ql.notices
    );

    // Originals cannot be deleted.
    assert!(!click(&mut ql, "$QL_BTN[1]", &env));
    assert_eq!(ql.selected_guid.as_deref(), Some("1010200"));
    ql.notices.clear();
    assert!(!click(&mut ql, "$Q_BT_DELETE_SELECTED", &env));
    assert!(
        ql.notices
            .iter()
            .any(|notice| notice == "You cannot delete originals."),
        "{:?}",
        ql.notices
    );

    // WITH_MOD: restore the wrapper, switch back to the MOD row and delete
    // wrappers + new_mods + mods folders (MODFIND + mod_delete from_anno).
    fs::write(&mod_wrapper, mod_assets_xml("1500000099")).unwrap();
    assert!(!click(&mut ql, "$QL_BTN[2]", &env));
    assert_eq!(ql.selected_guid.as_deref(), Some("1500000099"));
    ql.notices.clear();
    ql.queued_confirm = Some(true);
    assert!(!click(&mut ql, "$Q_BT_DELETE_SELECTED_WITH_MOD", &env));
    assert!(!mod_wrapper.exists(), "sandbox MOD wrapper deleted");
    assert!(
        !new_mods.join("TestModFolder").exists(),
        "new_mods folder deleted"
    );
    assert!(
        !anno_mods.join("TestModFolder").exists(),
        "anno mods folder deleted"
    );
    assert!(
        !build_menu_mod.exists(),
        "BuildMenu mod deleted via mod_delete"
    );
    assert!(
        decoy_wrapper.is_file(),
        "shipped-like decoy still untouched"
    );
    assert!(original_wrapper.is_file());
    assert!(
        ql.last_question
            .as_deref()
            .is_some_and(|q| q.contains("Really delete mod AND folders?")),
        "{:?}",
        ql.last_question
    );
    assert!(
        ql.notices.iter().any(|notice| notice == "Success."),
        "{:?}",
        ql.notices
    );
    assert!(
        ql.notices
            .iter()
            .all(|notice| !notice.contains("not ported")),
        "{:?}",
        ql.notices
    );
}

#[test]
fn pick_quickload_blocking_helper_accept_cancel_empty_and_initial() {
    reset_quickload_memory();
    let dir = tempfile::tempdir().unwrap();
    let texts = texts(dir.path());
    let files = editor_files(dir.path());
    let resources = Resources::default();
    let parent = make_parent("quickload-pick-parent");
    let parent_hwnd = parent.hwnd;

    // ImportObject ("*", tag 2) accept returns the selected item's GUID.
    let dialog_hwnd = Cell::new(0isize);
    let result = pick_import_object_with(
        parent_hwnd,
        Lang::English,
        &resources,
        Some(&files),
        None,
        &texts,
        |ql, env| {
            assert_eq!(
                unsafe { IsWindowEnabled(parent_hwnd) },
                0,
                "parent disabled"
            );
            dialog_hwnd.set(ql.form.hwnd as isize);
            assert!(ql.topmenu);
            assert_eq!(ql.folders, vec!["_pProductsBasics", "_pProductsLuxury"]);
            assert_eq!(ql.tag, 2);
            assert_eq!(ql.items.len(), 1);
            assert_eq!(ql.items[0].guid, "1010002");
            assert_eq!(ql.selected_guid.as_deref(), Some("1010002"));
            let window = ql.form.hwnd as isize;
            ql.handle_event(
                UiEvent::Key {
                    vk: VK_RETURN,
                    ctrl: false,
                    window,
                },
                env,
            );
            true
        },
    )
    .expect("picker opens");
    assert_eq!(result.as_deref(), Some("1010002"));
    assert_eq!(
        unsafe { IsWindowEnabled(parent_hwnd) },
        1,
        "parent re-enabled after accept"
    );
    assert_eq!(unsafe { IsWindow(dialog_hwnd.get() as HWND) }, 0);

    // Cancel via $CANCEL returns Ok(None) and re-enables the parent.
    let dialog_hwnd = Cell::new(0isize);
    let result = pick_quickload_with(
        parent_hwnd,
        Lang::English,
        &resources,
        Some(&files),
        None,
        &texts,
        "#_pProducts",
        1,
        0,
        "",
        |ql, env| {
            assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 0);
            dialog_hwnd.set(ql.form.hwnd as isize);
            let id = ql.form.control_id_for_var("$CANCEL").expect("$CANCEL");
            let window = ql.form.hwnd as isize;
            ql.handle_event(
                UiEvent::Command {
                    window,
                    id,
                    code: 0,
                },
                env,
            );
            true
        },
    )
    .expect("picker opens");
    assert!(result.is_none(), "{result:?}");
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 1);
    assert_eq!(unsafe { IsWindow(dialog_hwnd.get() as HWND) }, 0);

    // Empty category: the dialog stays open (no auto-cancel), the seam closes
    // it quickly via Esc.
    let started = Instant::now();
    let result = pick_quickload_with(
        parent_hwnd,
        Lang::English,
        &resources,
        Some(&files),
        None,
        &texts,
        "#_tFarms",
        0,
        0,
        "",
        |ql, env| {
            assert!(ql.items.is_empty());
            assert_eq!(ql.form.text("$QLCOUNT"), "0 Objects");
            assert!(!ql.done);
            assert!(ql.form.is_visible());
            let window = ql.form.hwnd as isize;
            ql.handle_event(
                UiEvent::Key {
                    vk: VK_ESCAPE,
                    ctrl: false,
                    window,
                },
                env,
            );
            true
        },
    )
    .expect("picker opens");
    assert!(result.is_none(), "{result:?}");
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 1);

    // `initial` preselects by GUID or display name after the first refresh.
    // Reset the tag memory so tag 0 (All) is used instead of the remembered
    // tag 2 from the ImportObject picker above.
    reset_quickload_memory();
    let result = pick_quickload_with(
        parent_hwnd,
        Lang::English,
        &resources,
        Some(&files),
        None,
        &texts,
        "#_pProducts",
        0,
        0,
        "Soap",
        |ql, env| {
            assert_eq!(ql.selected_guid.as_deref(), Some("1010203"));
            assert_eq!(ql.form.listview_selected("$QPICKLIST1"), Some(2));
            let window = ql.form.hwnd as isize;
            ql.handle_event(
                UiEvent::Key {
                    vk: VK_RETURN,
                    ctrl: false,
                    window,
                },
                env,
            );
            true
        },
    )
    .expect("picker opens");
    assert_eq!(result.as_deref(), Some("1010203"));
    let result = pick_quickload_with(
        parent_hwnd,
        Lang::English,
        &resources,
        Some(&files),
        None,
        &texts,
        "_lListModerate",
        -1,
        1,
        "501954",
        |ql, env| {
            assert_eq!(ql.selected_guid.as_deref(), Some("501954"));
            let window = ql.form.hwnd as isize;
            ql.handle_event(
                UiEvent::Key {
                    vk: VK_RETURN,
                    ctrl: false,
                    window,
                },
                env,
            );
            true
        },
    )
    .expect("picker opens");
    assert_eq!(result.as_deref(), Some("All Goods->501954"));
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 1);
    drop(parent);
}

#[test]
fn quickload_create_list_writes_selected_rows_to_sandbox() {
    reset_quickload_memory();
    let dir = tempfile::tempdir().unwrap();
    let texts = texts(dir.path());
    let files = editor_files(dir.path());
    // Add a numeric MOD row, a non-numeric GUID row and a zero GUID row.
    fs::write(
        files.join("_pProductsBasics/xml.list"),
        "1010200 [Fische].xml\n1010203 [Seife].xml\nBAD [Weird].xml\n\
         1400000100 [Test Item].xml\n0 [Zero].xml\n",
    )
    .unwrap();
    let mut resources = Resources::default();
    resources.workspace_root = Some(dir.path().to_path_buf());
    let env = env(&resources, &texts);
    let work = quickload_work_root(&resources);
    let work_editor = work.join("EditorFiles");
    let shipped =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool/EditorFiles");
    let shipped_before = editor_dirs(&shipped);
    assert_ne!(
        work_editor
            .canonicalize()
            .unwrap_or_else(|_| work_editor.clone()),
        shipped.canonicalize().unwrap_or_else(|_| shipped.clone())
    );

    let mut ql = open(dir.path(), "#_pProducts", 0, 0, &texts);
    let rows: Vec<(&str, &str)> = ql
        .items
        .iter()
        .map(|item| (item.guid.as_str(), item.name.as_str()))
        .collect();
    assert_eq!(
        rows,
        vec![
            ("1010002", "Champagne"),
            ("1010200", "Fish"),
            ("1010203", "Soap"),
            ("1400000100", "Test Item (MOD)"),
            ("BAD", "Weird"),
            ("0", "Zero"),
        ]
    );
    ql.suppress_dialogs = true;

    // Selection order = row order: numeric Fish, numeric MOD Test Item and
    // the non-numeric and zero GUID rows are skipped. The prompt name is
    // trimmed; the list lands in the sandbox work root with CRLF lines.
    select_rows(&ql, &[1, 3, 4, 5]);
    ql.queued_list_name = Some(Some("  My List  ".to_owned()));
    assert!(!click(&mut ql, "$Q_BT_CREATE_LIST", &env));
    assert!(ql.queued_list_name.is_none(), "prompt seam consumed");
    let list_file = work_editor.join("_lMy List/xml.list");
    assert_eq!(
        fs::read(&list_file).unwrap(),
        b"1010200 [Fish].xml\r\n1400000100 [Test Item (MOD)].xml\r\n"
    );
    assert_eq!(ql.last_notice.as_deref(), Some("Success."));
    assert_eq!(
        ql.notices
            .iter()
            .filter(|notice| *notice == "Success.")
            .count(),
        1
    );

    // Non-ASCII list names are kept; a single numeric row works too.
    select_rows(&ql, &[1]);
    ql.queued_list_name = Some(Some("Übung-日本".to_owned()));
    ql.notices.clear();
    assert!(!click(&mut ql, "$Q_BT_CREATE_LIST", &env));
    assert_eq!(
        fs::read(work_editor.join("_lÜbung-日本/xml.list")).unwrap(),
        b"1010200 [Fish].xml\r\n"
    );
    assert_eq!(ql.last_notice.as_deref(), Some("Success."));

    // All selected rows filtered out by Int(GUID) > 0: folder is created
    // with an empty xml.list (legacy left the folder without the file).
    select_rows(&ql, &[4]);
    ql.queued_list_name = Some(Some("OnlyBad".to_owned()));
    assert!(!click(&mut ql, "$Q_BT_CREATE_LIST", &env));
    assert_eq!(
        fs::read(work_editor.join("_lOnlyBad/xml.list")).unwrap(),
        b""
    );

    // Empty selection: no prompt consumed, no folder, "No items selected.".
    let dirs_before = editor_dirs(&work_editor);
    select_rows(&ql, &[]);
    ql.queued_list_name = Some(Some("Should Not Use".to_owned()));
    ql.notices.clear();
    assert!(!click(&mut ql, "$Q_BT_CREATE_LIST", &env));
    assert!(
        ql.queued_list_name.is_some(),
        "empty selection must not open the prompt"
    );
    assert_eq!(ql.last_notice.as_deref(), Some("No items selected."));
    assert_eq!(editor_dirs(&work_editor), dirs_before);
    assert!(!work_editor.join("_lShould Not Use").exists());

    // Cancelled prompt: seam consumed, nothing written, no notice.
    select_rows(&ql, &[0]);
    ql.queued_list_name = Some(None);
    ql.notices.clear();
    assert!(!click(&mut ql, "$Q_BT_CREATE_LIST", &env));
    assert!(ql.queued_list_name.is_none());
    assert!(ql.notices.is_empty(), "{:?}", ql.notices);
    assert_eq!(editor_dirs(&work_editor), dirs_before);

    // Invalid names are rejected before touching the filesystem.
    for bad in [
        "",
        "   ",
        ".",
        "..",
        "a/../b",
        "sub/list",
        "sub\\list",
        "a:b",
        "CON",
        "lpt1.txt",
        "trailing.",
        "bad\x01name",
        &"x".repeat(201),
    ] {
        ql.queued_list_name = Some(Some(bad.to_owned()));
        ql.notices.clear();
        assert!(!click(&mut ql, "$Q_BT_CREATE_LIST", &env));
        assert!(ql.queued_list_name.is_none(), "seam consumed for {bad:?}");
        assert!(
            ql.last_notice.as_deref().is_some_and(
                |notice| notice.starts_with("Could not create list: invalid list name")
            ),
            "{bad:?} -> {:?}",
            ql.last_notice
        );
        assert_eq!(editor_dirs(&work_editor), dirs_before, "{bad:?}");
    }

    // The shipped reference tree was never touched.
    assert_eq!(editor_dirs(&shipped), shipped_before);
    assert!(!shipped.join("_lMy List").exists());
    drop(ql);
}

#[test]
fn quickload_preview_embeds_strip_in_widened_dialog_and_closes() {
    reset_quickload_memory();
    let dir = tempfile::tempdir().unwrap();
    let (files, resources, texts) = preview_fixture(dir.path());
    let env = env(&resources, &texts);
    let mut ql = open_files(&files, "#_pProducts", 1, 0, &texts, &resources);
    assert!(!ql.show_preview);
    assert_eq!(ql.items.len(), 3);
    assert_eq!(ql.selected_guid.as_deref(), Some("1500000999"));
    assert!(!ql.quick_preview_visible());
    assert!(ql.preview_hwnd().is_none());
    assert_eq!(window_rect(ql.form.hwnd).2, 780);
    assert_eq!(window_rect(ql.form.hwnd).3, 640);
    assert!(
        ql.form.hwnd_by_var("$QP_NAME").is_none(),
        "no preview controls in the 780 px layout"
    );

    // Enabling preview rebuilds the form as the widened 1140×640 layout
    // ($GLOBALX = 360) with the preview strip embedded at x = 0..360. The
    // selected item has no `_tAll` wrapper → strip hidden honestly; the window
    // is still widened because `$G_ITEM_PREVIEW = 1` widens regardless.
    ql.set_show_preview(&env, true);
    assert!(ql.show_preview);
    let (_, _, w, h) = window_rect(ql.form.hwnd);
    assert_eq!((w, h), (1140, 640));
    assert!(!ql.quick_preview_visible());
    assert!(ql.preview_hwnd().is_none());
    assert!(ql.last_preview_error.is_none());
    assert!(!ql.form.is_visible_var("$QP_NAME"));
    // QuickLoad controls shifted +360 (r74 dump / 1.5); left column stays.
    assert_eq!(control_rect(&ql, "$QLCATBTNS[0]"), (376, 56, 85, 22));
    assert_eq!(control_rect(&ql, "$QLCATBTNS[5]"), (822, 56, 85, 22));
    // Explicit "#_pProducts" filter hides the category row (TOPMENU = 0), so
    // the pick list sits at y = 56 with height 540 (46547).
    assert_eq!(control_rect(&ql, "$QPICKLIST1"), (376, 56, 532, 540));
    assert_eq!(control_rect(&ql, "$SELICON"), (954, 56, 128, 128));
    assert_eq!(control_rect(&ql, "$QL_BTN[0]"), (930, 190, 176, 25));
    assert_eq!(control_rect(&ql, "$QLCOUNT"), (930, 564, 176, 24));
    assert_eq!(control_rect(&ql, "$OK"), (930, 592, 84, 25));
    assert_eq!(control_rect(&ql, "$CANCEL"), (1022, 592, 84, 25));
    assert_eq!(
        control_rect(&ql, "$Q_BT_DELETE_SELECTED"),
        (910, 56, 24, 24)
    );
    assert_eq!(control_rect(&ql, "$BTSEARCHMODE"), (376, 600, 128, 24));
    assert_eq!(control_rect(&ql, "$ISEARCH"), (506, 600, 344, 24));
    assert_eq!(control_rect(&ql, "$BTCLEAR"), (854, 600, 24, 24));
    assert_eq!(control_rect(&ql, "$Q_TOGGLE_MODEL"), (880, 600, 24, 24));
    // Bottom-left finder button/label and the wide title are not shifted.
    assert_eq!(control_rect(&ql, "$BTSEARCH"), (16, 596, 16, 32));
    assert_eq!(control_rect(&ql, "$QTOP"), (16, 4, 1032, 36));
    // Embedded preview frame (`_GDIPLUS_GRAPHICSDRAWRECT(13, 51, 356, 544)`).
    assert_eq!(control_rect(&ql, "$QP_BORDER_T"), (13, 51, 357, 1));
    assert_eq!(control_rect(&ql, "$QP_BORDER_L"), (13, 51, 1, 545));

    // Select Other Item (row 1) → embedded strip appears with source rects.
    select_row(&mut ql, 1, &env);
    assert_eq!(ql.selected_guid.as_deref(), Some("1400000101"));
    assert!(ql.quick_preview_visible());
    assert_eq!(ql.preview_hwnd(), Some(ql.form.hwnd));
    {
        let preview = ql.quick_preview().expect("preview strip");
        assert_eq!(preview.id, "1400000101");
        assert_eq!(preview.layout.guid, "1400000101");
        assert_eq!(preview.layout.second_line, "Uncommon");
        assert!(
            preview
                .layout
                .label_texts()
                .contains(&"Equipped in Townhall")
        );
        assert!(
            !preview
                .layout
                .label_texts()
                .contains(&"Affects Brick, Clay")
        );
    }
    // `QUICKPREVIEW_INTERNAL` controls are children of the QuickLoad window:
    // `$PREVICON` (14, 52, 64, 64), `$BKLABEL` (84, 53, 280, 64), name at
    // (88, 58, 276, name_h), second line below it, all at x = 0 + $XOFF/$YOFF.
    assert_eq!(control_rect(&ql, "$PREVICON"), (14, 52, 64, 64));
    assert_eq!(control_rect(&ql, "$QP_BKLABEL"), (84, 53, 280, 64));
    let name_h = ql.quick_preview().unwrap().layout.name_rect.h;
    assert_eq!(control_rect(&ql, "$QP_NAME"), (88, 58, 276, name_h));
    assert_eq!(control_rect(&ql, "$QP_SECOND"), (88, 58 + name_h, 276, 24));
    assert_eq!(ql.form.text("$QP_NAME"), "Other Item");
    assert_eq!(ql.form.text("$QP_SECOND"), "Uncommon");
    assert!(ql.form.is_visible_var("$QP_BORDER_T"));
    assert!(ql.form.is_visible_var("$QP_BORDER_R"));
    assert_eq!(
        ql.quick_preview().unwrap().layout.rarity_color,
        modtool_gui::itempreview_ui::COL_UNCOMMON
    );
    // Dynamic labels fill the visible slots in layout order; the rest stay
    // hidden. Slot geometry matches the computed layout.
    let labels = ql.quick_preview().unwrap().layout.label_texts();
    assert!(!labels.is_empty());
    for (index, text) in labels.iter().enumerate() {
        let var = format!("$QP_L{index:02}");
        assert!(ql.form.is_visible_var(&var), "{var} visible for {text}");
        assert_eq!(ql.form.text(&var), *text);
    }
    assert!(!ql.form.is_visible_var(&format!("$QP_L{:02}", labels.len())));
    let first = ql.quick_preview().unwrap().layout.labels[0].clone();
    assert_eq!(
        control_rect(&ql, "$QP_L00"),
        (first.x, first.y, first.w, first.h)
    );

    // Select Test Item (row 2) → preview updates in place to Rare/Affects; no
    // dialog/popup window is recreated.
    let dialog_hwnd = ql.form.hwnd;
    select_row(&mut ql, 2, &env);
    assert_eq!(ql.selected_guid.as_deref(), Some("1400000100"));
    assert_eq!(ql.form.hwnd, dialog_hwnd);
    {
        let preview = ql.quick_preview().expect("preview strip");
        assert_eq!(preview.layout.guid, "1400000100");
        assert_eq!(preview.layout.second_line, "Rare");
        let labels = preview.layout.label_texts();
        assert!(labels.contains(&"Equipped in Guildhouse"), "{labels:?}");
        assert!(labels.contains(&"Affects Brick, Clay"), "{labels:?}");
    }
    assert_eq!(ql.form.text("$QP_NAME"), "Test Item");
    assert_eq!(ql.form.text("$QP_SECOND"), "Rare");

    // Search refresh updates the preview for the filtered selection.
    ql.search = "test".to_owned();
    ql.refresh(&env);
    assert_eq!(ql.items.len(), 1);
    assert_eq!(ql.selected_guid.as_deref(), Some("1400000100"));
    assert_eq!(
        ql.quick_preview()
            .map(|preview| preview.layout.guid.as_str()),
        Some("1400000100")
    );
    // Empty result hides the preview controls (no stale preview); the widened
    // window remains 1140×640.
    ql.search = "zzz".to_owned();
    ql.refresh(&env);
    assert!(ql.items.is_empty());
    assert!(!ql.quick_preview_visible());
    assert!(ql.quick_preview().is_none());
    assert!(ql.preview_hwnd().is_none());
    assert!(!ql.form.is_visible_var("$QP_NAME"));
    assert!(!ql.form.is_visible_var("$QP_BORDER_T"));
    assert_eq!(window_rect(ql.form.hwnd).2, 1140);
    // Another search shows the matching item's preview again.
    ql.search = "other".to_owned();
    ql.refresh(&env);
    assert_eq!(ql.items.len(), 1);
    assert_eq!(ql.selected_guid.as_deref(), Some("1400000101"));
    assert!(ql.quick_preview_visible());
    assert_eq!(
        ql.quick_preview()
            .map(|preview| preview.layout.guid.as_str()),
        Some("1400000101")
    );
    // Clearing search preserves the Other Item selection and preview.
    ql.search.clear();
    ql.refresh(&env);
    assert_eq!(ql.items.len(), 3);
    assert_eq!(ql.selected_guid.as_deref(), Some("1400000101"));
    assert!(ql.quick_preview_visible());
    // Tag button refresh: select Test Item then click "All" → the handler
    // clears the selection and refresh picks row 0 (no wrapper), hiding the
    // strip.
    select_row(&mut ql, 2, &env);
    assert!(ql.quick_preview_visible());
    assert!(!click(&mut ql, "$QL_BTN[0]", &env));
    assert_eq!(ql.selected_guid.as_deref(), Some("1500000999"));
    assert!(!ql.quick_preview_visible());
    assert!(ql.quick_preview().is_none());

    // Runtime toggle off rebuilds the 780×640 layout without preview controls;
    // toggle on rebuilds 1140×640 and shows the strip for the selection again.
    select_row(&mut ql, 2, &env);
    assert!(ql.quick_preview_visible());
    ql.set_show_preview(&env, false);
    assert!(!ql.show_preview);
    assert!(ql.quick_preview.is_none());
    let (_, _, w, h) = window_rect(ql.form.hwnd);
    assert_eq!((w, h), (780, 640));
    assert!(ql.form.hwnd_by_var("$QP_NAME").is_none());
    // Explicit filter -> TOPMENU = 0: pick list at y = 56, height 540.
    assert_eq!(control_rect(&ql, "$QPICKLIST1"), (16, 56, 532, 540));
    assert_eq!(ql.selected_guid.as_deref(), Some("1400000100"));
    ql.set_show_preview(&env, true);
    assert!(ql.show_preview);
    assert_eq!(window_rect(ql.form.hwnd).2, 1140);
    assert!(ql.quick_preview_visible());
    assert_eq!(
        ql.quick_preview()
            .map(|preview| preview.layout.guid.as_str()),
        Some("1400000100")
    );
    // Accept closes the strip together with QuickLoad.
    let window = ql.form.hwnd as isize;
    assert!(ql.handle_event(
        UiEvent::Key {
            vk: VK_RETURN,
            ctrl: false,
            window,
        },
        &env
    ));
    assert!(ql.accepted && ql.done);
    assert!(ql.quick_preview.is_none());
    drop(ql);

    // Cancel, Esc/Close and Drop hide the embedded strip (no separate popup).
    reset_quickload_memory();
    let mut ql = open_files(&files, "#_pProducts", 1, 0, &texts, &resources);
    ql.set_show_preview(&env, true);
    select_row(&mut ql, 1, &env);
    assert!(ql.quick_preview_visible());
    assert!(click(&mut ql, "$CANCEL", &env));
    assert!(ql.done && !ql.accepted);
    assert!(ql.quick_preview.is_none());
    assert!(!ql.quick_preview_visible());
    assert!(!ql.form.is_visible_var("$QP_NAME"));
    drop(ql);

    // Esc with an active search clears the search (strip stays); Esc with an
    // empty search cancels the dialog (source QuickLoad CHECKKEYBOARD).
    reset_quickload_memory();
    let mut ql = open_files(&files, "#_pProducts", 1, 0, &texts, &resources);
    ql.set_show_preview(&env, true);
    select_row(&mut ql, 1, &env);
    assert!(ql.quick_preview_visible());
    ql.search = "other".to_owned();
    ql.form.set_text("$ISEARCH", "other");
    assert!(!ql.handle_event(key_event(VK_ESCAPE), &env));
    assert!(ql.search.is_empty());
    assert!(!ql.done);
    assert!(ql.quick_preview_visible());
    assert!(ql.handle_event(key_event(VK_ESCAPE), &env));
    assert!(ql.done && !ql.accepted);
    assert!(ql.quick_preview.is_none());

    reset_quickload_memory();
    let mut ql = open_files(&files, "#_pProducts", 1, 0, &texts, &resources);
    ql.set_show_preview(&env, true);
    select_row(&mut ql, 1, &env);
    let window = ql.form.hwnd as isize;
    assert!(ql.handle_event(UiEvent::Close { window }, &env));
    assert!(ql.quick_preview.is_none());

    reset_quickload_memory();
    let mut ql = open_files(&files, "#_pProducts", 1, 0, &texts, &resources);
    ql.set_show_preview(&env, true);
    select_row(&mut ql, 1, &env);
    let hwnd = ql.form.hwnd;
    drop(ql);
    assert_eq!(unsafe { IsWindow(hwnd) }, 0);

    // `open_with_preview` / `with_preview` build the widened layout directly.
    reset_quickload_memory();
    let ql = QuickLoad::open_with_preview(
        std::ptr::null_mut(),
        Lang::English,
        "#_pProducts",
        2,
        0,
        "",
        &resources,
        Some(&files),
        None,
        &texts,
        true,
    )
    .unwrap();
    assert!(ql.show_preview);
    assert!(ql.quick_preview_visible());
    assert_eq!(
        ql.quick_preview()
            .map(|preview| preview.layout.guid.as_str()),
        Some("1400000100")
    );
    assert_eq!(window_rect(ql.form.hwnd).2, 1140);
    assert_eq!(ql.preview_hwnd(), Some(ql.form.hwnd));
    drop(ql);
    reset_quickload_memory();
    let ql = open_files(&files, "#_pProducts", 2, 0, &texts, &resources);
    assert_eq!(window_rect(ql.form.hwnd).2, 780);
    assert!(!ql.quick_preview_visible());
    let ql = ql.with_preview(&env, true);
    assert!(ql.quick_preview_visible());
    assert_eq!(window_rect(ql.form.hwnd).2, 1140);
    drop(ql);

    // Malformed wrapper XML records `last_preview_error` without a modal and
    // hides the strip.
    reset_quickload_memory();
    fs::write(
        files.join("_tAll/1400000104 [Broken].xml"),
        "<!DOCTYPE ModOps><ModOps></ModOps>",
    )
    .unwrap();
    let list_path = files.join("_pProductsMODs/xml.list");
    let mut list = fs::read_to_string(&list_path).unwrap();
    list.push_str("1400000104 [Broken].xml\n");
    fs::write(&list_path, list).unwrap();
    let mut ql = open_files(&files, "#_pProducts", 1, 0, &texts, &resources);
    ql.refresh(&env);
    let broken_row = ql
        .items
        .iter()
        .position(|item| item.guid == "1400000104")
        .expect("broken row");
    ql.set_show_preview(&env, true);
    select_row(&mut ql, broken_row, &env);
    assert!(!ql.quick_preview_visible());
    assert!(
        ql.last_preview_error
            .as_deref()
            .is_some_and(|error| error.contains("cannot parse")),
        "{:?}",
        ql.last_preview_error
    );
    assert!(ql.notices.iter().all(|notice| !notice.contains("preview")));
}

#[test]
fn pick_quickload_preview_variants_show_strip() {
    reset_quickload_memory();
    let dir = tempfile::tempdir().unwrap();
    let (files, resources, texts) = preview_fixture(dir.path());
    let parent = make_parent("quickload-preview-pick-parent");
    let parent_hwnd = parent.hwnd;

    // Preview-enabled blocking picker: initial GUID selects Test Item and its
    // embedded preview strip is visible during the hook in the widened dialog.
    let dialog_hwnd = Cell::new(0isize);
    let result = pick_quickload_preview_with(
        parent_hwnd,
        Lang::English,
        &resources,
        Some(&files),
        None,
        &texts,
        "#_pProducts",
        1,
        0,
        "1400000100",
        |ql, env| {
            assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 0);
            assert!(ql.show_preview);
            assert!(ql.quick_preview_visible());
            dialog_hwnd.set(ql.form.hwnd as isize);
            let preview = ql.quick_preview().expect("preview strip");
            assert_eq!(preview.layout.guid, "1400000100");
            assert_eq!(preview.layout.second_line, "Rare");
            assert!(
                preview
                    .layout
                    .label_texts()
                    .contains(&"Equipped in Guildhouse")
            );
            // Strips are children of the widened 1140×640 dialog and offset
            // +230/-? by the owner-centred source formula.
            let (_, _, w, h) = window_rect(ql.form.hwnd);
            assert_eq!((w, h), (1140, 640));
            let (parent_x, parent_y, _, _) = window_rect(parent_hwnd);
            let (ql_x, ql_y, _, _) = window_rect(ql.form.hwnd);
            assert_eq!((ql_x, ql_y), (parent_x + 230, parent_y + 26));
            assert_eq!(ql.preview_hwnd(), Some(ql.form.hwnd));
            assert_eq!(control_rect(ql, "$PREVICON"), (14, 52, 64, 64));
            assert_eq!(ql.form.text("$QP_NAME"), "Test Item");
            let window = ql.form.hwnd as isize;
            ql.handle_event(
                UiEvent::Key {
                    vk: VK_RETURN,
                    ctrl: false,
                    window,
                },
                env,
            );
            true
        },
    )
    .expect("picker opens");
    assert_eq!(result.as_deref(), Some("1400000100"));
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 1);
    assert_eq!(unsafe { IsWindow(dialog_hwnd.get() as HWND) }, 0);

    // ImportObject preview variant in a fresh tag-memory: Luxury tag 2 ->
    // Test Item; Esc cancels.
    reset_quickload_memory();
    let result = pick_import_object_preview_with(
        parent_hwnd,
        Lang::English,
        &resources,
        Some(&files),
        None,
        &texts,
        |ql, env| {
            assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 0);
            assert!(ql.topmenu);
            assert_eq!(ql.tag, 2);
            assert_eq!(ql.selected_guid.as_deref(), Some("1400000100"));
            assert!(ql.quick_preview_visible());
            assert_eq!(
                ql.quick_preview()
                    .map(|preview| preview.layout.guid.as_str()),
                Some("1400000100")
            );
            assert_eq!(window_rect(ql.form.hwnd).2, 1140);
            let window = ql.form.hwnd as isize;
            ql.handle_event(
                UiEvent::Key {
                    vk: VK_ESCAPE,
                    ctrl: false,
                    window,
                },
                env,
            );
            true
        },
    )
    .expect("picker opens");
    assert!(result.is_none(), "{result:?}");
    assert_eq!(unsafe { IsWindowEnabled(parent_hwnd) }, 1);
    drop(parent);
}

// ---------------------------------------------------------------------------
// Fidelity pass: layout/dump geometry, tag decoding, columns, row colours,
// per-GUID icons, SELICON blend, SHOWICON, appmode and search modes.
// ---------------------------------------------------------------------------

const LVM_GETCOLUMNWIDTH: u32 = 0x101D;

fn shipped_res_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool/res")
}

fn write_file(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, contents).unwrap();
}

fn control_rect(ql: &QuickLoad, var: &str) -> (i32, i32, i32, i32) {
    let hwnd = ql
        .form
        .hwnd_by_var(var)
        .unwrap_or_else(|| panic!("control {var} exists"));
    let mut rect = RECT::default();
    unsafe {
        GetWindowRect(hwnd, &mut rect);
    }
    let (wx, wy, _, _) = window_rect(ql.form.hwnd);
    (
        rect.left - wx,
        rect.top - wy,
        rect.right - rect.left,
        rect.bottom - rect.top,
    )
}

fn list_column_width(ql: &QuickLoad, var: &str, column: usize) -> i32 {
    let hwnd = ql.form.hwnd_by_var(var).expect("listview exists");
    unsafe { SendMessageW(hwnd, LVM_GETCOLUMNWIDTH, column, 0) as i32 }
}

/// Requested `LOGFONTW` face + weight of a control's `WM_GETFONT` (works even
/// when GDI substitutes a missing typeface on this machine, unlike
/// `GetTextFaceW`).
fn requested_font(ql: &QuickLoad, var: &str) -> (String, i32) {
    use windows_sys::Win32::Graphics::Gdi::{GetObjectW, HGDIOBJ, LOGFONTW};
    let hwnd = ql
        .form
        .hwnd_by_var(var)
        .unwrap_or_else(|| panic!("control {var} exists"));
    let font = unsafe {
        SendMessageW(hwnd, 0x0031 /* WM_GETFONT */, 0, 0)
    } as HGDIOBJ;
    let mut logfont: LOGFONTW = unsafe { std::mem::zeroed() };
    let got = unsafe {
        GetObjectW(
            font,
            std::mem::size_of::<LOGFONTW>() as i32,
            &mut logfont as *mut _ as *mut _,
        )
    };
    assert!(got > 0, "GetObjectW(WM_GETFONT) for {var}");
    let face = String::from_utf16_lossy(&logfont.lfFaceName);
    (face.trim_end_matches('\0').to_owned(), logfont.lfWeight)
}

fn row_guids(ql: &QuickLoad) -> Vec<(String, String)> {
    (0..ql.form.listview_count("$QPICKLIST1"))
        .map(|row| {
            (
                ql.form.listview_cell("$QPICKLIST1", row, 0),
                ql.form.listview_cell("$QPICKLIST1", row, 1),
            )
        })
        .collect()
}

/// EditorFiles fixture with Products (Basics/Construction/Luxury/MODs),
/// Farms (1Moderate/2Colony01/MODs), Items (HarborOffice/MODs) and `_tAll`
/// wrappers carrying `<Template>` (Product / GuildhouseItem). GUID 769 is in
/// the shipped `res/unsupported.guid` list.
fn rich_editor_files(dir: &Path) -> std::path::PathBuf {
    let root = dir.join("EditorFiles");
    let files: &[(&str, &str)] = &[
        (
            "_pProductsBasics/xml.list",
            "1010200 [Fische].xml\n1010203 [Seife].xml\n769 [Bad].xml\n",
        ),
        ("_pProductsConstruction/xml.list", "1010002 [Sekt].xml\n"),
        ("_pProductsLuxury/xml.list", "1010002 [Sekt].xml\n"),
        (
            "_pProductsMODs/xml.list",
            "1500000099 [TestMod].xml\n1010203 [Seife_MOD].xml\n",
        ),
        (
            "_pProductsAll/xml.list",
            "1010200 [Fische].xml\n1010203 [Seife].xml\n1010002 [Sekt].xml\n",
        ),
        (
            "_tFarms1Moderate/xml.list",
            "1010329 [Zuckerrohrplantage].xml\n",
        ),
        ("_tFarms2Colony01/xml.list", "1010330 [Tabakplantage].xml\n"),
        (
            "_tFarmsAll/xml.list",
            "1010329 [Zuckerrohrplantage].xml\n1010330 [Tabakplantage].xml\n",
        ),
        (
            "_iItemsHarborOffice/xml.list",
            "111106 [Blaue Lotusblume].xml\n",
        ),
        ("_iItemsAll/xml.list", "111106 [Blaue Lotusblume].xml\n"),
        (
            "_tAll/1010200 [Fische].xml",
            "<ModOps><ModOp Type=\"replace\" GUID=\"1010200\"><Asset><Template>Product</Template>\
             <Values><Standard><GUID>1010200</GUID></Standard></Values></Asset></ModOp></ModOps>",
        ),
        (
            "_tAll/1010203 [Seife_MOD].xml",
            "<ModOps><ModOp Type=\"replace\" GUID=\"1010203\"><Asset><Template>Product</Template>\
             <Values><Standard><GUID>1010203</GUID></Standard></Values></Asset></ModOp></ModOps>",
        ),
        (
            "_tAll/111106 [Blaue Lotusblume].xml",
            "<ModOps><ModOp Type=\"replace\" GUID=\"111106\"><Asset><Template>GuildhouseItem</Template>\
             <Values><Standard><GUID>111106</GUID></Standard></Values></Asset></ModOp></ModOps>",
        ),
    ];
    for (rel, contents) in files {
        write_file(&root.join(rel), contents);
    }
    for empty in ["_tFarmsMODs", "_iItemsMODs"] {
        fs::create_dir_all(root.join(empty)).unwrap();
    }
    root
}

#[test]
fn quickload_layout_controls_columns_fonts_match_source_and_dumps() {
    reset_quickload_memory();
    let dir = tempfile::tempdir().unwrap();
    let texts = texts(dir.path());
    let _files = editor_files(dir.path());
    let resources = Resources::default();
    let env = env(&resources, &texts);

    let mut ql = open(dir.path(), "*", 0, 0, &texts);
    assert!(ql.topmenu);
    // Non-preview window: $GUIW = 780, $GUIH = 640 ($GLOBALX = 0).
    let (_, _, w, h) = window_rect(ql.form.hwnd);
    assert_eq!((w, h), (780, 640));
    // 42 QuickLoad controls + the ListView's SysHeader32 child = 43 windows
    // (the live r74 dump has 43 QuickLoad rows after the 8 preview controls).
    let children = modtool_gui::native::inspect::children(ql.form.hwnd);
    assert_eq!(
        children.iter().filter(|c| c.class != "SysHeader32").count(),
        42
    );
    assert_eq!(children.len(), 43);
    assert_eq!(
        children
            .iter()
            .filter(|c| c.class == "SysListView32")
            .count(),
        1
    );
    {
        let rect = |var: &str| control_rect(&ql, var);
        // Source coordinates 46524-46624 / 67711-67732 (== r74/r87b / 1.5).
        assert_eq!(rect("$QLCATBTNS[0]"), (16, 56, 85, 22));
        assert_eq!(rect("$QLCATBTNS[1]"), (105, 56, 85, 22));
        assert_eq!(rect("$QLCATBTNS[5]"), (462, 56, 85, 22));
        assert_eq!(rect("$QPICKLIST1"), (16, 80, 532, 516)); // TOPMENU=1
        assert_eq!(rect("$QLSHADE"), (16, 56, 532, 540));
        assert_eq!(rect("$QTOP"), (16, 4, 672, 36));
        assert_eq!(rect("$SELICON"), (594, 56, 128, 128));
        assert_eq!(rect("$QL_BTN[0]"), (570, 190, 176, 25));
        assert_eq!(rect("$QL_BTN[11]"), (570, 498, 176, 25));
        assert_eq!(rect("$QLCOUNT"), (570, 564, 176, 24));
        assert_eq!(rect("$OK"), (570, 592, 84, 25));
        assert_eq!(rect("$CANCEL"), (662, 592, 84, 25));
        assert_eq!(rect("$Q_BT_DELETE_SELECTED"), (550, 56, 24, 24));
        assert_eq!(rect("$Q_BT_DELETE_SELECTED_WITH_MOD"), (550, 88, 24, 24));
        assert_eq!(rect("$Q_BT_CREATE_LIST"), (550, 152, 24, 24));
        assert_eq!(rect("$BTSEARCH"), (16, 596, 16, 32));
        assert_eq!(rect("$BTSEARCHMODE"), (16, 600, 128, 24));
        assert_eq!(rect("$ISEARCH"), (146, 600, 344, 24));
        assert_eq!(rect("$BTCLEAR"), (494, 600, 24, 24));
        assert_eq!(rect("$Q_TOGGLE_MODEL"), (520, 600, 24, 24));
        // Chrome pictures from CREATEWINDOW(780, 640).
        let chrome: Vec<(i32, i32, i32, i32)> = children
            .iter()
            .filter(|c| c.class == "Static" && c.style & 0x0F == 0x0E) // SS_BITMAP
            .map(|c| {
                let (wx, wy, _, _) = window_rect(ql.form.hwnd);
                (c.rect.0 - wx, c.rect.1 - wy, c.rect.2, c.rect.3)
            })
            .collect();
        for expected in [
            (0, 0, 780, 40),    // top_clear.bmp
            (0, 40, 4, 600),    // back_w.bmp
            (776, 40, 4, 600),  // back_e.bmp
            (0, 636, 780, 4),   // back_s.bmp
            (0, 624, 16, 16),   // back_sw.bmp
            (764, 624, 16, 16), // back_se.bmp
            (0, 0, 16, 16),     // back_nw.bmp
            (764, 0, 16, 16),   // back_ne.bmp
        ] {
            assert!(chrome.contains(&expected), "missing chrome {expected:?}");
        }
    }
    // Column widths 46553-46556.
    assert_eq!(list_column_width(&ql, "$QPICKLIST1", 0), 192);
    assert_eq!(list_column_width(&ql, "$QPICKLIST1", 1), 84);
    assert_eq!(list_column_width(&ql, "$QPICKLIST1", 2), 100);
    assert_eq!(list_column_width(&ql, "$QPICKLIST1", 3), 100);
    // Fonts/weights from GUICtrlSetFont calls + AutoIt bitmap-button default.
    let font = |var: &str| requested_font(&ql, var);
    assert_eq!(font("$QTOP"), ("Bookman Old Style".to_owned(), 800));
    assert_eq!(font("$QLCATBTNS[0]"), ("Bookman Old Style".to_owned(), 400));
    assert_eq!(font("$QL_BTN[0]"), ("Bookman Old Style".to_owned(), 200));
    assert_eq!(font("$QL_BTN[11]"), ("Bookman Old Style".to_owned(), 200));
    assert_eq!(font("$QLCOUNT"), ("Bookman Old Style".to_owned(), 200));
    assert_eq!(font("$OK"), ("Bookman Old Style".to_owned(), 200));
    assert_eq!(font("$CANCEL"), ("Bookman Old Style".to_owned(), 200));
    assert_eq!(font("$QPICKLIST1"), ("Bookman Old Style".to_owned(), 400));
    assert_eq!(font("$BTSEARCHMODE"), ("Bookman Old Style".to_owned(), 600));
    assert_eq!(font("$ISEARCH"), ("Bookman Old Style".to_owned(), 200));
    for var in [
        "$SELICON",
        "$Q_BT_DELETE_SELECTED",
        "$Q_BT_DELETE_SELECTED_WITH_MOD",
        "$Q_BT_CREATE_LIST",
        "$BTSEARCH",
        "$BTCLEAR",
        "$Q_TOGGLE_MODEL",
    ] {
        assert_eq!(font(var), ("MS Shell Dlg".to_owned(), 400), "{var}");
    }
    // Texts/tooltips and default search mode (Global Search, 39698).
    assert_eq!(ql.form.text("$QTOP"), "Choose Object");
    assert_eq!(ql.form.text("$QLCOUNT"), "3 Objects");
    assert_eq!(ql.form.text("$QL_BTN[0]"), "All");
    assert_eq!(ql.form.text("$QL_BTN[1]"), "Basics");
    assert_eq!(ql.form.text("$QL_BTN[2]"), "Luxury");
    assert_eq!(ql.form.tip_text("$QL_BTN[1]").as_deref(), Some("Products"));
    assert_eq!(ql.form.text("$BTSEARCHMODE"), "Global Search");
    assert!(!ql.form.is_visible_var("$Q_BT_CREATE_LIST"));
    assert!(ql.form.is_visible_var("$QLCATBTNS[5]"));
    assert!(ql.form.is_visible_var("$QL_BTN[2]"));
    assert!(!ql.form.is_visible_var("$QL_BTN[3]"));
    // First toggle -> Local Search, second -> Global Search.
    assert!(!click(&mut ql, "$BTSEARCHMODE", &env));
    assert!(!ql.global_search);
    assert_eq!(ql.form.text("$BTSEARCHMODE"), "Local Search");
    assert!(!click(&mut ql, "$BTSEARCHMODE", &env));
    assert!(ql.global_search);
    assert_eq!(ql.form.text("$BTSEARCHMODE"), "Global Search");
    drop(ql);

    // TOPMENU=0 (?explicit filter): categories hidden, picker at (16, 56, 532, 540).
    let ql = open(dir.path(), "#_pProducts", 0, 0, &texts);
    assert!(!ql.topmenu);
    assert!(!ql.form.is_visible_var("$QLCATBTNS[0]"));
    assert_eq!(control_rect(&ql, "$QPICKLIST1"), (16, 56, 532, 540));
    assert_eq!(control_rect(&ql, "$QLSHADE"), (16, 56, 532, 540));
    assert_eq!(control_rect(&ql, "$QTOP"), (16, 4, 672, 36));
    assert_eq!(ql.form.text("$QL_BTN[0]"), "All");
    assert_eq!(ql.form.text("$QL_BTN[1]"), "Basics");
}

#[test]
fn quickload_tag_order_labels_columns_rarity_and_row_colours() {
    reset_quickload_memory();
    let dir = tempfile::tempdir().unwrap();
    let texts = texts(dir.path());
    let files = rich_editor_files(dir.path());
    let shipped_res = shipped_res_dir();
    let resources = Resources::discover(None, Some(&shipped_res), Some(&files), None, None);
    let env = env(&resources, &texts);

    let mut ql = open_files(&files, "#_pProducts", 0, 0, &texts, &resources);
    // QREFRESHLIST: sorted folders with MODs moved to the end (47022-47030).
    assert_eq!(
        ql.folders,
        vec![
            "_pProductsBasics",
            "_pProductsConstruction",
            "_pProductsLuxury",
            "_pProductsMODs"
        ]
    );
    assert_eq!(
        ql.folder_labels,
        vec!["Basics", "Construction", "Luxury", "MODs (Products)"]
    );
    assert!(ql.form.is_visible_var("$QL_BTN[4]"));
    assert!(!ql.form.is_visible_var("$QL_BTN[5]"));
    assert_eq!(ql.form.tip_text("$QL_BTN[1]").as_deref(), Some("Products"));
    assert_eq!(ql.form.tip_text("$QL_BTN[4]").as_deref(), Some("Products"));
    // tag 0: Basics (Fish, Soap, Bad/unsupported), Construction (Champagne),
    // Luxury duplicate skipped, MODs (TestMod; Seife_MOD duplicate skipped).
    let rows = row_guids(&ql);
    assert_eq!(
        rows,
        vec![
            ("Bad".to_owned(), "769".to_owned()),
            ("Champagne".to_owned(), "1010002".to_owned()),
            ("Fish".to_owned(), "1010200".to_owned()),
            ("Soap".to_owned(), "1010203".to_owned()),
            ("TestMod (MOD)".to_owned(), "1500000099".to_owned()),
        ]
    );
    // Fourth column: _tAll wrapper <Template> (GETRARITY_INTERNAL fallback).
    let fish_row = rows.iter().position(|(_, guid)| guid == "1010200").unwrap();
    assert_eq!(ql.form.listview_cell("$QPICKLIST1", fish_row, 3), "Product");
    assert_eq!(ql.form.listview_cell("$QPICKLIST1", 1, 3), "");
    // UPDATELVICONS row colours: unsupported 769 -> 14721184.
    assert_eq!(ql.row_background(0), Some(14_721_184));
    assert_eq!(
        ql.form.listview_row_color("$QPICKLIST1", 0),
        Some(14_721_184)
    );
    assert!(!ql.items[0].supported);
    assert_eq!(ql.form.listview_row_color("$QPICKLIST1", 1), None);
    assert_eq!(ql.form.listview_row_color("$QPICKLIST1", fish_row), None);
    // $QLCOUNT toggles hide_unsupported: unsupported row removed, count text.
    assert_eq!(ql.form.text("$QLCOUNT"), "5 Objects");
    assert!(!click(&mut ql, "$QLCOUNT", &env));
    assert!(ql.hide_unsupported);
    assert_eq!(ql.items.len(), 4);
    assert!(ql.items.iter().all(|item| item.guid != "769"));
    assert_eq!(ql.form.text("$QLCOUNT"), "4 Objects");
    assert!(!click(&mut ql, "$QLCOUNT", &env));
    assert_eq!(ql.items.len(), 5);
    // MODs tag: TestMod (mod range) and Soap (MOD) (original range but _MOD
    // wrapper) get $COL_MODCOLOR / $COL_ORGCOLOR; delete buttons become active.
    assert!(!click(&mut ql, "$QL_BTN[4]", &env));
    assert_eq!(ql.tag, 4);
    assert_eq!(
        row_guids(&ql),
        vec![
            ("Soap (MOD)".to_owned(), "1010203".to_owned()),
            ("TestMod (MOD)".to_owned(), "1500000099".to_owned()),
        ]
    );
    assert_eq!(
        ql.form.listview_row_color("$QPICKLIST1", 0),
        Some(15_790_288)
    );
    assert_eq!(
        ql.form.listview_row_color("$QPICKLIST1", 1),
        Some(13_693_136)
    );
    assert_eq!(ql.row_background(0), Some(15_790_288));
    assert_eq!(ql.row_background(1), Some(13_693_136));
    assert_eq!(ql.mod_button_images(), ("bt_delete.bmp", "bt_kill.bmp"));
    assert!(!click(&mut ql, "$QL_BTN[1]", &env));
    assert_eq!(ql.mod_button_images(), ("bt_delete_d.bmp", "bt_kill_d.bmp"));

    // Farms labels: digit boundary ("1Moderate") + MODs last.
    let ql = open_files(&files, "#_tFarms", 0, 0, &texts, &resources);
    assert_eq!(
        ql.folders,
        vec!["_tFarms1Moderate", "_tFarms2Colony01", "_tFarmsMODs"]
    );
    assert_eq!(
        ql.folder_labels,
        vec!["1Moderate", "2Colony01", "MODs (Farms)"]
    );
    assert_eq!(ql.form.tip_text("$QL_BTN[1]").as_deref(), Some("Farms"));
    assert_eq!(ql.form.tip_text("$QL_BTN[3]").as_deref(), Some("Farms"));
    assert_eq!(ql.items.len(), 2);
    assert_eq!(ql.form.text("$QLCOUNT"), "2 Objects");

    // Items: `_i` folder hides the Region column immediately; switching back
    // to Products keeps the width at 0 (source 47125-47127 never restores it).
    let mut ql = open_files(&files, "#_pProducts", 0, 0, &texts, &resources);
    assert_eq!(list_column_width(&ql, "$QPICKLIST1", 0), 192);
    assert_eq!(list_column_width(&ql, "$QPICKLIST1", 1), 84);
    assert_eq!(list_column_width(&ql, "$QPICKLIST1", 2), 100);
    assert_eq!(list_column_width(&ql, "$QPICKLIST1", 3), 100);
    assert!(!click(&mut ql, "$QLCATBTNS[3]", &env));
    assert_eq!(ql.category, 3);
    assert_eq!(ql.folders, vec!["_iItemsHarborOffice", "_iItemsMODs"]);
    assert_eq!(ql.folder_labels, vec!["HarborOffice", "MODs (Items)"]);
    assert_eq!(list_column_width(&ql, "$QPICKLIST1", 2), 0);
    assert_eq!(ql.items.len(), 1);
    assert_eq!(ql.items[0].guid, "111106");
    assert_eq!(ql.items[0].rarity, "GuildhouseItem");
    assert_eq!(ql.form.listview_cell("$QPICKLIST1", 0, 3), "GuildhouseItem");
    assert_eq!(ql.form.tip_text("$QL_BTN[1]").as_deref(), Some("Items"));
    assert!(!click(&mut ql, "$QLCATBTNS[0]", &env));
    assert_eq!(ql.category, 0);
    assert_eq!(list_column_width(&ql, "$QPICKLIST1", 2), 0);

    // Temp/rarity.cache ($ODICTRARITYGUID) overrides the template column.
    let app = dir.path().join("app");
    write_file(&app.join("Temp/rarity.cache"), "111106->Rare\n");
    let resources = Resources::discover(None, Some(&shipped_res), Some(&files), None, Some(&app));
    let env2 = self::env(&resources, &texts);
    let mut ql = open_files(&files, "#_iItems", 1, 0, &texts, &resources);
    assert_eq!(ql.items.len(), 1);
    assert_eq!(ql.items[0].rarity, "Rare");
    assert_eq!(ql.form.listview_cell("$QPICKLIST1", 0, 3), "Rare");
    assert_eq!(list_column_width(&ql, "$QPICKLIST1", 2), 0);
    // _iItemsMODs is empty: tag 2 yields "0 Objects".
    assert!(!click(&mut ql, "$QL_BTN[2]", &env2));
    assert_eq!(ql.items.len(), 0);
    assert_eq!(ql.form.text("$QLCOUNT"), "0 Objects");

    // German UI strings from the live r74 dump (Auswählen / Produkte /
    // Grundbedürfnisse / Baumaterial / ... / MODs (Produkte) / 5 Objekte /
    // OK / Abbruch / Globale Suche). Reset the tag memory so the explicit
    // tag 0 is not overridden by the remembered tag from the earlier opens.
    reset_quickload_memory();
    let ql_de = QuickLoad::open(
        std::ptr::null_mut(),
        Lang::German,
        "*",
        0,
        0,
        "",
        &resources,
        Some(&files),
        None,
        &texts,
    )
    .expect("German QuickLoad opens");
    assert_eq!(
        ql_de.folder_labels,
        vec![
            "Grundbedürfnisse",
            "Baumaterial",
            "Luxusbedürfnisse",
            "MODs (Produkte)"
        ]
    );
    assert_eq!(ql_de.form.text("$QLCATBTNS[0]"), "Produkte");
    assert_eq!(ql_de.form.text("$QLCATBTNS[1]"), "Farmen");
    assert_eq!(ql_de.form.text("$QLCATBTNS[2]"), "Fabriken");
    assert_eq!(ql_de.form.text("$QLCATBTNS[3]"), "Items");
    assert_eq!(ql_de.form.text("$QLCATBTNS[4]"), "Schiffe");
    assert_eq!(ql_de.form.text("$QLCATBTNS[5]"), "Öffentlich");
    assert_eq!(ql_de.form.text("$QTOP"), "Auswählen");
    assert_eq!(ql_de.form.text("$BTSEARCHMODE"), "Globale Suche");
    assert_eq!(ql_de.form.text("$QLCOUNT"), "5 Objekte");
    assert_eq!(ql_de.form.text("$OK"), "OK");
    assert_eq!(ql_de.form.text("$CANCEL"), "Abbruch");
}

#[test]
fn quickload_row_icons_selicon_blend_and_showicon_flag() {
    reset_quickload_memory();
    let dir = tempfile::tempdir().unwrap();
    let texts = texts(dir.path());
    let files = rich_editor_files(dir.path());
    let shipped_res = shipped_res_dir();
    let icon_file = shipped_res.join("bt_modelview.bmp");
    assert!(icon_file.is_file(), "shipped res icon exists");
    let app = dir.path().join("app");
    // Both 1010200 (Fish) and 1010203 (Soap) map to the same icon file so the
    // image list must deduplicate them (CREATEIMAGELIST 43216-43223).
    write_file(
        &app.join("Temp/icons.cache"),
        &format!(
            "1010200->{}\n1010203->{}\n",
            icon_file.display(),
            icon_file.display()
        ),
    );
    let resources = Resources::discover(None, Some(&shipped_res), Some(&files), None, Some(&app));
    let env = env(&resources, &texts);
    let mut ql = open_files(&files, "#_pProducts", 0, 0, &texts, &resources);
    let rows = row_guids(&ql);
    let row_of =
        |rows: &[(String, String)], guid: &str| rows.iter().position(|(_, g)| g == guid).unwrap();
    let bad = row_of(&rows, "769");
    let champagne = row_of(&rows, "1010002");
    let fish = row_of(&rows, "1010200");
    let soap = row_of(&rows, "1010203");
    // 32×32 image list attached (UPDATELVICONS 43105-43107); unmapped rows
    // keep iImage = -1 (blank).
    assert!(ql.form.listview_has_icons("$QPICKLIST1"));
    assert_eq!(ql.form.listview_image_list_count("$QPICKLIST1"), 1);
    assert_eq!(ql.form.listview_item_icon("$QPICKLIST1", champagne), None);
    assert_eq!(ql.form.listview_item_icon("$QPICKLIST1", bad), None);
    let fish_icon = ql
        .form
        .listview_item_icon("$QPICKLIST1", fish)
        .expect("Fish row icon");
    let soap_icon = ql
        .form
        .listview_item_icon("$QPICKLIST1", soap)
        .expect("Soap row icon");
    assert_eq!(fish_icon, soap_icon, "identical icon files share one index");
    assert_eq!(ql.icon_library().icons_len(), 2);
    // Row 0 is Bad (769): no icon -> fallback bitmap, dimmed delete buttons.
    assert_eq!(ql.selected_guid.as_deref(), Some("769"));
    assert_eq!(ql.selicon_icon_guid(), None);
    assert!(!ql.form.has_tip("$SELICON"));
    assert_eq!(ql.mod_button_images(), ("bt_delete_d.bmp", "bt_kill_d.bmp"));
    assert!(ql.form.image_bitmap_handle("$SELICON").is_some());
    assert!(
        ql.form
            .image_bitmap_handle("$Q_BT_DELETE_SELECTED")
            .is_some()
    );
    assert!(
        ql.form
            .image_bitmap_handle("$Q_BT_DELETE_SELECTED_WITH_MOD")
            .is_some()
    );
    // Selecting Fish blends its icon over back_factory.bmp at 128×128 and
    // registers the Name/GUID tooltip (GUICTRLPUREPNG 49256-49285).
    select_row(&mut ql, fish, &env);
    assert_eq!(ql.selected_guid.as_deref(), Some("1010200"));
    assert_eq!(ql.selicon_icon_guid(), Some("1010200"));
    assert_eq!(
        ql.form.tip_text("$SELICON").as_deref(),
        Some("Name: Fish\nGUID: 1010200\n")
    );
    let pixel = ql
        .form
        .image_pixel("$SELICON", 64, 64)
        .expect("SELICON bitmap");
    assert_eq!(pixel[3], 255, "opaque back_factory base");
    // Selecting Soap switches the blended icon to its GUID.
    select_row(&mut ql, soap, &env);
    assert_eq!(ql.selicon_icon_guid(), Some("1010203"));
    assert_eq!(
        ql.form.tip_text("$SELICON").as_deref(),
        Some("Name: Soap\nGUID: 1010203\n")
    );
    // MODs tag: selected Soap (MOD) gets the active delete bitmaps and its
    // icon; TestMod (MOD) has no mapped icon -> fallback.
    assert!(!click(&mut ql, "$QL_BTN[4]", &env));
    assert_eq!(ql.selected_guid.as_deref(), Some("1010203"));
    assert_eq!(ql.mod_button_images(), ("bt_delete.bmp", "bt_kill.bmp"));
    assert_eq!(ql.selicon_icon_guid(), Some("1010203"));
    assert_eq!(
        ql.form.tip_text("$SELICON").as_deref(),
        Some("Name: Soap\nGUID: 1010203\n")
    );
    let mod_row = row_guids(&ql)
        .iter()
        .position(|(_, guid)| guid == "1500000099")
        .unwrap();
    select_row(&mut ql, mod_row, &env);
    assert_eq!(ql.selicon_icon_guid(), None);
    assert_eq!(ql.mod_button_images(), ("bt_delete.bmp", "bt_kill.bmp"));
    drop(ql);

    // $SHOWICON = 0 (open_with_appmode parameter): $SELICON stays on the
    // back_button48 fallback with no tooltip, while row icons stay painted
    // (UPDATELVICONS is not gated by $SHOWICON in the source). Fresh tag
    // memory so tag 0 (All) is used instead of the remembered MODs tag.
    reset_quickload_memory();
    let mut ql = QuickLoad::open_with_appmode(
        std::ptr::null_mut(),
        Lang::English,
        "*",
        0,
        0,
        "",
        &resources,
        Some(&files),
        None,
        &texts,
        1,
        false,
    )
    .expect("QuickLoad with SHOWICON=0");
    assert!(!ql.show_icons);
    assert!(ql.topmenu);
    assert_eq!(ql.appmode, 1);
    assert_eq!(ql.category, 0);
    let fish_row = row_guids(&ql)
        .iter()
        .position(|(_, guid)| guid == "1010200")
        .unwrap();
    select_row(&mut ql, fish_row, &env);
    assert_eq!(ql.selected_guid.as_deref(), Some("1010200"));
    assert_eq!(ql.selicon_icon_guid(), None);
    assert!(!ql.form.has_tip("$SELICON"));
    assert!(ql.form.image_bitmap_handle("$SELICON").is_some());
    assert!(
        ql.form
            .listview_item_icon("$QPICKLIST1", fish_row)
            .is_some(),
        "row icons are independent of $SHOWICON"
    );
    // Runtime toggle back on re-blends the selected row's icon and tooltip.
    ql.set_show_icons(&env, true);
    assert!(ql.show_icons);
    assert_eq!(ql.selicon_icon_guid(), Some("1010200"));
    assert_eq!(
        ql.form.tip_text("$SELICON").as_deref(),
        Some("Name: Fish\nGUID: 1010200\n")
    );
    ql.set_show_icons(&env, false);
    assert_eq!(ql.selicon_icon_guid(), None);
    let ql2 = ql.with_show_icons(&env, true);
    assert_eq!(ql2.selicon_icon_guid(), Some("1010200"));
}

#[test]
fn quickload_appmode_maps_category_filter_and_switches_tabs() {
    reset_quickload_memory();
    let dir = tempfile::tempdir().unwrap();
    let texts = texts(dir.path());
    let files = rich_editor_files(dir.path());
    let resources = Resources::discover(None, Some(&shipped_res_dir()), Some(&files), None, None);
    let env = env(&resources, &texts);

    assert_eq!(QuickLoad::filter_for_appmode(1), "#_pProducts");
    assert_eq!(QuickLoad::filter_for_appmode(2), "#_tFarms");
    assert_eq!(QuickLoad::filter_for_appmode(3), "#_tFactories");
    assert_eq!(QuickLoad::filter_for_appmode(4), "#_iItems");
    assert_eq!(QuickLoad::filter_for_appmode(5), "#_sShips");
    assert_eq!(QuickLoad::filter_for_appmode(6), "#_tPublic");

    // Farm editor import: QUICKLOAD("", "*", 0, 0, ...) with $APPMODE = 2.
    let mut ql = QuickLoad::open_with_appmode(
        std::ptr::null_mut(),
        Lang::English,
        "*",
        0,
        0,
        "",
        &resources,
        Some(&files),
        None,
        &texts,
        2,
        true,
    )
    .expect("Farm-mode QuickLoad opens");
    assert!(ql.topmenu);
    assert_eq!(ql.appmode, 2);
    assert_eq!(ql.category, 1);
    assert_eq!(
        ql.folders,
        vec!["_tFarms1Moderate", "_tFarms2Colony01", "_tFarmsMODs"]
    );
    assert_eq!(ql.folder_labels[0], "1Moderate");
    assert_eq!(ql.items.len(), 2);
    assert_eq!(
        row_guids(&ql),
        vec![
            ("Tabakplantage".to_owned(), "1010330".to_owned()),
            ("Zuckerrohrplantage".to_owned(), "1010329".to_owned()),
        ]
    );
    // Runtime $APPMODE switch -> Items category/filter, Region column hidden.
    assert_eq!(list_column_width(&ql, "$QPICKLIST1", 2), 100);
    ql.set_appmode(4, &env);
    assert_eq!(ql.appmode, 4);
    assert_eq!(ql.category, 3);
    assert_eq!(ql.folders, vec!["_iItemsHarborOffice", "_iItemsMODs"]);
    assert_eq!(ql.items.len(), 1);
    assert_eq!(ql.items[0].guid, "111106");
    assert_eq!(list_column_width(&ql, "$QPICKLIST1", 2), 0);
    // Products default with the explicit tag still works.
    let ql = QuickLoad::open_with_appmode(
        std::ptr::null_mut(),
        Lang::English,
        "*",
        2,
        0,
        "",
        &resources,
        Some(&files),
        None,
        &texts,
        1,
        true,
    )
    .expect("Product-mode QuickLoad opens");
    assert_eq!(ql.category, 0);
    assert_eq!(ql.tag, 2);
    assert_eq!(
        row_guids(&ql),
        vec![("Champagne".to_owned(), "1010002".to_owned())]
    );
}

#[test]
fn quickload_global_and_local_search_follow_source_modes() {
    reset_quickload_memory();
    let dir = tempfile::tempdir().unwrap();
    let texts = texts(dir.path());
    let _files = editor_files(dir.path());
    let mut resources = Resources::default();
    resources.workspace_root = Some(dir.path().to_path_buf());
    let env = env(&resources, &texts);
    let mut ql = open(dir.path(), "#_pProducts", 1, 0, &texts);
    assert!(ql.global_search);
    assert_eq!(ql.form.text("$BTSEARCHMODE"), "Global Search");
    assert_eq!(ql.items.len(), 2, "tag 1 Basics: Fish, Soap");
    // Global Search scans all valid assets (EditorFiles caches) for >1 char
    // queries, not only the active folder.
    ql.search = "champagne".to_owned();
    ql.refresh(&env);
    assert_eq!(
        ql.items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
        vec!["Champagne"]
    );
    assert_eq!(ql.form.text("$QLCOUNT"), "1 Objects");
    ql.search = "1010002".to_owned();
    ql.refresh(&env);
    assert_eq!(
        ql.items.iter().map(|i| i.guid.as_str()).collect::<Vec<_>>(),
        vec!["1010002"]
    );
    // One-character searches are not evaluated (StringLen($STEXT) > 1):
    // the active folder list stays visible.
    ql.search = "c".to_owned();
    ql.refresh(&env);
    assert_eq!(ql.items.len(), 2);
    // Toggle to Local Search: filters the active folder only.
    assert!(!click(&mut ql, "$BTSEARCHMODE", &env));
    assert!(!ql.global_search);
    assert_eq!(ql.form.text("$BTSEARCHMODE"), "Local Search");
    ql.search = "soap".to_owned();
    ql.refresh(&env);
    assert_eq!(
        ql.items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
        vec!["Soap"]
    );
    ql.search = "champagne".to_owned();
    ql.refresh(&env);
    assert!(ql.items.is_empty());
    assert_eq!(ql.form.text("$QLCOUNT"), "0 Objects");
    // Tag "All" includes Luxury -> Champagne matches locally by display name.
    assert!(!click(&mut ql, "$QL_BTN[0]", &env));
    assert_eq!(
        ql.items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
        vec!["Champagne"]
    );
    // Local Search only matches column 0 (display name) — a GUID substring is
    // not matched (46780-46787), and one-character queries keep the full list.
    ql.search = "1010002".to_owned();
    ql.refresh(&env);
    assert!(ql.items.is_empty());
    ql.search = "champagne".to_owned();
    ql.refresh(&env);
    assert_eq!(
        ql.items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
        vec!["Champagne"]
    );
    ql.search = "fish".to_owned();
    ql.refresh(&env);
    assert_eq!(
        ql.items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
        vec!["Fish"]
    );
    ql.search = "f".to_owned();
    ql.refresh(&env);
    assert_eq!(ql.items.len(), 3, "one-character local query not evaluated");
    assert!(!click(&mut ql, "$BTCLEAR", &env));
    assert!(ql.search.is_empty());
    assert_eq!(ql.items.len(), 3);
    // Global Search with no hit -> 0 Objects.
    assert!(!click(&mut ql, "$BTSEARCHMODE", &env));
    assert!(ql.global_search);
    ql.search = "zzz".to_owned();
    ql.refresh(&env);
    assert!(ql.items.is_empty());
    assert_eq!(ql.form.text("$QLCOUNT"), "0 Objects");
}

// ---------------------------------------------------------------------------
// Second fidelity pass: embedded 1140×640 preview layout, Global Search file
// side effects ($G_GLOBAL_SEARCH + sandbox _gFilterObjects/xml.list) and
// cross-dialog tag memory ($DEFCATELEMARR / $ODICTLASTSELECT / $G_PREFER_MODS).
// ---------------------------------------------------------------------------

#[test]
fn quickload_embedded_preview_geometry_matches_wide_dump() {
    reset_quickload_memory();
    let dir = tempfile::tempdir().unwrap();
    let (files, resources, texts) = preview_fixture(dir.path());
    let parent = make_parent("quickload-wide-preview-parent");
    let (parent_x, parent_y, _, _) = window_rect(parent.hwnd);

    // Widened preview dialog: 1140×640, centred with the source formula
    // $G_GUI_X + ($G_GUI_W - $GUIW) / 2 = owner.x + (1600 - 1140) / 2 = +230,
    // $G_GUI_Y + (692 - 640) / 2 = +26 (46517-46518).
    let ql = QuickLoad::open_with_preview(
        parent.hwnd,
        Lang::English,
        "*",
        2,
        0,
        "",
        &resources,
        Some(&files),
        None,
        &texts,
        true,
    )
    .expect("preview QuickLoad opens");
    let (ql_x, ql_y, ql_w, ql_h) = window_rect(ql.form.hwnd);
    assert_eq!((ql_w, ql_h), (1140, 640));
    assert_eq!((ql_x, ql_y), (parent_x + 230, parent_y + 26));
    assert!(ql.topmenu);
    assert_eq!(ql.tag, 2);
    assert!(ql.quick_preview_visible());
    assert_eq!(ql.preview_hwnd(), Some(ql.form.hwnd));
    // QuickLoad controls shifted by $GLOBALX = 360: r74 dump (physical 1710×960
    // at 150% DPI) / 1.5 gives these logical rectangles (TOPMENU = 1).
    assert_eq!(control_rect(&ql, "$QLCATBTNS[0]"), (376, 56, 85, 22));
    assert_eq!(control_rect(&ql, "$QLCATBTNS[5]"), (822, 56, 85, 22));
    assert_eq!(control_rect(&ql, "$QPICKLIST1"), (376, 80, 532, 516));
    assert_eq!(control_rect(&ql, "$SELICON"), (954, 56, 128, 128));
    assert_eq!(control_rect(&ql, "$QL_BTN[0]"), (930, 190, 176, 25));
    assert_eq!(control_rect(&ql, "$QLCOUNT"), (930, 564, 176, 24));
    assert_eq!(control_rect(&ql, "$OK"), (930, 592, 84, 25));
    assert_eq!(control_rect(&ql, "$CANCEL"), (1022, 592, 84, 25));
    assert_eq!(
        control_rect(&ql, "$Q_BT_DELETE_SELECTED"),
        (910, 56, 24, 24)
    );
    assert_eq!(
        control_rect(&ql, "$Q_BT_DELETE_SELECTED_WITH_MOD"),
        (910, 88, 24, 24)
    );
    assert_eq!(control_rect(&ql, "$Q_BT_CREATE_LIST"), (910, 152, 24, 24));
    assert_eq!(control_rect(&ql, "$BTSEARCHMODE"), (376, 600, 128, 24));
    assert_eq!(control_rect(&ql, "$ISEARCH"), (506, 600, 344, 24));
    assert_eq!(control_rect(&ql, "$BTCLEAR"), (854, 600, 24, 24));
    assert_eq!(control_rect(&ql, "$Q_TOGGLE_MODEL"), (880, 600, 24, 24));
    // Title spans both columns; finder button/label stay in the left column.
    assert_eq!(control_rect(&ql, "$QTOP"), (16, 4, 1032, 36));
    assert_eq!(control_rect(&ql, "$BTSEARCH"), (16, 596, 16, 32));
    // Chrome pictures use $GUIW = 1140 (CREATEWINDOW 67711-67732).
    let children = modtool_gui::native::inspect::children(ql.form.hwnd);
    let chrome: Vec<(i32, i32, i32, i32)> = children
        .iter()
        .filter(|c| c.class == "Static" && c.style & 0x0F == 0x0E) // SS_BITMAP
        .map(|c| (c.rect.0 - ql_x, c.rect.1 - ql_y, c.rect.2, c.rect.3))
        .collect();
    for expected in [
        (0, 0, 1140, 40),    // top_clear.bmp
        (0, 40, 4, 600),     // back_w.bmp
        (1136, 40, 4, 600),  // back_e.bmp
        (0, 636, 1140, 4),   // back_s.bmp
        (1124, 624, 16, 16), // back_se.bmp
        (1124, 0, 16, 16),   // back_ne.bmp
    ] {
        assert!(chrome.contains(&expected), "missing chrome {expected:?}");
    }
    // Embedded QUICKPREVIEW_INTERNAL controls in the left 360 px: r74 dump
    // (previcon 21,78,96,96 / bklabel 126,79,420,96 / name 132,87,414,30 /
    // second 132,117,414,36) divided by 1.5.
    assert_eq!(control_rect(&ql, "$PREVICON"), (14, 52, 64, 64));
    assert_eq!(control_rect(&ql, "$QP_BKLABEL"), (84, 53, 280, 64));
    let name_h = ql.quick_preview().unwrap().layout.name_rect.h;
    assert_eq!(control_rect(&ql, "$QP_NAME"), (88, 58, 276, name_h));
    assert_eq!(control_rect(&ql, "$QP_SECOND"), (88, 58 + name_h, 276, 24));
    assert_eq!(ql.form.text("$QP_NAME"), "Test Item");
    assert_eq!(ql.form.text("$QP_SECOND"), "Rare");
    assert!(ql.form.is_visible_var("$PREVICON"));
    assert!(ql.form.is_visible_var("$QP_BKLABEL"));
    assert!(ql.form.is_visible_var("$QP_BORDER_T"));
    assert!(ql.form.is_visible_var("$QP_BORDER_B"));
    assert!(ql.form.is_visible_var("$QP_BORDER_L"));
    assert!(ql.form.is_visible_var("$QP_BORDER_R"));
    // Header colours: Rare background, white text; dynamic labels black.
    let layout = &ql.quick_preview().unwrap().layout;
    assert_eq!(layout.rarity_color, modtool_gui::itempreview_ui::COL_RARE);
    assert!(!layout.shade);
    // Preview controls are real children of the QuickLoad window (no popup).
    let preview_vars = [
        "$PREVICON",
        "$QP_BKLABEL",
        "$QP_NAME",
        "$QP_SECOND",
        "$QP_BORDER_T",
        "$QP_BORDER_B",
        "$QP_BORDER_L",
        "$QP_BORDER_R",
    ];
    for var in preview_vars {
        let hwnd = ql.form.hwnd_by_var(var).unwrap_or_else(|| panic!("{var}"));
        let mut rect = RECT::default();
        unsafe {
            GetWindowRect(hwnd, &mut rect);
        }
        assert!(rect.left - ql_x >= 0 && rect.right <= ql_x + 1140, "{var}");
    }
    drop(ql);

    // Non-preview dialog stays 780×640 at owner.x + (1600 - 780) / 2 = +410.
    reset_quickload_memory();
    let ql = QuickLoad::open(
        parent.hwnd,
        Lang::English,
        "#_pProducts",
        2,
        0,
        "",
        &resources,
        Some(&files),
        None,
        &texts,
    )
    .expect("non-preview QuickLoad opens");
    let (ql_x, ql_y, ql_w, ql_h) = window_rect(ql.form.hwnd);
    assert_eq!((ql_w, ql_h), (780, 640));
    assert_eq!((ql_x, ql_y), (parent_x + 410, parent_y + 26));
    // Explicit "#_pProducts" filter hides the category row (TOPMENU = 0).
    assert_eq!(control_rect(&ql, "$QPICKLIST1"), (16, 56, 532, 540));
    assert!(ql.form.hwnd_by_var("$QP_NAME").is_none());
    drop(parent);
}

fn write_search_texts(dir: &Path) -> GameTexts {
    let path = dir.join("texts_search.xml");
    fs::write(
        &path,
        "<TextExport><Texts>
          <Text><GUID>1010200</GUID><Text>Fish</Text></Text>
          <Text><GUID>1010203</GUID><Text>Soap</Text></Text>
          <Text><GUID>1010002</GUID><Text>Champagne</Text></Text>
          <Text><GUID>999001</GUID><Text>Special Asset</Text></Text>
        </Texts></TextExport>",
    )
    .unwrap();
    GameTexts::load(&path).unwrap()
}

fn global_search_fixture(dir: &Path) -> std::path::PathBuf {
    let root = dir.join("EditorFiles");
    let files: &[(&str, &str)] = &[
        (
            "_pProductsBasics/xml.list",
            "1010200 [Fische].xml\n1010203 [Seife].xml\n",
        ),
        ("_pProductsLuxury/xml.list", "1010002 [Sekt].xml\n"),
        // Non-editor assets: 999001 has translated text, 999002 has none.
        (
            "_lSpecials/xml.list",
            "999001 [Specialmodell].xml\n999002 [Plainmodell].xml\n",
        ),
        (
            "_tAll/1010200 [Fische].xml",
            "<ModOps><ModOp Type=\"replace\" GUID=\"1010200\"><Asset><Template>Product</Template>\
             <Values><Standard><GUID>1010200</GUID></Standard></Values></Asset></ModOp></ModOps>",
        ),
        (
            "_tAll/1010203 [Seife].xml",
            "<ModOps><ModOp Type=\"replace\" GUID=\"1010203\"><Asset><Template>Product</Template>\
             <Values><Standard><GUID>1010203</GUID></Standard></Values></Asset></ModOp></ModOps>",
        ),
        (
            "_tAll/1010002 [Sekt].xml",
            "<ModOps><ModOp Type=\"replace\" GUID=\"1010002\"><Asset><Template>Product</Template>\
             <Values><Standard><GUID>1010002</GUID></Standard></Values></Asset></ModOp></ModOps>",
        ),
        (
            "_tAll/999001 [Specialmodell].xml",
            "<ModOps><ModOp Type=\"replace\" GUID=\"999001\"><Asset><Template>CustomModel</Template>\
             <Values><Standard><GUID>999001</GUID></Standard></Values></Asset></ModOp></ModOps>",
        ),
        (
            "_tAll/999002 [Plainmodell].xml",
            "<ModOps><ModOp Type=\"replace\" GUID=\"999002\"><Asset><Template>SomethingElse</Template>\
             <Values><Standard><GUID>999002</GUID></Standard></Values></Asset></ModOp></ModOps>",
        ),
    ];
    for (rel, contents) in files {
        write_file(&root.join(rel), contents);
    }
    root
}

#[test]
fn quickload_global_search_writes_sandbox_filter_list_and_global_mode() {
    reset_quickload_memory();
    let dir = tempfile::tempdir().unwrap();
    let texts = write_search_texts(dir.path());
    let files = global_search_fixture(dir.path());
    let mut resources = Resources::default();
    resources.workspace_root = Some(dir.path().to_path_buf());
    let env = env(&resources, &texts);
    let shipped_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../ModTool_5.5/ModTool/EditorFiles/_gFilterObjects");
    let shipped_list = shipped_root.join("xml.LIST");
    let shipped_before = fs::read(&shipped_list).ok();
    let mut shipped_entries_before: Vec<String> = fs::read_dir(&shipped_root)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| entry.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    shipped_entries_before.sort();
    let sandbox_list = quickload_filter_list_path(&resources);
    let sandbox_editor_files = quickload_work_root(&resources).join("EditorFiles");
    assert_ne!(
        sandbox_editor_files
            .canonicalize()
            .unwrap_or_else(|_| sandbox_editor_files.clone()),
        shipped_root
            .parent()
            .unwrap()
            .canonicalize()
            .unwrap_or_else(|_| shipped_root.parent().unwrap().to_path_buf())
    );
    assert!(sandbox_list.starts_with(dir.path()));

    let mut ql = open_files(&files, "#_pProducts", 1, 0, &texts, &resources);
    assert!(ql.global_search);
    assert!(!ql.global_asset_search);

    // Non-editor asset with translated text: excluded while
    // $G_GLOBAL_SEARCH = 0 (EDITORFROMTEMPLATE("CustomModel") = 0). The
    // sandbox result list is still created/cleared by the search.
    ql.search = "special".to_owned();
    ql.refresh(&env);
    assert!(ql.items.is_empty());
    assert_eq!(ql.form.text("$QLCOUNT"), "0 Objects");
    assert_eq!(ql.global_filter_error(), None);
    assert_eq!(ql.last_global_filter_file(), Some(sandbox_list.as_path()));
    assert_eq!(fs::read(&sandbox_list).unwrap(), b"");
    assert!(ql.notices.is_empty());

    // $G_GLOBAL_SEARCH = 1 (GETMODEL 72577-72579): translated non-editor
    // assets are kept; re-runs the active Global Search immediately.
    ql.set_global_asset_search(&env, true);
    assert!(ql.global_asset_search);
    assert_eq!(
        row_guids(&ql),
        vec![("Special Asset".to_owned(), "999001".to_owned())]
    );
    assert_eq!(ql.form.text("$QLCOUNT"), "1 Objects");
    assert_eq!(
        fs::read_to_string(&sandbox_list).unwrap(),
        "999001 [Special Asset].xml\r\n"
    );
    assert!(ql.quick_preview.is_none() || !ql.show_preview);

    // Untranslated non-editor GUID: TEXTFORID(999002) == "999002", so even
    // $G_GLOBAL_SEARCH = 1 excludes it (46476/46763).
    ql.search = "999002".to_owned();
    ql.refresh(&env);
    assert!(ql.items.is_empty());
    assert_eq!(fs::read(&sandbox_list).unwrap(), b"");

    // Editor-template asset (Product) is kept in both modes; the list is
    // overwritten with only the current hits.
    ql.search = "fish".to_owned();
    ql.refresh(&env);
    assert_eq!(
        row_guids(&ql),
        vec![("Fish".to_owned(), "1010200".to_owned())]
    );
    assert_eq!(
        fs::read_to_string(&sandbox_list).unwrap(),
        "1010200 [Fish].xml\r\n"
    );
    ql.search = "1010002".to_owned();
    ql.refresh(&env);
    assert_eq!(
        row_guids(&ql),
        vec![("Champagne".to_owned(), "1010002".to_owned())]
    );
    assert_eq!(
        fs::read_to_string(&sandbox_list).unwrap(),
        "1010002 [Champagne].xml\r\n"
    );
    // Turning $G_GLOBAL_SEARCH off again re-runs the active search.
    ql.search = "special".to_owned();
    ql.refresh(&env);
    assert_eq!(ql.items.len(), 1);
    ql.set_global_asset_search(&env, false);
    assert!(ql.items.is_empty());
    assert_eq!(fs::read(&sandbox_list).unwrap(), b"");
    // Write a persistent result list for the filter-picker read-back below.
    ql.set_global_asset_search(&env, true);
    assert_eq!(ql.items.len(), 1);
    assert_eq!(
        fs::read_to_string(&sandbox_list).unwrap(),
        "999001 [Special Asset].xml\r\n"
    );
    drop(ql);

    // Filter picker reading the written sandbox list: QUICKLOAD("", "#_gFilter",
    // 0, 1, ...) with the sandbox EditorFiles root expands `_gFilterObjects`
    // and reads its xml.list.
    reset_quickload_memory();
    let mut picker = QuickLoad::open(
        std::ptr::null_mut(),
        Lang::English,
        "#_gFilter",
        0,
        1,
        "",
        &resources,
        Some(&sandbox_editor_files),
        None,
        &texts,
    )
    .expect("filter picker opens over sandbox EditorFiles");
    assert_eq!(picker.folders, vec!["_gFilterObjects".to_owned()]);
    assert_eq!(picker.items.len(), 1);
    assert_eq!(picker.items[0].guid, "999001");
    assert_eq!(picker.items[0].name, "Special Asset");
    assert!(click(&mut picker, "$OK", &env));
    assert_eq!(
        picker.result.as_ref().map(|r| r.text.as_str()),
        Some("Special Asset->999001")
    );
    drop(picker);

    // The shipped ModTool_5.5/EditorFiles/_gFilterObjects cache was never
    // touched (only its shipped `xml.LIST` remains; bytes + directory entries
    // unchanged).
    assert_eq!(fs::read(&shipped_list).ok(), shipped_before);

    let mut shipped_entries_after: Vec<String> = fs::read_dir(&shipped_root)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| entry.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    shipped_entries_after.sort();
    assert_eq!(shipped_entries_after, shipped_entries_before);

    // Write failure (target is a directory) is recorded silently: no notice
    // box, empty result list, error exposed via `global_filter_error`.
    reset_quickload_memory();
    let dir2 = tempfile::tempdir().unwrap();
    let texts2 = write_search_texts(dir2.path());
    let files2 = global_search_fixture(dir2.path());
    let mut resources2 = Resources::default();
    resources2.workspace_root = Some(dir2.path().to_path_buf());
    let env2 = QuickLoadEnv {
        resources: &resources2,
        loaded: None,
        texts: &texts2,
    };
    let blocked = quickload_filter_list_path(&resources2);
    fs::create_dir_all(&blocked).unwrap();
    let mut ql2 = open_files(&files2, "#_pProducts", 1, 0, &texts2, &resources2);
    ql2.search = "fish".to_owned();
    ql2.refresh(&env2);
    assert!(ql2.items.is_empty());
    assert!(ql2.global_filter_error().is_some());
    assert_eq!(ql2.last_global_filter_file(), None);
    assert!(ql2.notices.is_empty());
}

#[test]
fn quickload_shared_tag_memory_follows_defcatelemarr_and_odictlastselect() {
    reset_quickload_memory();
    let fresh = quickload_memory();
    assert_eq!(fresh.category_tags, [3, 1, 1, 5, 3, 7]);
    assert!(!fresh.prefer_mods);
    assert_eq!(fresh.current_tag, -1);
    assert!(fresh.last_select.is_empty());

    let dir = tempfile::tempdir().unwrap();
    let texts = texts(dir.path());
    let files = rich_editor_files(dir.path());
    let resources = Resources::discover(None, Some(&shipped_res_dir()), Some(&files), None, None);
    let env = env(&resources, &texts);

    // First open of "#_pProducts": absent from $ODICTLASTSELECT -> tag 0 is
    // recorded; $Q_TAG becomes the initial tag (46500-46506).
    let mut ql = open_files(&files, "*", 0, 0, &texts, &resources);
    assert_eq!(ql.category, 0);
    assert_eq!(ql.tag, 0);
    assert_eq!(ql.items.len(), 5);
    {
        let memory = quickload_memory();
        assert_eq!(memory.last_select.get("#_pProducts"), Some(&0));
        assert_eq!(memory.current_tag, 0);
    }
    // Tag click updates $ODICTLASTSELECT[$FILEFILTER] = T; Construction has
    // no "MODs" caption -> $G_PREFER_MODS = 0.
    assert!(!click(&mut ql, "$QL_BTN[2]", &env));
    assert_eq!(ql.tag, 2);
    assert_eq!(ql.items.len(), 1);
    assert_eq!(ql.items[0].guid, "1010002");
    {
        let memory = quickload_memory();
        assert_eq!(memory.last_select.get("#_pProducts"), Some(&2));
        assert_eq!(memory.current_tag, 2);
        assert!(!memory.prefer_mods);
    }
    drop(ql);

    // Reopen the same filter with tag 0: the remembered tag 2 wins
    // (46498-46502 `$ODICTLASTSELECT.Exists($FILEFILTER) And $TAG >= 0`).
    let mut ql = open_files(&files, "*", 0, 0, &texts, &resources);
    assert_eq!(ql.tag, 2);
    assert_eq!(ql.items.len(), 1);
    assert_eq!(ql.items[0].guid, "1010002");

    // Category switch Farms: current Products tag 2 is stored in
    // $DEFCATELEMARR[0]; Farms uses its default tag 1 (`_tFarms1Moderate`).
    assert!(!click(&mut ql, "$QLCATBTNS[1]", &env));
    assert_eq!(ql.category, 1);
    assert_eq!(ql.tag, 1);
    assert_eq!(
        ql.folders,
        vec!["_tFarms1Moderate", "_tFarms2Colony01", "_tFarmsMODs"]
    );
    assert_eq!(
        row_guids(&ql),
        vec![("Zuckerrohrplantage".to_owned(), "1010329".to_owned())]
    );
    assert_eq!(quickload_memory().category_tags[0], 2);
    assert_eq!(quickload_memory().category_tags[1], 1);
    // Tag click on Farms: 2Colony01 -> last_select["#_tFarms"] = 2.
    assert!(!click(&mut ql, "$QL_BTN[2]", &env));
    assert_eq!(ql.tag, 2);
    assert_eq!(
        row_guids(&ql),
        vec![("Tabakplantage".to_owned(), "1010330".to_owned())]
    );
    assert_eq!(quickload_memory().last_select.get("#_tFarms"), Some(&2));
    // MODs (Farms) caption sets $G_PREFER_MODS = 1 (46692-46699).
    assert!(!click(&mut ql, "$QL_BTN[3]", &env));
    assert_eq!(ql.tag, 3);
    assert!(ql.items.is_empty());
    assert!(quickload_memory().prefer_mods);
    assert_eq!(quickload_memory().current_tag, 3);
    // Switching back to All clears $G_PREFER_MODS (caption "All").
    assert!(!click(&mut ql, "$QL_BTN[0]", &env));
    assert_eq!(ql.tag, 0);
    assert_eq!(ql.items.len(), 2);
    assert!(!quickload_memory().prefer_mods);
    assert_eq!(quickload_memory().last_select.get("#_tFarms"), Some(&0));
    drop(ql);

    // Category Items: stores Farms tag 0 in $DEFCATELEMARR[1]; Items uses its
    // default tag 5, which exceeds the two fixture folders and clamps to All
    // in the port (source loads all folders without highlighting a tag).
    let mut ql = open_files(&files, "*", 0, 0, &texts, &resources);
    assert_eq!(ql.tag, 2, "remembered Products tag");
    assert!(!click(&mut ql, "$QLCATBTNS[3]", &env));
    assert_eq!(ql.category, 3);
    assert_eq!(ql.tag, 0);
    assert_eq!(ql.items.len(), 1);
    assert_eq!(ql.items[0].guid, "111106");
    // The previous category was Products (0), so only $DEFCATELEMARR[0] was
    // updated; Farms' entry keeps the default tag 1 (tag clicks inside Farms
    // only touch $ODICTLASTSELECT, not $DEFCATELEMARR).
    assert_eq!(quickload_memory().category_tags[1], 1);
    assert!(!click(&mut ql, "$QLCATBTNS[1]", &env));
    assert_eq!(ql.category, 1);
    assert_eq!(ql.tag, 1);
    assert_eq!(
        row_guids(&ql),
        vec![("Zuckerrohrplantage".to_owned(), "1010329".to_owned())]
    );
    // Back to Products: $DEFCATELEMARR[0] = 2 (saved when switching to Items).
    assert!(!click(&mut ql, "$QLCATBTNS[0]", &env));
    assert_eq!(ql.category, 0);
    assert_eq!(ql.tag, 2);
    assert_eq!(ql.items.len(), 1);
    assert_eq!(ql.items[0].guid, "1010002");
    assert_eq!(quickload_memory().category_tags[0], 2);
    assert_eq!(quickload_memory().category_tags[3], 0);
    drop(ql);

    // Reset restores the AutoIt initial values; a fresh open records tag 0
    // again and shows All folders.
    reset_quickload_memory();
    let cleared = quickload_memory();
    assert_eq!(cleared.category_tags, [3, 1, 1, 5, 3, 7]);
    assert!(cleared.last_select.is_empty());
    assert!(!cleared.prefer_mods);
    assert_eq!(cleared.current_tag, -1);
    let ql = open_files(&files, "*", 0, 0, &texts, &resources);
    assert_eq!(ql.tag, 0);
    assert_eq!(ql.items.len(), 5);
    assert_eq!(quickload_memory().last_select.get("#_pProducts"), Some(&0));
    drop(ql);

    // Negative initial tag: recorded raw in $ODICTLASTSELECT and normalised
    // with `$TAG *= -1` for the active selection (46503-46505).
    reset_quickload_memory();
    let ql = open_files(&files, "#_pProducts", -1, 0, &texts, &resources);
    assert_eq!(ql.tag, 1);
    assert_eq!(ql.items.len(), 3, "Basics folder");
    assert_eq!(quickload_memory().last_select.get("#_pProducts"), Some(&-1));
    assert_eq!(quickload_memory().current_tag, 1);
}
