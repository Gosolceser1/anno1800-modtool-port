//! Native `GLOBALFINDER` (F55) tests: generated layout, catalog loading from
//! `EditorFiles\**\xml.list` + `_tAll` templates + game texts, `FINDASSET`
//! search/filter, debounce, single/multiple results, `QUICKDICT` chooser,
//! Enter/Esc/close/cancel, `$LASTUSERINPUT`, language switch and the modal
//! blocking helper.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use modtool_gui::dialogs::{last_user_input, set_last_user_input};
use modtool_gui::finder_ui::{
    COL_BACKCOLOR, COL_GREEN, COL_RED, FINDER_DEBOUNCE, FINDER_HEIGHT, FINDER_OWNER_OFFSET,
    FINDER_WIDTH, FinderCatalog, FinderDialog, FinderEditorMode, FinderEntry, FinderOptions,
    editor_from_template, global_finder,
};
use modtool_gui::form::{Lang, translate};
use modtool_gui::form_data_extra::form;
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent, inspect};
use modtool_gui::resources::Resources;
use tempfile::tempdir;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetWindowLongPtrW, GetWindowRect,
};

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn class_counts(form: &NativeForm) -> (BTreeMap<String, usize>, usize) {
    let children = inspect::children(form.hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    (by_class, children.len())
}

fn window_rect(hwnd: windows_sys::Win32::Foundation::HWND) -> (i32, i32, i32, i32) {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) };
    (
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    )
}

fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dir");
    }
    fs::write(path, content).expect("write fixture file");
}

fn make_parent(resources: &Resources) -> NativeForm {
    let window = modtool_gui::form::WindowSpec {
        title: "Parent",
        width: 400,
        height: 300,
        style: 0x8000_0000,
        exstyle: 0x0008_0000,
        color_key: 0x00FF_00FF,
        background: 0x00DA_CFA7,
        function: "TEST_PARENT",
        source_line: 0,
    };
    NativeForm::create(
        &window,
        &[],
        &[],
        resources,
        Lang::English,
        CreateOptions::default(),
    )
    .expect("parent form")
}

fn entry(guid: &str, text: &str, template: Option<&str>) -> FinderEntry {
    FinderEntry {
        guid: guid.to_owned(),
        text: text.to_owned(),
        template: template.map(str::to_owned),
    }
}

fn sample_catalog(global_search: bool) -> FinderCatalog {
    FinderCatalog::from_entries(
        vec![
            entry("1010195", "Potatoes", Some("GuildhouseItem")),
            entry("1010196", "Seed Potatoes", Some("Product")),
            entry("1500000000", "Wood MOD", Some("Product")),
            entry("1500000001", "Mystery", None),
        ],
        global_search,
    )
}

fn finder_options<'a>(text: &'a str, default: &'a str) -> FinderOptions<'a> {
    FinderOptions {
        text,
        default,
        debounce: Duration::ZERO,
        modal: true,
        on_opened: None,
    }
}

fn type_query(dialog: &mut FinderDialog, text: &str) {
    dialog.set_query(text);
    let id = dialog.form.control_id_for_var("$DUSERINPUT").unwrap();
    let window = dialog.form.hwnd as isize;
    dialog.handle_event(UiEvent::Command {
        window,
        id,
        code: 0x0300, // EN_CHANGE
    });
}

fn click(dialog: &mut FinderDialog, var: &str) -> bool {
    let id = dialog.form.control_id_for_var(var).unwrap();
    let window = dialog.form.hwnd as isize;
    dialog.handle_event(UiEvent::Command {
        window,
        id,
        code: 0,
    })
}

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

