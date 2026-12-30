//! Docklands window (form F51) with the shipped files and a temporary home.

use std::path::{Path, PathBuf};

use modtool_features::docklands::{TRADE_CONTRACT_FILE, TradeLevel};
use modtool_features::settings::Settings;
use modtool_gui::editors::docklands_app::{DocklandsApp, GoodsAction};
use modtool_gui::program::app::{EditorKind, LaunchOptions};
use modtool_gui::ui::native::{UiEvent, drain_events};
use windows_sys::Win32::UI::Controls::UDM_GETBUDDY;
use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;

const NM_CLICK: u32 = -2_i32 as u32;

fn shipped() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool")
}

struct Setup {
    dir: tempfile::TempDir,
}

impl Setup {
    fn new() -> Option<Self> {
        if !shipped().join("EditorFiles/TradeContractFeature").is_dir() {
            eprintln!("SKIP: shipped files not present");
            return None;
        }
        let dir = tempfile::tempdir().unwrap();
        // The tests of this file run one after the other.
        unsafe { std::env::set_var("MODTOOL_APP_ROOT", dir.path()) };
        Some(Self { dir })
    }

    fn open(&self) -> DocklandsApp {
        DocklandsApp::new(LaunchOptions {
            editor: EditorKind::Docklands,
            modtool_dir: Some(shipped()),
            auto_close_ms: Some(120_000),
            ..Default::default()
        })
        .unwrap()
    }

    fn file(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.path().join("Temp/Docklands").join(name)).unwrap()
    }

    fn settings(&self) -> Settings {
        Settings::load(self.dir.path()).unwrap().settings
    }
}

fn window(app: &DocklandsApp) -> isize {
    app.form().hwnd as isize
}

fn click(app: &mut DocklandsApp, var: &str) {
    let id = app.form().control_id_for_var(var).unwrap();
    let window = window(app);
    app.handle(UiEvent::Command {
        window,
        id,
        code: 0,
    });
}

fn click_row(app: &mut DocklandsApp, list: &str, row: usize) {
    app.form().listview_select(list, row);
    let id = app.form().control_id_for_var(list).unwrap();
    let window = window(app);
    app.handle(UiEvent::Notify {
        window,
        id,
        code: NM_CLICK,
    });
}

fn goods(app: &DocklandsApp) -> Vec<String> {
    let goods = &app.controller().state().goods;
    (0..goods.len())
        .map(|slot| goods.get(slot).unwrap().good.to_string())
        .collect()
}

fn marks(app: &DocklandsApp) -> usize {
    let selector = &app.controller().state().selector;
    selector.iter().filter(|marked| **marked).count()
}

#[test]
fn window_shows_the_files_and_uses_english_tips() {
    let Some(setup) = Setup::new() else { return };
    let app = setup.open();
    let form = app.form();
    assert!(form.is_visible());
    assert_eq!(
        form.listview_count("$LTRADERLIST"),
        app.controller().state().traders.len()
    );
    assert!(form.listview_count("$LTRIGGERLIST") > 30);
    assert_eq!(form.text("$COST_INGREDIENTSGUID[0]"), "1010017");
    assert_ne!(form.text("$COST_AMOUNTS[0]"), "");
    assert_ne!(form.text("$IWAITTIME"), "");
    assert_ne!(form.text("$ADDMODULES[0][4]"), "");
    assert_eq!(
        form.tip_text("$BTTRIGGERSAVEAS").as_deref(),
        Some("Create a new trigger")
    );
    let updown = form.hwnd_by_var("$BTADDMODULES_INC[2][3]").unwrap();
    let buddy = unsafe { SendMessageW(updown, UDM_GETBUDDY, 0, 0) };
    assert_eq!(
        buddy,
        form.hwnd_by_var("$ADDMODULES[2][3]").unwrap() as isize
    );
}

#[test]
fn goods_menu_and_trigger_drop_change_the_trader() {
    let Some(setup) = Setup::new() else { return };
    let mut app = setup.open();
    click_row(&mut app, "$LTRADERLIST", 0);
    let before = goods(&app);
    assert!(before.len() > 2);

    app.goods_action(0, GoodsAction::MoveRight);
    assert_eq!(goods(&app)[..2], [before[1].clone(), before[0].clone()]);
    app.goods_action(1, GoodsAction::Level(TradeLevel::Epic));
    assert_eq!(
        app.controller().state().goods.get(1).unwrap().level,
        TradeLevel::Epic
    );
    app.pick_next("1010017");
    app.goods_action(before.len(), GoodsAction::Choose);
    assert_eq!(goods(&app).last().unwrap(), "1010017");
    assert!(setup.file(TRADE_CONTRACT_FILE).contains("1010017"));
    app.goods_action(0, GoodsAction::Remove);
    assert_eq!(goods(&app).len(), before.len());

    // Clicking a good selects its trigger, clicking a trigger marks its goods.
    click(&mut app, "$BTDOCKLANDTRADERGOODS[0]");
    assert_eq!(marks(&app), 1);
    let row = app.form().listview_selected("$LTRIGGERLIST").unwrap();
    assert_eq!(app.controller().state().selected_trigger, Some(row));
    click_row(&mut app, "$LTRIGGERLIST", row);
    assert!(marks(&app) >= 1);

    let other = usize::from(row == 0);
    click_row(&mut app, "$LTRIGGERLIST", other);
    let trigger = app.controller().state().triggers[other].guid;
    app.assign_trigger(0);
    let goods = &app.controller().state().goods;
    assert!(!goods.slots_for_trigger(trigger).is_empty());
    assert_eq!(app.messages().last(), Some("Trigger assigned."));

    // The good is still marked when its trigger does not exist any more.
    click_row(&mut app, "$LTRIGGERLIST", other);
    click(&mut app, "$BTTRIGGERREMOVE");
    click_row(&mut app, "$LTRIGGERLIST", 0);
    click(&mut app, "$BTDOCKLANDTRADERGOODS[0]");
    assert_eq!(marks(&app), 1);
    assert_eq!(app.form().listview_selected("$LTRIGGERLIST"), None);
}

