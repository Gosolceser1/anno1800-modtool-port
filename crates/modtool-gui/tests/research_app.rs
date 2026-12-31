//! Research window (form F52) with the shipped files and a temporary home.

use std::path::{Path, PathBuf};

use modtool_features::research::GodlikeTarget;
use modtool_features::settings::Settings;
use modtool_gui::editors::research_app::ResearchApp;
use modtool_gui::program::app::{EditorKind, LaunchOptions};
use modtool_gui::ui::native::{UiEvent, drain_events, pump_messages};

const LIST: &str = "$LGODLIKELIST";
const NM_CLICK: u32 = -2_i32 as u32;
const NM_DBLCLK: u32 = -3_i32 as u32;

fn shipped() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool")
}

struct Setup {
    dir: tempfile::TempDir,
}

impl Setup {
    fn new() -> Option<Self> {
        if !shipped().join("EditorFiles/ResearchFeature").is_dir() {
            eprintln!("SKIP: shipped files not present");
            return None;
        }
        let dir = tempfile::tempdir().unwrap();
        // The tests of this file run one after the other.
        unsafe { std::env::set_var("MODTOOL_APP_ROOT", dir.path()) };
        Some(Self { dir })
    }

    fn open(&self) -> ResearchApp {
        ResearchApp::new(LaunchOptions {
            editor: EditorKind::Research,
            modtool_dir: Some(shipped()),
            auto_close_ms: Some(120_000),
            ..Default::default()
        })
        .unwrap()
    }

    fn settings(&self) -> Settings {
        Settings::load(self.dir.path()).unwrap().settings
    }

    fn feature(&self) -> String {
        std::fs::read_to_string(
            self.dir
                .path()
                .join("Temp/Research/120244 [ResearchFeature].xml"),
        )
        .unwrap()
    }
}

fn click(app: &mut ResearchApp, var: &str) {
    let id = app.form().control_id_for_var(var).unwrap();
    let window = app.form().hwnd as isize;
    app.handle(UiEvent::Command {
        window,
        id,
        code: 0,
    });
}

fn notify_row(app: &mut ResearchApp, row: usize, code: u32) {
    app.form().listview_select(LIST, row);
    let id = app.form().control_id_for_var(LIST).unwrap();
    let window = app.form().hwnd as isize;
    app.handle(UiEvent::Notify { window, id, code });
}

/// Handle what the window sent itself.
fn settle(app: &mut ResearchApp) {
    for _ in 0..3 {
        pump_messages(5);
        for event in drain_events() {
            app.handle(event);
        }
    }
}

fn value(app: &ResearchApp, row: usize) -> String {
    let target = GodlikeTarget::from_list_guid(&app.form().listview_cell(LIST, row, 1));
    let data = &app.editor().data;
    data.target_cost(&target).unwrap().min_workforce.clone()
}

#[test]
fn window_shows_the_first_object() {
    let Some(setup) = Setup::new() else { return };
    let app = setup.open();
    let form = app.form();
    assert!(form.is_visible());
    assert_eq!(form.listview_cell(LIST, 0, 0), "Common");
    assert_eq!(form.listview_selected(LIST), Some(0));
    assert_eq!(form.text("$SELGODLIKE"), "Common");
    assert_ne!(form.text("$IMINWORKFORCE"), "");
    assert_ne!(form.text("$IRESEARCHPOPULATION"), "");
    assert_ne!(form.text("$COST_INGREDIENTSGUID[0]"), "");
    assert!(!form.is_visible_var("$IGUID_TR"));
    // The name comes from the texts of the game; without them it is the number.
    let elders = match std::env::var_os("MODTOOL_ASSETS_XML") {
        Some(_) => "Elders",
        None => "114330",
    };
    assert_eq!(form.text("$BTTRIGGERUNHIDEPOPULATION"), elders);
    assert_eq!(form.text("$BTTRIGGERUNLOCKPOPULATION"), elders);
    // Bonus mods are on by default: 5 qualities and 12 objects.
    assert_eq!(form.listview_count(LIST), 17);
}

#[test]
fn save_to_selected_changes_ticked_rows_and_values_only() {
    let Some(setup) = Setup::new() else { return };
    let mut app = setup.open();
    settle(&mut app);
    let untouched = value(&app, 2);
    app.form().listview_set_checked(LIST, 0, true);
    app.form().listview_set_checked(LIST, 6, true);
    app.form().set_text("$IMINWORKFORCE", "777");
    app.form().set_text("$IMINWORKFORCETIME", "5");
    app.form().set_text("$IMAXWORKFORCE", "888");
    app.form().set_checked("$CBCRAFT[2]", false);
    let before = app.editor().data.qualities[0].max_workforce.clone();
    click(&mut app, "$BTSAVEGODLIKE");
    assert_eq!(value(&app, 0), "777");
    assert_eq!(value(&app, 6), "777");
    assert_eq!(value(&app, 2), untouched);
    assert_eq!(app.editor().data.qualities[0].max_workforce, before);
    assert_eq!(app.form().text("$IMINWORKFORCETIME"), "5:00");

    click(&mut app, "$BTSAVERESEARCH");
    assert_eq!(app.messages().last(), Some("Success."));
    assert!(setup.feature().contains("777"));
}