#[test]
fn finder_window_matches_f55_layout() {
    let spec = form("F55").expect("F55 spec");
    assert_eq!(spec.inventory_total, 19);
    assert_eq!(spec.controls.len(), 19);
    assert!(spec.skipped.is_empty());
    assert!(spec.menus.is_empty());

    let resources = resources();
    let form_en = NativeForm::create(
        &spec.window,
        spec.controls,
        spec.menus,
        &resources,
        Lang::English,
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    )
    .expect("native F55 form");
    let (by_class, total) = class_counts(&form_en);
    // 19 controls: 4 Pic + 11 Label = 15 Static, 3 Buttons, 1 Edit.
    assert_eq!(total, 19, "{by_class:?}");
    assert_eq!(by_class.get("Static").copied(), Some(15));
    assert_eq!(by_class.get("Button").copied(), Some(3));
    assert_eq!(by_class.get("Edit").copied(), Some(1));

    let style = unsafe { GetWindowLongPtrW(form_en.hwnd, GWL_STYLE) as u32 };
    let exstyle = unsafe { GetWindowLongPtrW(form_en.hwnd, GWL_EXSTYLE) as u32 };
    assert_eq!(style & 0x8000_0000, 0x8000_0000, "WS_POPUP");
    assert_eq!(exstyle & 0x0008_0000, 0x0008_0000, "WS_EX_LAYERED");
    let (_, _, width, height) = window_rect(form_en.hwnd);
    assert_eq!((width, height), (FINDER_WIDTH, FINDER_HEIGHT));

    assert_eq!(form_en.text("$DTEXT"), "");
    assert_eq!(form_en.text("$DSTATUS1"), "");
    assert_eq!(form_en.text("$DSTATUS2"), "");
    assert_eq!(form_en.text("$DUSERINPUTOVER"), "...");
    assert_eq!(form_en.text("$DUSERINPUTGUID"), "");
    assert_eq!(form_en.text("$DUSERINPUTTEMPLATE"), "");
    assert_eq!(form_en.text("$DUSERINPUTCOUNT"), "0");
    assert_eq!(form_en.text("$DUSERINPUT"), "");
    assert_eq!(form_en.text("$_OK"), "Load object");
    assert_eq!(form_en.text("$_NO"), "Cancel");
    for var in [
        "$DTEXT",
        "$DSTATUS1",
        "$DSTATUS2",
        "$DUSERINPUTOVER",
        "$DUSERINPUTGUID",
        "$DUSERINPUTTEMPLATE",
        "$DUSERINPUTCOUNT",
        "$DUSERINPUT",
        "$_OK",
        "$_NO",
    ] {
        assert!(form_en.hwnd_by_var(var).is_some(), "{var}");
    }
    drop(form_en);

    // German branch: spec table texts (translated labels/buttons).
    let form_de = NativeForm::create(
        &spec.window,
        spec.controls,
        spec.menus,
        &resources,
        Lang::German,
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    )
    .expect("native F55 form (German)");
    assert_eq!(form_de.text("$_OK"), "Lade Objekt");
    assert_eq!(form_de.text("$_NO"), "Abbruch");
    drop(form_de);
}

#[test]
fn finder_editor_from_template_maps_the_six_editor_tables() {
    assert_eq!(
        editor_from_template("Product"),
        Some(FinderEditorMode::Product)
    );
    assert_eq!(
        editor_from_template("product"),
        Some(FinderEditorMode::Product),
        "AutoIt = is case-insensitive"
    );
    assert_eq!(
        editor_from_template("FarmBuilding"),
        Some(FinderEditorMode::Farm)
    );
    assert_eq!(
        editor_from_template("HeavyFreeAreaBuilding_Arctic"),
        Some(FinderEditorMode::Farm)
    );
    assert_eq!(
        editor_from_template("FactoryBuilding7"),
        Some(FinderEditorMode::Factory)
    );
    assert_eq!(
        editor_from_template("FactoryBuilding7_BuildPermit"),
        Some(FinderEditorMode::Factory)
    );
    assert_eq!(
        editor_from_template("slotfactorybuilding7_arctic"),
        Some(FinderEditorMode::Factory)
    );
    assert_eq!(
        editor_from_template("GuildhouseItem"),
        Some(FinderEditorMode::Item)
    );
    assert_eq!(
        editor_from_template("CultureBuff"),
        Some(FinderEditorMode::Item)
    );
    assert_eq!(
        editor_from_template("TradeShip"),
        Some(FinderEditorMode::Vehicle)
    );
    assert_eq!(
        editor_from_template("DivingBellShip"),
        Some(FinderEditorMode::Vehicle)
    );
    assert_eq!(
        editor_from_template("Warehouse"),
        Some(FinderEditorMode::Public)
    );
    assert_eq!(
        editor_from_template("Docklands"),
        Some(FinderEditorMode::Public)
    );
    assert_eq!(editor_from_template("SomeOtherTemplate"), None);
    assert_eq!(editor_from_template(""), None);
    assert_eq!(editor_from_template("   "), None);
}

// ---------------------------------------------------------------------------
// Catalog
// ---------------------------------------------------------------------------

