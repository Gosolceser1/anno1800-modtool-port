//! World map window (`WORLDMAPPER`, form F60) with the shipped session data and
//! a temporary game folder.

use std::path::{Path, PathBuf};

use image::{Rgba, RgbaImage};
use modtool_features::worldmap::{
    MAP_PICTURE_OFFSET_X, MAP_PICTURE_OFFSET_Y, MapPixel, NewSessionSelection, RoutePoint,
    SessionRegion, WorldMapLayout, route_point_from_pixel,
};
use modtool_gui::editors::worldmap_app::{WorldMapApp, compose_worldmap_picture};
use modtool_gui::program::app::{EditorKind, LaunchOptions};
use modtool_gui::ui::form::{COL_GREEN, Lang};
use modtool_gui::ui::native::UiEvent;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetMenuState, GetWindowRect, MF_BYCOMMAND, MF_GRAYED,
};

const NAMES: [(&str, &str); 5] = [
    ("180023", "The Old World"),
    ("180025", "The New World"),
    ("180045", "The Arctic"),
    ("112132", "Enbesa"),
    ("110934", "Cape Trelawney"),
];

fn shipped() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool")
}

struct Setup {
    dir: tempfile::TempDir,
    layout: WorldMapLayout,
}

impl Setup {
    /// Temporary home and game folder; `None` without the shipped data.
    fn new() -> Option<Self> {
        if !shipped().join("res/Sessions/[Sessions] ModTool").is_dir() {
            eprintln!("SKIP: shipped session data not present");
            return None;
        }
        let dir = tempfile::tempdir().unwrap();
        // The tests of this file run one after the other.
        unsafe { std::env::set_var("MODTOOL_APP_ROOT", dir.path().join("home")) };
        let game = dir.path().join("game");
        std::fs::create_dir_all(game.join("mods")).unwrap();
        let texts: String = NAMES
            .iter()
            .map(|(guid, text)| format!("<Text><GUID>{guid}</GUID><Text>{text}</Text></Text>"))
            .collect();
        std::fs::create_dir_all(dir.path().join("texts")).unwrap();
        std::fs::write(
            dir.path().join("texts/texts_english.xml"),
            format!("<TextExport><Texts>{texts}</Texts></TextExport>"),
        )
        .unwrap();
        let layout = WorldMapLayout::new(&game, shipped());
        Some(Self { dir, layout })
    }

    fn open(&self) -> WorldMapApp {
        let options = LaunchOptions {
            editor: EditorKind::WorldMap,
            modtool_dir: Some(shipped()),
            texts: Some(self.dir.path().join("texts")),
            auto_close_ms: Some(120_000),
            ..Default::default()
        };
        WorldMapApp::new_with_layout(options, self.layout.clone()).unwrap()
    }
}

fn row_of(app: &WorldMapApp, list: &str, guid: &str) -> Option<usize> {
    (0..app.form().listview_count(list)).find(|&row| app.form().listview_cell(list, row, 1) == guid)
}

/// Position of a control in the window.
fn position(app: &WorldMapApp, var: &str) -> (i32, i32) {
    let rect = |hwnd| unsafe {
        let mut rect: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut rect);
        rect
    };
    let window = rect(app.form().hwnd);
    let control = rect(app.form().hwnd_by_var(var).unwrap());
    (control.left - window.left, control.top - window.top)
}

fn add(app: &mut WorldMapApp, name: &str, at: MapPixel) -> String {
    let selection = NewSessionSelection {
        name: name.to_owned(),
        region: SessionRegion::Moderate,
        traders: [true; 6],
        keyboard_shortcut: "S".to_owned(),
        layout: None,
    };
    app.create_session(at, &selection);
    assert_eq!(app.messages().last(), Some("Success."));
    app.editor().unwrap().selected_session.clone().unwrap()
}

fn grayed(app: &WorldMapApp, var: &str) -> bool {
    let menu = app.form().menu_for_var("$MSESSIONCONTEXT").unwrap();
    let id = app.form().menu_items[var];
    unsafe { GetMenuState(menu, id, MF_BYCOMMAND) & MF_GRAYED != 0 }
}

