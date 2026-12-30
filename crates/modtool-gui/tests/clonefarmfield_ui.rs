//! Clone a farm field (form F25): the list and the question for the name.

use modtool_gui::data::texts::GameTexts;
use modtool_gui::program::resources::Resources;
use modtool_gui::ui::form::Lang;
use modtool_gui::ui::native::UiEvent;
use modtool_gui::ui::tool_dialog::{NM_DBLCLK, ToolDialog};
use modtool_gui::windows::clonefarmfield_ui::FarmFieldDialog;

const LIST: &str = "$LFARMFIELDLIST";

#[test]
fn asks_for_a_field_and_a_name() {
    let dir = tempfile::tempdir().unwrap();
    let fields = dir.path().join("_tFarmfieldsAll");
    std::fs::create_dir(&fields).unwrap();
    std::fs::write(
        fields.join("xml.list"),
        "100656 [Paprikafeld].xml\r\n1010273 [Kartoffelfeld].xml\r\n",
    )
    .unwrap();
    let texts = GameTexts::default();
    texts.insert("100656", "Paprika Field");
    let resources = Resources::discover(None, None, None, None, None);
    let mut dialog = FarmFieldDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources,
        &texts,
        dir.path(),
        true,
    )
    .unwrap();
    assert_eq!(dialog.form.listview_count(LIST), 2);
    assert_eq!(dialog.form.listview_cell(LIST, 0, 0), "Paprika Field");
    assert_eq!(dialog.form.listview_cell(LIST, 0, 1), "100656");

    let window = dialog.form.hwnd as isize;
    let id = |dialog: &FarmFieldDialog, var| dialog.form.control_id_for_var(var).unwrap();
    let clone = UiEvent::Command {
        window,
        id: id(&dialog, "$BTCLONE"),
        code: 0,
    };
    // Nothing selected, then no name: the window stays.
    assert!(!dialog.handle_event(clone));
    assert!(dialog.messages.history().is_empty());
    dialog.form.listview_select(LIST, 0);
    dialog.messages.answer(None);
    assert!(!dialog.handle_event(clone));
    assert_eq!(dialog.chosen, None);

    dialog.messages.answer(Some("My Field"));
    let double_click = UiEvent::Notify {
        window,
        id: id(&dialog, LIST),
        code: NM_DBLCLK,
    };
    assert!(dialog.handle_event(double_click));
    assert_eq!(
        dialog.chosen,
        Some(("100656".to_owned(), "My Field".to_owned()))
    );
}
