//! End-to-end tests for the native Research (GODLIKE) editor application
//! (`ResearchApp`, form `F52`): real Win32 form, real bundled research
//! working files (copied into a temporary app root), controller binding,
//! edits, trigger/cost panels, language switch, save/export/import/restore
//! round trips and `--dump-report`.
//!
//! Each test uses its own temp app root (`--modtool-dir`), never the supplied
//! `ModTool_5.5/ModTool` tree.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::Document;
use modtool_features::research::{
    GodlikeTarget, Quality, list_research_packages, xml_select_value,
};
use modtool_features::triggers::{TriggerMode, TriggerTarget};
use modtool_gui::app::{EditorKind, LaunchOptions};
use modtool_gui::form::Lang;
use modtool_gui::icon_ui::decode_image;
use modtool_gui::infomsg_ui::{COL_BLUE, COL_GREEN};
use modtool_gui::native::UiEvent;
use modtool_gui::research_app::ResearchApp;
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetClassNameW, GetWindow, IsWindow, PostMessageW, WM_CLOSE,
};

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
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        if let Some(dialog) = find_owned_dialog(parent)
            && unsafe { IsWindowEnabled(parent) } == 0
        {
            return dialog;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "dialog did not appear"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn shipped_modtool() -> PathBuf {
    repo_root().join("ModTool_5.5").join("ModTool")
}

fn copy_dir_all(source: &Path, destination: &Path) {
    fs::create_dir_all(destination).expect("create destination directory");
    for entry in fs::read_dir(source).expect("read source directory") {
        let entry = entry.expect("directory entry");
        let path = entry.path();
        let target = destination.join(entry.file_name());
        if path.is_dir() {
            copy_dir_all(&path, &target);
        } else {
            fs::copy(&path, &target).expect("copy fixture file");
        }
    }
}

/// Temporary app root mirroring the bundled `EditorFiles` research inputs
/// (same shape as the backend `real_layout()` fixture) plus the list caches
/// used by the QuickChoice pickers.
fn temp_app(temp: &Path) -> PathBuf {
    let app = temp.join("ModTool");
    let editor_files = shipped_modtool().join("EditorFiles");
    for dir in [
        "Godlike",
        "GodlikeBonus",
        "ProgressBalancing",
        "ResearchFeature",
        "_lPopulation",
        "_pProductsWorkforce",
        "_tFarmsAll",
        "_tFactoriesAll",
        "_tPublicAll",
        "_bMonument",
        "_sShipsAll",
        "_pProductsBasics",
        "_pProductsOther",
    ] {
        let source = editor_files.join(dir);
        if source.is_dir() {
            copy_dir_all(&source, &app.join("EditorFiles").join(dir));
        }
    }
    let cache = editor_files.join("_tTriggers").join("118940.xml");
    if cache.is_file() {
        let target = app.join("EditorFiles").join("_tTriggers");
        fs::create_dir_all(&target).expect("trigger cache dir");
        fs::copy(&cache, target.join("118940.xml")).expect("copy trigger cache");
    }
    app
}

fn open_app(app_root: &Path, dump_report: Option<&Path>) -> ResearchApp {
    let opts = LaunchOptions {
        editor: EditorKind::Research,
        modtool_dir: Some(app_root.to_path_buf()),
        res: Some(shipped_modtool().join("res")),
        exit_after_bind: true,
        dump_report: dump_report.map(Path::to_path_buf),
        auto_close_ms: Some(60_000),
        ..Default::default()
    };
    let mut app = ResearchApp::new(opts).expect("ResearchApp opens");
    assert!(
        app.test_editor().is_some(),
        "research working set was opened (status: {:?})",
        app.test_status()
    );
    assert_eq!(
        app.run_loop(),
        None,
        "binding never requests another editor"
    );
    app
}

fn work_dir(app_root: &Path) -> PathBuf {
    app_root.join("Temp").join("Research")
}

fn read_doc(path: &Path) -> Document {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    Document::parse(&text).unwrap_or_else(|e| panic!("parse {}: {e}", path.display()))
}

fn select(doc: &Document, xpath: &str) -> Option<String> {
    xml_select_value(doc, xpath).expect("xpath evaluation")
}

fn report_line<'a>(report: &'a str, key: &str) -> &'a str {
    let prefix = format!("{key}: ");
    report
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .unwrap_or_else(|| panic!("report has no line `{key}: ...`"))
}

