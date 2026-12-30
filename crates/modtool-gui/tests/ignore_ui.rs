//! Ignore mods: a real window on a temporary mods folder.

use std::fs;

use modtool_gui::program::resources::Resources;
use modtool_gui::ui::form::{COL_RED, Lang};
use modtool_gui::ui::native::UiEvent;
use modtool_gui::ui::tool_dialog::ToolDialog;
use modtool_gui::windows::ignore_ui::{IgnoreModsDialog, load_ignore_cache};

const LIST: &str = "$LIGNORELIST";

fn click(dialog: &mut IgnoreModsDialog, var: &str) -> bool {
    let event = UiEvent::Command {
        window: dialog.form.hwnd as isize,
        id: dialog.form.control_id_for_var(var).unwrap(),
        code: 0,
    };
    dialog.handle_event(event)
}

fn rows(dialog: &IgnoreModsDialog) -> Vec<(String, String, bool)> {
    (0..dialog.form.listview_count(LIST))
        .map(|row| {
            (
                dialog.form.listview_cell(LIST, row, 0),
                dialog.form.listview_cell(LIST, row, 1),
                dialog.form.listview_is_checked(LIST, row),
            )
        })
        .collect()
}

fn row(name: &str, origin: &str, ticked: bool) -> (String, String, bool) {
    (name.to_owned(), origin.to_owned(), ticked)
}

#[test]
fn switches_mods_and_saves_the_ignored_ones() {
    let temp = tempfile::tempdir().unwrap();
    let mods = temp.path().join("mods");
    for folder in ["-Off", ".git", "Alpha", "_Beer"] {
        fs::create_dir_all(mods.join(folder)).unwrap();
    }
    fs::write(mods.join("_Beer/modtool.tag"), "[ModTool]").unwrap();
    let cache = temp.path().join("Temp/ignore.cache");
    fs::create_dir_all(cache.parent().unwrap()).unwrap();
    fs::write(&cache, "alpha\r\n\r\nGone\r\nALPHA\r\n").unwrap();
    assert_eq!(load_ignore_cache(&cache), ["alpha", "Gone"]);

    let resources = Resources::discover(None, None, None, None, None);
    let mut dialog = IgnoreModsDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources,
        mods.clone(),
        cache.clone(),
        true,
    )
    .unwrap();
    assert_eq!(
        rows(&dialog),
        [
            row("-Off", "Alien", false),
            row("Alpha", "Alien", true),
            row("_Beer", "ModTool", false)
        ]
    );
    assert_eq!(dialog.form.listview_row_color(LIST, 0), Some(COL_RED));
    assert_eq!(dialog.form.listview_row_color(LIST, 1), None);

    // Switching mods keeps the ticks.
    dialog.form.listview_select(LIST, 1);
    click(&mut dialog, "$BTIGNOREDISABLE");
    assert!(mods.join("-Alpha").is_dir());
    assert_eq!(rows(&dialog)[0], row("-Alpha", "Alien", true));
    dialog.form.listview_select(LIST, 1);
    click(&mut dialog, "$BTIGNOREENABLE");
    assert!(mods.join("Off").is_dir());

    click(&mut dialog, "$BTIGNORESELALL");
    assert!(rows(&dialog).iter().all(|row| row.2));
    click(&mut dialog, "$BTIGNORESELNONE");
    assert!(rows(&dialog).iter().all(|row| !row.2));
    dialog.form.listview_set_checked(LIST, 0, true);
    assert!(click(&mut dialog, "$BTOK"));
    assert!(dialog.accepted);
    assert_eq!(fs::read_to_string(&cache).unwrap(), "-Alpha\r\n");
}

#[test]
fn cancel_changes_nothing() {
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir_all(temp.path().join("mods/Alpha")).unwrap();
    let cache = temp.path().join("ignore.cache");
    let resources = Resources::discover(None, None, None, None, None);
    let mut dialog = IgnoreModsDialog::open(
        std::ptr::null_mut(),
        Lang::German,
        &resources,
        temp.path().join("mods"),
        cache.clone(),
        true,
    )
    .unwrap();
    click(&mut dialog, "$BTIGNORESELALL");
    let window = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Close { window }));
    assert!(!dialog.accepted);
    assert!(!cache.exists());
}
