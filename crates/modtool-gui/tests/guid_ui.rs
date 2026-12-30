//! GUID Manager: a real window on temporary mod folders.

use std::fs;
use std::path::Path;

use modtool_gui::program::resources::Resources;
use modtool_gui::ui::form::Lang;
use modtool_gui::ui::native::{NativeForm, UiEvent};
use modtool_gui::ui::tool_dialog::{NM_CLICK, ToolDialog};
use modtool_gui::windows::guid_ui::GuidManagerDialog;

const ASSETS: &str = "data/config/export/main/asset/assets.xml";
const TEXTS: &str = "data/config/gui/texts_german.xml";

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn make_mod(root: &Path, name: &str, guid: &str, description: &str) {
    let folder = root.join(name);
    write(&folder.join("modtool.tag"), "[ModTool]\r\nItem\r\n");
    write(
        &folder.join(ASSETS),
        &format!(
            "<ModOps><ModOp Type=\"add\" Path=\"//Asset[Values/Standard/GUID='{guid}']\"/><ModOp GUID='190742' Type='addNextSibling'><Asset><Values><Standard><GUID>{guid}</GUID><InfoDescription>{description}</InfoDescription><IconFilename>1{guid}.png</IconFilename></Standard></Values></Asset></ModOp></ModOps>"
        ),
    );
    write(
        &folder.join(TEXTS),
        &format!(
            "<ModOps><ModOp><Text><GUID>{guid}</GUID><Text>Bier</Text></Text></ModOp></ModOps>"
        ),
    );
}

fn names(form: &NativeForm, list: &str, column: usize) -> Vec<String> {
    (0..form.listview_count(list))
        .map(|row| form.listview_cell(list, row, column))
        .collect()
}

#[test]
fn lists_changes_and_repairs_guids() {
    let temp = tempfile::tempdir().unwrap();
    let mods = temp.path().join("new_mods");
    make_mod(&mods, "_Beer", "1400000001", "1400000002");
    make_mod(&mods, "_Rum", "1400000001", "0");
    write(&mods.join("Foreign/readme.txt"), "no mod of ModTool");
    let resources = Resources::discover(None, None, None, None, None);
    let mut dialog = GuidManagerDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources,
        mods.clone(),
        true,
    )
    .unwrap();
    assert!(dialog.form.is_topmost());
    assert_eq!(names(&dialog.form, "$LVMODS", 0), ["_Beer", "_Rum"]);
    assert_eq!(names(&dialog.form, "$LVMODS", 1), ["Item", "Item"]);
    assert_eq!(dialog.form.text("$LBLGUIDS"), "GUIDs used in _Beer");
    assert_eq!(names(&dialog.form, "$LVGUIDS", 1), ["GUID", "Desc"]);
    assert_eq!(names(&dialog.form, "$LVDBLGUIDS", 0), ["_Rum"]);
    assert_eq!(names(&dialog.form, "$LVDBLGUIDS", 2), ["_Beer"]);
    assert!(dialog.form.is_enabled_var("$BTFIXMODS"));

    // The selected GUID of the selected mod gets another number.
    dialog.form.listview_select("$LVMODS", 1);
    dialog.handle_event(UiEvent::Notify {
        window: dialog.form.hwnd as isize,
        id: dialog.form.control_id_for_var("$LVMODS").unwrap(),
        code: NM_CLICK,
    });
    assert_eq!(names(&dialog.form, "$LVGUIDS", 0), ["1400000001"]);
    dialog.form.listview_select("$LVGUIDS", 0);
    dialog.change_guid(1400000050);
    let assets = fs::read_to_string(mods.join("_Rum").join(ASSETS)).unwrap();
    assert!(assets.contains("<GUID>1400000050</GUID>"));
    assert!(
        assets.contains("GUID='1400000050'"),
        "also in paths: {assets}"
    );
    assert!(assets.contains("11400000001.png"), "only whole GUIDs");
    let texts = fs::read_to_string(mods.join("_Rum").join(TEXTS)).unwrap();
    assert!(texts.contains("<GUID>1400000050</GUID>"));
    assert_eq!(names(&dialog.form, "$LVGUIDS", 0), ["1400000050"]);
    assert!(names(&dialog.form, "$LVDBLGUIDS", 0).is_empty());
    assert!(!dialog.form.is_enabled_var("$BTFIXMODS"));

    // Make it double again: the later mod gets a free GUID.
    dialog.change_guid(1400000001);
    dialog.messages.answer(None);
    dialog.fix_doubles();
    assert_eq!(
        names(&dialog.form, "$LVDBLGUIDS", 0),
        ["_Rum"],
        "No keeps it"
    );
    dialog.fix_doubles();
    assert_eq!(dialog.messages.last(), Some("1 double GUIDs fixed"));
    let fixed = names(&dialog.form, "$LVGUIDS", 0);
    assert_ne!(fixed, ["1400000001"]);
    let texts = fs::read_to_string(mods.join("_Rum").join(TEXTS)).unwrap();
    assert!(texts.contains(&fixed[0]));
    let beer = fs::read_to_string(mods.join("_Beer").join(ASSETS)).unwrap();
    assert!(beer.contains("<GUID>1400000001</GUID>"));

    let window = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Close { window }));
}