#[test]
fn research_binds_real_editor_data_edits_and_language_switch() {
    let shipped_cache_before =
        fs::read(shipped_modtool().join("EditorFiles/_tTriggers/118940.xml")).ok();
    let temp = tempfile::tempdir().expect("tempdir");
    let app_root = temp_app(temp.path());
    let mut app = open_app(&app_root, None);
    let work = work_dir(&app_root);
    assert_eq!(app.test_layout().work_dir(), work.as_path());
    for file in [
        "120244 [ResearchFeature].xml",
        "118940 [Forschungsinstitut].xml",
        "124839 [Lehmvorkommen verschieben].xml",
        "2000006004 [Schokoladenproduktion in der alten Welt].xml",
        "ResearchInstituteTrigger.xml",
    ] {
        assert!(
            work.join(file).is_file(),
            "{file} restored into Temp/Research"
        );
    }

    // --- Initial bind: rows (bonus mods on by default) and Common quality.
    {
        let editor = app.test_editor().expect("editor");
        assert!(editor.bonus_mods, "Bonus Mods defaults to on");
        assert!(!editor.autosave, "Autosave defaults to off (AutoIt global)");
        assert_eq!(editor.data.research_population, "118745");
        assert_eq!(editor.data.item_crafting_workforce, "1010117");
        assert_eq!(
            app.test_rows().len(),
            17,
            "5 quality headers + 12 Godlike items (bonus mod on)"
        );
        assert_eq!(app.test_rows()[5].guid, "124839");
        assert_eq!(app.test_rows()[16].guid, "2000006004");
        assert_eq!(app.test_rows()[16].name, "Old World Chocolate Production");
        assert_eq!(
            editor.selected,
            Some(GodlikeTarget::Quality(Quality::Common))
        );
    }
    {
        let form = app.test_form();
        assert_eq!(form.text("$SELGODLIKE"), "Common");
        assert_eq!(form.text("$IMINWORKFORCE"), "1");
        assert_eq!(form.text("$IMINWORKFORCETIME"), "30:00");
        assert_eq!(form.text("$IMAXWORKFORCE"), "10000");
        assert_eq!(form.text("$IMAXWORKFORCETIME"), "10:00");
        assert_eq!(form.text("$IGUID_TR"), "128475");
        assert_eq!(form.text("$IMAXPOINTS"), "");
        assert_eq!(form.listview_count("$LGODLIKELIST"), 17);
        assert_eq!(form.listview_selected("$LGODLIKELIST"), Some(0));
        assert_eq!(form.listview_cell("$LGODLIKELIST", 0, 0), "Common");
        assert_eq!(form.listview_cell("$LGODLIKELIST", 0, 1), "0");
        assert_eq!(form.listview_cell("$LGODLIKELIST", 1, 0), "Uncommon");
        assert_eq!(form.listview_cell("$LGODLIKELIST", 1, 1), "1");
        assert_eq!(
            form.listview_cell("$LGODLIKELIST", 5, 0),
            "Move Clay Deposit"
        );
        assert_eq!(form.listview_cell("$LGODLIKELIST", 5, 1), "124839");
        assert_eq!(
            form.listview_cell("$LGODLIKELIST", 16, 0),
            "Old World Chocolate Production"
        );
        assert_eq!(form.listview_cell("$LGODLIKELIST", 16, 1), "2000006004");
    }
    {
        let form = app.test_form();
        assert_eq!(form.text("$IRESEARCHPOPULATION"), "118745");
        assert_eq!(form.text("$BTRESEARCHPOPULATION"), "Scholars");
        assert_eq!(form.text("$ICRAFTINGPOPULATION"), "1010117");
        assert_eq!(form.text("$BTCRAFTINGPOPULATION"), "Engineer Workforce");
        assert_eq!(form.text("$COST_INGREDIENTSGUID[0]"), "1010017");
        assert_eq!(form.text("$COST_AMOUNTS[0]"), "120000");
        assert_eq!(form.text("$COST_INGREDIENTSGUID[1]"), "1010196");
        assert_eq!(form.text("$COST_AMOUNTS[1]"), "100");
        assert_eq!(form.text("$COST_INGREDIENTSGUID[2]"), "1010205");
        assert_eq!(form.text("$COST_AMOUNTS[2]"), "300");
        assert_eq!(form.text("$COST_INGREDIENTSGUID[3]"), "1010218");
        assert_eq!(form.text("$COST_AMOUNTS[3]"), "275");
        assert_eq!(form.text("$COST_INGREDIENTSGUID[4]"), "1010207");
        assert_eq!(form.text("$COST_AMOUNTS[4]"), "195");
        assert_eq!(form.text("$COST_INGREDIENTSGUID[5]"), "1010202");
        assert_eq!(form.text("$COST_AMOUNTS[5]"), "195");
    }
    // Trigger panel restored from the bundled ResearchInstituteTrigger.xml.
    {
        let form = app.test_form();
        assert!(form.is_checked("$CTRIGGERPOPULATION"));
        assert!(!form.is_checked("$CTRIGGERTRUE"));
        assert_eq!(form.text("$ITRIGGERUNHIDEPOPULATIONGUID"), "114330");
        assert_eq!(form.text("$ITRIGGERUNLOCKPOPULATIONGUID"), "114330");
        assert_eq!(form.text("$ITRIGGERUNHIDEPOPULATION"), "200");
        assert_eq!(form.text("$ITRIGGERUNLOCKPOPULATION"), "300");
        assert_eq!(form.text("$BTTRIGGERUNHIDEPOPULATION"), "Elders");
        assert_eq!(form.text("$BTTRIGGERUNLOCKPOPULATION"), "Elders");
        assert!(form.is_enabled_var("$ITRIGGERUNHIDEPOPULATION"));
        assert!(!form.is_visible_var("$BTTRIGGERUNHIDEOBJECT"));
        let trigger = app.test_editor().unwrap().data.trigger_state;
        assert_eq!(trigger.mode, TriggerMode::Population);
        assert_eq!(
            trigger.unhide_population,
            TriggerTarget::with_amount(modtool_mods::Guid::new(114_330), 200)
        );
        assert_eq!(
            trigger.unlock_population,
            TriggerTarget::with_amount(modtool_mods::Guid::new(114_330), 300)
        );
    }

    // --- Select Godlike item 124839 (row 5, UPDATEONERESEARCH).
    app.test_select_row(5);
    {
        let form = app.test_form();
        assert_eq!(form.listview_selected("$LGODLIKELIST"), Some(5));
        assert_eq!(form.text("$SELGODLIKE"), "Move Clay Deposit");
        assert_eq!(form.text("$IMINWORKFORCE"), "1000");
        assert_eq!(form.text("$IMINWORKFORCETIME"), "90:00");
        assert_eq!(form.text("$IMAXWORKFORCE"), "10000");
        assert_eq!(form.text("$IMAXWORKFORCETIME"), "10:00");
        assert_eq!(form.text("$IGUID_TR"), "126888");
        assert_eq!(form.text("$IMAXPOINTS"), "250000");
        assert_eq!(
            app.test_editor().unwrap().selected,
            Some(GodlikeTarget::Item("124839".to_owned()))
        );
    }

    // --- Edits + "Save to selected" on two ticked rows with Min. time unticked.
    app.test_edit_text("$IMINWORKFORCE", "1500");
    app.test_edit_text("$IMAXPOINTS", "300000");
    app.test_set_checked("$CBCRAFT[1]", false);
    assert!(!app.test_editor().unwrap().checks.min_time);
    app.test_form()
        .listview_set_checked("$LGODLIKELIST", 5, true);
    app.test_form()
        .listview_set_checked("$LGODLIKELIST", 6, true);
    app.test_save_selected(false);
    {
        let editor = app.test_editor().unwrap();
        let clay = editor.data.godlike("124839").expect("clay");
        assert_eq!(clay.cost.min_workforce, "1500");
        assert_eq!(clay.cost.max_points_cost, "300000");
        assert_eq!(clay.cost.min_time.text(), "90:00");
        let oil = editor.data.godlike("124840").expect("oil");
        assert_eq!(oil.cost.min_workforce, "1500");
        assert_eq!(oil.cost.max_points_cost, "300000");
        assert_eq!(oil.cost.min_time.text(), "90:00");
        assert_eq!(editor.form.min_workforce, "1500");
    }
    assert!(
        app.test_status()
            .unwrap_or("")
            .contains("save_selected_ok: true")
    );
    app.test_set_checked("$CBCRAFT[1]", true);

    // --- Time normalisation (SAVEONERESEARCH $UPDATE = 1) and Auto mode.
    app.test_select_row(7);
    app.test_edit_text("$IMINWORKFORCETIME", "42");
    app.test_edit_text("$IMAXPOINTS", "");
    app.test_form()
        .listview_set_checked("$LGODLIKELIST", 5, false);
    app.test_form()
        .listview_set_checked("$LGODLIKELIST", 6, false);
    app.test_form()
        .listview_set_checked("$LGODLIKELIST", 7, true);
    app.test_save_selected(false);
    assert_eq!(app.test_form().text("$IMINWORKFORCETIME"), "42:00");
    {
        let mine = app
            .test_editor()
            .unwrap()
            .data
            .godlike("124841")
            .expect("mine");
        assert_eq!(mine.cost.min_time.text(), "42:00");
        assert_eq!(mine.cost.min_time.millis(), 2_520_000);
    }
    // Auto button: disables "Save to selected", saves without time normalisation.
    app.test_click("$BTSAVEGODLIKEAUTO");
    assert!(app.test_auto_mode());
    assert!(!app.test_form().is_enabled_var("$BTSAVEGODLIKE"));
    app.test_select_row(8);
    app.test_edit_text("$IMINWORKFORCETIME", "10");
    app.test_form()
        .listview_set_checked("$LGODLIKELIST", 7, false);
    app.test_form()
        .listview_set_checked("$LGODLIKELIST", 8, true);
    app.test_save_selected(true);
    assert_eq!(
        app.test_form().text("$IMINWORKFORCETIME"),
        "10",
        "auto mode does not rewrite the time input"
    );
    assert_eq!(
        app.test_editor()
            .unwrap()
            .data
            .godlike("124842")
            .expect("fertility")
            .cost
            .min_time
            .text(),
        "10:00"
    );
    app.test_click("$BTSAVEGODLIKEAUTO");
    assert!(!app.test_auto_mode());
    assert!(app.test_form().is_enabled_var("$BTSAVEGODLIKE"));
    app.test_form()
        .listview_set_checked("$LGODLIKELIST", 8, false);

    // --- Checklist group toggle (double-click emulation): rows 5..8 together.
    app.test_toggle_group(5);
    for row in 5..=8 {
        assert!(
            app.test_form().listview_is_checked("$LGODLIKELIST", row),
            "row {row} ticked by group toggle"
        );
    }
    app.test_toggle_group(6);
    for row in 5..=8 {
        assert!(
            !app.test_form().listview_is_checked("$LGODLIKELIST", row),
            "row {row} unticked by group toggle"
        );
    }
    app.test_toggle_group(0);
    for row in 0..=4 {
        assert!(app.test_form().listview_is_checked("$LGODLIKELIST", row));
    }
    app.test_toggle_group(2);
    for row in 0..=4 {
        assert!(!app.test_form().listview_is_checked("$LGODLIKELIST", row));
    }

    // --- Trigger radios + HANDLETRIGGERRADIO layout.
    app.test_set_checked("$CTRIGGEROBJECT", true);
    {
        let form = app.test_form();
        assert_eq!(
            app.test_editor().unwrap().data.trigger_state.mode,
            TriggerMode::Objects
        );
        assert!(form.is_visible_var("$BTTRIGGERUNHIDEOBJECT"));
        assert!(form.is_enabled_var("$ITRIGGERUNHIDEOBJECT"));
        assert!(!form.is_visible_var("$BTTRIGGERUNHIDEPOPULATION"));
        assert!(!form.is_visible_var("$ITRIGGERUNLOCKPOPULATION"));
        assert!(form.is_checked("$CTRIGGEROBJECT"));
        assert!(!form.is_checked("$CTRIGGERPOPULATION"));
    }
    app.test_set_checked("$CTRIGGERTRUE", true);
    {
        let form = app.test_form();
        assert_eq!(
            app.test_editor().unwrap().data.trigger_state.mode,
            TriggerMode::AlwaysTrue
        );
        assert!(!form.is_enabled_var("$ITRIGGERUNHIDEOBJECT"));
        assert!(!form.is_enabled_var("$ITRIGGERUNHIDEPOPULATION"));
        assert!(!form.is_enabled_var("$BTTRIGGERUNHIDEPOPULATION"));
        assert!(!form.is_enabled_var("$BTTRIGGERUNLOCKOBJECT"));
    }
    app.test_set_checked("$CTRIGGERUNLOCK", true);
    {
        let form = app.test_form();
        assert_eq!(
            app.test_editor().unwrap().data.trigger_state.mode,
            TriggerMode::Unlock
        );
        assert!(form.is_visible_var("$BTTRIGGERUNLOCKOBJECT"));
        assert!(form.is_enabled_var("$BTTRIGGERUNLOCKOBJECT"));
        assert!(!form.is_visible_var("$ITRIGGERUNLOCKOBJECT"));
        assert!(!form.is_visible_var("$ITRIGGERUNHIDEOBJECT"));
        assert!(!form.is_visible_var("$BTTRIGGERUNHIDEPOPULATION"));
    }
    app.test_set_checked("$CTRIGGERPOPULATION", true);
    assert_eq!(
        app.test_editor().unwrap().data.trigger_state.mode,
        TriggerMode::Population
    );

    // --- Trigger hidden inputs and pickers.
    app.test_edit_text("$ITRIGGERUNHIDEOBJECT", "5");
    app.test_edit_text("$ITRIGGERUNHIDEOBJECTGUID", "1010516");
    {
        let target = app.test_editor().unwrap().data.trigger_state.unhide_object;
        assert_eq!(target.guid, Some(modtool_mods::Guid::new(1_010_516)));
        assert_eq!(target.amount, Some(5));
    }
    app.test_edit_text("$ITRIGGERUNHIDEOBJECT", "");
    app.test_edit_text("$ITRIGGERUNHIDEOBJECTGUID", "");
    app.test_edit_text("$ITRIGGERUNLOCKOBJECTGUID", "");
    assert!(
        app.test_pick_trigger_target("unhide_object", "1010516"),
        "known trigger pick target"
    );
    {
        let trigger = app.test_editor().unwrap().data.trigger_state;
        assert_eq!(
            trigger.unhide_object,
            TriggerTarget::with_amount(modtool_mods::Guid::new(1_010_516), 1)
        );
        assert_eq!(
            trigger.unlock_object,
            TriggerTarget::with_amount(modtool_mods::Guid::new(1_010_516), 1),
            "empty unlock object target is mirrored"
        );
    }
    assert_eq!(app.test_form().text("$ITRIGGERUNHIDEOBJECTGUID"), "1010516");
    assert_eq!(app.test_form().text("$ITRIGGERUNLOCKOBJECT"), "1");
    assert!(!app.test_form().text("$BTTRIGGERUNHIDEOBJECT").is_empty());
    // Locked object target no longer empty -> picking unhide does not mirror.
    app.test_edit_text("$ITRIGGERUNLOCKOBJECTGUID", "1010517");
    assert!(app.test_pick_trigger_target("unhide_object", "1010518"));
    {
        let trigger = app.test_editor().unwrap().data.trigger_state;
        assert_eq!(
            trigger.unhide_object.guid,
            Some(modtool_mods::Guid::new(1_010_518))
        );
        assert_eq!(
            trigger.unlock_object.guid,
            Some(modtool_mods::Guid::new(1_010_517))
        );
    }
    assert!(app.test_pick_trigger_target("unhide_population", "118745"));
    assert_eq!(
        app.test_editor()
            .unwrap()
            .data
            .trigger_state
            .unhide_population,
        TriggerTarget::with_amount(modtool_mods::Guid::new(118_745), 1)
    );
    assert_eq!(
        app.test_form().text("$BTTRIGGERUNHIDEPOPULATION"),
        "Scholars"
    );
    assert!(!app.test_pick_trigger_target("bogus", "1"));

    // --- Population/workforce pickers write through to ResearchFeature.
    app.test_set_population("research", "114330")
        .expect("population");
    {
        let form = app.test_form();
        assert_eq!(form.text("$IRESEARCHPOPULATION"), "114330");
        assert_eq!(form.text("$BTRESEARCHPOPULATION"), "Elders");
        assert_eq!(
            app.test_editor().unwrap().data.research_population,
            "114330"
        );
    }
    let feature = read_doc(&work.join("120244 [ResearchFeature].xml"));
    assert_eq!(
        select(&feature, "//ResearchFeature/ResearchPopulation").as_deref(),
        Some("114330")
    );
    app.test_set_population("crafting", "124478")
        .expect("crafting");
    let feature = read_doc(&work.join("120244 [ResearchFeature].xml"));
    assert_eq!(
        select(&feature, "//ResearchFeature/ItemCraftingWorkforce").as_deref(),
        Some("124478")
    );
    assert_eq!(app.test_form().text("$ICRAFTINGPOPULATION"), "124478");
    assert!(!app.test_form().text("$BTCRAFTINGPOPULATION").is_empty());

    // --- Cost panel edits, picker, save and restore.
    app.test_edit_text("$COST_AMOUNTS[0]", "150000");
    assert_eq!(
        app.test_editor().unwrap().costs.costs.ingredients[0].amount,
        "150000"
    );
    app.test_pick_cost_ingredient(5, "1010231");
    {
        let form = app.test_form();
        assert_eq!(form.text("$COST_INGREDIENTSGUID[5]"), "1010231");
        assert_eq!(
            form.text("$COST_AMOUNTS[5]"),
            "195",
            "picker keeps the amount"
        );
    }
    app.test_edit_text("$COST_AMOUNTS[5]", "250");
    app.test_cost_save().expect("cost save");
    let center = read_doc(&work.join("118940 [Forschungsinstitut].xml"));
    assert_eq!(
        select(&center, "//Costs/Item[1]/Amount").as_deref(),
        Some("150000")
    );
    assert_eq!(
        select(&center, "//Costs/Item[1]/Ingredient").as_deref(),
        Some("1010017")
    );
    assert_eq!(
        select(&center, "//Costs/Item[6]/Ingredient").as_deref(),
        Some("1010231")
    );
    assert_eq!(
        select(&center, "//Costs/Item[6]/Amount").as_deref(),
        Some("250")
    );
    app.test_cost_restore().expect("cost restore");
    {
        let costs = &app.test_editor().unwrap().costs.costs.ingredients;
        assert_eq!(costs[0].ingredient, "1010017");
        assert_eq!(costs[0].amount, "120000");
        assert_eq!(costs[5].ingredient, "1010202");
        assert_eq!(costs[5].amount, "195");
    }
    assert_eq!(app.test_form().text("$COST_AMOUNTS[0]"), "120000");
    assert_eq!(app.test_form().text("$COST_INGREDIENTSGUID[5]"), "1010202");

    // --- Bonus Mods toggle (copy/remove `2000006*` working files).
    app.test_select_row(5);
    app.test_set_checked("$CBBONUSMODS", false);
    assert!(!app.test_editor().unwrap().bonus_mods);
    assert!(
        !work
            .join("2000006004 [Schokoladenproduktion in der alten Welt].xml")
            .exists()
    );
    assert_eq!(app.test_rows().len(), 16, "5 headers + 11 Godlikes");
    assert!(
        app.test_editor()
            .unwrap()
            .last_update
            .as_ref()
            .unwrap()
            .missing_godlikes
            .contains(&"2000006004".to_owned())
    );
    assert_eq!(
        app.test_editor().unwrap().selected,
        Some(GodlikeTarget::Item("124839".to_owned()))
    );
    assert_eq!(
        app.test_form().listview_cell("$LGODLIKELIST", 15, 1),
        "124850"
    );
    app.test_set_checked("$CBBONUSMODS", true);
    assert!(app.test_editor().unwrap().bonus_mods);
    assert!(
        work.join("2000006004 [Schokoladenproduktion in der alten Welt].xml")
            .is_file()
    );
    assert_eq!(app.test_rows().len(), 17);
    assert!(
        app.test_editor()
            .unwrap()
            .last_update
            .as_ref()
            .unwrap()
            .missing_godlikes
            .is_empty()
    );

    // --- Language switch: form rebuilt in German, pending edits preserved.
    app.test_select_row(1);
    assert_eq!(app.test_form().text("$SELGODLIKE"), "Uncommon");
    app.test_edit_text("$IMINWORKFORCE", "123");
    app.test_switch_language();
    {
        let form = app.test_form();
        assert_eq!(form.text("$SELGODLIKE"), "Ungewöhnlich");
        assert_eq!(form.text("$IMINWORKFORCE"), "123", "pending edit survives");
        assert_eq!(form.text("$IMINWORKFORCETIME"), "30:00");
        assert_eq!(form.listview_cell("$LGODLIKELIST", 0, 0), "Gewöhnlich");
        assert_eq!(form.listview_cell("$LGODLIKELIST", 1, 0), "Ungewöhnlich");
        assert_eq!(
            form.listview_cell("$LGODLIKELIST", 5, 0),
            "Lehmvorkommen verschieben"
        );
        assert_eq!(form.listview_count("$LGODLIKELIST"), 17);
        assert_eq!(form.listview_selected("$LGODLIKELIST"), Some(1));
        assert!(form.is_checked("$CBBONUSMODS"));
        assert!(form.is_checked("$CTRIGGERPOPULATION"));
        assert_eq!(form.text("$IRESEARCHPOPULATION"), "114330");
        assert_eq!(form.text("$BTRESEARCHPOPULATION"), "Älteste");
        assert_eq!(form.text("$COST_AMOUNTS[0]"), "120000");
        assert_eq!(form.text("$BTLOADRESEARCH"), "MOD importieren");
        assert_eq!(form.text("$BTSAVERESEARCH"), "Speichern");
        assert_eq!(form.text("$BTCLOSERESEARCH"), "Schließen");
        assert_eq!(form.text("$BTRESTORERESEARCH"), "Wiederherstellen");
        assert_eq!(form.text("$BTEXPORTRESEARCH"), "MOD exportieren");
        assert!(form.is_visible_var("$BTTRIGGERUNHIDEPOPULATION"));
        assert!(!form.is_visible_var("$BTTRIGGERUNHIDEOBJECT"));
    }
    // Pending edit on row 5 + F7 back to English keeps the value and labels.
    app.test_select_row(5);
    assert_eq!(
        app.test_form().text("$SELGODLIKE"),
        "Lehmvorkommen verschieben"
    );
    assert_eq!(app.test_form().text("$IMINWORKFORCE"), "1000");
    assert_eq!(app.test_form().text("$IMAXPOINTS"), "250000");
    app.test_edit_text("$IMAXPOINTS", "777");
    app.test_key(0x76, false); // F7
    {
        let form = app.test_form();
        assert_eq!(form.text("$SELGODLIKE"), "Move Clay Deposit");
        assert_eq!(form.text("$IMAXPOINTS"), "777");
        assert_eq!(form.text("$IMINWORKFORCE"), "1000");
        assert_eq!(form.text("$BTCLOSERESEARCH"), "Close Research");
        assert_eq!(form.text("$BTLOADRESEARCH"), "Import MOD");
        assert_eq!(form.text("$BTSAVERESEARCH"), "Save Research");
        assert_eq!(form.listview_cell("$LGODLIKELIST", 1, 0), "Uncommon");
        assert_eq!(
            form.listview_cell("$LGODLIKELIST", 5, 0),
            "Move Clay Deposit"
        );
    }
    // The original distribution's trigger cache was never touched.
    let shipped_cache_after =
        fs::read(shipped_modtool().join("EditorFiles/_tTriggers/118940.xml")).ok();
    assert_eq!(shipped_cache_before, shipped_cache_after);

    // --- Keyboard F5 requests the Vehicle editor.
    app.test_key(0x74, false);
    assert_eq!(app.run_loop(), Some(EditorKind::Vehicle));
}

