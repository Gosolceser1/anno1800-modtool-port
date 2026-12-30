//! Tests for the native `CLONEFARMFIELD` dialog (F25): generated inventory,
//! real Win32 form, farm-field list, name prompt hook, validation, clone
//! round trip into a temporary `new_mods` folder, region patch, GUID
//! allocation and Esc/Enter/Close/double-click handling.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_features::editors::RegionSet;
use modtool_features::export::ExportLayout;
use modtool_features::translation::{CleanStringMode, clean_string};
use modtool_gui::clonefarmfield_ui::{
    BASE_GUID, CloneFarmFieldDialog, CloneFarmFieldOptions, build_farm_field_entries,
    collect_used_guids, find_field_wrapper, load_farm_field_entries, next_free_guid, pickup_layout,
};
use modtool_gui::form::Lang;
use modtool_gui::form_data_extra::form;
use modtool_gui::infomsg_ui;
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent, inspect, offscreen_ui_enabled};
use modtool_gui::resources::Resources;
use modtool_gui::texts::GameTexts;
use modtool_mods::ModOpsDocument;
use std::time::{Duration, SystemTime};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetClientRect, GetWindow, GetWindowLongPtrW,
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, IsWindow, IsWindowVisible, SendMessageW,
};

const LVM_GETCOLUMNWIDTH: u32 = 0x101D;
const FIELD_GUID: &str = "1010273";

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn shipped_res() -> PathBuf {
    workspace_root().join("ModTool_5.5/ModTool/res")
}

fn synthetic_field_wrapper(id: &str) -> String {
    format!(
        "<ModOps><ModOp GUID=\"{id}\" Type=\"replace\" Path=\"/\"><Asset>\
         <Template>Farmfield</Template><Values>\
         <Standard><GUID>{id}</GUID><Name>agriculture_04_field (Potato Field)</Name><ID>PotatoField</ID></Standard>\
         <Building><AssociatedRegions>Moderate;Colony01</AssociatedRegions></Building>\
         <Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>1</Amount></Item></Costs></Cost>\
         <ModuleIrrigation></ModuleIrrigation>\
         <Locked><DefaultLockedState>1</DefaultLockedState></Locked>\
         <Custom>keep-clone</Custom>\
         </Values></Asset></ModOp></ModOps>"
    )
}

fn write_texts(path: &Path, entries: &[(&str, &str)]) {
    let mut xml = String::from("<?xml version=\"1.0\"?>\n<TextExport><Texts>\n");
    for (guid, text) in entries {
        xml.push_str(&format!(
            "<Text><GUID>{guid}</GUID><Text>{text}</Text></Text>\n"
        ));
    }
    xml.push_str("</Texts></TextExport>\n");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, xml).unwrap();
}

struct Fixture {
    _temp: tempfile::TempDir,
    app: PathBuf,
    new_mods: PathBuf,
    texts_dir: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().expect("tempdir");
        let app = temp.path().join("app");
        let editor_files = app.join("EditorFiles");
        fs::create_dir_all(editor_files.join("_tAll")).unwrap();
        fs::create_dir_all(editor_files.join("_tFarmfieldsAll")).unwrap();
        fs::write(
            editor_files
                .join("_tAll")
                .join("1010273 [Kartoffelfeld].xml"),
            synthetic_field_wrapper(FIELD_GUID),
        )
        .unwrap();
        fs::write(
            editor_files.join("_tFarmfieldsAll/xml.list"),
            "100656 [Paprikafeld].xml\n1010270 [Getreidefeld].xml\n1010273 [Kartoffelfeld].xml\n",
        )
        .unwrap();
        let texts_dir = temp.path().join("texts");
        write_texts(
            &texts_dir.join("texts_english.xml"),
            &[
                ("100656", "Paprika Field"),
                ("1010270", "Grain Field"),
                ("1010273", "Potato Field"),
            ],
        );
        write_texts(
            &texts_dir.join("texts_german.xml"),
            &[
                ("100656", "Paprikafeld"),
                ("1010270", "Getreidefeld"),
                ("1010273", "Kartoffelfeld"),
            ],
        );
        let new_mods = app.join("new_mods");
        Self {
            _temp: temp,
            app,
            new_mods,
            texts_dir,
        }
    }

    fn resources(&self) -> Resources {
        let res = shipped_res();
        Resources::discover(
            None,
            Some(&res),
            None,
            Some(&self.texts_dir),
            Some(&self.app),
        )
    }

    fn layout(&self) -> ExportLayout {
        ExportLayout::new(&self.app)
            .with_new_mods_dir(&self.new_mods)
            .with_author("Test Author")
            .with_version("24.10.2022")
    }

    fn options(&self) -> CloneFarmFieldOptions {
        let mut options = CloneFarmFieldOptions::new(self.layout());
        options.editor_origin = Some((0, 0));
        options
    }
}

fn dummy_parent(resources: &Resources) -> NativeForm {
    let spec = form("F15").expect("F15 spec");
    NativeForm::create(
        &spec.window,
        spec.controls,
        spec.menus,
        resources,
        Lang::English,
        CreateOptions {
            hidden: true,
            ..Default::default()
        },
    )
    .expect("dummy parent")
}

fn hwnd_text(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return String::new();
    }
    let mut buffer = vec![0u16; len as usize + 1];
    let copied = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
}

fn instance_text(form: &NativeForm, instance: &str) -> String {
    form.hwnd_by_instance(instance)
        .map(hwnd_text)
        .unwrap_or_else(|| panic!("{instance} missing"))
}

fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut rect = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut rect);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

fn window_pos(hwnd: HWND) -> (i32, i32, i32, i32) {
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

#[test]
fn f25_spec_and_real_win32_form_english_and_german() {
    let spec = form("F25").expect("F25 registered");
    assert_eq!(spec.id, "F25");
    assert_eq!(spec.function, "CLONEFARMFIELD");
    assert_eq!(spec.kind, "dialog");
    assert_eq!(spec.inventory_total, 13);
    assert_eq!(spec.controls.len(), 12);
    assert_eq!(spec.skipped.len(), 1);
    assert_eq!(spec.skipped[0].instance, "F25-I0013");
    assert_eq!(spec.skipped[0].kind, "ListViewItem");
    assert_eq!(spec.menus.len(), 0);
    assert_eq!(spec.secondary_windows.len(), 1);
    assert_eq!(spec.secondary_windows[0].function, "SHOWINFOMSG");
    assert_eq!(spec.window.width, 300);
    assert_eq!(spec.window.height, 400);
    assert_eq!(spec.window.style, 0x8000_0000);
    assert_eq!(spec.window.exstyle, 0x0008_0000);
    assert_eq!(spec.window.color_key, 0x00FF_00FF);
    assert_eq!(spec.window.background, 0x00DA_CFA7);
    assert_eq!(spec.window.source_line, 57956);

    let by_var = |var: &str| {
        spec.controls
            .iter()
            .find(|control| control.var == var)
            .unwrap_or_else(|| panic!("{var} exists"))
    };
    let by_instance = |instance: &str| {
        spec.controls
            .iter()
            .find(|control| control.instance == instance)
            .unwrap_or_else(|| panic!("{instance} exists"))
    };
    let title = by_instance("F25-I0009");
    assert_eq!(title.text_en, "Clone");
    assert_eq!(title.text_de, "Klonen");
    assert_eq!(title.font.pt, 20.0);
    assert_eq!(title.font.weight, 800);
    assert_eq!(title.font.face, "Bookman Old Style");
    assert_eq!(title.fg, 15_843_084);
    assert_eq!(title.bg, -2);
    assert_eq!(title.rect.x, 16);
    assert_eq!(title.rect.w, 192);
    let list = by_var("$LFARMFIELDLIST");
    assert_eq!(list.text_en, "Farm Field|GUID");
    assert_eq!(list.style_value, 9);
    assert_eq!(list.bg, 14_340_007);
    assert_eq!(
        (list.rect.x, list.rect.y, list.rect.w, list.rect.h),
        (8, 52, 284, 300)
    );
    let clone = by_var("$BTCLONE");
    assert_eq!(clone.text_en, "Clone");
    assert_eq!(clone.text_de, "Klonen");
    assert_eq!(clone.tooltip_en, "Clone");
    assert_eq!(clone.font.pt, 10.0);
    assert_eq!(clone.font.weight, 800);
    assert_eq!(clone.bg, 14_340_007);
    assert_eq!(
        (clone.rect.x, clone.rect.y, clone.rect.w, clone.rect.h),
        (60, 360, 80, 24)
    );
    let close = by_var("$BTCLOSE");
    assert_eq!(close.text_en, "Close");
    assert_eq!(close.text_de, "Schließen");
    assert_eq!(
        (close.rect.x, close.rect.y, close.rect.w, close.rect.h),
        (160, 360, 80, 24)
    );
    assert_eq!(by_instance("F25-I0001").image, "top_clear.bmp");
    assert_eq!(by_instance("F25-I0008").image, "back_ne.bmp");

    let fixture = Fixture::new();
    let resources = fixture.resources();
    let options = fixture.options();
    let dialog =
        CloneFarmFieldDialog::open(std::ptr::null_mut(), Lang::English, &resources, &options)
            .expect("F25 opens");
    let hwnd = dialog.form.hwnd;
    assert_eq!(client_size(hwnd), (300, 400));
    // `MODTOOL_OFFSCREEN_UI=1` moves every NativeForm to (-32000, -32000);
    // the dialog otherwise opens at the centred editor origin (650, 146).
    let expected_pos = if offscreen_ui_enabled() {
        (-32000, -32000, 300, 400)
    } else {
        (650, 146, 300, 400)
    };
    assert_eq!(window_pos(hwnd), expected_pos);
    let exstyle = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 };
    assert_eq!(exstyle & 0x0008_0000, 0x0008_0000);
    assert_eq!(hwnd_text(hwnd), "");
    let children = inspect::children(hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    assert_eq!(children.len(), 13, "{by_class:?}"); // 12 controls + SysHeader32
    assert_eq!(by_class.get("Static").copied(), Some(9));
    assert_eq!(by_class.get("Button").copied(), Some(2));
    assert_eq!(by_class.get("SysListView32").copied(), Some(1));
    assert_eq!(by_class.get("SysHeader32").copied(), Some(1));

    assert_eq!(instance_text(&dialog.form, "F25-I0009"), "Clone");
    assert_eq!(dialog.form.text("$BTCLONE"), "Clone");
    assert_eq!(dialog.form.text("$BTCLOSE"), "Close");
    assert_eq!(dialog.entries().len(), 3);
    assert_eq!(dialog.entries()[0].id, "100656");
    assert_eq!(dialog.entries()[0].name, "Paprika Field");
    assert_eq!(dialog.form.listview_count("$LFARMFIELDLIST"), 3);
    assert_eq!(
        dialog.form.listview_cell("$LFARMFIELDLIST", 0, 0),
        "Paprika Field"
    );
    assert_eq!(dialog.form.listview_cell("$LFARMFIELDLIST", 0, 1), "100656");
    assert_eq!(
        dialog.form.listview_cell("$LFARMFIELDLIST", 2, 0),
        "Potato Field"
    );
    assert_eq!(
        dialog.form.listview_cell("$LFARMFIELDLIST", 2, 1),
        FIELD_GUID
    );
    let list_hwnd = dialog.form.hwnd_by_var("$LFARMFIELDLIST").unwrap();
    let width = unsafe { SendMessageW(list_hwnd, LVM_GETCOLUMNWIDTH, 0, 0) };
    assert_eq!(width, 284);
    assert_eq!(dialog.form.listview_selected("$LFARMFIELDLIST"), None);
    // Font/colour restored from the source (57967–57970), not the simulator's
    // row-property slide onto $BTCLOSE.
    let close_spec = dialog
        .form
        .specs
        .iter()
        .find(|spec| spec.var == "$BTCLOSE")
        .unwrap();
    assert_eq!(close_spec.font.pt, 10.0);
    assert_eq!(close_spec.font.weight, 800);
    assert_eq!(close_spec.font.face, "Bookman Old Style");
    assert_eq!(close_spec.fg, -1);
    assert_eq!(close_spec.bg, 14_340_007);
    drop(dialog);

    // German open: translated captions and German list names.
    let dialog =
        CloneFarmFieldDialog::open(std::ptr::null_mut(), Lang::German, &resources, &options)
            .expect("F25 opens in German");
    assert_eq!(dialog.form.lang, Lang::German);
    assert_eq!(instance_text(&dialog.form, "F25-I0009"), "Klonen");
    assert_eq!(dialog.form.text("$BTCLONE"), "Klonen");
    assert_eq!(dialog.form.text("$BTCLOSE"), "Schließen");
    assert_eq!(
        dialog.form.listview_cell("$LFARMFIELDLIST", 2, 0),
        "Kartoffelfeld"
    );
    assert_eq!(
        dialog.form.listview_cell("$LFARMFIELDLIST", 2, 1),
        FIELD_GUID
    );
    drop(dialog);

    // Pure helpers: list override, case-insensitive wrapper lookup, entries.
    let empty = load_farm_field_entries(
        &fixture.app.join("EditorFiles"),
        &GameTexts::default(),
        Some(""),
    );
    assert!(empty.is_empty());
    let entries = build_farm_field_entries("1010273 [Kartoffelfeld].xml\n", &GameTexts::default());
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].list_view_text, "1010273|1010273");
    let editor_files = fixture.app.join("EditorFiles");
    let wrapper = find_field_wrapper(&editor_files, FIELD_GUID, false).expect("wrapper");
    assert!(wrapper.ends_with("1010273 [Kartoffelfeld].xml"));
    assert!(find_field_wrapper(&editor_files, "999999", false).is_none());
    let mut no_list = fixture.options();
    no_list.list_text = Some(String::new());
    let dialog =
        CloneFarmFieldDialog::open(std::ptr::null_mut(), Lang::English, &resources, &no_list)
            .expect("F25 opens with empty list");
    assert_eq!(dialog.form.listview_count("$LFARMFIELDLIST"), 0);
}