#[test]
fn finder_catalog_entries_search_and_global_filter() {
    let catalog = sample_catalog(false);
    assert_eq!(catalog.len(), 4);
    assert!(catalog.has_templates());
    assert_eq!(catalog.template_of("1010195"), "GuildhouseItem");
    assert_eq!(catalog.template_of("1500000001"), "");
    assert_eq!(catalog.template_of("nope"), "");
    assert_eq!(catalog.text_for("1010195"), "Potatoes");
    assert_eq!(catalog.text_for("424242"), "424242");

    // FINDASSET needs > 1 character; dialog-level search needs > 2.
    let found = catalog.search("potato");
    let hits: Vec<&str> = found.iter().map(|entry| entry.guid.as_str()).collect();
    assert_eq!(hits, vec!["1010195", "1010196"]);
    assert_eq!(catalog.search("po").len(), 2, "FINDASSET accepts 2 chars");
    assert!(catalog.search("p").is_empty(), "FINDASSET needs > 1 char");
    assert!(catalog.search("").is_empty());
    let hits = catalog.search("SEED");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].text, "Seed Potatoes");
    let hits = catalog.search("1010196");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].guid, "1010196");
    assert_eq!(catalog.search("wood").len(), 1);
    // No template, global search off: filtered out.
    assert!(catalog.search("mystery").is_empty());
    // Global search on + translated name != GUID: kept.
    let global = sample_catalog(true);
    let hits = global.search("mystery");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].guid, "1500000001");
    // From entries de-duplicates GUIDs in first-seen order.
    let deduped = FinderCatalog::from_entries(
        vec![
            entry("1", "First", Some("Product")),
            entry("1", "Second", Some("Product")),
            entry("2", "2", None),
        ],
        false,
    );
    assert_eq!(deduped.len(), 2);
    assert_eq!(deduped.text_for("1"), "First");
    // Without templates and global off, nothing matches.
    let no_templates = FinderCatalog::from_entries(vec![entry("1010195", "Potatoes", None)], false);
    assert!(!no_templates.has_templates());
    assert!(no_templates.search("potato").is_empty());
    // `text == guid` never passes the global-search branch.
    let raw_only = FinderCatalog::from_entries(vec![entry("1010195", "1010195", None)], true);
    assert!(raw_only.search("1010195").is_empty());
}

