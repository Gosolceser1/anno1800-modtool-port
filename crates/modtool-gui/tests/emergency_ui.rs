//! Emergency trigger: a real window on temporary `EditorFiles` and mods.

use std::fs;
use std::path::Path;

use modtool_core::asset_xml::Document;
use modtool_gui::data::loader::LoadedCatalog;
use modtool_gui::data::texts::GameTexts;
use modtool_gui::program::resources::Resources;
use modtool_gui::ui::form::Lang;
use modtool_gui::ui::native::{UiEvent, inspect};
use modtool_gui::ui::tool_dialog::ToolDialog;
use modtool_gui::windows::emergency_ui::{EmergencyDialog, write_trigger_mod};
use windows_sys::Win32::UI::Controls::LVM_GETCOLUMNWIDTH;
use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;

const LIST: &str = "$LASSETLIST";
const ASSETS: &str = "data/config/export/main/asset/assets.xml";

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn asset(guid: &str, template: &str, values: &str) -> String {
    format!(
        "<Asset><Template>{template}</Template><Values><Standard><GUID>{guid}</GUID></Standard>{values}</Values></Asset>"
    )
}

fn click(dialog: &mut EmergencyDialog, var: &str) -> bool {
    let event = UiEvent::Command {
        window: dialog.form.hwnd as isize,
        id: dialog.form.control_id_for_var(var).unwrap(),
        code: 0,
    };
    dialog.handle_event(event)
}

/// `GUID type` of every row, sorted.
fn rows(dialog: &EmergencyDialog) -> Vec<String> {
    let mut rows: Vec<String> = (0..dialog.form.listview_count(LIST))
        .map(|row| {
            let cell = |column| dialog.form.listview_cell(LIST, row, column);
            format!("{} {}", cell(1), cell(2)).trim().to_owned()
        })
        .collect();
    rows.sort();
    rows
}

fn list(guids: &[&str]) -> Vec<String> {
    guids.iter().map(|guid| (*guid).to_owned()).collect()
}

#[test]
fn collects_objects_and_writes_the_trigger_mod() {
    let temp = tempfile::tempdir().unwrap();
    let mut resources = Resources::discover(None, None, None, None, None);
    let editor_files = temp.path().join("EditorFiles");
    resources.editor_files = Some(editor_files.clone());
    // One object only exists as a file, like the objects of mods.
    write(
        &editor_files.join("_tAll/1400000009 [Boat]_MOD].xml"),
        &asset("1400000009", "TradeShip", ""),
    );
    let xml = [
        asset("100", "Farm", ""),
        asset("200", "ConstructionCategory", "<ConstructionCategory><BuildingList><Item><Building>100</Building></Item><Item><Building>999</Building></Item></BuildingList></ConstructionCategory>"),
        asset("300", "Shipyard", "<Shipyard><AssemblyOptions><Item><Vehicle>1400000009</Vehicle></Item></AssemblyOptions></Shipyard>"),
    ]
    .concat();
    let document =
        Document::parse(&format!("<AssetList><Assets>{xml}</Assets></AssetList>")).unwrap();
    let loaded = LoadedCatalog::from_document(temp.path().join("assets.xml"), document);
    let texts = GameTexts::default();
    let mods = temp.path().join("mods");
    let mut dialog = EmergencyDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources,
        Some(mods.clone()),
        &texts,
        Some(&loaded),
        true,
    )
    .unwrap();

    // The title is not covered by the empty author label.
    let title = dialog.form.hwnd_by_var("$LBTOP").unwrap();
    let title = inspect::drawn(title).unwrap();
    let gold = |x| (0..36).any(|y| title.get_pixel(x, y).0[0] > 0xE0);
    assert!((0..60).any(gold), "start of the title");

    let list_window = dialog.form.hwnd_by_var(LIST).unwrap();
    let width = |column| unsafe { SendMessageW(list_window, LVM_GETCOLUMNWIDTH, column, 0) };
    assert_eq!([0, 1, 2].map(width), [160, 70, 150]);

    click(&mut dialog, "$BTCREATEEMERGENCYTRIGGER");
    assert_eq!(dialog.messages.last(), Some("List is empty!"));
    assert!(!mods.exists());

    dialog.add_groups(&list(&["200"]));
    assert_eq!(
        rows(&dialog),
        ["100 Farm"],
        "unknown buildings are left out"
    );
    dialog.add_objects(&list(&["300", "100"]));
    dialog.add_ships(&list(&["300"]));
    assert_eq!(
        rows(&dialog),
        ["100 Farm", "1400000009 TradeShip", "300 Shipyard"]
    );

    dialog.form.set_text("$IASSETMANUAL", "77x");
    click(&mut dialog, "$BTADDMANUAL");
    click(&mut dialog, "$BTADDMANUAL");
    assert!(rows(&dialog).contains(&"77".to_owned()));
    assert_eq!(rows(&dialog).len(), 4);
    dialog.form.set_text("$IASSETMANUAL", "beer");
    click(&mut dialog, "$BTADDMANUAL");
    assert_eq!(dialog.form.text("$IASSETMANUAL"), "");

    let row = (0..4)
        .find(|&row| dialog.form.listview_cell(LIST, row, 1) == "77")
        .unwrap();
    dialog.form.listview_select(LIST, row);
    click(&mut dialog, "$BTDELETEASSET");
    assert_eq!(rows(&dialog).len(), 3);

    click(&mut dialog, "$BTCREATEEMERGENCYTRIGGER");
    let message = dialog.messages.last().unwrap();
    assert!(message.starts_with("Trigger created and activated.\r\n\r\nNow run"));
    let xml = fs::read_to_string(mods.join("_zzzTrigger").join(ASSETS)).unwrap();
    for guid in ["100", "300", "1400000009"] {
        assert!(xml.contains(&format!("<Item><Asset>{guid}</Asset></Item>")));
    }

    click(&mut dialog, "$BTCLEARASSET");
    assert!(rows(&dialog).is_empty());
    assert!(click(&mut dialog, "$BTCLOSEMODMAN"));
}