#[test]
fn clone_success_writes_mod_folder_and_result() {
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let parent = dummy_parent(&resources);
    let mut options = fixture.options();
    options.regions = RegionSet {
        moderate: true,
        ..RegionSet::new()
    };
    options.new_guid = Some("1400000500".to_owned());
    let mut dialog = CloneFarmFieldDialog::open(parent.hwnd, Lang::English, &resources, &options)
        .expect("F25 opens");
    assert_eq!(
        unsafe { IsWindowEnabled(parent.hwnd) },
        0,
        "parent disabled"
    );
    dialog.test_select_row(2);
    assert_eq!(dialog.form.listview_selected("$LFARMFIELDLIST"), Some(2));
    dialog.set_name_prompt(|| Some("My Field (ä!)".to_owned()));
    assert!(dialog.test_click("$BTCLONE"));
    assert!(dialog.done);
    assert!(!dialog.cancelled);
    assert_ne!(
        unsafe { IsWindowEnabled(parent.hwnd) },
        0,
        "parent restored"
    );
    let result = dialog.result.take().expect("result");
    assert_eq!(result.source_guid, FIELD_GUID);
    assert_eq!(result.new_guid, "1400000500");
    assert_eq!(result.display_name, "My Field (ä!)");
    assert_eq!(result.mod_folder, "field_my_field__ae__");
    assert_eq!(result.folder_name, "_field_my_field__ae__");
    let mod_dir = fixture.new_mods.join("_field_my_field__ae__");
    assert_eq!(result.mod_dir, mod_dir);
    let expected_files: Vec<String> = {
        let mut files = vec![
            "data/config/export/main/asset/assets.xml".to_owned(),
            "modtool.tag".to_owned(),
        ];
        for language in [
            "english",
            "german",
            "french",
            "italian",
            "chinese",
            "japanese",
            "korean",
            "polish",
            "russian",
            "spanish",
            "taiwanese",
        ] {
            files.push(format!("data/config/gui/texts_{language}.xml"));
        }
        files.sort();
        files
    };
    assert_eq!(result.files, expected_files);
    for file in &expected_files {
        assert!(mod_dir.join(file).is_file(), "missing {file}");
    }
    // PICKUPMODS("field_" & $MODNAME) (58010) imported the fresh clone into
    // the sandbox EditorFiles (wrappers in _tFarmfieldsMODs and _tAll).
    let pickup = result.pickup.as_ref().expect("PICKUPMODS pickup report");
    assert_eq!(pickup.mods_seen, 1);
    assert!(pickup.mods_skipped.is_empty(), "{:?}", pickup.mods_skipped);
    assert!(pickup.production_chains.is_empty());
    assert!(pickup.warnings.is_empty(), "{:?}", pickup.warnings);
    assert_eq!(pickup.picked.len(), 1);
    let picked = &pickup.picked[0];
    assert_eq!(picked.mod_folder, "_field_my_field__ae__");
    assert_eq!(picked.guid, "1400000500");
    assert!(picked.template.eq_ignore_ascii_case("Farmfield"));
    assert_eq!(picked.content_type, "Farm Field");
    assert_eq!(
        picked.destination_folder.as_deref(),
        Some("_tFarmfieldsMODs")
    );
    assert!(!picked.icon_only && !picked.icons_copied);
    let cleaned_name = clean_string("My Field (ä!)", CleanStringMode::Other);
    assert!(!cleaned_name.is_empty());
    let wrapper_name = format!("1400000500 [{cleaned_name}_MOD].xml");
    let expected_pickup_files = [
        fixture
            .app
            .join("EditorFiles/_tFarmfieldsMODs")
            .join(&wrapper_name),
        fixture.app.join("EditorFiles/_tAll").join(&wrapper_name),
    ];
    assert_eq!(picked.editor_files, expected_pickup_files);
    for file in &expected_pickup_files {
        assert!(file.starts_with(&fixture.app), "{}", file.display());
        let text = fs::read_to_string(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        assert!(text.contains("<ModOps>"), "{text}");
        assert!(text.contains("<GUID>1400000500</GUID>"), "{text}");
    }
    assert_eq!(result.pickup_imported(), 1);
    assert!(result.pickup_warnings().is_empty());
    assert_eq!(result.pickup_error, None);
    assert!(
        result.notes.iter().all(|note| {
            !note.to_lowercase().contains("not ported") && !note.contains("not_ported")
        }),
        "{:?}",
        result.notes
    );
    let notices = dialog.take_notices();
    assert!(
        notices
            .iter()
            .any(|notice| !notice.error && notice.text == "Success."),
        "{notices:?}"
    );
    let report = result.report();
    assert!(report.contains("clonefarmfield_ok: true"), "{report}");
    assert!(
        report.contains("clonefarmfield_new_guid: 1400000500"),
        "{report}"
    );
    assert!(report.contains("clonefarmfield_pickup: ok"), "{report}");
    assert!(
        report.contains("clonefarmfield_pickup_picked: 1"),
        "{report}"
    );
    assert!(
        report.contains("clonefarmfield_pickup_guid: 1400000500"),
        "{report}"
    );
    assert!(
        report.contains("clonefarmfield_pickup_editor_files: ["),
        "{report}"
    );
    assert!(
        report.contains("clonefarmfield_pickup_warnings: []"),
        "{report}"
    );
    assert!(
        report.contains("clonefarmfield_pickup_error: none"),
        "{report}"
    );
    assert!(
        !report.contains("not_ported") && !report.to_lowercase().contains("not ported"),
        "{report}"
    );

    // SHOWINFOMSG("Success.", 800, $COL_GREEN) (58012): non-blocking F17
    // overlay owned by the restored parent.
    let overlay = dialog.info_overlay().expect("success overlay");
    assert!(overlay.is_visible());
    assert_eq!(overlay.layout.text, "Success.");
    assert!(overlay.layout.header.is_none());
    assert_eq!(overlay.color(), infomsg_ui::COL_GREEN);
    assert_eq!(overlay.close_ms, Some(800));
    assert!(!overlay.is_modal());
    assert!(overlay.layout.ok_rect.is_none());
    let overlay_hwnd = overlay.hwnd();
    assert_ne!(unsafe { IsWindowVisible(overlay_hwnd) }, 0);
    assert_eq!(unsafe { GetWindow(overlay_hwnd, GW_OWNER) }, parent.hwnd);
    let overlay = dialog.take_info_overlay().expect("overlay handle");
    drop(overlay);
    assert_eq!(unsafe { IsWindow(overlay_hwnd) }, 0);

    // assets.xml is a valid ModOps document with the MODCLONE + field patches.
    let assets_text =
        fs::read_to_string(mod_dir.join("data/config/export/main/asset/assets.xml")).unwrap();
    let assets = ModOpsDocument::parse(&assets_text).expect("assets parses");
    assert!(
        !assets.has_errors(),
        "{:?}",
        assets.errors().collect::<Vec<_>>()
    );
    assert!(assets_text.contains("GUID=\"130248\""));
    assert!(assets_text.contains("Type=\"addnextsibling\""));
    assert!(!assets_text.contains("Path=\"/\""));
    assert!(assets_text.contains("<GUID>1400000500</GUID>"));
    assert!(!assets_text.contains("<ID>PotatoField</ID>"));
    assert!(assets_text.contains("<DefaultLockedState>0</DefaultLockedState>"));
    assert!(
        assets_text
            .contains("<AssociatedRegions>Moderate;Colony01;Africa;Arctic</AssociatedRegions>")
    );
    assert!(assets_text.contains("<RequiresIrrigation>0</RequiresIrrigation>"));
    assert!(assets_text.contains("<Custom>keep-clone</Custom>"));
    // modtool.tag written into the actual sorted folder with the real GUID.
    let tag = fs::read_to_string(mod_dir.join("modtool.tag")).unwrap();
    assert!(
        tag.starts_with("[ModTool]\nFarm Field\n\nGUIDs used:\n"),
        "{tag:?}"
    );
    assert!(tag.contains("1400000500"), "{tag:?}");
    assert!(!fixture.new_mods.join("field_my_field__ae__").exists());
    // SAVELANGUAGES: all 11 files with <new GUID> -> display name.
    for language in [
        "english",
        "german",
        "french",
        "italian",
        "chinese",
        "japanese",
        "korean",
        "polish",
        "russian",
        "spanish",
        "taiwanese",
    ] {
        let path = mod_dir.join(format!("data/config/gui/texts_{language}.xml"));
        let text = fs::read_to_string(&path).unwrap();
        let document = ModOpsDocument::parse(&text).unwrap_or_else(|e| panic!("{language}: {e}"));
        assert!(
            document
                .errors()
                .all(|issue| format!("{:?}", issue.code) == "MissingGuid"),
            "{language}: {:?}",
            document.errors().collect::<Vec<_>>()
        );
        assert!(
            text.contains("<GUID>1400000500</GUID>"),
            "{language}: {text}"
        );
        assert!(
            text.contains("<Text>My Field (ä!)</Text>"),
            "{language}: {text}"
        );
    }
    // Empty CREATEMODROOT subfolders also exist.
    assert!(mod_dir.join("data/modgraphics/icons").is_dir());
    assert!(mod_dir.join("data/modgraphics/models").is_dir());
}

#[test]
fn clone_validation_errors_and_region_patch() {
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let mut options = fixture.options();
    options.regions = RegionSet {
        moderate: true,
        ..RegionSet::new()
    };
    options.new_guid = Some("1400000501".to_owned());
    let mut dialog =
        CloneFarmFieldDialog::open(std::ptr::null_mut(), Lang::English, &resources, &options)
            .expect("F25 opens");
    // No selection.
    dialog.set_name_prompt(|| Some("Field".to_owned()));
    assert!(!dialog.test_click("$BTCLONE"));
    assert!(!dialog.done);
    let notices = dialog.take_notices();
    assert!(
        notices
            .iter()
            .any(|notice| notice.error && notice.text.contains("select a farm field"))
    );
    // Empty / cancelled name prompt: no clone, no notice, dialog stays open.
    dialog.test_select_row(2);
    dialog.set_name_prompt(|| Some(String::new()));
    assert!(!dialog.test_click("$BTCLONE"));
    assert!(!dialog.done);
    dialog.set_name_prompt(|| None);
    assert!(!dialog.test_click("$BTCLONE"));
    assert!(!dialog.done);
    assert!(dialog.take_notices().is_empty());
    // Missing wrapper for row 0 (100656).
    dialog.test_select_row(0);
    dialog.set_name_prompt(|| Some("Paprika Clone".to_owned()));
    assert!(!dialog.test_click("$BTCLONE"));
    assert!(!dialog.done);
    let notices = dialog.take_notices();
    assert!(
        notices
            .iter()
            .any(|notice| notice.error && notice.text.contains("not found in EditorFiles/_tAll")),
        "{notices:?}"
    );
    // Whitespace-only name rejected by the backend, not turned into field____.
    dialog.test_select_row(2);
    dialog.set_name_prompt(|| Some("   ".to_owned()));
    assert!(!dialog.test_click("$BTCLONE"));
    assert!(!dialog.done);
    let notices = dialog.take_notices();
    assert!(
        notices
            .iter()
            .any(|notice| notice.error && notice.text.contains("must not be empty")),
        "{notices:?}"
    );
    assert!(!fixture.new_mods.exists() || fs::read_dir(&fixture.new_mods).unwrap().count() == 0);
    // Empty name through the core returns Ok(None).
    assert_eq!(dialog.clone_field("").expect("empty is ignored"), None);

    // Africa region: the RequiresIrrigation patch is skipped; Enter clones.
    let mut africa = options;
    africa.regions = RegionSet {
        africa: true,
        ..RegionSet::new()
    };
    africa.new_guid = Some("1400000501".to_owned());
    let mut dialog =
        CloneFarmFieldDialog::open(std::ptr::null_mut(), Lang::English, &resources, &africa)
            .expect("F25 opens for Africa");
    dialog.test_select_row(2);
    dialog.set_name_prompt(|| Some("Field Africa".to_owned()));
    assert!(dialog.test_key(0x0D), "Enter triggers Clone");
    let result = dialog.result.take().expect("Africa clone");
    assert_eq!(result.new_guid, "1400000501");
    assert_eq!(result.mod_folder, "field_field_africa");
    let assets_text = fs::read_to_string(
        result
            .mod_dir
            .join("data/config/export/main/asset/assets.xml"),
    )
    .unwrap();
    assert!(
        assets_text
            .contains("<AssociatedRegions>Moderate;Colony01;Africa;Arctic</AssociatedRegions>")
    );
    assert!(!assets_text.contains("RequiresIrrigation"));
}

#[test]
fn clone_guid_allocation_keys_and_shipped_tree_guard() {
    // Pure GUID helpers.
    assert_eq!(
        next_free_guid(BASE_GUID, &[BASE_GUID, BASE_GUID + 1]),
        BASE_GUID + 2
    );
    assert_eq!(next_free_guid(BASE_GUID, &[]), BASE_GUID);
    let fixture = Fixture::new();
    let existing = fixture
        .new_mods
        .join("_existing/data/config/export/main/asset");
    fs::create_dir_all(&existing).unwrap();
    fs::write(
        existing.join("assets.xml"),
        format!(
            "<ModOps><ModOp GUID=\"1\" Type=\"replace\" Path=\"/\"><Asset><Template>Farmfield</Template>\
             <Values><Standard><GUID>{BASE_GUID}</GUID></Standard></Values></Asset></ModOp></ModOps>"
        ),
    )
    .unwrap();
    let used = collect_used_guids(&fixture.new_mods);
    assert!(used.contains(&BASE_GUID));
    let resources = fixture.resources();
    let options = fixture.options();
    let mut dialog =
        CloneFarmFieldDialog::open(std::ptr::null_mut(), Lang::English, &resources, &options)
            .expect("F25 opens");
    dialog.test_select_row(2);
    dialog.set_name_prompt(|| Some("Auto Guid".to_owned()));
    assert!(dialog.test_click("$BTCLONE"));
    let result = dialog.result.take().expect("auto GUID result");
    assert_eq!(result.new_guid, (BASE_GUID + 1).to_string());
    assert_eq!(result.folder_name, "_field_auto_guid");

    // Esc cancels.
    let mut dialog =
        CloneFarmFieldDialog::open(std::ptr::null_mut(), Lang::English, &resources, &options)
            .expect("F25 opens");
    assert!(dialog.test_key(0x1B));
    assert!(dialog.done && dialog.cancelled && dialog.result.is_none());

    // Close button cancels.
    let mut dialog =
        CloneFarmFieldDialog::open(std::ptr::null_mut(), Lang::English, &resources, &options)
            .expect("F25 opens");
    assert!(dialog.test_click("$BTCLOSE"));
    assert!(dialog.done && dialog.cancelled && dialog.result.is_none());

    // WM_CLOSE cancels.
    let mut dialog =
        CloneFarmFieldDialog::open(std::ptr::null_mut(), Lang::English, &resources, &options)
            .expect("F25 opens");
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Close { window: hwnd }));
    assert!(dialog.done && dialog.cancelled && dialog.result.is_none());

    // ListView double-click clones like $IDDBLCLK = 69001 ($BTCLONE).
    let mut dialog =
        CloneFarmFieldDialog::open(std::ptr::null_mut(), Lang::English, &resources, &options)
            .expect("F25 opens");
    dialog.test_select_row(2);
    dialog.set_name_prompt(|| Some("Double Click".to_owned()));
    assert!(dialog.test_double_click_list());
    assert!(dialog.done && !dialog.cancelled);
    let result = dialog.result.take().expect("double-click clone");
    assert_eq!(result.mod_folder, "field_double_click");
    assert_eq!(result.new_guid, (BASE_GUID + 2).to_string());

    // The shipped read-only tree is refused.
    let shipped = workspace_root().join("ModTool_5.5/ModTool");
    if shipped.is_dir() {
        let mut guard = fixture.options();
        guard.layout = ExportLayout::new(&shipped).with_new_mods_dir(shipped.join("new_mods"));
        let error =
            CloneFarmFieldDialog::open(std::ptr::null_mut(), Lang::English, &resources, &guard)
                .err()
                .expect("shipped tree refused");
        assert!(error.contains("read-only shipped ModTool tree"), "{error}");
    }
}