#[test]
fn finder_catalog_from_resources_reads_xml_lists_t_all_and_texts() {
    let dir = tempdir().expect("tempdir");
    let editor_files = dir.path().join("EditorFiles");
    write_file(
        &editor_files.join("_pProducts/xml.list"),
        "1010195 [Potatoes].xml\n1010196 [Seed Potatoes].xml\n",
    );
    write_file(
        &editor_files.join("_pProductsMODs/xml.list"),
        "1500000000 [Wood MOD].xml\n1500000001 [Mystery MOD].xml\n",
    );
    write_file(
        &editor_files.join("_qProductTemplates/xml.list"),
        "1900000001 [Widget].xml\n",
    );
    write_file(
        &editor_files.join("_tAll/1010195 [Potatoes].xml"),
        "<Asset><Template>Product</Template></Asset>",
    );
    write_file(
        &editor_files.join("_tAll/1010196 [Seed Potatoes].xml"),
        "<Asset><Template>Product</Template></Asset>",
    );
    write_file(
        &editor_files.join("_tAll/1500000000 [Wood MOD_MOD].xml"),
        "<Asset><Template>Product</Template></Asset>",
    );
    write_file(
        &editor_files.join("_tAll/1900000001 [Widget].xml"),
        "<Asset><Template>GuildhouseItem</Template></Asset>",
    );
    let texts_file = dir.path().join("texts_english.xml");
    write_file(
        &texts_file,
        r#"<?xml version="1.0"?>
<TextExport><Texts>
  <Text><GUID>1010195</GUID><Text>Potatoes</Text></Text>
  <Text><GUID>1010196</GUID><Text>Seed Potatoes</Text></Text>
  <Text><GUID>1500000000</GUID><Text>Wood MOD</Text></Text>
  <Text><GUID>1500000001</GUID><Text>Mystery</Text></Text>
  <Text><GUID>1900000001</GUID><Text>Widget Name</Text></Text>
</Texts></TextExport>"#,
    );
    let res = Resources::discover(None, None, Some(&editor_files), Some(&texts_file), None);
    let catalog = FinderCatalog::from_resources(&res, Lang::English, false);
    let guids: Vec<&str> = catalog
        .entries()
        .iter()
        .map(|entry| entry.guid.as_str())
        .collect();
    // xml.list recursion sorted by path: _pProducts, _pProductsMODs,
    // _qProductTemplates; _tAll adds no new GUIDs.
    assert_eq!(
        guids,
        vec![
            "1010195",
            "1010196",
            "1500000000",
            "1500000001",
            "1900000001"
        ]
    );
    assert!(catalog.has_templates());
    assert_eq!(catalog.template_of("1010195"), "Product");
    assert_eq!(catalog.template_of("1900000001"), "GuildhouseItem");
    assert_eq!(catalog.template_of("1500000001"), "");
    assert_eq!(catalog.text_for("1010195"), "Potatoes");
    assert_eq!(catalog.text_for("1900000001"), "Widget Name");
    let hits = catalog.search("potato");
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].guid, "1010195");
    assert_eq!(hits[1].guid, "1010196");
    let hits = catalog.search("widget");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].guid, "1900000001");
    // 1500000001 has no template and global search is off → filtered.
    assert!(catalog.search("mystery").is_empty());
    // Same tree with global search on: translated name matches.
    let global = FinderCatalog::from_resources(&res, Lang::English, true);
    let hits = global.search("mystery");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].guid, "1500000001");

    // Tree without `_tAll`: no templates, has_templates() false; only the
    // global-search branch can match.
    let dir2 = tempdir().unwrap();
    let editor_files2 = dir2.path().join("EditorFiles");
    write_file(
        &editor_files2.join("_pProducts/xml.list"),
        "1010195 [Potatoes].xml\n",
    );
    let texts2 = dir2.path().join("texts_english.xml");
    write_file(
        &texts2,
        "<TextExport><Texts><Text><GUID>1010195</GUID><Text>Potatoes</Text></Text></Texts></TextExport>",
    );
    let res2 = Resources::discover(None, None, Some(&editor_files2), Some(&texts2), None);
    let plain = FinderCatalog::from_resources(&res2, Lang::English, false);
    assert!(!plain.has_templates());
    assert_eq!(plain.template_of("1010195"), "");
    assert!(plain.search("potato").is_empty());
    let fallback = FinderCatalog::from_resources(&res2, Lang::English, true);
    assert_eq!(fallback.search("potato").len(), 1);
    assert!(!fallback.search("pota").is_empty());

    // Missing EditorFiles root: empty catalog, no panic.
    let empty = FinderCatalog::from_resources(
        &Resources::discover(
            None,
            None,
            Some(&dir2.path().join("does_not_exist")),
            None,
            None,
        ),
        Lang::English,
        false,
    );
    assert!(empty.is_empty());
}

#[test]
fn finder_catalog_from_resources_decodes_non_utf8_xml_lists() {
    let dir = tempdir().expect("tempdir");
    let editor_files = dir.path().join("EditorFiles");
    // Legacy CP1252 `Ä` (0xC4) in a display name makes the file non-UTF-8;
    // the GUID lines must still be collected (regression: `_lPopulation`).
    let list = editor_files.join("_lPopulation/xml.list");
    fs::create_dir_all(list.parent().unwrap()).unwrap();
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"114330 [");
    bytes.push(0xC4);
    bytes.extend_from_slice(b"lteste].xml\n118745 [Gelehrte].xml\n");
    assert!(std::str::from_utf8(&bytes).is_err(), "fixture is non-UTF-8");
    fs::write(&list, &bytes).unwrap();
    let texts_file = dir.path().join("texts_english.xml");
    write_file(
        &texts_file,
        "<TextExport><Texts>\
         <Text><GUID>114330</GUID><Text>Elders</Text></Text>\
         <Text><GUID>118745</GUID><Text>Scholars</Text></Text>\
         </Texts></TextExport>",
    );
    let res = Resources::discover(None, None, Some(&editor_files), Some(&texts_file), None);
    let catalog = FinderCatalog::from_resources(&res, Lang::English, true);
    let guids: Vec<&str> = catalog
        .entries()
        .iter()
        .map(|entry| entry.guid.as_str())
        .collect();
    assert_eq!(guids, vec!["114330", "118745"]);
    assert_eq!(catalog.text_for("114330"), "Elders");
    assert_eq!(catalog.search("scholar").len(), 1);

    // UTF-16LE with BOM is decoded as well.
    let editor_files16 = dir.path().join("EditorFiles16");
    let list16 = editor_files16.join("_lPopulation/xml.list");
    fs::create_dir_all(list16.parent().unwrap()).unwrap();
    let text16 = "114330 [Älteste].xml\r\n118745 [Gelehrte].xml\r\n";
    let mut bytes16 = vec![0xFF, 0xFE];
    for unit in text16.encode_utf16() {
        bytes16.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write(&list16, &bytes16).unwrap();
    let texts16 = dir.path().join("texts16_english.xml");
    write_file(
        &texts16,
        "<TextExport><Texts>\
         <Text><GUID>114330</GUID><Text>Elders</Text></Text>\
         <Text><GUID>118745</GUID><Text>Scholars</Text></Text>\
         </Texts></TextExport>",
    );
    let res16 = Resources::discover(None, None, Some(&editor_files16), Some(&texts16), None);
    let catalog16 = FinderCatalog::from_resources(&res16, Lang::English, true);
    let guids16: Vec<&str> = catalog16
        .entries()
        .iter()
        .map(|entry| entry.guid.as_str())
        .collect();
    assert_eq!(guids16, vec!["114330", "118745"]);
    assert_eq!(catalog16.text_for("118745"), "Scholars");
}

