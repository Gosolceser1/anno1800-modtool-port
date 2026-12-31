//! MOD Manager and MOD Composer: real windows on temporary mod folders.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use modtool_features::modmanager::ModManager;
use modtool_gui::program::resources::Resources;
use modtool_gui::ui::form::{Lang, WindowSpec};
use modtool_gui::ui::native::{CreateOptions, NativeForm, UiEvent, drain_events};
use modtool_gui::ui::tool_dialog::{NM_DBLCLK, ToolDialog};
use modtool_gui::windows::composer_ui::ComposerDialog;
use modtool_gui::windows::modman_ui::{List, ModManDialog, mod_manager};
use tempfile::TempDir;
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetClassNameW, GetDlgItem, GetWindow, IsWindowVisible, PostMessageW,
    WM_COMMAND,
};

const ASSETS: &str = "data/config/export/main/asset/assets.xml";
const COL_RED: u32 = 15_769_760;
const COL_BLUE: u32 = 12_632_319;

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A mod of ModTool with one product.
fn make_mod(root: &Path, name: &str, guid: &str) {
    let folder = root.join(name);
    write(
        &folder.join("modtool.tag"),
        &format!("[ModTool]\r\nProduct\r\n\r\nGUIDs used:\r\n{guid}\r\n"),
    );
    write(
        &folder.join(ASSETS),
        &format!(
            "<ModOps><ModOp GUID=\"114341\" Type=\"addNextSibling\"><Asset><Template>Product</Template><Values><Standard><GUID>{guid}</GUID></Standard></Values></Asset></ModOp></ModOps>"
        ),
    );
    write(
        &folder.join("data/config/gui/texts_english.xml"),
        &format!(
            "<ModOps><ModOp Type=\"add\" Path=\"/TextExport/Texts\"><Text><GUID>{guid}</GUID><Text>Name {guid}</Text></Text></ModOp></ModOps>"
        ),
    );
}

fn folders() -> (TempDir, ModManager) {
    let temp = tempfile::tempdir().unwrap();
    let manager = ModManager::new(temp.path().join("app"), temp.path().join("anno"));
    for folder in [
        manager.packages_dir.clone(),
        manager.new_mods_dir.clone(),
        manager.bonus_mods_dir.clone(),
        manager.mods_dir(),
        manager.temp_dir(),
        manager.editor_files_dir().join("_tAll"),
    ] {
        fs::create_dir_all(folder).unwrap();
    }
    (temp, manager)
}

fn send(dialog: &mut impl ToolDialog, var: &str, code: u32) -> bool {
    let window = dialog.form().hwnd as isize;
    let id = dialog.form().control_id_for_var(var).expect(var);
    // The list controls report what the test did to them, too.
    for event in drain_events() {
        dialog.handle_event(event);
    }
    dialog.handle_event(UiEvent::Notify { window, id, code })
        | (code == 0
            && dialog.handle_event(UiEvent::Command {
                window,
                id,
                code: 0,
            }))
}

fn click(dialog: &mut impl ToolDialog, var: &str) -> bool {
    send(dialog, var, 0)
}

fn select(dialog: &mut impl ToolDialog, list: &str, name: &str) {
    let names = names(dialog.form(), list);
    let row = names.iter().position(|row| row == name);
    let row = row.unwrap_or_else(|| panic!("{name} is not in {list}: {names:?}"));
    dialog.form().listview_select(list, row);
    for event in drain_events() {
        dialog.handle_event(event);
    }
}

fn type_text(dialog: &mut impl ToolDialog, edit: &str, text: &str) {
    let window = dialog.form().hwnd as isize;
    let id = dialog.form().control_id_for_var(edit).unwrap();
    for event in drain_events() {
        dialog.handle_event(event);
    }
    dialog.form().set_text(edit, text);
    // EN_CHANGE
    dialog.handle_event(UiEvent::Command {
        window,
        id,
        code: 0x0300,
    });
}

fn names(form: &NativeForm, list: &str) -> Vec<String> {
    (0..form.listview_count(list))
        .map(|row| form.listview_cell(list, row, 0))
        .collect()
}