#[test]
fn research_save_export_import_restore_roundtrip() {
    let shipped_cache_before =
        fs::read(shipped_modtool().join("EditorFiles/_tTriggers/118940.xml")).ok();
    let temp = tempfile::tempdir().expect("tempdir");
    let app_root = temp_app(temp.path());
    let mut app = open_app(&app_root, None);
    let work = work_dir(&app_root);

    // --- Edits: Common quality row (row 0) and Godlike 124839 (row 5).
    app.test_select_row(0);
    app.test_edit_text("$IMINWORKFORCE", "5");
    app.test_edit_text("$IMINWORKFORCETIME", "45:00");
    app.test_form()
        .listview_set_checked("$LGODLIKELIST", 0, true);
    app.test_save_selected(false);
    {
        let common = app.test_editor().unwrap().data.quality(Quality::Common);
        assert_eq!(common.min_workforce, "5");
        assert_eq!(common.min_time.text(), "45:00");
        assert_eq!(common.min_time.millis(), 2_700_000);
        assert_eq!(common.max_workforce, "10000");
    }
    app.test_select_row(5);
    app.test_edit_text("$IMINWORKFORCE", "1500");
    app.test_edit_text("$IMAXPOINTS", "300000");
    app.test_set_checked("$CBCRAFT[1]", false);
    app.test_form()
        .listview_set_checked("$LGODLIKELIST", 0, false);
    app.test_form()
        .listview_set_checked("$LGODLIKELIST", 5, true);
    app.test_save_selected(false);
    app.test_set_checked("$CBCRAFT[1]", true);

    // --- SAVERESEARCH writes ResearchFeature, Godlike, ProgressBalancing,
    // Research Center, trigger file and trigger cache.
    let report = app.test_save_research().expect("save research");
    assert_eq!(report.fields_written, 20);
    assert_eq!(
        report.updated_godlike_files.len(),
        12,
        "bonus mod on: 12 Godlike assets"
    );
    assert!(report.center_file.is_some());
    let trigger_file = report.trigger_file.clone().expect("trigger file generated");
    assert_eq!(trigger_file, work.join("ResearchInstituteTrigger.xml"));
    assert!(trigger_file.is_file());
    let cache_file = report
        .trigger_cache_file
        .clone()
        .expect("trigger cache written");
    assert!(cache_file.is_file());
    assert!(
        cache_file.starts_with(app_root.join("EditorFiles").join("_tTriggers")),
        "cache written to the writable copy: {}",
        cache_file.display()
    );
    assert_eq!(fs::read_to_string(&cache_file).unwrap().lines().count(), 12);
    assert_eq!(
        fs::read(shipped_modtool().join("EditorFiles/_tTriggers/118940.xml")).ok(),
        shipped_cache_before,
        "supplied distribution trigger cache untouched"
    );

    let feature = read_doc(&work.join("120244 [ResearchFeature].xml"));
    assert_eq!(
        select(
            &feature,
            "//ItemCraftingConfig/Common/MinimumWorkforceAmount"
        )
        .as_deref(),
        Some("5")
    );
    assert_eq!(
        select(&feature, "//ItemCraftingConfig/Common/MinimumWorkforceTime").as_deref(),
        Some("2700000")
    );
    assert_eq!(
        select(
            &feature,
            "//ItemCraftingConfig/Common/MaximumWorkforceAmount"
        )
        .as_deref(),
        Some("10000")
    );
    assert_eq!(
        select(&feature, "//ItemCraftingConfig/Common/MaximumWorkforceTime").as_deref(),
        Some("600000")
    );
    let clay = read_doc(&work.join("124839 [Lehmvorkommen verschieben].xml"));
    assert_eq!(
        select(&clay, "//Godlike/CraftingCostBalancing").as_deref(),
        Some("1700009001"),
        "SAVERESEARCH forces GODLIKEBALANCEGUIDS[$Q]"
    );
    assert_eq!(
        select(&clay, "//CraftingConfig/MinimumWorkforceAmount").as_deref(),
        Some("1500")
    );
    assert_eq!(
        select(&clay, "//CraftingConfig/MinimumWorkforceTime").as_deref(),
        Some("5400000")
    );
    let balance = read_doc(&work.join("1700009001 [Godlike].xml"));
    assert_eq!(
        select(&balance, "//ProgressBalancing/AbsoluteLimit").as_deref(),
        Some("300000"),
        "max points cost written through the forced balancing GUID"
    );
    let center = read_doc(&work.join("118940 [Forschungsinstitut].xml"));
    assert_eq!(
        select(&center, "//Maintenance/Maintenances/Item/Product").as_deref(),
        Some("1010117")
    );
    let trigger = read_doc(&trigger_file);
    assert_eq!(
        select(&trigger, "//TriggerCondition/Template").as_deref(),
        Some("ConditionPlayerCounter")
    );
    assert_eq!(
        select(&trigger, "//ConditionPlayerCounter/Context").as_deref(),
        Some("114330")
    );

    // --- Export MOD: SAVERESEARCH + PACKMOD + CREATEMODTAG into new_mods.
    app.test_export_research("My Research", false)
        .expect("export MOD");
    let status = app.test_status().expect("status").to_owned();
    assert!(status.contains("export_ok: true"), "{status}");
    assert!(
        status.contains("export_research_name: _res_my_research"),
        "{status}"
    );
    let folder = app_root.join("new_mods").join("_res_my_research");
    assert!(status.contains(&folder.display().to_string()), "{status}");
    assert!(status.contains("AUTOINSTALL"), "{status}");
    let packaged_assets = folder.join("data/config/export/main/asset/assets.xml");
    let modtool_tag = folder.join("modtool.tag");
    assert!(packaged_assets.is_file());
    assert!(modtool_tag.is_file());
    assert!(
        folder.join("data/config/gui/texts_english.xml").is_file(),
        "PACKMOD data copy"
    );
    assert!(
        folder
            .join("data/modgraphics/icons/icon_chocolate.png")
            .is_file(),
        "PACKMOD data copy (icons)"
    );
    let packed = fs::read_to_string(&packaged_assets).expect("packaged assets.xml");
    assert!(packed.starts_with("<?xml version=\"1.0\"?>\n<ModOps>\n"));
    assert!(packed.ends_with("</ModOps>\n"));
    assert!(
        packed.contains("<!-- START 120244 [ResearchFeature].xml -->"),
        "{packed:.400}"
    );
    assert!(packed.contains("<!-- END 120244 [ResearchFeature].xml -->"));
    assert!(packed.contains("<!-- START 124839 [Lehmvorkommen verschieben].xml -->"));
    assert!(packed.contains("<!-- START ResearchInstituteTrigger.xml -->"));
    assert!(packed.contains("<MinimumWorkforceAmount>5</MinimumWorkforceAmount>"));
    assert!(packed.contains("<CraftingCostBalancing>1700009001</CraftingCostBalancing>"));
    assert_eq!(
        packed.matches("<ModOps>").count(),
        1,
        "inner wrapper lines dropped"
    );
    assert_eq!(
        packed.matches("<?xml version=").count(),
        1,
        "inner xml declarations dropped, only the wrapper declaration remains"
    );
    // Re-validate the packaged document with the ModOps parser.
    let packaged_doc = Document::parse(&packed).expect("packaged assets.xml parses");
    assert!(packaged_doc.root_element().is_some());
    let tag = fs::read_to_string(&modtool_tag).expect("modtool.tag");
    assert!(
        tag.starts_with("[ModTool]\nResearch settings\n\nGUIDs used:\n"),
        "{tag}"
    );
    for guid in ["120244", "118940", "124839", "124840", "1700009001"] {
        assert!(tag.contains(guid), "modtool.tag lists {guid}: {tag}");
    }
    // Existing folder: refused unless overwrite is confirmed.
    let error = app
        .test_export_research("My Research", false)
        .expect_err("existing mod folder needs overwrite");
    assert!(error.contains("already exists"), "{error}");
    app.test_export_research("My Research", true)
        .expect("overwrite export");

    // --- Import MOD (LOADRESEARCH): the package becomes the working set.
    let packages = list_research_packages(app.test_layout()).expect("list packages");
    assert_eq!(packages, vec!["my_research".to_owned()]);
    app.test_load_package("my_research").expect("load package");
    {
        let editor = app.test_editor().unwrap();
        assert_eq!(editor.data.quality(Quality::Common).min_workforce, "5");
        assert_eq!(
            editor.data.godlike("124839").unwrap().cost.min_workforce,
            "1500"
        );
        let update = editor.last_update.as_ref().expect("update report");
        assert!(
            update.missing_godlikes.is_empty(),
            "{:?}",
            update.missing_godlikes
        );
        assert_eq!(update.loaded_godlikes.len(), 12);
    }
    assert!(work.join("120244 [ResearchFeature].xml").is_file());
    assert!(
        work.join("124839 [Lehmvorkommen verschieben].xml")
            .is_file()
    );
    assert!(
        !work
            .join("data/config/export/main/asset/assets.xml")
            .exists(),
        "UNPACKMOD removes the copied assets.xml"
    );
    let feature = read_doc(&work.join("120244 [ResearchFeature].xml"));
    assert_eq!(
        select(
            &feature,
            "//ItemCraftingConfig/Common/MinimumWorkforceAmount"
        )
        .as_deref(),
        Some("5")
    );
    assert!(
        app.test_status()
            .unwrap_or("")
            .contains("load_mod_ok: true")
    );
    // Selecting row 0 after the import shows the imported Common values.
    app.test_select_row(0);
    assert_eq!(app.test_form().text("$IMINWORKFORCE"), "5");
    assert_eq!(app.test_form().text("$IMINWORKFORCETIME"), "45:00");
    assert_eq!(app.test_form().text("$IGUID_TR"), "128475");

    // --- Restore Research resets the working set to the bundled defaults.
    app.test_restore().expect("restore research");
    {
        let editor = app.test_editor().unwrap();
        let common = editor.data.quality(Quality::Common);
        assert_eq!(common.min_workforce, "1");
        assert_eq!(common.min_time.text(), "30:00");
        assert_eq!(
            editor.data.godlike("124839").unwrap().cost.min_workforce,
            "1000"
        );
        assert_eq!(editor.data.trigger_state.mode, TriggerMode::Population);
        assert_eq!(
            editor.data.trigger_state.unlock_population,
            TriggerTarget::with_amount(modtool_mods::Guid::new(114_330), 300)
        );
    }
    let form = app.test_form();
    assert_eq!(form.text("$SELGODLIKE"), "Common");
    assert_eq!(form.text("$IMINWORKFORCE"), "1");
    assert_eq!(form.text("$COST_INGREDIENTSGUID[0]"), "1010017");
    assert_eq!(form.text("$COST_AMOUNTS[0]"), "120000");
    assert!(form.is_checked("$CTRIGGERPOPULATION"));
    assert_eq!(form.text("$ITRIGGERUNHIDEPOPULATION"), "200");
    let feature = read_doc(&work.join("120244 [ResearchFeature].xml"));
    assert_eq!(
        select(
            &feature,
            "//ItemCraftingConfig/Common/MinimumWorkforceAmount"
        )
        .as_deref(),
        Some("1")
    );

    // --- Close Research with Autosave checked saves the working set first.
    app.test_select_row(0);
    app.test_edit_text("$IMINWORKFORCE", "7");
    app.test_form()
        .listview_set_checked("$LGODLIKELIST", 0, true);
    app.test_save_selected(false);
    app.test_set_checked("$CBAUTOSAVE", true);
    app.test_click("$BTCLOSERESEARCH");
    assert_eq!(app.run_loop(), None);
    assert!(app.test_status().unwrap_or("").contains("save_ok: true"));
    let feature = read_doc(&work.join("120244 [ResearchFeature].xml"));
    assert_eq!(
        select(
            &feature,
            "//ItemCraftingConfig/Common/MinimumWorkforceAmount"
        )
        .as_deref(),
        Some("7"),
        "Close Research with Autosave saved the change"
    );

    // --- Standalone F10 export with `--auto-save` (prompt/boxes bypassed).
    let auto_temp = tempfile::tempdir().expect("tempdir");
    let auto_root = temp_app(auto_temp.path());
    let auto_opts = LaunchOptions {
        editor: EditorKind::Research,
        modtool_dir: Some(auto_root.clone()),
        res: Some(shipped_modtool().join("res")),
        auto_save: Some(auto_temp.path().join("AutoExport.xml")),
        auto_close_ms: Some(60_000),
        ..Default::default()
    };
    let mut auto_app = ResearchApp::new(auto_opts).expect("app with auto-save");
    auto_app.test_key(0x79, false); // F10
    let auto_status = auto_app
        .test_status()
        .expect("auto export status")
        .to_owned();
    assert!(auto_status.contains("export_ok: true"), "{auto_status}");
    assert!(
        auto_status.contains("export_research_name: _res_autoexport"),
        "{auto_status}"
    );
    let auto_folder = auto_root.join("new_mods").join("_res_autoexport");
    assert!(
        auto_folder
            .join("data/config/export/main/asset/assets.xml")
            .is_file()
    );
    assert!(auto_folder.join("modtool.tag").is_file());
    auto_app.test_click("$BTCLOSERESEARCH");
    assert_eq!(auto_app.run_loop(), None);
}

