//! Fertility editor (form F29) with the shipped files and a temporary home.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_gui::program::resources::Resources;
use modtool_gui::ui::form::Lang;
use modtool_gui::ui::native::{UiEvent, drain_events, inspect};
use modtool_gui::ui::tool_dialog::ToolDialog;
use modtool_gui::windows::fertility_ui::{FertilityDialog, check_var};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::UI::Controls::TCM_GETITEMRECT;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetWindowLongW, SendMessageW, WM_LBUTTONDOWN, WM_LBUTTONUP, WS_VISIBLE,
};

const AFRICA: usize = 3;
const POTATO: usize = 0;
const GRAIN: usize = 2;
const HERBS: usize = 28;

fn click(dialog: &mut FertilityDialog, var: &str) -> bool {
    let event = UiEvent::Command {
        window: dialog.form.hwnd as isize,
        id: dialog.form.control_id_for_var(var).unwrap(),
        code: 0,
    };
    dialog.handle_event(event)
}

fn state(dialog: &FertilityDialog, region: usize, row: usize) -> u8 {
    dialog.form.check_state(&check_var(region, row))
}

/// Clicks the tab of a region and passes on what the window reports.
fn click_tab(dialog: &mut FertilityDialog, region: usize) {
    let hwnd = dialog.form.hwnd_by_var("$TABFRT").unwrap();
    let mut place: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        SendMessageW(hwnd, TCM_GETITEMRECT, region, &raw mut place as isize);
        let (x, y) = (
            (place.left + place.right) / 2,
            (place.top + place.bottom) / 2,
        );
        let at = ((y << 16) | x) as isize;
        SendMessageW(hwnd, WM_LBUTTONDOWN, 1, at);
        SendMessageW(hwnd, WM_LBUTTONUP, 0, at);
    }
    for event in drain_events() {
        dialog.handle_event(event);
    }
}

#[test]
fn saves_imports_and_restores() {
    let shipped: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool");
    if !shipped.join("EditorFiles/Fertility").is_dir() {
        eprintln!("SKIP: shipped files not present");
        return;
    }
    let home = tempfile::tempdir().unwrap();
    // This file has only one test.
    unsafe { std::env::set_var("MODTOOL_APP_ROOT", home.path()) };
    let resources = Resources::discover(None, None, None, None, Some(&shipped));
    let mut dialog =
        FertilityDialog::open(std::ptr::null_mut(), Lang::English, &resources, true).unwrap();
    assert!(
        home.path()
            .join("Temp/Fertility/000000 [FarmFix].xml")
            .is_file()
    );
    // The tab control does not cover them.
    let row = dialog.form.hwnd_by_var(&check_var(0, POTATO)).unwrap();
    let drawn = inspect::drawn(row).unwrap();
    let red = |x| drawn.get_pixel(x, 10).0[0];
    let (sand, black) = (
        (20..100).any(|x| red(x) == 0xDA), // 14340007 (58723)
        (20..100).any(|x| red(x) < 0x60),
    );
    assert!(sand && black, "text on the window colour");
    assert_eq!(state(&dialog, 0, POTATO), 1);
    assert_eq!(state(&dialog, AFRICA, GRAIN), 0);

    click(&mut dialog, "$BTRESTOREFRT");
    assert_eq!(dialog.messages.last(), Some("No mods found."));

    // Every region has its own boxes.
    for region in [AFRICA, 1, 0] {
        click_tab(&mut dialog, region);
        for page in 0..4 {
            let hwnd = dialog.form.hwnd_by_var(&check_var(page, GRAIN)).unwrap();
            let shown = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32 & WS_VISIBLE != 0;
            assert_eq!(shown, page == region);
        }
    }

    // Cancel at the name keeps the irrigation (the original empties the file first, 58044).
    let farm_fix = home.path().join("Temp/Fertility/000000 [FarmFix].xml");
    let before = std::fs::read(&farm_fix).unwrap();
    dialog.messages.answer(None);
    click(&mut dialog, "$BTSAVEFRT");
    assert!(before.len() > 1000 && std::fs::read(&farm_fix).unwrap() == before);

    // Grain in Africa with irrigation, no potatoes in the Old World.
    dialog.form.set_check_state(&check_var(AFRICA, GRAIN), 2);
    dialog.form.set_check_state(&check_var(0, POTATO), 0);
    // Herbs in the New World: a box that the original does not have.
    dialog.form.set_check_state(&check_var(1, HERBS), 1);
    dialog.messages.answer(Some("My Set"));
    click(&mut dialog, "$BTSAVEFRT");
    let folder = home.path().join("new_mods/_0fert_my_set");
    let xml = fs::read_to_string(folder.join("data/config/export/main/asset/assets.xml")).unwrap();
    assert!(xml.contains("<!-- START 000000 [FarmFix].xml -->"), "{xml}");
    assert!(xml.contains("<RequiresIrrigation>1</RequiresIrrigation>"));
    assert!(xml.contains("<Fertility>6250</Fertility>"));
    assert!(xml.contains("<ModOp GUID=\"5464\" Type=\"replace\""));
    let tag = fs::read_to_string(folder.join("modtool.tag")).unwrap();
    assert!(
        tag.starts_with("[ModTool]\r\nFertility settings\r\n"),
        "{tag}"
    );

    // Restore all, then import the saved mod.
    click(&mut dialog, "$BTRESTOREALLFRT");
    assert_eq!(state(&dialog, 0, POTATO), 1);
    assert_eq!(state(&dialog, AFRICA, GRAIN), 0);
    dialog.messages.answer(Some("my_set"));
    click(&mut dialog, "$BTRESTOREFRT");
    assert_eq!(state(&dialog, 0, POTATO), 0);
    assert_eq!(state(&dialog, AFRICA, GRAIN), 2);
    assert_eq!(state(&dialog, 1, HERBS), 1);
    assert!(!home.path().join("Temp/Fertility/data").exists());

    // The same name again: No keeps the mod.
    dialog.messages.answer(Some("My Set"));
    dialog.messages.answer(None);
    click(&mut dialog, "$BTSAVEFRT");
    assert_eq!(dialog.messages.last(), Some("Mod exists. Overwrite?"));
    assert!(click(&mut dialog, "$BTCANCELFRT"));
}