#[test]
fn manager_lists_mods_and_switches_the_source() {
    let (_temp, manager) = folders();
    make_mod(&manager.packages_dir, "Pack", "1400000001");
    make_mod(&manager.new_mods_dir, "_Beer", "1400000002");
    make_mod(&manager.bonus_mods_dir, "Bonus", "1400000003");
    make_mod(&manager.mods_dir(), "_Active", "1400000004");
    make_mod(&manager.mods_dir(), "-_Inactive", "1400000005");
    write(
        &manager.mods_dir().join("_Active/modtool.desc"),
        "two\nlines",
    );
    let mut dialog = ModManDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources(),
        manager.clone(),
        true,
    )
    .unwrap();
    assert!(dialog.form.is_topmost());
    assert_eq!(names(&dialog.form, "$LSOURCEMOD"), ["Pack"]);
    assert_eq!(names(&dialog.form, "$LACTIVE"), ["_Active"]);
    assert_eq!(names(&dialog.form, "$LPASSIVE"), ["-_Inactive"]);
    assert_eq!(dialog.form.listview_cell("$LACTIVE", 0, 1), "ModTool");
    assert_eq!(dialog.form.listview_cell("$LACTIVE", 0, 2), "Product");
    assert_eq!(dialog.form.text("$LBLMODTOOL"), "ModTool-Packages (1/3)");
    assert!(
        dialog
            .form
            .text("$LBLSOURCE")
            .ends_with("new_mods_packages")
    );

    select(&mut dialog, "$LACTIVE", "_Active");
    assert_eq!(dialog.form.text("$EACTIVEMOD"), "two\r\nlines\r\n");

    click(&mut dialog, "$BTSWITCHMOD");
    assert_eq!(dialog.form.text("$LBLMODTOOL"), "ModTool-Mods (2/3)");
    assert_eq!(names(&dialog.form, "$LSOURCEMOD"), ["_Beer"]);
    click(&mut dialog, "$LBLMODTOOL");
    assert_eq!(dialog.form.text("$LBLMODTOOL"), "Bonus mods (3/3)");
    assert_eq!(names(&dialog.form, "$LSOURCEMOD"), ["Bonus"]);
    click(&mut dialog, "$BTSWITCHMOD");
    assert_eq!(names(&dialog.form, "$LSOURCEMOD"), ["Pack"]);
    assert!(click(&mut dialog, "$BTCLOSEMODMAN"));
    assert!(!dialog.open_composer);
}

#[test]
fn manager_installs_switches_renames_and_deletes_mods() {
    let (_temp, manager) = folders();
    make_mod(&manager.new_mods_dir, "_Beer", "1400000002");
    let mods = manager.mods_dir();
    let editor_file = manager
        .editor_files_dir()
        .join("_tAll/1400000002 [Beer_MOD].xml");
    write(&editor_file, "<Asset/>");
    let mut dialog = ModManDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources(),
        manager.clone(),
        true,
    )
    .unwrap();
    dialog.next_source();

    // It is copied as an inactive mod, which is selected. A double click does
    // nothing in this list.
    select(&mut dialog, "$LSOURCEMOD", "_Beer");
    send(&mut dialog, "$LSOURCEMOD", NM_DBLCLK);
    assert!(names(&dialog.form, "$LPASSIVE").is_empty());
    click(&mut dialog, "$BTADDMOD");
    assert_eq!(names(&dialog.form, "$LPASSIVE"), ["-_Beer"]);
    assert!(mods.join("-_Beer").join(ASSETS).is_file());

    // Again: the question can be answered with No.
    write(&mods.join("-_Beer/old.txt"), "");
    dialog.messages.answer(None);
    click(&mut dialog, "$BTADDMOD");
    assert_eq!(dialog.messages.last(), Some("Overwrite existing mods?"));
    assert!(mods.join("-_Beer/old.txt").is_file());
    click(&mut dialog, "$BTADDMOD");
    assert!(
        !mods.join("-_Beer/old.txt").exists(),
        "the folder is replaced"
    );

    // The description goes to the mod it was loaded from.
    type_text(&mut dialog, "$EPASSIVEMOD", "my beer");
    let text = fs::read_to_string(mods.join("-_Beer/modtool.desc")).unwrap();
    assert_eq!(text, "my beer");

    click(&mut dialog, "$BTACTIVATEMOD");
    assert_eq!(names(&dialog.form, "$LACTIVE"), ["_Beer"]);
    assert!(names(&dialog.form, "$LPASSIVE").is_empty());
    assert_eq!(dialog.form.text("$EPASSIVEMOD"), "");
    assert_eq!(dialog.form.text("$EACTIVEMOD"), "my beer\r\n");

    // Dragging works like the buttons; other directions do nothing.
    dialog.drop_rows("$LACTIVE", "$LSOURCEMOD");
    assert_eq!(names(&dialog.form, "$LACTIVE"), ["_Beer"]);
    dialog.drop_rows("$LACTIVE", "$LPASSIVE");
    assert_eq!(names(&dialog.form, "$LPASSIVE"), ["-_Beer"]);
    dialog.drop_rows("$LSOURCEMOD", "$LACTIVE");
    assert_eq!(names(&dialog.form, "$LACTIVE"), ["_Beer"]);

    dialog.messages.answer(Some("_Ale"));
    dialog.rename(List::Inactive);
    assert!(
        mods.join("-_Ale").is_dir(),
        "the user does not see the dash"
    );
    dialog.messages.answer(Some("a:b"));
    dialog.rename(List::Inactive);
    assert_eq!(dialog.messages.last(), Some("Illegal name: -a:b"));

    dialog.messages.answer(None);
    click(&mut dialog, "$BTDELETEMOD");
    assert!(manager.new_mods_dir.join("_Beer").is_dir());
    click(&mut dialog, "$BTDELETEMOD");
    assert_eq!(dialog.messages.last(), Some("Success."));
    assert!(!manager.new_mods_dir.join("_Beer").exists());
    assert!(!editor_file.exists(), "the editors forget its object");
    assert!(mods.join("_Beer").is_dir(), "the installed copy stays");
}