#[test]
fn every_session_has_its_flag_on_the_map() {
    let Some(setup) = Setup::new() else { return };
    let mut app = setup.open();
    let form = app.form();
    assert_eq!(form.listview_count("$WMFLAGS1"), 5);
    assert_eq!(form.listview_count("$WMFLAGS2"), 16);
    assert!(form.is_checked("$WMAUTOBACK") && form.is_checked("$AUTOSAVE"));
    assert!(!form.is_enabled_var("$BTCLEAR"));
    let known: Vec<_> = app
        .editor()
        .unwrap()
        .sessions()
        .iter()
        .filter(|row| row.known)
        .cloned()
        .collect();
    for (n, row) in known.iter().enumerate() {
        let (x, z) = row.map_point().unwrap();
        let expected = (
            x as i32 + MAP_PICTURE_OFFSET_X,
            z as i32 + MAP_PICTURE_OFFSET_Y,
        );
        let flag = format!("$FLAGS[{n}]");
        assert!(form.is_visible_var(&flag));
        assert_eq!(position(&app, &flag), (expected.0 - 18, expected.1 - 40));
        assert_eq!(form.text(&format!("$FLAGLABELS[{n}]")), row.display_name);
    }
    assert!(!form.is_visible_var("$FLAGS[5]"));
    assert!(!form.is_visible_var("$WMEXPEDITIONS[0]"));

    // "Show other" swaps the lists and shows the small markers.
    app.form().set_checked("$BTFLAGSTOGGLE", true);
    app.click("$BTFLAGSTOGGLE");
    assert!(app.form().is_visible_var("$WMFLAGS2") && !app.form().is_visible_var("$WMFLAGS1"));
    assert!(app.form().is_visible_var("$WMEXPEDITIONS[15]"));
    assert!(!app.form().is_visible_var("$WMEXPEDITIONS[16]"));
    app.click("$BTCLOSE");
    assert!(app.is_closed());
    assert!(!setup.layout.xml_path().exists());
}

/// 45065: a session chosen with the arrow keys shows its routes too.
#[test]
fn a_session_chosen_without_a_click_shows_its_routes() {
    let Some(setup) = Setup::new() else { return };
    let mut app = setup.open();
    let row = row_of(&app, "$WMFLAGS1", "180023").unwrap();
    modtool_gui::ui::native::drain_events();
    app.form().listview_select("$WMFLAGS1", row);
    modtool_gui::ui::native::pump_messages(5);
    for event in modtool_gui::ui::native::drain_events() {
        app.dispatch(event);
    }
    assert_eq!(app.form().listview_count("$CONNECTS"), 4);
    // A route chosen that way shows its points.
    assert_eq!(app.form().listview_count("$WMLIST"), 0);
    app.form().listview_select("$CONNECTS", 0);
    modtool_gui::ui::native::pump_messages(5);
    for event in modtool_gui::ui::native::drain_events() {
        app.dispatch(event);
    }
    assert!(app.form().listview_count("$WMLIST") > 1);
    assert!(app.form().is_enabled_var("$BTCLEAR"));
}

#[test]
fn routes_are_listed_drawn_and_saved() {
    let Some(setup) = Setup::new() else { return };
    let mut app = setup.open();
    let row = row_of(&app, "$WMFLAGS1", "180023").unwrap();
    app.form().listview_select("$WMFLAGS1", row);
    app.click_list("$WMFLAGS1");
    let targets = |app: &WorldMapApp| -> Vec<String> {
        (0..app.form().listview_count("$CONNECTS"))
            .map(|row| app.form().listview_cell("$CONNECTS", row, 3))
            .collect()
    };
    assert_eq!(targets(&app), ["110934", "112132", "180025", "180045"]);
    assert_eq!(
        app.form().listview_cell("$CONNECTS", 0, 2),
        "Cape Trelawney"
    );
    app.form().set_checked("$WMSHOWALL", true);
    app.click("$WMSHOWALL");
    assert!(targets(&app).len() > 4);
    app.form().set_checked("$WMSHOWALL", false);
    app.click("$WMSHOWALL");

    app.form().listview_select("$CONNECTS", 0);
    app.click_list("$CONNECTS");
    let loaded = app.form().listview_count("$WMLIST");
    assert!(loaded > 1 && app.form().is_enabled_var("$BTCLEAR"));

    // 76716 and 77166: filtering the list makes "Clear route" grey, showing
    // all routes leaves it as it is.
    for (var, ticked, stays) in [
        ("$WMSHOWALL", true, true),
        ("$WMSHOWALL", false, false),
        ("$WMAUTOBACK", false, false),
        ("$WMAUTOBACK", true, false),
    ] {
        app.form().listview_select("$CONNECTS", 0);
        app.click_list("$CONNECTS");
        assert!(app.form().is_enabled_var("$BTCLEAR"));
        app.form().set_checked(var, ticked);
        app.click(var);
        assert_eq!(app.form().is_enabled_var("$BTCLEAR"), stays, "{var}");
    }
    app.form().listview_select("$CONNECTS", 0);
    app.click_list("$CONNECTS");

    // Clear, then draw: only moves of more than 5 pixels inside the map count.
    app.click("$BTCLEAR");
    assert_eq!(app.form().listview_count("$WMLIST"), 0);
    let mut last = (0, 0);
    for position in [
        (300, 300),
        (303, 304),
        (340, 300),
        (5, 300),
        (380, 340),
        (420, 340),
    ] {
        app.draw_route_to(position, &mut last);
    }
    assert_eq!(app.form().listview_count("$WMLIST"), 4);
    let first = route_point_from_pixel(MapPixel::new(290, 250)).unwrap();
    assert_eq!(app.form().listview_cell("$WMLIST", 0, 0), first.x);
    assert_eq!(app.form().listview_cell("$WMLIST", 0, 1), first.z);
    app.form().listview_select("$WMLIST", 0);
    app.click("$BTDELETE");
    assert_eq!(app.form().listview_count("$WMLIST"), 3);
    assert_eq!(app.form().listview_selected("$WMLIST"), Some(2));

    app.click("$BTSAVE");
    assert_eq!(app.messages().last(), Some("Success."));
    app.click("$BTSAVECLOSE");
    assert!(app.is_closed());
    let mut app = setup.open();
    app.select_session("180023");
    app.form().listview_select("$CONNECTS", 0);
    app.click_list("$CONNECTS");
    assert_eq!(app.form().listview_count("$WMLIST"), 3);
    app.click("$BTCLOSE");
}