// ---------------------------------------------------------------------------
// Dialog interaction
// ---------------------------------------------------------------------------

#[test]
fn finder_dialog_initial_state_search_and_result_fields() {
    let resources = resources();
    let parent = make_parent(&resources);
    let catalog = sample_catalog(false);
    set_last_user_input("previous input");
    // `$DEF` empty → `$LASTUSERINPUT` is used (71330–71332).
    let mut options = finder_options("Find an object", "");
    let mut dialog = FinderDialog::open(
        parent.hwnd,
        Lang::English,
        &resources,
        catalog.clone(),
        &mut options,
    )
    .expect("open finder");
    let form = &dialog.form;
    assert_eq!(form.text("$DTEXT"), "Find an object");
    assert_eq!(form.text("$DUSERINPUT"), "previous input");
    assert_eq!(form.text("$DUSERINPUTOVER"), "...");
    assert_eq!(form.text("$DUSERINPUTCOUNT"), "0");
    assert!(!form.is_enabled_var("$_OK"), "$_OK starts disabled");
    assert_eq!(dialog.old_text(), "", "timer not armed before typing");
    assert_eq!(dialog.matches().len(), 0);
    let (px, py, _, _) = window_rect(parent.hwnd);
    let (x, y, w, h) = window_rect(dialog.form.hwnd);
    // The F55 dialog is centred on its owner's actual origin. Under
    // `MODTOOL_OFFSCREEN_UI=1` the parent sits at (-32000,-32000) and owned
    // dialogs keep their exact offsets relative to it (staying off-screen).
    assert_eq!(
        (x, y, w, h),
        (
            px + FINDER_OWNER_OFFSET.0,
            py + FINDER_OWNER_OFFSET.1,
            FINDER_WIDTH,
            FINDER_HEIGHT
        )
    );

    // Explicit default overrides $LASTUSERINPUT.
    let mut explicit_options = finder_options("Find", "abcd");
    let explicit = FinderDialog::open(
        parent.hwnd,
        Lang::English,
        &resources,
        catalog.clone(),
        &mut explicit_options,
    )
    .unwrap();
    assert_eq!(explicit.form.text("$DUSERINPUT"), "abcd");
    drop(explicit);

    // Multiple matches: 2.
    type_query(&mut dialog, "potato");
    assert!(!dialog.is_finished());
    assert_eq!(dialog.old_text(), "potato");
    assert_eq!(dialog.matches().len(), 2);
    assert_eq!(dialog.result_guid(), Some("1010195"));
    assert_eq!(dialog.form.text("$DUSERINPUTOVER"), "Potatoes");
    assert_eq!(dialog.form.text("$DUSERINPUTGUID"), "1010195");
    assert_eq!(dialog.form.text("$DUSERINPUTTEMPLATE"), "GuildhouseItem");
    assert_eq!(dialog.form.text("$DUSERINPUTCOUNT"), "2");
    assert_eq!(dialog.form.text("$DSTATUS1"), "Multiple entries");
    assert_eq!(
        dialog.form.text("$DSTATUS2"),
        "Press TAB to select, ENTER to load!"
    );
    assert!(dialog.form.is_enabled_var("$_OK"));

    // Single match: 1.
    type_query(&mut dialog, "seed");
    assert_eq!(dialog.matches().len(), 1);
    assert_eq!(dialog.result_guid(), Some("1010196"));
    assert_eq!(dialog.form.text("$DUSERINPUTOVER"), "Seed Potatoes");
    assert_eq!(dialog.form.text("$DUSERINPUTGUID"), "1010196");
    assert_eq!(dialog.form.text("$DUSERINPUTTEMPLATE"), "Product");
    assert_eq!(dialog.form.text("$DUSERINPUTCOUNT"), "1");
    assert_eq!(dialog.form.text("$DSTATUS1"), "");
    assert_eq!(dialog.form.text("$DSTATUS2"), "Press ENTER to load!");

    // Zero matches clear the fields/status and disable OK (deviation 1).
    type_query(&mut dialog, "myst");
    assert_eq!(dialog.matches().len(), 0);
    assert_eq!(dialog.result_guid(), None);
    assert_eq!(dialog.form.text("$DUSERINPUTOVER"), "");
    assert_eq!(dialog.form.text("$DUSERINPUTGUID"), "");
    assert_eq!(dialog.form.text("$DUSERINPUTTEMPLATE"), "");
    assert_eq!(dialog.form.text("$DUSERINPUTCOUNT"), "0");
    assert_eq!(dialog.form.text("$DSTATUS1"), "");
    assert_eq!(dialog.form.text("$DSTATUS2"), "");
    assert!(!dialog.form.is_enabled_var("$_OK"));

    // Query shorter than 3 characters also clears the previous result.
    type_query(&mut dialog, "po");
    assert_eq!(dialog.old_text(), "po");
    assert_eq!(dialog.form.text("$DUSERINPUTGUID"), "");
    assert!(!dialog.form.is_enabled_var("$_OK"));

    // GUID query then Enter: returns the GUID and stores $LASTUSERINPUT.
    type_query(&mut dialog, "1010196");
    assert_eq!(dialog.form.text("$DUSERINPUTGUID"), "1010196");
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: 0,
    }));
    assert!(dialog.is_finished());
    assert!(dialog.is_accepted());
    assert_eq!(dialog.take_result().as_deref(), Some("1010196"));
    assert_eq!(last_user_input(), "1010196");

    // New dialog with empty `$DEF` now starts with that `$LASTUSERINPUT`.
    let mut next_options = finder_options("Find", "");
    let next = FinderDialog::open(
        parent.hwnd,
        Lang::English,
        &resources,
        catalog,
        &mut next_options,
    )
    .unwrap();
    assert_eq!(next.form.text("$DUSERINPUT"), "1010196");
}