/// Top-level `ModToolNativeGui` windows owned by `parent` (hidden/owned test
/// forms only; never touches other processes).
fn owned_native_windows(parent: HWND) -> Vec<HWND> {
    struct Search {
        parent: HWND,
        found: Vec<HWND>,
    }
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> i32 {
        let search = unsafe { &mut *(lparam as *mut Search) };
        if unsafe { GetWindow(hwnd, GW_OWNER) } == search.parent {
            let mut class = [0u16; 64];
            let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
            let name = String::from_utf16_lossy(&class[..len.max(0) as usize]);
            if name == "ModToolNativeGui" {
                search.found.push(hwnd);
            }
        }
        1
    }
    let mut search = Search {
        parent,
        found: Vec::new(),
    };
    unsafe { EnumWindows(Some(callback), &mut search as *mut Search as LPARAM) };
    search.found
}

fn fingerprint_dir(dir: &Path, out: &mut Vec<(PathBuf, u64, SystemTime)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            fingerprint_dir(&path, out);
        } else {
            out.push((
                path,
                meta.len(),
                meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            ));
        }
    }
}

/// Metadata fingerprint of the shipped directories `PICKUPMODS` could write
/// (`_tFarmfieldsMODs`, `_tAll`, `new_mods`, `modgraphics`), read-only scan.
fn shipped_fingerprint() -> Vec<(PathBuf, u64, SystemTime)> {
    let root = workspace_root().join("ModTool_5.5/ModTool");
    let mut out = Vec::new();
    for dir in [
        root.join("EditorFiles/_tFarmfieldsMODs"),
        root.join("EditorFiles/_tAll"),
        root.join("new_mods"),
        root.join("modgraphics"),
    ] {
        fingerprint_dir(&dir, &mut out);
    }
    out.sort();
    out
}