#[test]
fn sessions_are_added_renamed_deleted_and_discarded() {
    let Some(setup) = Setup::new() else { return };
    let mut app = setup.open();
    assert!(!app.prepare_menu(5, 5), "outside the map");
    assert!(app.prepare_menu(510, 450));
    assert!(grayed(&app, "$M_BM_DELETE") && grayed(&app, "$M_BM_RENAME"));

    let guid = add(&mut app, "Test Colony", MapPixel::new(500, 400));
    assert_eq!(guid, "1999807000");
    let row = row_of(&app, "$WMFLAGS1", &guid).unwrap();
    assert_eq!(app.form().listview_selected("$WMFLAGS1"), Some(row));
    assert_eq!(
        app.form().listview_row_color("$WMFLAGS1", row),
        Some(COL_GREEN)
    );
    assert!(app.form().is_visible_var("$FLAGS[5]"));
    let second = add(&mut app, "Second", MapPixel::new(700, 400));
    assert_eq!(second, "1999807006", "five more GUIDs belong to a session");

    // Right click on the first flag selects it and offers rename and delete.
    assert!(app.prepare_menu(510, 440));
    assert_eq!(app.editor().unwrap().selected_session.as_ref(), Some(&guid));
    assert!(!grayed(&app, "$M_BM_DELETE") && !grayed(&app, "$M_BM_RENAME"));
    app.messages().answer(Some("New Name"));
    app.click("$BTRENAME");
    assert_eq!(app.form().listview_cell("$WMFLAGS1", row, 0), "New Name");

    // "No" keeps it, the sessions of the game need the Shift key.
    app.messages().answer(None);
    app.delete_session(false);
    assert_eq!(app.form().listview_count("$WMFLAGS1"), 7);
    app.delete_session(false);
    assert!(row_of(&app, "$WMFLAGS1", &guid).is_none());
    app.select_session("180025");
    app.delete_session(false);
    assert_eq!(app.form().listview_count("$WMFLAGS1"), 6);
    app.delete_session(true);
    assert!(row_of(&app, "$WMFLAGS1", "180025").is_none());

    // Closing asks first; "Yes" restores the files.
    app.messages().answer(None);
    app.dispatch(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: 0,
    });
    assert!(!app.is_closed());
    app.click("$BTCLOSE");
    assert!(app.is_closed());
    let app = setup.open();
    assert_eq!(app.form().listview_count("$WMFLAGS1"), 5);
}

#[test]
fn reset_removes_all_added_sessions() {
    let Some(setup) = Setup::new() else { return };
    let mut app = setup.open();
    add(&mut app, "One", MapPixel::new(500, 400));
    add(&mut app, "Two", MapPixel::new(600, 400));
    app.click("$BTRESET");
    assert_eq!(app.form().listview_count("$WMFLAGS1"), 5);
    assert!(!app.form().is_visible_var("$FLAGS[5]"));
    assert!(!app.editor().unwrap().changed);
    assert!(
        !setup
            .layout
            .session_mod_dir()
            .join("data/sessions")
            .exists()
    );
}