/// 63842, 63914: the package chosen last is chosen again when the window
/// comes back.
#[test]
fn composer_remembers_the_chosen_package() {
    let (_temp, manager) = folders();
    make_mod(&manager.packages_dir, "Old", "1400000005");
    write(&manager.packages_dir.join("Empty/package_dir.txt"), "");
    let open = || {
        let manager = manager.clone();
        ComposerDialog::open(
            std::ptr::null_mut(),
            Lang::English,
            &resources(),
            manager,
            true,
        )
        .unwrap()
    };
    let mut dialog = open();
    select(&mut dialog, "$LPACKAGES", "Old");
    assert!(click(&mut dialog, "$BTCANCELPCK"));
    drop(dialog);
    let dialog = open();
    assert_eq!(dialog.form.listview_selected("$LPACKAGES"), Some(1));
}

#[test]
fn composer_packs_adds_removes_and_unpacks_mods() {
    let (temp, manager) = folders();
    make_mod(&manager.new_mods_dir, "_Beer", "1400000002");
    make_mod(&manager.new_mods_dir, "_Rum", "1400000003");
    make_mod(&manager.new_mods_dir, "-_Off", "1400000004");
    make_mod(&manager.packages_dir, "Old", "1400000005");
    write(&manager.packages_dir.join("Empty/package_dir.txt"), "");
    let mut dialog = ComposerDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources(),
        manager.clone(),
        true,
    )
    .unwrap();
    dialog.form.show();
    assert_eq!(names(&dialog.form, "$LSOURCEPCK"), ["_Beer", "_Rum"]);
    assert_eq!(names(&dialog.form, "$LPACKAGES"), ["Empty", "Old"]);
    let kind = |row| dialog.form.listview_cell("$LPACKAGES", row, 1);
    assert_eq!([kind(0), kind(1)], ["Empty MOD package", "Old MOD package"]);
    assert_eq!(
        [0, 1].map(|row| dialog.form.listview_row_color("$LPACKAGES", row)),
        [Some(COL_BLUE), Some(COL_RED)]
    );
    assert!(!dialog.form.is_visible_var("$BTSAVEPCK"));

    // Adding a mod without an open package asks for the name of a new one.
    dialog.form.set_checked("$CCREATEINFO", true);
    select(&mut dialog, "$LSOURCEPCK", "_Beer");
    dialog.messages.answer(None);
    click(&mut dialog, "$BTADDPCK");
    assert_eq!(dialog.messages.last(), Some("Enter MOD package name"));
    assert_eq!(names(&dialog.form, "$LPACKAGES"), ["Empty", "Old"]);
    dialog.messages.answer(Some("Drinks"));
    dialog.drop_rows("$LSOURCEPCK", "$LPACKAGES");
    assert_eq!(names(&dialog.form, "$LPACKAGES"), ["..", "_Beer"]);
    assert!(dialog.form.is_visible_var("$BTSAVEPCK"));
    select(&mut dialog, "$LSOURCEPCK", "_Rum");
    click(&mut dialog, "$BTADDPCK");
    click(&mut dialog, "$BTADDPCK");
    assert_eq!(
        dialog.messages.last(),
        Some("_Rum\r\nObject exists. Overwrite?")
    );
    assert_eq!(names(&dialog.form, "$LPACKAGES"), ["..", "_Beer", "_Rum"]);

    click(&mut dialog, "$BTSAVEPCK");
    assert_eq!(dialog.messages.last(), Some("Success."));
    let package = manager.packages_dir.join("Drinks");
    let read = |file: &str| fs::read_to_string(package.join(file)).unwrap();
    assert_eq!(read("package_dir.txt"), "_Beer\r\n_Rum\r\n");
    assert_eq!(
        read("modtool.desc"),
        "_Beer (Product)\r\n_Rum (Product)\r\n"
    );
    assert_eq!(read("modtool.tag"), "[ModTool]\r\nMOD package");
    let assets = read(ASSETS);
    assert!(assets.contains("1400000002") && assets.contains("1400000003"));
    assert!(read("data/config/gui/texts_english.xml").contains("Name 1400000003"));
    assert!(package.join("pack.7z").is_file());

    // Leaving through ".." and opening again shows the same mods.
    select(&mut dialog, "$LPACKAGES", "..");
    send(&mut dialog, "$LPACKAGES", NM_DBLCLK);
    assert_eq!(
        names(&dialog.form, "$LPACKAGES"),
        ["Drinks", "Empty", "Old"]
    );
    assert!(!manager.temp_dir().join("pack7z").exists());
    assert_eq!(
        dialog.form.text("$EPACKAGEDESC"),
        "_Beer (Product)\r\n_Rum (Product)\r\n"
    );
    send(&mut dialog, "$LPACKAGES", NM_DBLCLK);
    assert_eq!(names(&dialog.form, "$LPACKAGES"), ["..", "_Beer", "_Rum"]);

    // Taking one mod out of the package; the user keeps the change.
    select(&mut dialog, "$LPACKAGES", "_Beer");
    click(&mut dialog, "$BTREMPCK");
    assert_eq!(dialog.messages.last(), Some("Remove mod from package?"));
    select(&mut dialog, "$LPACKAGES", "..");
    click(&mut dialog, "$BTREMPCK");
    assert_eq!(names(&dialog.form, "$LPACKAGES"), ["..", "_Rum"]);
    dialog.double_click();
    assert!(
        dialog
            .messages
            .history()
            .contains(&"Save changes?".to_owned())
    );
    assert_eq!(
        fs::read_to_string(package.join("package_dir.txt")).unwrap(),
        "_Rum\r\n"
    );

    // A whole package goes back to new_mods.
    fs::remove_dir_all(manager.new_mods_dir.join("_Rum")).unwrap();
    dialog.open_package("Empty");
    assert_eq!(names(&dialog.form, "$LPACKAGES"), [".."]);
    select(&mut dialog, "$LPACKAGES", "..");
    dialog.double_click();
    select(&mut dialog, "$LPACKAGES", "Drinks");
    click(&mut dialog, "$BTUNPACKPCK");
    assert_eq!(
        dialog.messages.history().iter().rev().nth(1).unwrap(),
        "Unpack all mods. Overwrite existing?"
    );
    assert!(manager.new_mods_dir.join("_Rum").join(ASSETS).is_file());
    assert_eq!(dialog.unpacked, ["_Rum"]);
    assert_eq!(names(&dialog.form, "$LSOURCEPCK"), ["_Beer", "_Rum"]);

    click(&mut dialog, "$BTTOGGLEARCHIVE");
    assert_eq!(names(&dialog.form, "$LSOURCEPCK"), ["-_Off"]);
    assert!(click(&mut dialog, "$BTJUMPMODMAN"));
    assert!(dialog.open_manager);
    drop(temp);
}