#[test]
fn clone_pickup_imports_into_sandbox_and_shows_success_overlay() {
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let parent = dummy_parent(&resources);
    let mut options = fixture.options();
    options.new_guid = Some("1400000502".to_owned());

    // PickupLayout mirrors the writable ExportLayout sandbox (never shipped).
    let layout = pickup_layout(&options.layout);
    assert_eq!(layout.app_dir, fixture.app);
    assert_eq!(layout.new_mods_dir, fixture.new_mods);
    assert!(layout.modtool_first, "SORTER() == \"_\"");
    let no_prefix = fixture.layout().with_modtool_first(false);
    assert_eq!(no_prefix.sorter(), "");
    assert!(!pickup_layout(&no_prefix).modtool_first);

    let before = shipped_fingerprint();
    let mut dialog = CloneFarmFieldDialog::open(parent.hwnd, Lang::English, &resources, &options)
        .expect("F25 opens");
    dialog.test_select_row(2);
    dialog.set_name_prompt(|| Some("My Field (ä!)".to_owned()));
    assert!(dialog.test_click("$BTCLONE"));
    assert!(dialog.done && !dialog.cancelled);
    let result = dialog.result.take().expect("result");
    assert_eq!(result.new_guid, "1400000502");
    assert_eq!(
        result.mod_dir,
        fixture.new_mods.join("_field_my_field__ae__")
    );

    let pickup = result.pickup.as_ref().expect("pickup report");
    assert_eq!(pickup.mods_seen, 1);
    assert!(pickup.mods_skipped.is_empty(), "{:?}", pickup.mods_skipped);
    assert!(pickup.production_chains.is_empty());
    assert!(pickup.warnings.is_empty(), "{:?}", pickup.warnings);
    assert_eq!(pickup.picked.len(), 1);
    let picked = &pickup.picked[0];
    assert_eq!(picked.mod_folder, "_field_my_field__ae__");
    assert_eq!(picked.guid, "1400000502");
    assert!(picked.template.eq_ignore_ascii_case("Farmfield"));
    assert_eq!(picked.content_type, "Farm Field");
    assert_eq!(
        picked.destination_folder.as_deref(),
        Some("_tFarmfieldsMODs")
    );
    assert!(!picked.icon_only && !picked.icons_copied);
    let cleaned = clean_string("My Field (ä!)", CleanStringMode::Other);
    let wrapper = format!("1400000502 [{cleaned}_MOD].xml");
    let picked_mod_folder = fixture
        .app
        .join("EditorFiles/_tFarmfieldsMODs")
        .join(&wrapper);
    let picked_t_all = fixture.app.join("EditorFiles/_tAll").join(&wrapper);
    assert_eq!(
        picked.editor_files,
        [picked_mod_folder.clone(), picked_t_all.clone()]
    );
    for file in &picked.editor_files {
        assert!(
            file.starts_with(&fixture.app),
            "{} not under temp sandbox",
            file.display()
        );
        let text = fs::read_to_string(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        assert!(text.contains("<ModOps>"), "{text}");
        assert!(text.contains("<GUID>1400000502</GUID>"), "{text}");
        assert!(
            !file.to_string_lossy().contains("ModTool_5.5"),
            "{}",
            file.display()
        );
    }
    // Shipped ModTool_5.5 is untouched (metadata fingerprint + absent paths).
    let shipped = workspace_root().join("ModTool_5.5/ModTool");
    assert!(
        !shipped
            .join("EditorFiles/_tFarmfieldsMODs")
            .join(&wrapper)
            .exists()
    );
    assert!(!shipped.join("EditorFiles/_tAll").join(&wrapper).exists());
    assert!(!shipped.join("new_mods/_field_my_field__ae__").exists());
    assert_eq!(
        before,
        shipped_fingerprint(),
        "shipped ModTool_5.5 tree unchanged"
    );

    assert_eq!(result.pickup_imported(), 1);
    assert!(result.pickup_warnings().is_empty());
    assert!(result.pickup_error.is_none());
    assert!(
        result.notes.iter().all(|note| {
            !note.to_lowercase().contains("not ported") && !note.contains("not_ported")
        }),
        "{:?}",
        result.notes
    );
    let report = result.report();
    assert!(report.contains("clonefarmfield_pickup: ok"), "{report}");
    assert!(
        report.contains("clonefarmfield_pickup_picked: 1"),
        "{report}"
    );
    assert!(
        report.contains("clonefarmfield_pickup_guid: 1400000502"),
        "{report}"
    );
    assert!(report.contains(&wrapper), "{report}");
    assert!(report.contains("_tFarmfieldsMODs"), "{report}");
    assert!(report.contains("_tAll"), "{report}");
    assert!(
        report.contains("clonefarmfield_pickup_warnings: []"),
        "{report}"
    );
    assert!(
        report.contains("clonefarmfield_pickup_error: none"),
        "{report}"
    );
    let lower = report.to_lowercase();
    assert!(
        !lower.contains("not ported") && !lower.contains("not_ported"),
        "{report}"
    );
    assert!(!lower.contains("pickupmods cache import"), "{report}");

    // Non-blocking F17 SHOWINFOMSG("Success.", 800, $COL_GREEN) overlay.
    let overlay = dialog.info_overlay().expect("success overlay");
    assert!(overlay.is_visible());
    assert_eq!(overlay.layout.text, "Success.");
    assert!(overlay.layout.header.is_none());
    assert_eq!(overlay.color(), infomsg_ui::COL_GREEN);
    assert_eq!(overlay.close_ms, Some(800));
    assert!(!overlay.is_modal());
    assert!(overlay.layout.ok_rect.is_none());
    let overlay_hwnd = overlay.hwnd();
    assert_ne!(unsafe { IsWindowVisible(overlay_hwnd) }, 0);
    assert_eq!(unsafe { GetWindow(overlay_hwnd, GW_OWNER) }, parent.hwnd);
    let opened = overlay.opened;
    let overlay = dialog.info_overlay_mut().unwrap();
    assert!(!overlay.tick_at(opened + Duration::from_millis(799)));
    assert!(overlay.is_visible());
    assert!(overlay.tick_at(opened + Duration::from_millis(800)));
    assert!(overlay.is_closed() && !overlay.is_visible());
    drop(dialog.take_info_overlay());
    assert_eq!(
        unsafe { IsWindow(overlay_hwnd) },
        0,
        "overlay window destroyed"
    );
    assert_ne!(
        unsafe { IsWindowEnabled(parent.hwnd) },
        0,
        "parent restored"
    );
    drop(dialog);
    assert!(
        owned_native_windows(parent.hwnd).is_empty(),
        "no lingering F25/overlay window"
    );
}

#[test]
fn clone_pickup_failure_recorded_and_german_success_overlay() {
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let parent = dummy_parent(&resources);
    let mut options = fixture.options();
    options.new_guid = Some("1400000503".to_owned());
    // Force PICKUPMODS to fail while writing the Farm Field wrapper: the
    // destination folder path exists as a file. The clone itself must still
    // succeed and be returned with the pickup error recorded.
    let blocked = fixture.app.join("EditorFiles/_tFarmfieldsMODs");
    fs::write(&blocked, b"not a directory").unwrap();
    let mut dialog = CloneFarmFieldDialog::open(parent.hwnd, Lang::German, &resources, &options)
        .expect("F25 opens");
    dialog.test_select_row(2);
    dialog.set_name_prompt(|| Some("Mein Feld".to_owned()));
    assert!(dialog.test_click("$BTCLONE"));
    assert!(dialog.done && !dialog.cancelled);
    let result = dialog.result.take().expect("clone survives pickup failure");
    assert_eq!(result.new_guid, "1400000503");
    assert_eq!(result.mod_dir, fixture.new_mods.join("_field_mein_feld"));
    assert!(result.mod_dir.join("modtool.tag").is_file());
    assert!(
        result
            .mod_dir
            .join("data/config/export/main/asset/assets.xml")
            .is_file()
    );
    assert!(result.pickup.is_none());
    let error = result
        .pickup_error
        .as_deref()
        .expect("pickup error recorded");
    assert!(!error.is_empty());
    assert!(
        result
            .notes
            .iter()
            .any(|note| note.contains("PICKUPMODS failed:")),
        "{:?}",
        result.notes
    );
    assert!(
        result.notes.iter().all(|note| {
            !note.to_lowercase().contains("not ported") && !note.contains("not_ported")
        }),
        "{:?}",
        result.notes
    );
    assert_eq!(result.pickup_imported(), 0);
    assert!(result.pickup_warnings().is_empty());
    let report = result.report();
    assert!(report.contains("clonefarmfield_pickup: failed"), "{report}");
    assert!(report.contains("clonefarmfield_pickup_error: "), "{report}");
    assert!(report.contains(error), "{report}");
    assert!(
        !report.contains("not_ported") && !report.to_lowercase().contains("not ported"),
        "{report}"
    );
    // The first destination failed before the _tAll copy: no wrapper for the
    // new GUID landed anywhere under the sandbox EditorFiles/_tAll.
    let t_all_entries: Vec<String> = fs::read_dir(fixture.app.join("EditorFiles/_tAll"))
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        !t_all_entries
            .iter()
            .any(|name| name.starts_with("1400000503")),
        "{t_all_entries:?}"
    );

    // Notices: source-like German success text, never an error.
    let notices = dialog.take_notices();
    assert!(
        notices
            .iter()
            .any(|notice| !notice.error && notice.text == "Erfolg."),
        "{notices:?}"
    );
    // German SHOWINFOMSG("Erfolg.", 800, $COL_GREEN) toast: Esc does not
    // close a non-modal auto-hide toast, the 800 ms timer does.
    let overlay = dialog.info_overlay().expect("German success overlay");
    assert!(overlay.is_visible());
    assert_eq!(overlay.layout.text, "Erfolg.");
    assert_eq!(overlay.color(), infomsg_ui::COL_GREEN);
    assert_eq!(overlay.close_ms, Some(800));
    assert!(!overlay.is_modal());
    let overlay_hwnd = overlay.hwnd();
    let opened = overlay.opened;
    let overlay = dialog.info_overlay_mut().unwrap();
    let window = overlay.form.hwnd as isize;
    assert!(!overlay.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window,
    }));
    assert!(!overlay.tick_at(opened + Duration::from_millis(100)));
    assert!(overlay.is_visible());
    assert!(overlay.tick_at(opened + Duration::from_millis(800)));
    assert!(overlay.is_closed());
    drop(dialog.take_info_overlay());
    assert_eq!(unsafe { IsWindow(overlay_hwnd) }, 0);
    drop(dialog);
    assert!(owned_native_windows(parent.hwnd).is_empty());
}