#[test]
fn finder_dialog_multiple_choice_tab_cancel_close_and_debounce() {
    let resources = resources();
    let parent = make_parent(&resources);
    let catalog = sample_catalog(false);

    // --- QUICKDICT chooser from clicking the count button ---
    let mut options = finder_options("Find", "");
    let mut dialog = FinderDialog::open(
        parent.hwnd,
        Lang::English,
        &resources,
        catalog.clone(),
        &mut options,
    )
    .unwrap();
    type_query(&mut dialog, "potato");
    assert_eq!(dialog.matches().len(), 2);
    click(&mut dialog, "$DUSERINPUTCOUNT");
    assert!(dialog.quick_active());
    assert!(
        !dialog.form.is_enabled(),
        "owner disabled while chooser open"
    );
    {
        let quick_form = dialog.quick_form().expect("chooser form");
        assert_eq!(quick_form.text("$QTITLE0"), "Multiple entries");
        assert_eq!(quick_form.text("$QTITLE1"), "Choose an object");
        assert_eq!(quick_form.listview_count("$QPICKLIST2"), 2);
    }
    let (quick_window, list_id, ok_id) = {
        let quick_form = dialog.quick_form().unwrap();
        (
            quick_form.hwnd as isize,
            quick_form.control_id_for_var("$QPICKLIST2").unwrap(),
            quick_form.control_id_for_var("$OK").unwrap(),
        )
    };
    dialog
        .quick_form_mut()
        .unwrap()
        .listview_select("$QPICKLIST2", 0);
    assert!(!dialog.handle_event(UiEvent::Notify {
        window: quick_window,
        id: list_id,
        code: (-101i32) as u32,
    }));
    assert!(
        !dialog.handle_event(UiEvent::Command {
            window: quick_window,
            id: ok_id,
            code: 0,
        }),
        "chooser closes, the finder itself stays open"
    );
    assert!(!dialog.quick_active());
    assert!(dialog.form.is_enabled());
    assert!(!dialog.is_finished());
    assert_eq!(dialog.matches().len(), 1);
    assert_eq!(dialog.form.text("$DUSERINPUT"), "Potatoes");
    assert_eq!(dialog.form.text("$DUSERINPUTOVER"), "Potatoes");
    assert_eq!(dialog.form.text("$DUSERINPUTGUID"), "1010195");
    assert_eq!(dialog.form.text("$DUSERINPUTTEMPLATE"), "GuildhouseItem");
    assert_eq!(dialog.form.text("$DUSERINPUTCOUNT"), "1");
    assert_eq!(dialog.form.text("$DSTATUS2"), "Press ENTER to load!");
    assert_eq!(dialog.old_text(), "Potatoes");
    assert!(dialog.form.is_enabled_var("$_OK"));
    // Enter accepts the chosen GUID; $LASTUSERINPUT is the input text.
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: 0,
    }));
    assert_eq!(dialog.take_result().as_deref(), Some("1010195"));
    assert_eq!(last_user_input(), "Potatoes");

    // --- Tab opens the chooser; Esc there cancels only the chooser ---
    let mut options = finder_options("Find", "");
    let mut dialog = FinderDialog::open(
        parent.hwnd,
        Lang::English,
        &resources,
        catalog.clone(),
        &mut options,
    )
    .unwrap();
    type_query(&mut dialog, "potato");
    assert!(!dialog.handle_event(UiEvent::Key {
        vk: 0x09,
        ctrl: false,
        window: 0,
    }));
    assert!(dialog.quick_active(), "Tab opens QUICKDICT for >1 match");
    assert!(!dialog.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: 0,
    }));
    assert!(!dialog.quick_active());
    assert!(!dialog.is_finished());
    assert!(dialog.form.is_enabled());
    assert_eq!(dialog.form.text("$DUSERINPUTCOUNT"), "2");
    assert_eq!(dialog.form.text("$DUSERINPUTGUID"), "1010195");
    // Esc on the main dialog cancels.
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: 0,
    }));
    assert!(dialog.is_finished());
    assert!(!dialog.is_accepted());
    assert_eq!(dialog.take_result(), None);

    // --- Enter with no match finishes with no result; $_NO cancels; close cancels ---
    let mut options = finder_options("Find", "");
    let mut dialog = FinderDialog::open(
        parent.hwnd,
        Lang::English,
        &resources,
        catalog.clone(),
        &mut options,
    )
    .unwrap();
    type_query(&mut dialog, "myst");
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: 0,
    }));
    assert!(dialog.is_finished());
    assert!(!dialog.is_accepted());
    assert_eq!(dialog.take_result(), None);

    let mut options = finder_options("Find", "");
    let mut dialog = FinderDialog::open(
        parent.hwnd,
        Lang::English,
        &resources,
        catalog.clone(),
        &mut options,
    )
    .unwrap();
    type_query(&mut dialog, "seed");
    assert!(click(&mut dialog, "$_NO"));
    assert!(dialog.is_finished());
    assert!(!dialog.is_accepted());
    assert_eq!(dialog.take_result(), None);

    let mut options = finder_options("Find", "");
    let mut dialog = FinderDialog::open(
        parent.hwnd,
        Lang::English,
        &resources,
        catalog.clone(),
        &mut options,
    )
    .unwrap();
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Close { window: hwnd }));

    // --- 500 ms debounce ---
    let mut options = FinderOptions {
        text: "Find",
        default: "",
        debounce: FINDER_DEBOUNCE,
        modal: true,
        on_opened: None,
    };
    let mut dialog = FinderDialog::open(
        parent.hwnd,
        Lang::English,
        &resources,
        catalog,
        &mut options,
    )
    .unwrap();
    type_query(&mut dialog, "seed");
    assert!(dialog.matches().is_empty(), "search is debounced");
    let deadline = dialog.deadline().expect("debounce armed");
    assert!(!dialog.tick_at(deadline - Duration::from_millis(1)));
    assert!(dialog.matches().is_empty());
    assert!(dialog.tick_at(deadline));
    assert_eq!(dialog.matches().len(), 1);
    assert_eq!(dialog.form.text("$DUSERINPUTGUID"), "1010196");
    assert_eq!(dialog.deadline(), None);
    // Another tick does nothing (searched once per timer expiry).
    assert!(!dialog.tick_at(Instant::now() + Duration::from_secs(5)));
    // A new EN_CHANGE re-arms the timer.
    type_query(&mut dialog, "potato");
    assert!(dialog.deadline().is_some());
    assert!(dialog.search_now());
    assert_eq!(dialog.matches().len(), 2);
}