/// 70122: Enter saves wherever the focus is in the window.
#[test]
fn enter_in_a_field_saves_to_the_ticked_rows() {
    let Some(setup) = Setup::new() else { return };
    let mut app = setup.open();
    settle(&mut app);
    app.form().listview_set_checked(LIST, 0, true);
    app.form().set_text("$IMINWORKFORCE", "777");
    let field = app.form().hwnd_by_var("$IMINWORKFORCE").unwrap();
    app.handle(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: field as isize,
    });
    assert_eq!(value(&app, 0), "777");
}

#[test]
fn auto_saves_typing_but_not_a_new_selection() {
    let Some(setup) = Setup::new() else { return };
    let mut app = setup.open();
    settle(&mut app);
    app.form().listview_set_checked(LIST, 1, true);
    let start = value(&app, 1);
    app.form().set_text("$IMINWORKFORCE", "41");
    settle(&mut app);
    assert_eq!(value(&app, 1), start, "Auto is off");

    click(&mut app, "$BTSAVEGODLIKEAUTO");
    assert!(!app.form().is_enabled_var("$BTSAVEGODLIKE"));
    app.form().set_text("$IMINWORKFORCE", "42");
    settle(&mut app);
    assert_eq!(value(&app, 1), "42");
    assert_ne!(value(&app, 5), "42");

    notify_row(&mut app, 5, NM_CLICK);
    settle(&mut app);
    assert_eq!(value(&app, 1), "42", "another row was only shown");
    click(&mut app, "$BTSAVEGODLIKEAUTO");
    assert!(app.form().is_enabled_var("$BTSAVEGODLIKE"));
}

#[test]
fn double_click_ticks_the_group() {
    let Some(setup) = Setup::new() else { return };
    let mut app = setup.open();
    let ticked = |app: &ResearchApp| -> Vec<usize> {
        (0..app.form().listview_count(LIST))
            .filter(|row| app.form().listview_is_checked(LIST, *row))
            .collect()
    };
    notify_row(&mut app, 6, NM_DBLCLK);
    assert_eq!(ticked(&app), [5, 6, 7, 8]);
    notify_row(&mut app, 8, NM_DBLCLK);
    assert!(ticked(&app).is_empty());
    notify_row(&mut app, 2, NM_DBLCLK);
    assert_eq!(ticked(&app), [0, 1, 2, 3, 4]);
}

#[test]
fn populations_and_bonus_mods_are_saved_at_once() {
    let Some(setup) = Setup::new() else { return };
    let mut app = setup.open();
    app.pick_next("15000003");
    click(&mut app, "$BTRESEARCHPOPULATION");
    assert_eq!(app.form().text("$IRESEARCHPOPULATION"), "15000003");
    assert!(setup.feature().contains("<ResearchPopulation>15000003<"));

    app.form().set_checked("$CBBONUSMODS", false);
    click(&mut app, "$CBBONUSMODS");
    assert_eq!(app.form().listview_count(LIST), 16);
    assert!(!setup.settings().research_bonus);
}

#[test]
fn export_restore_and_import() {
    let Some(setup) = Setup::new() else { return };
    let game_mods = setup.dir.path().join("mod-tools/anno/mods");
    std::fs::create_dir_all(&game_mods).unwrap();
    let mut app = setup.open();
    settle(&mut app);
    let shipped_value = value(&app, 0);
    app.form().listview_set_checked(LIST, 0, true);
    app.form().set_text("$IMINWORKFORCE", "777");
    click(&mut app, "$BTSAVEGODLIKE");
    app.messages().answer(Some("Port"));
    app.messages().answer(Some("Yes"));
    click(&mut app, "$BTEXPORTRESEARCH");
    let folder = std::fs::read_dir(setup.dir.path().join("new_mods"))
        .unwrap()
        .flatten()
        .find(|entry| entry.file_name().to_string_lossy().ends_with("res_port"))
        .expect("exported mod");
    assert!(game_mods.join(folder.file_name()).is_dir());

    app.messages().answer(Some("Yes"));
    click(&mut app, "$BTRESTORERESEARCH");
    assert_eq!(app.form().text("$IMINWORKFORCE"), shipped_value);
    app.messages().answer(Some("port"));
    click(&mut app, "$BTLOADRESEARCH");
    assert_eq!(app.messages().last(), Some("Success."));
    assert_eq!(app.form().text("$IMINWORKFORCE"), "777");
}

#[test]
fn close_saves_only_with_autosave() {
    let Some(setup) = Setup::new() else { return };
    for autosave in [false, true] {
        let mut app = setup.open();
        settle(&mut app);
        app.form().listview_set_checked(LIST, 0, true);
        app.form().set_text("$IMINWORKFORCE", "4711");
        click(&mut app, "$BTSAVEGODLIKE");
        app.form().set_checked("$CBAUTOSAVE", autosave);
        click(&mut app, "$BTCLOSERESEARCH");
        assert!(app.is_closed());
        assert_eq!(setup.feature().contains("4711"), autosave);
        assert_eq!(setup.settings().research_autosave, autosave);
        drop(app);
        drain_events();
    }
}