#[test]
fn research_dump_report_contains_form_and_bound_state() {
    let temp = tempfile::tempdir().expect("tempdir");
    let app_root = temp_app(temp.path());
    let report_path = temp.path().join("research-report.txt");
    let app = open_app(&app_root, Some(&report_path));
    let report = fs::read_to_string(&report_path).expect("report written");
    assert_eq!(report_line(&report, "editor"), "Research (Research)");
    assert_eq!(report_line(&report, "window_title"), "ModTool");
    assert_eq!(report_line(&report, "language"), "English");
    assert_eq!(report_line(&report, "form_id"), "F52");
    assert_eq!(report_line(&report, "form_function"), "CREATERESEARCHGUI");
    assert_eq!(report_line(&report, "form_inventory_total"), "105");
    // 105 = 93 controls (incl. the two `Kind::Group` frames) + 12 runtime ListViewItems.
    assert_eq!(report_line(&report, "form_controls"), "93");
    assert_eq!(report_line(&report, "form_menus"), "0");
    assert_eq!(report_line(&report, "form_skipped"), "12");
    assert_eq!(report_line(&report, "form_secondary_windows"), "1");
    assert!(
        report.contains("F52-I0035"),
        "group frame emitted as a control"
    );
    assert!(
        !report.contains("form_skipped_instance: F52-I0035"),
        "group frame no longer skipped"
    );
    assert!(
        report.contains("form_skipped_instance: F52-I0105 kind=ListViewItem"),
        "skipped ListViewItem listed"
    );
    assert!(
        report.contains("main_child_windows: 94"),
        "child window count"
    );
    assert!(
        report.contains("main_classes: {\"Button\": 41, \"Edit\": 27, \"Static\": 24, \"SysHeader32\": 1, \"SysListView32\": 1}")
    );
    assert_eq!(report_line(&report, "open"), "true");
    assert_eq!(report_line(&report, "bonus_mods"), "true");
    assert_eq!(report_line(&report, "autosave"), "false");
    assert_eq!(report_line(&report, "auto_save_selected"), "false");
    assert_eq!(report_line(&report, "selected"), "quality:Common");
    assert_eq!(report_line(&report, "selected_row"), "0");
    assert_eq!(report_line(&report, "list_rows"), "17");
    assert_eq!(
        report_line(&report, "list_row.0"),
        "name=\"Common\" guid=\"0\" kind=header group=0 background=15794160"
    );
    assert_eq!(
        report_line(&report, "list_row.5"),
        "name=\"Move Clay Deposit\" guid=\"124839\" kind=item group=1 background=16773360"
    );
    assert_eq!(
        report_line(&report, "list_row.16"),
        "name=\"Old World Chocolate Production\" guid=\"2000006004\" kind=item group=3 background=16777200"
    );
    assert_eq!(
        report_line(&report, "form_fields"),
        "min_workforce=\"1\" min_time=\"30:00\" max_workforce=\"10000\" max_time=\"10:00\" max_points_cost=\"\""
    );
    assert_eq!(
        report_line(&report, "checks"),
        "min_workforce=true min_time=true max_workforce=true max_time=true max_points_cost=true"
    );
    assert_eq!(report_line(&report, "research_population"), "\"118745\"");
    assert_eq!(
        report_line(&report, "item_crafting_workforce"),
        "\"1010117\""
    );
    assert!(report.contains("quality: min_workforce=\"1\" min_time=\"30:00\" min_ms=1800000 max_workforce=\"10000\" max_time=\"10:00\" max_ms=600000 balancing=\"128475\" max_points=\"\" cleared=false"), "common quality line");
    assert!(report.contains("godlike.124839: min_workforce=\"1000\" min_time=\"90:00\" min_ms=5400000 max_workforce=\"10000\" max_time=\"10:00\" max_ms=600000 balancing=\"126888\" max_points=\"250000\" cleared=false"), "clay godlike line");
    assert_eq!(report_line(&report, "trigger_mode"), "Population");
    assert_eq!(
        report_line(&report, "trigger.unhide_population"),
        "guid=\"114330\" amount=\"200\""
    );
    assert_eq!(
        report_line(&report, "trigger.unlock_population"),
        "guid=\"114330\" amount=\"300\""
    );
    assert_eq!(
        report_line(&report, "trigger.unhide_object"),
        "guid=\"\" amount=\"\""
    );
    assert_eq!(
        report_line(&report, "cost.0"),
        "ingredient=\"1010017\" amount=\"120000\""
    );
    assert_eq!(
        report_line(&report, "cost.5"),
        "ingredient=\"1010202\" amount=\"195\""
    );
    assert_eq!(report_line(&report, "loaded_godlikes"), "12");
    assert_eq!(report_line(&report, "missing_godlikes"), "[]");
    assert_eq!(report_line(&report, "form.$SELGODLIKE"), "Common");
    assert_eq!(report_line(&report, "form.$IMINWORKFORCE"), "1");
    assert_eq!(report_line(&report, "form.$IMINWORKFORCETIME"), "30:00");
    assert_eq!(report_line(&report, "form.$IGUID_TR"), "128475");
    assert_eq!(report_line(&report, "form.$IRESEARCHPOPULATION"), "118745");
    assert_eq!(
        report_line(&report, "form.$BTRESEARCHPOPULATION"),
        "Scholars"
    );
    assert_eq!(report_line(&report, "form.$CBBONUSMODS"), "true");
    assert_eq!(report_line(&report, "form.$CBAUTOSAVE"), "false");
    assert_eq!(report_line(&report, "form.$CTRIGGERPOPULATION"), "true");
    assert_eq!(report_line(&report, "form.$BTSAVEGODLIKE.enabled"), "true");
    assert_eq!(
        report_line(&report, "form.$ITRIGGERUNHIDEPOPULATION.visible"),
        "true"
    );
    assert_eq!(
        report_line(&report, "form.$BTTRIGGERUNHIDEOBJECT.visible"),
        "false"
    );
    assert_eq!(report_line(&report, "form.$LGODLIKELIST.rows"), "17");
    assert_eq!(
        report_line(&report, "form.$LGODLIKELIST.row.0"),
        "cells=[\"Common\", \"0\"] checked=false selected=true"
    );
    assert_eq!(
        report_line(&report, "form.$LGODLIKELIST.row.5"),
        "cells=[\"Move Clay Deposit\", \"124839\"] checked=false selected=false"
    );
    assert_eq!(
        report_line(&report, "form.$COST_INGREDIENTSGUID[0]"),
        "1010017"
    );
    assert_eq!(report_line(&report, "form.$COST_AMOUNTS[0]"), "120000");
    assert!(app.test_editor().is_some());
}