#[test]
fn finder_dialog_language_switch_and_colour_constants() {
    let resources = resources();
    let parent = make_parent(&resources);
    let catalog = sample_catalog(false);
    let mut options = finder_options("Find", "");
    let mut dialog = FinderDialog::open(
        parent.hwnd,
        Lang::English,
        &resources,
        catalog,
        &mut options,
    )
    .unwrap();
    type_query(&mut dialog, "potato");
    assert_eq!(dialog.form.text("$DSTATUS1"), "Multiple entries");
    dialog.set_language(parent.hwnd, Lang::German).unwrap();
    // Translated statuses + buttons from `translate`; fields preserved.
    assert_eq!(dialog.lang(), Lang::German);
    assert_eq!(dialog.form.text("$_OK"), "Lade Objekt");
    assert_eq!(dialog.form.text("$_NO"), "Abbruch");
    assert_eq!(dialog.form.text("$DSTATUS1"), "Mehrere Einträge");
    assert_eq!(
        dialog.form.text("$DSTATUS2"),
        "Drücke TAB zur Auswahl, ENTER zum Laden!"
    );
    assert_eq!(dialog.form.text("$DUSERINPUT"), "potato");
    assert_eq!(dialog.form.text("$DUSERINPUTOVER"), "Potatoes");
    assert_eq!(dialog.form.text("$DUSERINPUTGUID"), "1010195");
    assert_eq!(dialog.form.text("$DUSERINPUTCOUNT"), "2");
    assert!(dialog.form.is_enabled_var("$_OK"));
    assert_eq!(dialog.matches().len(), 2);
    // Searching after the switch produces German single-result status.
    type_query(&mut dialog, "seed");
    assert_eq!(dialog.form.text("$DSTATUS2"), "Drücke ENTER zum Laden!");
    assert_eq!(dialog.form.text("$DUSERINPUTGUID"), "1010196");
    assert!(dialog.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: 0,
    }));
    assert_eq!(dialog.take_result().as_deref(), Some("1010196"));

    // Colour constants from the AutoIt globals.
    assert_eq!(COL_GREEN, 10_547_360);
    assert_eq!(COL_RED, 15_769_760);
    assert_eq!(COL_BACKCOLOR, 14_340_007);
    let _ = translate(Lang::English, "Multiple entries");
}