#[test]
fn a_trigger_mod_gets_the_documented_type_spelling() {
    let temp = tempfile::tempdir().unwrap();
    let template = temp.path().join("res/zzzTrigger");
    fs::create_dir_all(template.join(ASSETS).parent().unwrap()).unwrap();
    fs::write(
        template.join(ASSETS),
        "<ModOps>\r\n<ModOp Type=\"addnextSibling\" GUID='130248'>\r\n<Asset><Values><Trigger><UnlockAssets>\r\n</UnlockAssets></Trigger></Values></Asset>\r\n</ModOp>\r\n</ModOps>\r\n",
    )
    .unwrap();
    let target = temp.path().join("mods/_zzzTrigger");
    write_trigger_mod(&template, &target, &list(&["7"])).unwrap();
    assert_eq!(
        fs::read_to_string(target.join(ASSETS)).unwrap(),
        "<ModOps>\r\n<ModOp Type=\"addNextSibling\" GUID='130248'>\r\n<Asset><Values><Trigger><UnlockAssets>\r\n<Item><Asset>7</Asset></Item>\r\n</UnlockAssets></Trigger></Values></Asset>\r\n</ModOp>\r\n</ModOps>\r\n"
    );
}

#[test]
fn a_new_trigger_mod_replaces_the_last_one() {
    let temp = tempfile::tempdir().unwrap();
    let template = Resources::discover(None, None, None, None, None)
        .res_dir
        .unwrap()
        .join("zzzTrigger");
    let target = temp.path().join("mods/_zzzTrigger");
    write_trigger_mod(&template, &target, &list(&["1", "2"])).unwrap();
    write_trigger_mod(&template, &target, &list(&["3"])).unwrap();
    assert!(target.join("modtool.tag").is_file());
    let xml = fs::read_to_string(target.join(ASSETS)).unwrap();
    let document = Document::parse(&xml).unwrap();
    let unlock = document
        .descendants_named(document.root(), "UnlockAssets")
        .next()
        .unwrap();
    let guids: Vec<_> = document
        .descendants_named(unlock, "Asset")
        .filter_map(|node| document.text_content(node))
        .collect();
    assert_eq!(guids, ["3"]);
    assert!(write_trigger_mod(&temp.path().join("none"), &target, &list(&["3"])).is_err());
}