#[test]
fn research_help_panel_finder_catalog_and_pickers() {
    let temp = tempfile::tempdir().expect("tempdir");
    let app_root = temp_app(temp.path());
    let mut app = open_app(&app_root, None);

    // Help buttons open the in-process native help panel (INFOBOX) at the
    // original anchors (#research, #trigger).
    app.test_click("$BTHELPRESEARCH");
    {
        let panel = app.test_help_panel().expect("help panel opened");
        assert!(panel.is_visible());
        assert_eq!(panel.current_tag(), "#research");
        assert!(!panel.content_text().is_empty());
    }
    app.test_click("$BTHELPTRIGGER");
    assert_eq!(app.test_help_panel().unwrap().current_tag(), "#trigger");
    // Esc closes/drops the panel and consumes the key.
    let panel_hwnd = app.test_help_panel().unwrap().hwnd();
    app.test_dispatch(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: 0,
    });
    assert!(app.test_help_panel().is_none());
    assert_eq!(unsafe { IsWindow(panel_hwnd) }, 0);
    // Reopen, F7 switches language and closes the panel; the next help click
    // opens a fresh German panel, and its Exit button hides/drops it.
    app.test_click("$BTHELPRESEARCH");
    assert!(app.test_help_panel().is_some());
    app.test_switch_language();
    assert!(app.test_help_panel().is_none());
    app.test_click("$BTHELPRESEARCH");
    let (panel_hwnd, exit_id) = {
        let panel = app
            .test_help_panel()
            .expect("help panel reopened after language switch");
        assert_eq!(panel.lang, Lang::German);
        assert_eq!(panel.form.text("$LBHTMLTOP"), "Hilfe");
        assert_eq!(panel.current_tag(), "#research");
        (
            panel.hwnd(),
            panel.form.control_id_for_var("$IDBUTTON_EXIT").unwrap(),
        )
    };
    app.test_dispatch(UiEvent::Command {
        window: panel_hwnd as isize,
        id: exit_id,
        code: 0,
    });
    assert!(app.test_help_panel().is_none());
    assert_eq!(unsafe { IsWindow(panel_hwnd) }, 0);

    // GLOBALFINDER catalog: Research rows plus EditorFiles xml.list entries.
    let catalog = app.test_finder_catalog();
    assert!(catalog.contains("124839"), "Research row in finder catalog");
    assert!(
        catalog
            .search("124839")
            .iter()
            .any(|entry| entry.guid == "124839"),
        "GUID search finds the Research row"
    );
    // A finder result selects the matching Research row.
    let target_index = app
        .test_rows()
        .iter()
        .position(|row| row.is_item() && row.guid == "124849")
        .expect("Godlike row 124849");
    app.test_load_finder_result("124849");
    assert_eq!(
        app.test_form().listview_selected("$LGODLIKELIST"),
        Some(target_index)
    );

    // Population / workforce / cost ingredient / trigger target pickers route
    // through picker_support::pick_from_filter / trigger_ui::pick_trigger_target
    // (the seam supplies the chosen GUID without opening the modal F07 dialog)
    // and commit through the same apply helpers.
    app.test_set_picker_result("114330");
    app.test_click("$BTRESEARCHPOPULATION");
    assert_eq!(app.test_form().text("$IRESEARCHPOPULATION"), "114330");
    // F7 earlier in this test switched the form to German.
    assert_eq!(app.test_form().text("$BTRESEARCHPOPULATION"), "Älteste");
    assert_eq!(
        app.test_editor().unwrap().data.research_population,
        "114330"
    );

    app.test_set_picker_result("124478");
    app.test_click("$BTCRAFTINGPOPULATION");
    assert_eq!(app.test_form().text("$ICRAFTINGPOPULATION"), "124478");
    assert!(!app.test_form().text("$BTCRAFTINGPOPULATION").is_empty());
    assert_eq!(
        app.test_editor().unwrap().data.item_crafting_workforce,
        "124478"
    );

    app.test_set_picker_result("1010231");
    app.test_click("$COST_INGREDIENTS[0]");
    assert_eq!(app.test_form().text("$COST_INGREDIENTSGUID[0]"), "1010231");
    assert_eq!(
        app.test_editor().unwrap().costs.costs.ingredients[0].ingredient,
        "1010231"
    );
    assert!(
        app.test_form()
            .tip_text("$COST_INGREDIENTS[0]")
            .is_some_and(|tip| !tip.is_empty()),
        "picked ingredient updates the button tooltip"
    );

    app.test_set_picker_result("118745");
    app.test_click("$BTTRIGGERUNHIDEPOPULATION");
    assert_eq!(
        app.test_form().text("$BTTRIGGERUNHIDEPOPULATION"),
        "Gelehrte"
    );
    assert_eq!(
        app.test_form().text("$ITRIGGERUNHIDEPOPULATIONGUID"),
        "118745"
    );
    assert_eq!(app.test_form().text("$ITRIGGERUNHIDEPOPULATION"), "1");
    assert_eq!(
        app.test_editor()
            .unwrap()
            .data
            .trigger_state
            .unhide_population,
        modtool_features::triggers::TriggerTarget::with_amount(modtool_mods::Guid::new(118_745), 1)
    );

    app.test_set_picker_result("1010516");
    app.test_click("$BTTRIGGERUNHIDEOBJECT");
    assert_eq!(app.test_form().text("$ITRIGGERUNHIDEOBJECTGUID"), "1010516");
    assert_eq!(app.test_form().text("$ITRIGGERUNHIDEOBJECT"), "1");
    assert!(!app.test_form().text("$BTTRIGGERUNHIDEOBJECT").is_empty());
    assert_eq!(
        app.test_editor().unwrap().data.trigger_state.unhide_object,
        modtool_features::triggers::TriggerTarget::with_amount(
            modtool_mods::Guid::new(1_010_516),
            1
        )
    );
    assert!(!app.test_choice_active());

    // Import object (F9 / Ctrl+O / $DEFIMPORT) uses
    // quickload::pick_import_object; the chosen GUID runs the honest
    // load_search_result_guid notice (Research has no catalog loader).
    app.test_set_import_result("124839");
    app.test_key(0x78, false); // F9
    assert!(
        app.test_last_notice()
            .is_some_and(|notice| notice.contains("cannot load catalog assets")),
        "{:?}",
        app.test_last_notice()
    );
    app.test_set_import_result("124839");
    app.test_key(0x4F, true); // Ctrl+O
    assert!(
        app.test_last_notice()
            .is_some_and(|notice| notice.contains("cannot load catalog assets"))
    );
    app.test_set_import_result("124839");
    app.test_click("$DEFIMPORT");
    assert!(
        app.test_last_notice()
            .is_some_and(|notice| notice.contains("cannot load catalog assets"))
    );

    // F8 opens the native FILTERXML dialog; the blocking helper is cancelled
    // by WM_CLOSE from a helper thread.
    let parent = app.test_form().hwnd as isize;
    let handle = std::thread::spawn(move || {
        let dialog = wait_modal_dialog(parent as HWND);
        unsafe {
            PostMessageW(dialog, WM_CLOSE, 0, 0);
        }
    });
    app.test_key(0x77, false);
    handle.join().unwrap();
    assert!(find_owned_dialog(parent as HWND).is_none());
    assert!(app.test_help_panel().is_none());
}