#[test]
fn finder_blocking_helper_modal_hook_result() {
    let resources = resources();
    let parent = make_parent(&resources);
    let parent_raw = parent.hwnd as isize;
    let disabled = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&disabled);
    let mut options = FinderOptions {
        text: "Find an object",
        default: "abcd",
        debounce: Duration::ZERO,
        modal: true,
        on_opened: Some(Box::new(move |dialog: &mut FinderDialog| {
            flag.store(
                unsafe { IsWindowEnabled(parent_raw as _) == 0 },
                Ordering::SeqCst,
            );
            assert_eq!(dialog.form.text("$DUSERINPUT"), "abcd");
            type_query(dialog, "seed");
            assert_eq!(dialog.form.text("$DUSERINPUTGUID"), "1010196");
            dialog.handle_event(UiEvent::Key {
                vk: 0x0D,
                ctrl: false,
                window: 0,
            });
        })),
    };
    let result = global_finder(
        parent.hwnd,
        Lang::English,
        &resources,
        sample_catalog(false),
        &mut options,
    );
    assert_eq!(result.as_deref(), Some("1010196"));
    assert!(
        disabled.load(Ordering::SeqCst),
        "parent disabled during the modal finder"
    );
    assert!(unsafe { IsWindowEnabled(parent.hwnd) != 0 });
    assert_eq!(last_user_input(), "seed");

    // Non-modal cancel path.
    let enabled_in_hook = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&enabled_in_hook);
    let mut options = FinderOptions {
        text: "Find",
        default: "",
        debounce: Duration::ZERO,
        modal: false,
        on_opened: Some(Box::new(move |dialog: &mut FinderDialog| {
            flag.store(
                unsafe { IsWindowEnabled(parent_raw as _) != 0 },
                Ordering::SeqCst,
            );
            let id = dialog.form.control_id_for_var("$_NO").unwrap();
            let window = dialog.form.hwnd as isize;
            dialog.handle_event(UiEvent::Command {
                window,
                id,
                code: 0,
            });
        })),
    };
    let result = global_finder(
        parent.hwnd,
        Lang::English,
        &resources,
        sample_catalog(true),
        &mut options,
    );
    assert_eq!(result, None);
    assert!(enabled_in_hook.load(Ordering::SeqCst));
}