#[test]
fn composer_keeps_the_package_when_the_user_says_no() {
    let (_temp, manager) = folders();
    make_mod(&manager.new_mods_dir, "_Beer", "1400000002");
    make_mod(&manager.packages_dir, "Old", "1400000005");
    let mut dialog = ComposerDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources(),
        manager.clone(),
        true,
    )
    .unwrap();
    // Packages of old versions have no pack.7z.
    dialog.open_package("Old");
    assert!(!dialog.messages.last().unwrap().is_empty());
    assert_eq!(names(&dialog.form, "$LPACKAGES"), ["Old"]);

    // Name of an existing package: No keeps it.
    dialog.messages.answer(Some("Old"));
    dialog.messages.answer(None);
    assert!(!dialog.new_package());
    assert!(manager.packages_dir.join("Old").join(ASSETS).is_file());

    dialog.messages.answer(Some("New"));
    assert!(dialog.new_package());
    let list = manager.packages_dir.join("New/package_dir.txt");
    assert_eq!(fs::read(&list).unwrap(), b"");
    select(&mut dialog, "$LSOURCEPCK", "_Beer");
    dialog.add();
    // Closing without saving leaves the empty package.
    dialog.messages.answer(None);
    assert!(click(&mut dialog, "$BTCANCELPCK"));
    assert_eq!(fs::read(&list).unwrap(), b"");
    assert!(!manager.temp_dir().join("pack7z").exists());

    dialog.messages.answer(None);
    select(&mut dialog, "$LPACKAGES", "Old");
    dialog.delete_packages();
    assert!(manager.packages_dir.join("Old").exists());
    dialog.delete_packages();
    assert!(!manager.packages_dir.join("Old").exists());
    dialog.delete_mods();
    assert!(!manager.new_mods_dir.join("_Beer").exists());
}