#[test]
fn research_prepare_workspace_mirrors_picker_list_caches() {
    let temp = tempfile::tempdir().expect("tempdir");
    let app_root = temp.path().join("fresh_app");
    let shipped = shipped_modtool();
    let opts = LaunchOptions {
        editor: EditorKind::Research,
        modtool_dir: Some(app_root.clone()),
        editor_files: Some(shipped.join("EditorFiles")),
        res: Some(shipped.join("res")),
        exit_after_bind: true,
        auto_close_ms: Some(60_000),
        ..Default::default()
    };
    let mut app = ResearchApp::new(opts).expect("ResearchApp opens with the shipped EditorFiles");
    assert!(
        app.test_editor().is_some(),
        "research working set opened (status: {:?})",
        app.test_status()
    );
    assert_eq!(app.run_loop(), None);
    let sandbox = app_root.join("EditorFiles");
    for dir in [
        "_lPopulation",
        "_pProductsWorkforce",
        "_pProductsBasics",
        "_tFarmsAll",
    ] {
        assert!(
            sandbox.join(dir).join("xml.list").is_file(),
            "{dir}/xml.list mirrored into the sandbox"
        );
    }
    // Picker filters resolve entries from the sandbox cache copy through
    // picker_support (including the #_pProducts prefix expansion) and the
    // clicked arms commit the chosen GUID.
    for filter in ["_lPopulation", "_pProductsWorkforce", "#_pProducts"] {
        assert!(
            app.test_filter_entry_count(filter) > 0,
            "{filter} resolves entries from the sandbox caches"
        );
    }
    app.test_set_picker_result("114330");
    app.test_click("$BTRESEARCHPOPULATION");
    assert_eq!(app.test_form().text("$BTRESEARCHPOPULATION"), "Elders");
    app.test_set_picker_result("1010231");
    app.test_click("$COST_INGREDIENTS[0]");
    assert_eq!(app.test_form().text("$COST_INGREDIENTSGUID[0]"), "1010231");
    assert!(!app.test_choice_active());
}