#[test]
fn a_set_of_sessions_is_saved_and_loaded() {
    let Some(setup) = Setup::new() else { return };
    let mut app = setup.open();
    let guid = add(&mut app, "In the set", MapPixel::new(500, 400));
    app.messages().answer(Some("a?b"));
    app.click("$BTSAVESET");
    assert_eq!(app.messages().last(), Some("Illegal name: a?b"));
    app.messages().answer(Some("My set"));
    app.click("$BTSAVESET");
    assert_eq!(app.messages().last(), Some("Success."));
    let package = setup.dir.path().join("home/Sessions/My set.7z");
    assert!(package.is_file());

    app.click("$BTRESET");
    assert!(row_of(&app, "$WMFLAGS1", &guid).is_none());
    app.install_set(&package);
    assert!(!app.is_closed());
    assert!(row_of(&app, "$WMFLAGS1", &guid).is_some());
    // A file that is no set keeps the sessions.
    let broken = setup.dir.path().join("broken.7z");
    std::fs::write(&broken, "x").unwrap();
    app.install_set(&broken);
    assert!(row_of(&app, "$WMFLAGS1", &guid).is_some());
    assert!(setup.layout.fc_path().is_file());
}

/// One is enough; the original asks from the second mod on (76818).
#[test]
fn other_session_mods_are_disabled_only_with_consent() {
    for names in [&["Alien1"][..], &["Alien1", "Alien2"]] {
        let Some(setup) = Setup::new() else { return };
        let mods = setup.layout.mods_dir();
        for name in names {
            let world = mods
                .join(name)
                .join("data/graphics/ui/3d_objects/world_map");
            std::fs::create_dir_all(&world).unwrap();
            std::fs::write(world.join("world_map_01.fc"), "").unwrap();
            let map = mods.join(name).join("data/sessions/maps/one");
            std::fs::create_dir_all(&map).unwrap();
            std::fs::write(map.join("one.a7t"), "").unwrap();
        }
        let mut app = setup.open();
        let question = format!("{} other sessions were found", names.len());
        assert!(app.messages().history()[0].starts_with(&question));
        for name in names {
            assert!(mods.join(format!("-{name}")).is_dir());
        }
        assert_eq!(app.form().listview_count("$WMFLAGS1"), 5);
    }
}

#[test]
fn help_opens_in_its_own_window_and_escape_closes_the_map() {
    let options = LaunchOptions {
        editor: EditorKind::WorldMap,
        no_load: true,
        lang: Lang::German,
        auto_close_ms: Some(30_000),
        ..Default::default()
    };
    let mut app = WorldMapApp::new(options).unwrap();
    assert_eq!(app.form().text("$BTCLOSE"), "Schließen");
    let escape = UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: 0,
    };
    app.click("$BTHELPREPLACETRELAWNEY");
    assert!(modtool_gui::windows::help::window().is_some());
    assert!(!app.is_closed());
    app.dispatch(escape);
    assert!(app.is_closed());
}

/// `WMDRAW` (76740): the route lies on the picture where it was drawn.
#[test]
fn route_and_selected_point_are_painted_on_the_picture() {
    let base = RgbaImage::from_pixel(128, 128, Rgba([10, 20, 30, 255]));
    let point = |x, z| route_point_from_pixel(MapPixel::new(x, z)).unwrap();
    let changed = |image: &RgbaImage, x: u32, y: u32| {
        (x - 2..=x + 2)
            .any(|x| (y - 2..=y + 2).any(|y| image.get_pixel(x, y) != base.get_pixel(x, y)))
    };
    assert_eq!(compose_worldmap_picture(&base, &[], Some(0)), base);
    let invalid = [RoutePoint::new("abc", "def")];
    assert_eq!(compose_worldmap_picture(&base, &invalid, Some(0)), base);

    let route = [point(20, 20), point(100, 20)];
    let line = compose_worldmap_picture(&base, &route, None);
    assert!(changed(&line, 20, 20) && changed(&line, 60, 20) && changed(&line, 98, 20));
    assert!(!changed(&line, 60, 60));
    let single = compose_worldmap_picture(&base, &route[..1], Some(0));
    assert!(changed(&single, 20, 20) && !changed(&single, 60, 20));
    let far = [RoutePoint::new("1e300", "-1e300"), point(20, 20)];
    assert_eq!(
        compose_worldmap_picture(&base, &far, Some(9)).dimensions(),
        (128, 128)
    );
}