fn parent_window(resources: &Resources) -> NativeForm {
    let window = WindowSpec {
        title: "mod tools parent",
        width: 400,
        height: 300,
        style: 0x8000_0000, // WS_POPUP
        exstyle: 0,
        color_key: 0,
        background: 0x00DA_CFA7,
        function: "TEST",
        source_line: 0,
    };
    let options = CreateOptions {
        position: Some((40, 40)),
        ..CreateOptions::default()
    };
    NativeForm::create(&window, &[], &[], resources, Lang::English, options).unwrap()
}

/// The window that `parent` waits for.
fn wait_for_dialog(parent: HWND) -> HWND {
    unsafe extern "system" fn check(hwnd: HWND, data: LPARAM) -> i32 {
        let search = unsafe { &mut *(data as *mut (HWND, HWND)) };
        let mut class = [0u16; 32];
        let length = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), 32) } as usize;
        let own_window = String::from_utf16_lossy(&class[..length]) == "ModToolNativeGui";
        if own_window && unsafe { GetWindow(hwnd, GW_OWNER) } == search.0 {
            search.1 = hwnd;
            return 0;
        }
        1
    }
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end {
        let mut search: (HWND, HWND) = (parent, std::ptr::null_mut());
        unsafe { EnumWindows(Some(check), &mut search as *mut (HWND, HWND) as LPARAM) };
        let ready = !search.1.is_null()
            && unsafe { IsWindowEnabled(parent) == 0 && IsWindowVisible(search.1) != 0 };
        if ready {
            return search.1;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("no window was opened");
}

#[test]
fn manager_blocks_the_editor_until_it_is_closed() {
    let (_temp, manager) = folders();
    make_mod(&manager.mods_dir(), "Beer", "1400000002");
    let resources = resources();
    let parent = parent_window(&resources);
    let jump = {
        let dialog = ModManDialog::open(
            std::ptr::null_mut(),
            Lang::English,
            &resources,
            manager.clone(),
            true,
        );
        let form = dialog.unwrap().form;
        form.control_id_for_var("$BTJUMPCOMPOSER").unwrap()
    };
    let owner = parent.hwnd as isize;
    let user = std::thread::spawn(move || {
        let dialog = wait_for_dialog(owner as HWND);
        unsafe {
            let button = GetDlgItem(dialog, jump as i32);
            PostMessageW(dialog, WM_COMMAND, jump as usize, button as isize);
        }
    });
    let go_on = mod_manager(parent.hwnd, Lang::English, &resources, manager.clone());
    user.join().unwrap();
    assert!(go_on, "the composer opens next");
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    // Closing brings the folder names to the load order.
    assert!(manager.mods_dir().join("_Beer").is_dir());
}