#[test]
fn research_picker_import_and_icon_arms_are_wired_not_not_ported() {
    let source = include_str!("../src/research_app.rs");
    assert!(
        !source.contains("not_ported("),
        "Research picker/import/icon arms no longer emit not-ported notices"
    );
    for needle in [
        "picker_support::pick_from_filter",
        "trigger_ui::{pick_trigger_target",
        "TriggerTargetKind",
        "trigger_target_label",
        "quickload::pick_import_object",
        "select_and_generate_icon_library",
        "IconLibrary::load_modtool_caches",
    ] {
        assert!(
            source.contains(needle),
            "{needle} is wired in research_app.rs"
        );
    }
}

/// Follow-ups on the Research editor: `SHOWINFOMSG` overlays through the
/// native F17 `infomsg_ui` slot (auto-hide, no lingering window), ListView
/// row colours (`GODLIKE_COLORS`), `$PICICON` / `$COST_INGREDIENTS` icon
/// blending, `_tAll` template restore for `$COST_BT_RESTORE` and the
/// interactive export `Install MOD?` / `AUTOINSTALL` flow.
#[test]
fn research_overlays_colors_icons_t_all_and_autoinstall_are_wired() {
    let temp = tempfile::tempdir().expect("tempdir");
    let app_root = temp_app(temp.path());

    // `_tAll/118940*` template cache (generated by startup MAKEASSETS in a
    // real app root): a distinct amount proves $COST_BT_RESTORE uses it.
    let t_all = app_root.join("EditorFiles").join("_tAll");
    fs::create_dir_all(&t_all).expect("_tAll dir");
    let shipped_center = fs::read_to_string(
        shipped_modtool().join("EditorFiles/Godlike/118940 [Forschungsinstitut].xml"),
    )
    .expect("shipped center xml");
    let template = shipped_center.replacen("<Amount>120000</Amount>", "<Amount>424242</Amount>", 1);
    assert_ne!(template, shipped_center);
    fs::write(t_all.join("118940 [Forschungsinstitut].xml"), template).expect("_tAll template");

    let mut app = open_app(&app_root, None);

    // --- ListView row colours (GUICtrlSetBkColor / NM_CUSTOMDRAW).
    {
        let form = app.test_form();
        let rows = app.test_rows();
        assert_eq!(rows.len(), 17);
        for (index, row) in rows.iter().enumerate() {
            assert_eq!(
                form.listview_row_color("$LGODLIKELIST", index),
                Some(row.background),
                "row {index} background"
            );
        }
        assert_eq!(
            form.listview_row_color("$LGODLIKELIST", 0),
            Some(15_794_160),
            "quality header row uses GODLIKE_COLORS[0]"
        );
        assert_eq!(
            form.listview_row_color("$LGODLIKELIST", 5),
            Some(16_773_360),
            "first Godlike group uses GODLIKE_COLORS[1]"
        );
        assert_eq!(
            form.listview_row_color("$LGODLIKELIST", 9),
            Some(15_790_335),
            "second Godlike group uses GODLIKE_COLORS[2]"
        );
        assert_eq!(
            form.listview_row_color("$LGODLIKELIST", 13),
            Some(16_777_200),
            "third Godlike group uses GODLIKE_COLORS[3]"
        );
    }

    // --- $PICICON: the initial Common quality row blends res/icon_item.png
    // over back_common.bmp at 72x72 and uploads the RGBA composite.
    {
        assert!(app.test_icon_painted(), "Common row blends icon_item.png");
        let composite = app.test_pic_icon_image().expect("composite").clone();
        assert_eq!(composite.dimensions(), (72, 72));
        let res = shipped_modtool().join("res");
        let backdrop = decode_image(&res.join("back_common.bmp")).expect("backdrop");
        let backdrop72 =
            image::imageops::resize(&backdrop, 72, 72, image::imageops::FilterType::CatmullRom);
        assert_ne!(
            composite.as_raw(),
            backdrop72.as_raw(),
            "icon_item.png is composited over the backdrop"
        );
        assert_eq!(
            app.test_form().image_pixel("$PICICON", 36, 34),
            Some(composite.get_pixel(36, 34).0),
            "$PICICON holds the 72x72 RGBA composite"
        );
        // Cost ingredient buttons get the 28x28 backdrop blend (no icon
        // cache in the shipped tree -> backdrop only).
        assert!(
            app.test_form()
                .image_pixel("$COST_INGREDIENTS[0]", 10, 10)
                .is_some(),
            "$COST_INGREDIENTS[0] bitmap is set"
        );
    }
    // Item row without a resolvable ICONFORID file falls back to the backdrop
    // alone (legacy $PNG_FILE = $BACKFILE), still a real bitmap.
    app.test_select_row(5);
    assert!(!app.test_icon_painted(), "no icon cache: backdrop only");
    assert!(app.test_pic_icon_image().is_some());
    assert!(app.test_form().image_pixel("$PICICON", 36, 36).is_some());

    // --- SHOWINFOMSG overlays: none during open; "No mods found." toast.
    assert!(app.test_info_history().is_empty());
    assert!(!app.test_info_visible());
    app.test_click("$BTLOADRESEARCH");
    {
        let last = app.test_info_history().last().expect("overlay record");
        assert_eq!(last.text, "No mods found.");
        assert_eq!(last.close_ms, 800);
        assert_eq!(last.color, COL_BLUE);
        assert!(!last.forget);
        let (text, color, visible) = app.test_info_state().expect("live overlay");
        assert_eq!(text, "No mods found.");
        assert_eq!(color, COL_BLUE);
        assert!(visible);
        let hwnd = app.test_info_hwnd().expect("overlay hwnd");
        assert_ne!(unsafe { IsWindow(hwnd) }, 0);
        // $CLOSE timer: after 2 s the overlay auto-hides and is destroyed.
        assert!(app.test_tick_info(2));
        assert!(!app.test_info_visible());
        assert_eq!(unsafe { IsWindow(hwnd) }, 0, "no lingering overlay window");
        assert!(!app.test_tick_info(2));
    }

    // $BTSAVERESEARCH: "Saving..." ($FORGET=1) then "Success." (800 ms green).
    app.test_click("$BTSAVERESEARCH");
    {
        let history = app.test_info_history();
        let tail: Vec<_> = history[history.len() - 2..]
            .iter()
            .map(|entry| {
                (
                    entry.text.as_str(),
                    entry.close_ms,
                    entry.color,
                    entry.forget,
                )
            })
            .collect();
        assert_eq!(
            tail,
            vec![
                ("Saving...", 0, COL_BLUE, true),
                ("Success.", 800, COL_GREEN, false),
            ]
        );
        let (text, color, visible) = app.test_info_state().expect("live Success overlay");
        assert_eq!(text, "Success.");
        assert_eq!(color, COL_GREEN);
        assert!(visible);
        let hwnd = app.test_info_hwnd().expect("overlay hwnd");
        assert!(app.test_tick_info(2));
        assert_eq!(unsafe { IsWindow(hwnd) }, 0);
        assert!(app.test_info_hwnd().is_none());
    }

    // $BTRESTORERESEARCH (confirmation suppressed in auto mode): "Restoring..."
    // then "Success."; the list is rebuilt with the row colours again.
    app.test_click("$BTRESTORERESEARCH");
    {
        let history = app.test_info_history();
        let tail: Vec<_> = history[history.len() - 2..]
            .iter()
            .map(|entry| {
                (
                    entry.text.as_str(),
                    entry.close_ms,
                    entry.color,
                    entry.forget,
                )
            })
            .collect();
        assert_eq!(
            tail,
            vec![
                ("Restoring...", 0, COL_BLUE, true),
                ("Success.", 800, COL_GREEN, false),
            ]
        );
        assert_eq!(
            app.test_form().listview_row_color("$LGODLIKELIST", 5),
            Some(16_773_360),
            "row colours restored after reload"
        );
        assert!(app.test_tick_info(2));
    }

    // $BTSAVEGODLIKE: "Saving..." (250 ms green, $FORGET=1) then HIDEINFOMSG.
    app.test_form()
        .listview_set_checked("$LGODLIKELIST", 5, true);
    let before = app.test_info_history().len();
    app.test_click("$BTSAVEGODLIKE");
    {
        let history = app.test_info_history();
        assert_eq!(history.len(), before + 1);
        let last = history.last().unwrap();
        assert_eq!(last.text, "Saving...");
        assert_eq!(last.close_ms, 250);
        assert_eq!(last.color, COL_GREEN);
        assert!(last.forget);
        assert!(!app.test_info_visible(), "HIDEINFOMSG closed the toast");
        assert!(app.test_info_hwnd().is_none());
    }

    // $COST_BT_SAVE / $COST_BT_RESTORE: "Success." toast; restore reads the
    // _tAll/118940* template (424242) instead of the bundled Godlike copy.
    app.test_click("$COST_BT_SAVE");
    assert_eq!(
        app.test_info_state().map(|(text, color, _)| (text, color)),
        Some(("Success.".to_owned(), COL_GREEN))
    );
    assert!(app.test_tick_info(2));
    app.test_click("$COST_BT_RESTORE");
    assert_eq!(app.test_form().text("$COST_AMOUNTS[0]"), "424242");
    assert_eq!(
        app.test_editor().unwrap().costs.costs.ingredients[0].amount,
        "424242"
    );
    assert!(
        app.test_status()
            .unwrap_or("")
            .contains("cost_restore_template: "),
        "{:?}",
        app.test_status()
    );
    assert!(
        app.test_status().unwrap_or("").contains("_tAll"),
        "template came from _tAll: {:?}",
        app.test_status()
    );
    assert_eq!(
        app.test_info_state().map(|(text, color, _)| (text, color)),
        Some(("Success.".to_owned(), COL_GREEN))
    );
    assert!(app.test_tick_info(2));

    // --- Interactive export: exporting... -> Success. -> Install MOD? -> AUTOINSTALL.
    app.test_export_research_interactive("Install Test", true);
    {
        let history = app.test_info_history();
        let tail: Vec<_> = history[history.len() - 3..]
            .iter()
            .map(|entry| {
                (
                    entry.text.as_str(),
                    entry.close_ms,
                    entry.color,
                    entry.forget,
                )
            })
            .collect();
        assert_eq!(
            tail,
            vec![
                ("exporting...", 0, COL_BLUE, true),
                ("Success.", 800, COL_GREEN, false),
                ("MOD installed.", 1000, COL_BLUE, false),
            ]
        );
        let status = app.test_status().expect("export status").to_owned();
        assert!(status.contains("export_ok: true"), "{status}");
        assert!(
            status.contains("export_research_name: _res_install_test"),
            "{status}"
        );
        assert!(
            status.contains("export_autoinstall_prompt: true"),
            "{status}"
        );
        assert!(status.contains("export_installed: "), "{status}");
        let target = app
            .test_last_install()
            .expect("installed path")
            .to_path_buf();
        assert!(
            target.ends_with("mod-tools/anno/mods/_res_install_test")
                || target.ends_with("mod-tools\\anno\\mods\\_res_install_test"),
            "{}",
            target.display()
        );
        assert!(target.join("modtool.tag").is_file());
        assert!(
            target
                .join("data/config/export/main/asset/assets.xml")
                .is_file()
        );
        assert_eq!(
            app.test_info_state().map(|(text, color, _)| (text, color)),
            Some(("MOD installed.".to_owned(), COL_BLUE))
        );
        let hwnd = app.test_info_hwnd().expect("overlay hwnd");
        assert!(app.test_tick_info(2));
        assert_eq!(unsafe { IsWindow(hwnd) }, 0);
        // Sandbox install target cleanup (shared settings-app sandbox).
        let _ = fs::remove_dir_all(&target);
    }
    // Declining "Install MOD?" exports without AUTOINSTALL.
    app.test_export_research_interactive("Decline Test", false);
    {
        let last = app.test_info_history().last().unwrap();
        assert_eq!(last.text, "Success.");
        let status = app.test_status().expect("export status").to_owned();
        assert!(
            status.contains("export_research_name: _res_decline_test"),
            "{status}"
        );
        assert!(status.contains("export_installed: none"), "{status}");
        assert!(app.test_tick_info(2));
    }
    app.test_click("$BTCLOSERESEARCH");
    assert!(app.test_info_hwnd().is_none());
    assert_eq!(app.run_loop(), None);
}