#[test]
fn traders_and_triggers_can_be_added_and_deleted() {
    let Some(setup) = Setup::new() else { return };
    let mut app = setup.open();
    let traders = app.form().listview_count("$LTRADERLIST");
    app.messages().answer(None);
    click(&mut app, "$BTADDNEWTRADER");
    assert_eq!(app.form().listview_count("$LTRADERLIST"), traders);
    app.messages().answer(Some("My Shop|Everything"));
    click(&mut app, "$BTADDNEWTRADER");
    assert_eq!(app.form().listview_count("$LTRADERLIST"), traders + 1);
    assert_eq!(app.form().listview_selected("$LTRADERLIST"), Some(traders));
    assert_eq!(app.form().text("$LBTRADER"), "My Shop");
    app.messages().answer(Some("Yes"));
    click(&mut app, "$BTDELETETRADER");
    assert_eq!(app.form().listview_count("$LTRADERLIST"), traders);

    let triggers = app.form().listview_count("$LTRIGGERLIST");
    app.messages().answer(Some("Mine"));
    click(&mut app, "$BTTRIGGERSAVEAS");
    assert_eq!(app.form().listview_count("$LTRIGGERLIST"), triggers + 1);
    let created = app.controller().state().selected_trigger.unwrap();
    assert_eq!(app.controller().state().triggers[created].name, "mine");

    // ActiveTradeContracts has an amount but no good.
    app.form().combo_select("$IPLAYERCOUNTER", 2);
    let id = app.form().control_id_for_var("$IPLAYERCOUNTER").unwrap();
    let window = window(&app);
    app.handle(UiEvent::Command {
        window,
        id,
        code: 1,
    });
    assert!(app.form().is_enabled_var("$ICOUNTERAMOUNT"));
    assert!(!app.form().is_enabled_var("$ICONTEXTTEXT"));
    app.form().set_text("$ICOUNTERAMOUNT", "7");
    click(&mut app, "$BTTRIGGERSAVE");
    assert_eq!(app.messages().last(), Some("Success."));
    let path = app.controller().state().triggers[created].path.clone();
    assert!(
        std::fs::read_to_string(path)
            .unwrap()
            .contains("ActiveTradeContracts")
    );
    click(&mut app, "$BTTRIGGERREMOVE");
    assert_eq!(app.form().listview_count("$LTRIGGERLIST"), triggers);
}

#[test]
fn export_asks_to_install_and_can_be_imported() {
    let Some(setup) = Setup::new() else { return };
    let game_mods = setup.dir.path().join("mod-tools/anno/mods");
    std::fs::create_dir_all(&game_mods).unwrap();
    let mut app = setup.open();
    app.form().set_text("$IWAITTIME", "12:34");
    app.form().set_text("$ADDMODULES[0][4]", "9");
    app.messages().answer(Some("Port"));
    app.messages().answer(Some("Yes"));
    click(&mut app, "$BTEXPORT");
    assert!(
        app.messages()
            .history()
            .iter()
            .any(|text| text == "Install MOD?")
    );
    let mods = setup.dir.path().join("new_mods");
    let folder = std::fs::read_dir(&mods)
        .unwrap()
        .flatten()
        .find(|entry| entry.file_name().to_string_lossy().ends_with("dock_port"))
        .expect("exported mod");
    assert!(game_mods.join(folder.file_name()).is_dir());

    app.messages().answer(Some("Yes"));
    click(&mut app, "$BTTRADERRESTORE");
    assert_ne!(app.form().text("$IWAITTIME"), "12:34");
    app.messages().answer(Some("port"));
    click(&mut app, "$BTTRADERLOAD");
    assert_eq!(app.messages().last(), Some("Success."));
    assert_eq!(app.form().text("$IWAITTIME"), "12:34");
    assert_eq!(app.form().text("$ADDMODULES[0][4]"), "9");
}

#[test]
fn close_saves_only_with_autosave() {
    let Some(setup) = Setup::new() else { return };
    let mut app = setup.open();
    app.form().set_text("$COST_AMOUNTS[0]", "4711");
    app.form().set_checked("$CBAUTOSAVE", false);
    click(&mut app, "$BTCLOSE");
    assert!(app.is_closed());
    drop(app);
    drain_events();
    assert!(!setup.file("601470 [Speicherstadt].xml").contains("4711"));
    assert!(!setup.settings().docklands_autosave);

    let mut app = setup.open();
    app.form().set_text("$COST_AMOUNTS[0]", "4711");
    app.form().set_checked("$CBAUTOSAVE", true);
    let window = window(&app);
    app.handle(UiEvent::Close { window });
    assert!(app.is_closed());
    assert!(setup.file("601470 [Speicherstadt].xml").contains("4711"));
    assert!(setup.settings().docklands_autosave);
    drop(app);
    drain_events();
    assert!(setup.open().form().is_checked("$CBAUTOSAVE"));
}