/// Cross-editor `LOADOBJECT` handoff: a GUID whose `_tAll` template belongs to
/// a main editor queues the GUID (`app::request_load_guid`) and requests that
/// editor; unknown GUIDs keep the honest notice.
#[test]
fn research_cross_editor_guid_handoff_queues_guid_and_switches() {
    let _ = modtool_gui::app::take_pending_load_guid();
    let temp = tempfile::tempdir().expect("tempdir");
    let app_root = temp_app(temp.path());
    let t_all = app_root.join("EditorFiles").join("_tAll");
    fs::create_dir_all(&t_all).expect("_tAll");
    fs::write(
        t_all.join("1010262 [Grainfarm].xml"),
        "<ModOps><ModOp GUID=\"1010262\"><Asset><Template>FarmBuilding</Template></Asset></ModOp></ModOps>",
    )
    .expect("_tAll template");
    let mut app = open_app(&app_root, None);
    // Unknown GUID: honest notice (no template maps it).
    app.test_set_import_result("999999999");
    app.test_key(0x78, false); // F9
    assert!(
        app.test_last_notice()
            .is_some_and(|notice| notice.contains("cannot load catalog assets")),
        "{:?}",
        app.test_last_notice()
    );
    // FarmBuilding GUID: handed off to the Farm editor with the queued GUID.
    app.test_set_import_result("1010262");
    app.test_key(0x78, false); // F9
    assert_eq!(app.run_loop(), Some(EditorKind::Farm));
    assert_eq!(
        modtool_gui::app::take_pending_load_guid().as_deref(),
        Some("1010262")
    );
}
