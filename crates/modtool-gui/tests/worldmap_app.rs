//! Real Win32 end-to-end tests of the native World Map / Session editor
//! (`WorldMapApp`, AutoIt `WORLDMAPPER`, form F60): no-load initialisation,
//! bundled-session binding, session/route editing, flags/expedition toggles,
//! Trelawney option, language switch, save/export round-trip, delete/reset,
//! keyboard editor switching and `--dump-report` content.

use std::path::{Path, PathBuf};

use image::{Rgba, RgbaImage};
use modtool_features::buildmenu::NameTable;
use modtool_features::worldmap::{
    MAP_PICTURE_OFFSET_X, MAP_PICTURE_OFFSET_Y, MapPixel, RoutePoint, SessionRegion,
    WorldMapEditor, WorldMapLayout, recalc_x, recalc_z, route_point_from_pixel,
};
use modtool_gui::app::{EditorKind, LaunchOptions};
use modtool_gui::form::Lang;
use modtool_gui::native::UiEvent;
use modtool_gui::worldmap_app::{WorldMapApp, compose_worldmap_picture};
use windows_sys::Win32::UI::WindowsAndMessaging::IsWindow;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn app_root() -> PathBuf {
    repo_root().join("ModTool_5.5/ModTool")
}

fn real_app_available() -> bool {
    app_root()
        .join(
            "res/Sessions/[Sessions] ModTool/data/graphics/ui/3d_objects/world_map/world_map_01.fc",
        )
        .is_file()
        && app_root()
            .join("res/Sessions/Moderate/Bermudas.a7t")
            .is_file()
}

fn texts_xml(entries: &[(&str, &str)]) -> String {
    let mut out = String::from("<TextExport><Texts>");
    for (guid, text) in entries {
        out.push_str(&format!(
            "<Text><GUID>{guid}</GUID><Text>{text}</Text></Text>"
        ));
    }
    out.push_str("</Texts></TextExport>\n");
    out
}

fn base_names() -> NameTable {
    NameTable::from_pairs([
        ("180023", "The Old World"),
        ("180025", "The New World"),
        ("180045", "The Arctic"),
        ("112132", "Enbesa"),
        ("110934", "Cape Trelawney"),
    ])
}

fn write_texts(dir: &Path) {
    std::fs::create_dir_all(dir).expect("texts dir");
    std::fs::write(
        dir.join("texts_english.xml"),
        texts_xml(&[
            ("180023", "The Old World"),
            ("180025", "The New World"),
            ("180045", "The Arctic"),
            ("112132", "Enbesa"),
            ("110934", "Cape Trelawney"),
        ]),
    )
    .expect("english texts");
    std::fs::write(
        dir.join("texts_german.xml"),
        texts_xml(&[
            ("180023", "Die Alte Welt"),
            ("180025", "Die Neue Welt"),
            ("180045", "Die Arktis"),
            ("112132", "Enbesa"),
            ("110934", "Kap Trelawney"),
        ]),
    )
    .expect("german texts");
}

/// Temporary Anno game directory (`<game>/mods`) using the bundled
/// `ModTool_5.5/ModTool` as `@ScriptDir` (`res/Sessions`).
fn temp_layout() -> Option<(tempfile::TempDir, PathBuf, WorldMapLayout)> {
    if !real_app_available() {
        eprintln!("SKIP: bundled Sessions data not present");
        return None;
    }
    let temp = tempfile::tempdir().expect("tempdir");
    let game = temp.path().join("Anno1800");
    std::fs::create_dir_all(game.join("mods")).expect("mods dir");
    let texts = temp.path().join("texts");
    write_texts(&texts);
    let layout = WorldMapLayout::new(&game, app_root());
    Some((temp, texts, layout))
}

fn app_options(texts_dir: &Path, report: Option<&Path>) -> LaunchOptions {
    LaunchOptions {
        editor: EditorKind::WorldMap,
        lang: modtool_gui::form::Lang::English,
        modtool_dir: Some(app_root()),
        texts: Some(texts_dir.to_path_buf()),
        auto_close_ms: Some(120_000),
        dump_report: report.map(Path::to_path_buf),
        ..Default::default()
    }
}

fn report_has_line(report: &str, expected: &str) -> bool {
    report.lines().any(|line| line == expected)
}

fn report_line<'a>(report: &'a str, prefix: &str) -> &'a str {
    report
        .lines()
        .find(|line| line.starts_with(prefix))
        .unwrap_or_else(|| panic!("report has no line starting with {prefix:?}"))
}

fn control_line<'a>(report: &'a str, var: &str) -> &'a str {
    let needle = format!("\t{var}\tclass=");
    report
        .lines()
        .find(|line| line.contains(&needle))
        .unwrap_or_else(|| panic!("control {var} missing from report"))
}

#[test]
fn worldmap_app_no_load_initialises_form_and_report() {
    let dir = tempfile::tempdir().expect("tempdir");
    let report_path = dir.path().join("worldmap-noload.txt");
    let opts = LaunchOptions {
        editor: EditorKind::WorldMap,
        no_load: true,
        auto_close_ms: Some(80),
        dump_report: Some(report_path.clone()),
        ..Default::default()
    };
    let mut app = WorldMapApp::new(opts).expect("WorldMapApp::new (no_load)");
    assert!(app.test_editor().is_none());
    {
        assert_eq!(app.test_form().text("$LBTOP"), "Session Editor");
        assert_eq!(app.test_form().text("$BTCLOSE"), "Close");
        assert_eq!(app.test_form().text("$BTSAVECLOSE"), "Save and Close");
        assert!(app.test_form().is_checked("$WMAUTOBACK"));
        assert!(app.test_form().is_checked("$AUTOSAVE"));
        assert!(!app.test_form().is_checked("$WMSHOWALL"));
        assert!(!app.test_form().is_checked("$BTFLAGSTOGGLE"));
        assert!(!app.test_form().is_checked("$WMREPLACETRELAWNEY"));
        assert!(app.test_form().is_visible_var("$WMFLAGS1"));
        assert!(!app.test_form().is_visible_var("$WMFLAGS2"));
        assert!(!app.test_form().is_visible_var("$DETECTEMPTY"));
        assert!(!app.test_form().is_enabled_var("$BTCLEAR"));
        assert_eq!(app.test_form().listview_count("$WMFLAGS1"), 0);
        assert_eq!(app.test_form().listview_count("$WMFLAGS2"), 0);
        assert_eq!(app.test_form().listview_count("$CONNECTS"), 0);
        assert_eq!(app.test_form().listview_count("$WMLIST"), 0);
        assert!(!app.test_form().is_visible_var("$FLAGS[0]"));
        assert!(!app.test_form().is_visible_var("$FLAGLABELS[0]"));
        assert!(!app.test_form().is_visible_var("$FLAGS[$FLAGCOUNT]"));
        assert!(!app.test_form().is_visible_var("$FLAGLABELS[$FLAGCOUNT]"));
        assert!(!app.test_form().is_visible_var("$WMEXPEDITIONS[0]"));
        assert!(!app.test_form().is_visible_var("$WMEXPEDITIONLABELS[0]"));
    }
    assert_eq!(app.run_loop(), None);
    let report = std::fs::read_to_string(&report_path).expect("report written");
    assert!(report_has_line(&report, "editor: World Map (WorldMap)"));
    assert!(report_has_line(&report, "window_title: World Map"));
    assert!(report_has_line(&report, "form_id: F60"));
    assert!(report_has_line(&report, "function: WORLDMAPPER"));
    assert!(report_has_line(&report, "inventory_total: 64"));
    assert!(report_has_line(&report, "skipped_instances: 10"));
    assert!(report_has_line(&report, "editor_open: false"));
    assert!(report_has_line(&report, "language: English"));
    assert!(report_has_line(&report, "main_child_windows: 50"));
    assert!(report.contains("main_classes: {"));
    assert!(report.contains("# main native controls"));
    let top = control_line(&report, "$LBTOP");
    assert!(top.starts_with("F60-I0009\t$LBTOP\tclass=Static\t"));
    assert!(top.contains("text=\"Session Editor\""));
    assert!(report.contains("\t$WMFLAGS1\tclass=SysListView32\t"));
    assert!(report.contains("\t$WMFLAGS2\tclass=SysListView32\t"));
    assert!(!report.contains("# bound editor state"));
    assert!(!report.contains("sessions: 21"));

    // F7 language switch rebuilds the unbound form and keeps the defaults.
    app.test_switch_language();
    assert_eq!(app.test_form().text("$BTCLOSE"), "Schließen");
    assert_eq!(
        app.test_form().text("$BTSAVECLOSE"),
        "Speichern und schließen"
    );
    assert!(app.test_form().is_checked("$WMAUTOBACK"));
    assert!(app.test_form().is_checked("$AUTOSAVE"));
    assert!(app.test_form().is_visible_var("$WMFLAGS1"));
    assert!(!app.test_form().is_visible_var("$WMFLAGS2"));
    assert!(!app.test_form().is_enabled_var("$BTCLEAR"));
    assert_eq!(app.test_form().listview_count("$WMFLAGS1"), 0);
    let report = app.test_report();
    assert!(report_has_line(&report, "language: German"));
    assert!(report_has_line(&report, "editor_open: false"));
}

#[test]
fn worldmap_help_panel_opens_closes_and_switches_language() {
    let opts = LaunchOptions {
        editor: EditorKind::WorldMap,
        no_load: true,
        auto_close_ms: Some(30_000),
        ..Default::default()
    };
    let mut app = WorldMapApp::new(opts).expect("WorldMapApp::new (no_load)");
    // `$BTHELPREPLACETRELAWNEY` opens the in-process native help panel.
    app.test_click("$BTHELPREPLACETRELAWNEY");
    {
        let panel = app.test_help_panel().expect("help panel opened");
        assert!(panel.is_visible());
        assert_eq!(panel.current_tag(), "#trelawney");
        assert!(!panel.content_text().is_empty());
    }
    let panel_hwnd = app.test_help_panel().unwrap().hwnd();
    // Esc closes/drops the panel and consumes the key.
    app.test_dispatch(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: 0,
    });
    assert!(app.test_help_panel().is_none());
    assert_eq!(unsafe { IsWindow(panel_hwnd) }, 0);
    // Reopen, F7 switches language and closes the panel; the next help click
    // opens a fresh German panel.
    app.test_click("$BTHELPREPLACETRELAWNEY");
    assert!(app.test_help_panel().is_some());
    app.test_switch_language();
    assert!(app.test_help_panel().is_none());
    app.test_click("$BTHELPREPLACETRELAWNEY");
    let (panel_hwnd, exit_id) = {
        let panel = app
            .test_help_panel()
            .expect("help panel reopened after language switch");
        assert_eq!(panel.lang, Lang::German);
        assert_eq!(panel.form.text("$LBHTMLTOP"), "Hilfe");
        assert_eq!(panel.current_tag(), "#trelawney");
        (
            panel.hwnd(),
            panel.form.control_id_for_var("$IDBUTTON_EXIT").unwrap(),
        )
    };
    // The panel Exit button hides/drops the panel.
    app.test_dispatch(UiEvent::Command {
        window: panel_hwnd as isize,
        id: exit_id,
        code: 0,
    });
    assert!(app.test_help_panel().is_none());
    assert_eq!(unsafe { IsWindow(panel_hwnd) }, 0);
}

#[test]
fn worldmap_app_loads_bundled_sessions_and_edits() {
    let Some((_temp, texts_dir, layout)) = temp_layout() else {
        return;
    };
    let dir = tempfile::tempdir().expect("tempdir");
    let report_path = dir.path().join("worldmap-load.txt");
    let mut opts = app_options(&texts_dir, Some(&report_path));
    opts.exit_after_bind = true;
    let mut app = WorldMapApp::new_with_layout(opts, layout.clone()).expect("WorldMapApp");
    assert_eq!(app.run_loop(), None);
    let report = std::fs::read_to_string(&report_path).expect("report written");
    assert!(report_has_line(&report, "editor_open: true"));
    assert!(report_has_line(&report, "sessions: 21"));
    assert!(report_has_line(&report, "known_sessions: 5"));
    assert!(report_has_line(&report, "other_sessions: 16"));
    assert!(report_has_line(&report, "splines: 85"));
    assert!(report_has_line(&report, "connections: 0"));
    assert!(report_has_line(&report, "route_points: 0"));
    assert!(report_has_line(&report, "selected_session: None"));
    assert!(report_has_line(&report, "selected_connection: None"));
    assert!(report_has_line(&report, "auto_reverse: true"));
    assert!(report_has_line(&report, "autosave: true"));
    assert!(report_has_line(&report, "show_all: false"));
    assert!(report_has_line(&report, "show_other: false"));
    assert!(report_has_line(&report, "replace_trelawney: false"));
    assert!(report_has_line(&report, "changed: false"));
    assert!(report.contains("# bound editor state"));
    assert!(report.contains(
        "flag_slot[0]: button=$FLAGS[0] label=$FLAGLABELS[0] guid=Some(\"180025\") visible=true"
    ));
    assert!(report.contains("session[0]: guid=180025 name=\"The New World\""));

    let editor = app.test_editor().expect("editor opened");
    assert_eq!(editor.sessions().len(), 21);
    assert_eq!(editor.model.splines.len(), 85);
    assert_eq!(editor.sessions().iter().filter(|row| row.known).count(), 5);
    assert_eq!(
        editor.sessions().iter().filter(|row| !row.known).count(),
        16
    );
    assert_eq!(app.test_form().listview_count("$WMFLAGS1"), 5);
    assert_eq!(app.test_form().listview_count("$WMFLAGS2"), 16);
    assert!(app.test_form().is_visible_var("$WMFLAGS1"));
    assert!(!app.test_form().is_visible_var("$WMFLAGS2"));
    let old_row = (0..app.test_form().listview_count("$WMFLAGS1"))
        .find(|&row| app.test_form().listview_cell("$WMFLAGS1", row, 1) == "180023")
        .expect("180023 row in $WMFLAGS1");
    assert_eq!(
        app.test_form().listview_cell("$WMFLAGS1", old_row, 0),
        "The Old World"
    );
    assert_eq!(
        app.test_form().listview_cell("$WMFLAGS1", old_row, 1),
        "180023"
    );

    // Flag slot 0 follows the first known session; position = RECALC + (10, 50).
    let row_new = editor
        .sessions()
        .iter()
        .find(|row| row.guid == "180025")
        .expect("180025");
    let (map_x, map_z) = row_new.map_point().expect("map point");
    let slots = app.test_flag_slots();
    assert_eq!(slots.len(), 2);
    assert_eq!(slots[0].button_var, "$FLAGS[0]");
    assert_eq!(slots[0].label_var, "$FLAGLABELS[0]");
    assert_eq!(slots[0].guid.as_deref(), Some("180025"));
    assert!(slots[0].visible);
    assert_eq!(slots[0].window_pos, Some((map_x as i32, map_z as i32)));
    assert_eq!(app.test_form().text("$FLAGLABELS[0]"), "The New World");
    assert!(app.test_form().is_visible_var("$FLAGS[0]"));
    assert!(app.test_form().is_visible_var("$FLAGLABELS[0]"));

    // Session click (180023): routes refresh, route list clears, flag follows.
    assert!(app.test_select_session("180023"));
    let editor = app.test_editor().expect("editor");
    assert_eq!(editor.selected_session.as_deref(), Some("180023"));
    assert_eq!(
        app.test_form().listview_selected("$WMFLAGS1"),
        Some(old_row)
    );
    assert_eq!(app.test_form().listview_count("$CONNECTS"), 4);
    assert_eq!(
        app.test_form().listview_cell("$CONNECTS", 0, 0),
        "The Old World"
    );
    assert_eq!(app.test_form().listview_cell("$CONNECTS", 0, 1), "180023");
    assert_eq!(
        app.test_form().listview_cell("$CONNECTS", 0, 2),
        "Cape Trelawney"
    );
    assert_eq!(app.test_form().listview_cell("$CONNECTS", 0, 3), "110934");
    let destinations: Vec<String> = (0..4)
        .map(|row| app.test_form().listview_cell("$CONNECTS", row, 3))
        .collect();
    assert_eq!(destinations, vec!["110934", "112132", "180025", "180045"]);
    assert_eq!(app.test_form().listview_count("$WMLIST"), 0);
    assert!(!app.test_form().is_enabled_var("$BTCLEAR"));
    let slots = app.test_flag_slots();
    assert_eq!(slots[0].guid.as_deref(), Some("180023"));
    assert_eq!(app.test_form().text("$FLAGLABELS[0]"), "The Old World");
    assert_eq!(slots[1].guid.as_deref(), Some("180025"));
    assert_eq!(
        app.test_form().text("$FLAGLABELS[$FLAGCOUNT]"),
        "The New World"
    );

    // "Show all" refreshes $CONNECTS through the backend.
    app.test_check("$WMSHOWALL", true);
    assert!(app.test_editor().expect("editor").show_all);
    let with_all = app.test_connections().len();
    assert!(
        with_all > 4,
        "expected more known-to-known routes: {with_all}"
    );
    assert_eq!(app.test_form().listview_count("$CONNECTS"), with_all);
    app.test_check("$WMSHOWALL", false);
    assert!(!app.test_editor().expect("editor").show_all);
    assert_eq!(app.test_form().listview_count("$CONNECTS"), 4);

    // Route click: loads ApproximationPoints into $WMLIST, enables $BTCLEAR.
    let loaded = app
        .test_select_connection_row(0)
        .expect("load 180023_110934");
    assert_eq!(loaded.spline_name, "180023_110934");
    let route_len = app.test_editor().expect("editor").route.len();
    assert_eq!(route_len, loaded.points.len());
    assert!(route_len > 0);
    assert_eq!(app.test_form().listview_count("$WMLIST"), route_len);
    assert!(app.test_form().is_enabled_var("$BTCLEAR"));
    assert_eq!(app.test_form().listview_selected("$CONNECTS"), Some(0));
    for (row, point) in loaded.points.iter().take(3).enumerate() {
        assert_eq!(app.test_form().listview_cell("$WMLIST", row, 0), point.x);
        assert_eq!(app.test_form().listview_cell("$WMLIST", row, 1), point.z);
    }

    // Selecting a waypoint row marks it.
    app.test_select_route_row(1.min(route_len - 1));
    assert!(
        app.test_editor()
            .expect("editor")
            .selected_route_point
            .is_some()
    );

    // Ctrl+drag waypoint path: add point (autosave on writes the spline).
    let added = app
        .test_add_route_point(MapPixel::new(500, 400))
        .expect("add waypoint");
    let expected_point = route_point_from_pixel(MapPixel::new(500, 400)).expect("point");
    assert_eq!(added, expected_point);
    assert_eq!(added.x, "4.705882");
    assert_eq!(added.z, "-4.000000");
    let route_after_add = app.test_editor().expect("editor").route.len();
    assert_eq!(route_after_add, route_len + 1);
    assert_eq!(app.test_form().listview_count("$WMLIST"), route_after_add);
    assert!(
        app.test_editor().expect("editor").last_save.is_some(),
        "autosave ($BTSAVEQUIET) saved the route after adding a waypoint"
    );
    assert!(app.test_editor().expect("editor").changed);

    // Reduce / delete / clear.
    let reduced = app.test_reduce_route();
    assert!(reduced >= 2 && reduced < route_after_add);
    assert_eq!(app.test_form().listview_count("$WMLIST"), reduced);
    let removed = app.test_delete_route_points(&[0]);
    assert_eq!(removed, 1);
    assert_eq!(app.test_form().listview_count("$WMLIST"), reduced - 1);
    app.test_clear_route();
    assert_eq!(app.test_editor().expect("editor").route.len(), 0);
    assert_eq!(app.test_form().listview_count("$WMLIST"), 0);
    assert!(app.test_form().is_enabled_var("$BTCLEAR"));

    // Reload the saved route from the connection row.
    assert!(app.test_select_connection_row(0).is_ok());
    assert!(!app.test_editor().expect("editor").route.is_empty());

    // Auto-reverse off adds incoming routes; on restores the 4 outgoing rows.
    app.test_check("$WMAUTOBACK", false);
    assert!(!app.test_editor().expect("editor").auto_reverse);
    assert!(app.test_connections().len() > 4);
    assert_eq!(
        app.test_form().listview_count("$CONNECTS"),
        app.test_connections().len()
    );
    app.test_check("$WMAUTOBACK", true);
    assert!(app.test_editor().expect("editor").auto_reverse);
    assert_eq!(app.test_form().listview_count("$CONNECTS"), 4);

    // "Show other": $WMFLAGS2 + expedition slot visible, connections include
    // unnamed sessions; the first unknown session can be selected.
    app.test_check("$BTFLAGSTOGGLE", true);
    assert!(app.test_editor().expect("editor").show_other);
    assert!(!app.test_form().is_visible_var("$WMFLAGS1"));
    assert!(app.test_form().is_visible_var("$WMFLAGS2"));
    assert_eq!(app.test_form().listview_count("$WMFLAGS2"), 16);
    let expedition = app.test_expedition_slot();
    assert_eq!(expedition.0, "$WMEXPEDITIONS[0]");
    assert!(expedition.1.is_some());
    assert!(expedition.2);
    assert!(app.test_form().is_visible_var("$WMEXPEDITIONS[0]"));
    assert!(app.test_form().is_visible_var("$WMEXPEDITIONLABELS[0]"));
    assert_eq!(
        app.test_form().text("$WMEXPEDITIONLABELS[0]"),
        app.test_session_rows().1[0].raw_name
    );
    assert_eq!(app.test_form().listview_count("$CONNECTS"), 17);
    let other_guid = expedition.1.clone().expect("expedition guid");
    assert!(app.test_select_session(&other_guid));
    assert_eq!(
        app.test_editor()
            .expect("editor")
            .selected_session
            .as_deref(),
        Some(other_guid.as_str())
    );
    assert_eq!(app.test_form().listview_selected("$WMFLAGS2"), Some(0));
    app.test_check("$BTFLAGSTOGGLE", false);
    assert!(app.test_form().is_visible_var("$WMFLAGS1"));
    assert!(!app.test_form().is_visible_var("$WMFLAGS2"));
    assert!(!app.test_form().is_visible_var("$WMEXPEDITIONS[0]"));
    assert!(!app.test_form().is_visible_var("$WMEXPEDITIONLABELS[0]"));
    assert!(!app.test_editor().expect("editor").show_other);

    // Back to 180023 with a loaded route for the state-preservation checks.
    assert!(app.test_select_session("180023"));
    assert!(app.test_select_connection_row(0).is_ok());
    let route_before_switch = app.test_editor().expect("editor").route.len();
    assert!(route_before_switch > 0);

    // Shrink Crown Falls toggle (set_replace_trelawney).
    app.test_check("$WMREPLACETRELAWNEY", true);
    assert!(app.test_editor().expect("editor").replace_trelawney);
    assert!(
        layout
            .session_mod_dir()
            .join("data/dlc01/sessions/maps/sunken_treasures/moderate_continental_01/moderate_c_01.a7t")
            .is_file()
    );
    app.test_check("$WMREPLACETRELAWNEY", false);
    assert!(!app.test_editor().expect("editor").replace_trelawney);
    assert!(!layout.session_mod_dir().join("data/dlc01").exists());

    // F7 language switch preserves session/route/selection and localizes names.
    app.test_switch_language();
    assert_eq!(app.test_form().text("$BTCLOSE"), "Schließen");
    assert_eq!(
        app.test_editor()
            .expect("editor")
            .selected_session
            .as_deref(),
        Some("180023")
    );
    assert_eq!(
        app.test_editor().expect("editor").route.len(),
        route_before_switch
    );
    assert_eq!(
        app.test_form().listview_count("$WMLIST"),
        route_before_switch
    );
    assert_eq!(app.test_form().listview_selected("$CONNECTS"), Some(0));
    let de_row = (0..app.test_form().listview_count("$WMFLAGS1"))
        .find(|&row| app.test_form().listview_cell("$WMFLAGS1", row, 1) == "180023")
        .expect("180023 row after language switch");
    assert_eq!(
        app.test_form().listview_cell("$WMFLAGS1", de_row, 0),
        "Die Alte Welt"
    );
    assert_eq!(app.test_form().text("$FLAGLABELS[0]"), "Die Alte Welt");
    assert_eq!(
        report_line(&app.test_report(), "language: "),
        "language: German"
    );

    // Discard close restores backups and removes the working XML.
    let close = app.test_close(false).expect("discard close");
    assert!(close.xml_removed);
    assert!(close.restored);
    assert!(!layout.xml_path().exists());
    assert_eq!(app.run_loop(), None);
}

#[test]
fn worldmap_app_add_rename_route_export_and_reopen_round_trip() {
    let Some((_temp, texts_dir, layout)) = temp_layout() else {
        return;
    };
    let dir = tempfile::tempdir().expect("tempdir");
    let opts = app_options(&texts_dir, None);
    let mut app = WorldMapApp::new_with_layout(opts, layout.clone()).expect("WorldMapApp");
    let fc_before = std::fs::read(layout.fc_path()).expect("fc before");
    assert_eq!(app.test_editor().expect("editor").sessions().len(), 21);

    let added = app
        .test_add_session(
            "Test Colony",
            SessionRegion::Moderate,
            MapPixel::new(500, 400),
        )
        .expect("add session");
    assert_eq!(added.guid, "1999807000");
    assert_eq!(added.clean_name, "test_colony");
    assert_eq!(added.world_x, "4.705882");
    assert_eq!(added.world_z, "-4.000000");
    let guid = added.guid.clone();
    assert_eq!(
        app.test_editor()
            .expect("editor")
            .selected_session
            .as_deref(),
        Some(guid.as_str())
    );
    assert_eq!(app.test_editor().expect("editor").sessions().len(), 22);
    assert_eq!(app.test_form().listview_count("$WMFLAGS1"), 6);
    let new_row = (0..6)
        .find(|&row| app.test_form().listview_cell("$WMFLAGS1", row, 1) == guid)
        .expect("new session row");
    assert_eq!(
        app.test_form().listview_cell("$WMFLAGS1", new_row, 0),
        "Test Colony"
    );
    assert_eq!(
        app.test_form().listview_selected("$WMFLAGS1"),
        Some(new_row)
    );
    let slots = app.test_flag_slots();
    assert_eq!(slots[0].guid.as_deref(), Some(guid.as_str()));
    assert_eq!(app.test_form().text("$FLAGLABELS[0]"), "Test Colony");
    assert!(layout.asset_path().is_file());
    assert!(
        layout
            .session_mod_dir()
            .join("data/sessions/maps/test_colony/test_colony.a7t")
            .is_file()
    );
    assert!(
        layout
            .session_mod_dir()
            .join("data/modgraphics/test_colony.png")
            .is_file()
    );

    // Rename updates the list, flag label and text XML in every language.
    let renamed = app
        .test_rename_session(&guid, "Renamed Colony")
        .expect("rename");
    assert_eq!(renamed.guid, guid);
    assert_eq!(renamed.new_name, "Renamed Colony");
    let row = (0..app.test_form().listview_count("$WMFLAGS1"))
        .find(|&row| app.test_form().listview_cell("$WMFLAGS1", row, 1) == guid)
        .unwrap();
    assert_eq!(
        app.test_form().listview_cell("$WMFLAGS1", row, 0),
        "Renamed Colony"
    );
    assert_eq!(app.test_form().text("$FLAGLABELS[0]"), "Renamed Colony");
    let german = std::fs::read_to_string(layout.texts_path("german")).expect("texts_german");
    assert!(german.contains("Renamed Colony"));
    assert_eq!(
        app.test_editor()
            .expect("editor")
            .selected_session
            .as_deref(),
        Some(guid.as_str())
    );

    // The cloned routes of the new session appear in $CONNECTS (the legacy
    // `AssetFix -w` clones spline records without ApproximationPoints, so the
    // fresh session starts with empty routes, exactly like the original).
    assert!(
        !app.test_connections().is_empty(),
        "new session should have cloned outgoing splines"
    );
    assert!(
        app.test_connections()
            .iter()
            .all(|row| row.approximation_points == 0),
        "cloned session splines start without approximation points"
    );
    // Edit a route of the bundled 180023 session (non-empty spline).
    assert!(app.test_select_session("180023"));
    let loaded = app
        .test_select_connection_row(0)
        .expect("load 180023_110934");
    assert_eq!(loaded.spline_name, "180023_110934");
    assert!(!loaded.points.is_empty());
    let route_before = app.test_editor().expect("editor").route.len();

    // Disable autosave so the explicit $BTSAVE path is exercised.
    app.test_check("$AUTOSAVE", false);
    assert!(!app.test_editor().expect("editor").autosave);
    let pixel = MapPixel::new(512, 300);
    let expected_point = route_point_from_pixel(pixel).expect("route point");
    let point = app.test_add_route_point(pixel).expect("add waypoint");
    assert_eq!(point, expected_point);
    assert_eq!(
        app.test_editor().expect("editor").route.len(),
        route_before + 1
    );
    assert!(
        app.test_editor().expect("editor").last_save.is_none(),
        "autosave off: adding a waypoint must not save the route"
    );
    assert_eq!(app.test_form().listview_count("$WMLIST"), route_before + 1);

    let save = app.test_save_route().expect("save route");
    assert_eq!(save.points_written, route_before + 1);
    assert!(save.forward_updated);
    assert_eq!(
        app.test_editor()
            .expect("editor")
            .last_save
            .as_ref()
            .map(|r| r.points_written),
        Some(route_before + 1)
    );

    // Export: valid ModOps XML + .fc written; status recorded.
    let export_path = dir.path().join("worldmap-export.xml");
    let status = app.test_export_to(&export_path).expect("export status");
    assert!(status.contains("export_ok: true"), "{status}");
    assert!(
        status.contains(&format!("export_path: {}", export_path.display())),
        "{status}"
    );
    assert!(status.contains("export_is_new: true"), "{status}");
    assert!(status.contains("export_fc_saved: true"), "{status}");
    assert!(status.contains(&format!("export_fc_path: {}", layout.fc_path().display())));
    let exported = std::fs::read_to_string(&export_path).expect("exported assets.xml");
    assert!(exported.contains("<ModOps"));
    assert!(exported.contains(&guid));
    assert!(exported.contains("SessionModerate"));
    assert!(modtool_gui::packaging::validate_export_modops(&exported).is_ok());
    let fc_after_export = std::fs::read(layout.fc_path()).expect("fc after export");
    assert_ne!(fc_after_export, fc_before, "export rewrote world_map_01.fc");
    assert!(layout.xml_path().is_file());
    let report = app.test_report();
    assert!(report.contains("# export (test helper)"));
    assert!(report.contains("export_ok: true"));
    assert!(report_line(&report, "sessions: ") == "sessions: 22");

    // Save and Close writes the .fc and removes the working XML.
    let close = app.test_close(true).expect("save close");
    assert!(close.saved);
    assert!(close.xml_removed);
    assert!(!layout.xml_path().exists());
    assert_eq!(app.run_loop(), None);

    // Reopen the backend from the saved .fc/asset: session + route persisted.
    let mut reopened = WorldMapEditor::open(layout.clone(), base_names()).expect("reopen");
    assert_eq!(reopened.sessions().len(), 22);
    let row = reopened
        .sessions()
        .iter()
        .find(|row| row.guid == guid)
        .expect("renamed session persisted");
    assert_eq!(row.display_name, "Renamed Colony");
    assert!(row.custom);
    let rows = reopened.select_session(Some(&save.from_guid));
    assert!(
        rows.iter().any(|row| row.spline_name == save.forward_name),
        "saved forward spline is listed in the connections: {:?}",
        rows.iter()
            .map(|row| row.spline_name.clone())
            .collect::<Vec<_>>()
    );
    let reopened_route = reopened
        .select_connection(&save.from_guid, &save.to_guid)
        .expect("load saved route");
    assert!(
        reopened_route
            .points
            .iter()
            .any(|p| p.x == point.x && p.z == point.z),
        "added waypoint persisted: {:?}",
        reopened_route.points
    );
    let _ = reopened.close(false);
    let asset = std::fs::read_to_string(layout.asset_path()).expect("asset");
    assert!(asset.contains(&guid));
    assert!(asset.contains("SessionModerate"));
    // The display name lives in the text XML files (all languages updated).
    for language in ["german", "english"] {
        let texts = std::fs::read_to_string(layout.texts_path(language)).expect("texts");
        assert!(texts.contains("Renamed Colony"), "{language} texts");
    }
}

#[test]
fn worldmap_app_delete_reset_and_editor_keys() {
    let Some((_temp, texts_dir, layout)) = temp_layout() else {
        return;
    };
    let opts = app_options(&texts_dir, None);
    let mut app = WorldMapApp::new_with_layout(opts, layout.clone()).expect("WorldMapApp");
    let first = app
        .test_add_session(
            "Delete Me",
            SessionRegion::Moderate,
            MapPixel::new(400, 300),
        )
        .expect("add first");
    assert_eq!(first.guid, "1999807000");
    let second = app
        .test_add_session("Reset Me", SessionRegion::Moderate, MapPixel::new(600, 300))
        .expect("add second");
    assert_eq!(
        second.guid, "1999807006",
        "second session skips the five auxiliary GUIDs of the first"
    );
    assert_eq!(app.test_editor().expect("editor").sessions().len(), 23);
    let report = app.test_report();
    assert!(report_has_line(&report, "sessions: 23"));
    assert!(report_has_line(&report, "known_sessions: 7"));
    assert!(report_has_line(&report, "other_sessions: 16"));
    assert!(report_has_line(
        &report,
        "selected_session: Some(\"1999807006\")"
    ));
    assert!(
        report.contains(
            "flag_slot[0]: button=$FLAGS[0] label=$FLAGLABELS[0] guid=Some(\"1999807006\")"
        )
    );
    assert!(report.contains("session[21]: guid=1999807000 name=\"Delete Me\""));
    assert!(report.contains("session[22]: guid=1999807006 name=\"Reset Me\""));

    // Delete the first custom session.
    assert!(app.test_select_session(&first.guid));
    let deleted = app
        .test_delete_session(&first.guid)
        .expect("delete session");
    assert_eq!(deleted.guid, first.guid);
    assert!(!deleted.session.removed_files.is_empty());
    assert!(
        !layout
            .session_mod_dir()
            .join("data/sessions/maps/delete_me/delete_me.a7t")
            .exists()
    );
    assert!(
        !layout
            .session_mod_dir()
            .join("data/modgraphics/delete_me.png")
            .exists()
    );
    assert_eq!(app.test_editor().expect("editor").sessions().len(), 22);
    assert_eq!(app.test_editor().expect("editor").selected_session, None);
    assert_eq!(app.test_form().listview_count("$WMFLAGS1"), 6);
    assert_eq!(app.test_form().listview_selected("$WMFLAGS1"), None);
    assert!(!app.test_form().is_enabled_var("$BTCLEAR"));
    let report = app.test_report();
    assert!(report_has_line(&report, "sessions: 22"));
    assert!(report_has_line(&report, "selected_session: None"));
    assert!(report.contains("session[21]: guid=1999807006 name=\"Reset Me\""));

    // "Delete ALL custom sessions" restores the base world map.
    let reset = app.test_reset_sessions().expect("reset sessions");
    assert!(reset.restored_fc);
    assert_eq!(reset.removed_custom_sessions, vec![second.guid.clone()]);
    let editor = app.test_editor().expect("editor");
    assert_eq!(editor.sessions().len(), 21);
    assert!(!editor.changed);
    assert_eq!(editor.selected_session, None);
    assert!(!editor.replace_trelawney);
    assert_eq!(editor.sessions().iter().filter(|row| row.custom).count(), 0);
    assert!(layout.xml_path().is_file());
    assert!(!layout.asset_path().exists());
    assert!(!layout.session_mod_dir().join("data/sessions").exists());
    assert_eq!(app.test_form().listview_count("$WMFLAGS1"), 5);
    assert_eq!(app.test_form().listview_count("$WMFLAGS2"), 16);
    assert!(!app.test_form().is_checked("$WMREPLACETRELAWNEY"));
    assert!(!app.test_form().is_enabled_var("$BTCLEAR"));
    let report = app.test_report();
    assert!(report_has_line(&report, "sessions: 21"));
    assert!(report_has_line(&report, "known_sessions: 5"));
    assert!(report_has_line(&report, "changed: false"));
    assert!(report_has_line(&report, "replace_trelawney: false"));
    assert!(report_has_line(&report, "route_points: 0"));

    // F1 requests the Product editor (the app loop returns the next editor).
    app.test_key(0x70, false);
    assert_eq!(app.run_loop(), Some(EditorKind::Product));
}

#[test]
fn worldmap_import_and_icon_library_arms_are_wired() {
    let Some((_temp, texts_dir, layout)) = temp_layout() else {
        return;
    };
    let opts = app_options(&texts_dir, None);
    let mut app = WorldMapApp::new_with_layout(opts, layout.clone()).expect("WorldMapApp");
    let known: Vec<String> = app
        .test_session_rows()
        .0
        .iter()
        .map(|row| row.guid.clone())
        .collect();
    assert!(known.len() >= 2, "bundled world map has known sessions");

    // $DEFIMPORT / F9 / Ctrl+O route through quickload::pick_import_object and
    // LOADOBJECT selects the matching session row.
    let first = known[0].clone();
    let second = known[1].clone();
    app.test_set_import_result(&second);
    app.test_click("$DEFIMPORT");
    assert_eq!(
        app.test_editor().unwrap().selected_session.as_deref(),
        Some(second.as_str())
    );
    app.test_set_import_result(&first);
    app.test_key(0x78, false); // F9
    assert_eq!(
        app.test_editor().unwrap().selected_session.as_deref(),
        Some(first.as_str())
    );
    app.test_set_import_result(&second);
    app.test_key(0x4F, true); // Ctrl+O
    assert_eq!(
        app.test_editor().unwrap().selected_session.as_deref(),
        Some(second.as_str())
    );

    // Unknown imported asset: honest "not a session" notice (no not-ported).
    app.test_set_import_result("999999999");
    app.test_key(0x78, false);
    let notice = app.test_last_notice().unwrap_or("");
    assert!(notice.contains("not a session"), "{notice:?}");
    assert!(!notice.contains("not ported"), "{notice:?}");

    // Source guard: only the three intentional honest notices remain (7z
    // session-set save/load and the source-disabled Enbesa entry); the import
    // and GENICONLIB arms are wired to quickload / icon_ui.
    let source = include_str!("../src/worldmap_app.rs");
    assert!(!source.contains("Import object (IMPORTOBJECT/QUICKLOAD) is not ported yet."));
    assert!(source.contains("quickload::pick_import_object"));
    assert!(source.contains("select_and_generate_icon_library"));
    assert!(source.contains("IconLibrary::load_modtool_caches"));
    assert!(source.contains("IconLibrary::new()"));
    let not_ported_calls: Vec<&str> = source
        .lines()
        .filter(|line| line.contains("not_ported(\""))
        .collect();
    assert_eq!(not_ported_calls.len(), 3, "{not_ported_calls:?}");
    assert!(
        not_ported_calls
            .iter()
            .all(|line| line.contains("session set") || line.contains("Add Enbesan")),
        "{not_ported_calls:?}"
    );
}

/// `WMDRAW` (76740–76770) painting on `$WMPIC`: base `WorldMap.jpg` when
/// `$WMLIST` is empty, polyline + selected-node 4×4 ellipse after waypoints
/// are added, selection changes via `$WMLIST` rows, `LVN_ITEMCHANGED` and
/// `$WMPIC` click, erase restoring the base, and panic-free handling of
/// single points / out-of-range / invalid coordinates.
#[test]
fn worldmap_wmdraw_paints_routes_selection_and_erase() {
    // --- Pure compose helper: empty route = base, invalid/out-of-range rows
    // are skipped/clipped, single point only draws the selection marker.
    let tiny = RgbaImage::from_pixel(32, 32, Rgba([10, 20, 30, 255]));
    assert_eq!(
        compose_worldmap_picture(&tiny, &[], Some(0)).as_raw(),
        tiny.as_raw(),
        "empty route leaves the base untouched"
    );
    let invalid = [RoutePoint::new("abc", "def")];
    assert_eq!(
        compose_worldmap_picture(&tiny, &invalid, Some(0)).as_raw(),
        tiny.as_raw(),
        "unparsable coordinates are skipped"
    );
    let huge = [
        RoutePoint::new("1e300", "-1e300"),
        RoutePoint::new("1e300", "1e300"),
        RoutePoint::new("4", "-4"),
    ];
    let wild = compose_worldmap_picture(&tiny, &huge, Some(99));
    assert_eq!(wild.dimensions(), (32, 32));
    // A single waypoint at picture pixel (40, 40): world coordinates from
    // CALCX/CALCZ, WMDRAW window coordinates (50, 90) = pixel + (10, 50).
    let canvas = RgbaImage::from_pixel(128, 128, Rgba([10, 20, 30, 255]));
    let single = [route_point_from_pixel(MapPixel::new(40, 40)).expect("route point")];
    let one = compose_worldmap_picture(&canvas, &single, Some(0));
    let (world_x, world_z) = single[0].values().expect("route coordinates");
    assert!((world_x - modtool_features::worldmap::calc_x(40.0)).abs() < 1e-6);
    assert!((world_z - modtool_features::worldmap::calc_z(40.0)).abs() < 1e-6);
    let sx = recalc_x(world_x) + f64::from(MAP_PICTURE_OFFSET_X);
    let sy = recalc_z(world_z) + f64::from(MAP_PICTURE_OFFSET_Y);
    assert!(
        (sx - 50.0).abs() < 1e-2 && (sy - 90.0).abs() < 1e-2,
        "{sx},{sy}"
    );
    let mut marker_drawn = false;
    for y in 0..128u32 {
        for x in 0..128u32 {
            let dx = f64::from(x) + 0.5 - sx;
            let dy = f64::from(y) + 0.5 - sy;
            let changed = one.get_pixel(x, y).0 != [10, 20, 30, 255];
            if changed {
                assert!(
                    (dx.hypot(dy) - 2.0).abs() < 1.6,
                    "only the 4x4 selected-node ellipse is painted at ({x},{y})"
                );
                marker_drawn = true;
            }
        }
    }
    assert!(marker_drawn, "selected-node ellipse drawn on the canvas");
    let empty = RgbaImage::new(0, 0);
    assert_eq!(
        compose_worldmap_picture(&empty, &single, Some(0)).dimensions(),
        (0, 0)
    );

    // --- Real editor with the bundled WorldMap.jpg and session data.
    let Some((_temp, texts_dir, layout)) = temp_layout() else {
        return;
    };
    let opts = app_options(&texts_dir, None);
    let mut app =
        WorldMapApp::new_with_layout(opts, layout.clone()).expect("WorldMapApp::new_with_layout");
    app.test_check("$AUTOSAVE", false);

    // Initial load: empty $WMLIST -> base WorldMap.jpg uploaded to $WMPIC.
    let base = app
        .test_base_picture()
        .expect("WorldMap.jpg decoded")
        .clone();
    assert_eq!(base.dimensions(), (1024, 800));
    let painted = app.test_picture_image().expect("initial WMDRAW paint");
    assert_eq!(
        painted.as_raw(),
        base.as_raw(),
        "empty $WMLIST paints the base map only"
    );
    let base_px = base.get_pixel(30, 40).0;
    assert_eq!(
        app.test_form().image_pixel("$WMPIC", 30, 40),
        Some(base_px),
        "control holds the dynamic RGBA bitmap"
    );
    assert!(app.test_picture_erase_count() >= 1);

    // Add two waypoints (picture-relative pixels): polyline between them and
    // the marker for the newly selected second row are painted.
    let first = MapPixel::new(200, 200);
    let second = MapPixel::new(600, 400);
    app.test_add_route_point(first).expect("add first waypoint");
    app.test_add_route_point(second)
        .expect("add second waypoint");
    assert_eq!(app.test_form().listview_count("$WMLIST"), 2);
    assert_eq!(app.test_editor().unwrap().selected_route_point, Some(1));
    assert_eq!(app.test_form().listview_selected("$WMLIST"), Some(1));
    let after_add = app.test_picture_image().expect("painted").clone();
    assert_ne!(
        after_add.as_raw(),
        base.as_raw(),
        "polyline + marker change $WMPIC pixels"
    );
    let (x0, y0) = (
        first.x + MAP_PICTURE_OFFSET_X,
        first.z + MAP_PICTURE_OFFSET_Y,
    );
    let (x1, y1) = (
        second.x + MAP_PICTURE_OFFSET_X,
        second.z + MAP_PICTURE_OFFSET_Y,
    );
    let mut changed = 0usize;
    for y in 0..base.height() {
        for x in 0..base.width() {
            if after_add.get_pixel(x, y) != base.get_pixel(x, y) {
                changed += 1;
            }
        }
    }
    assert!(
        changed > 100,
        "route polyline + marker touch many pixels: {changed}"
    );
    // The route line passes through the midpoint (410, 350).
    let (mx, my) = ((x0 + x1) / 2, (y0 + y1) / 2);
    let mut line_pixels = 0usize;
    let mut sample: Option<(u32, u32)> = None;
    for y in (my - 4)..=(my + 4) {
        for x in (mx - 4)..=(mx + 4) {
            if after_add.get_pixel(x as u32, y as u32) != base.get_pixel(x as u32, y as u32) {
                line_pixels += 1;
                if sample.is_none() {
                    sample = Some((x as u32, y as u32));
                }
            }
        }
    }
    assert!(line_pixels >= 5, "polyline crosses the midpoint box");
    let (px, py) = sample.expect("changed line pixel");
    assert_eq!(
        app.test_form().image_pixel("$WMPIC", px, py),
        Some(after_add.get_pixel(px, py).0),
        "control bitmap matches the painted RGBA image at the line pixel"
    );
    // Far away from the whole route (lower-right corner) the picture is unchanged.
    assert_eq!(after_add.get_pixel(900, 700), base.get_pixel(900, 700));
    assert_eq!(
        app.test_form().image_pixel("$WMPIC", 900, 700),
        Some(base.get_pixel(900, 700).0)
    );

    // Select row 0: the 4x4 ellipse moves from the second waypoint to the first.
    app.test_select_route_row(0);
    assert_eq!(app.test_editor().unwrap().selected_route_point, Some(0));
    assert_eq!(app.test_form().listview_selected("$WMLIST"), Some(0));
    let selected_first = app.test_picture_image().expect("painted").clone();
    let differs_near = |image: &RgbaImage, other: &RgbaImage, cx: i32, cy: i32| -> bool {
        ((cy - 5)..=(cy + 5)).any(|y| {
            ((cx - 5)..=(cx + 5))
                .any(|x| image.get_pixel(x as u32, y as u32) != other.get_pixel(x as u32, y as u32))
        })
    };
    assert!(
        differs_near(&selected_first, &after_add, x0, y0),
        "selected-node ellipse drawn at the first waypoint"
    );
    assert!(
        differs_near(&selected_first, &after_add, x1, y1),
        "ellipse removed from the previously selected second waypoint"
    );

    // LVN_ITEMCHANGED on $WMLIST paints the ellipse for the new list selection.
    let list_id = app
        .test_form()
        .control_id_for_var("$WMLIST")
        .expect("$WMLIST control id");
    let hwnd = app.test_form().hwnd as isize;
    app.test_form().listview_select("$WMLIST", 1);
    app.test_dispatch(UiEvent::Notify {
        window: hwnd,
        id: list_id,
        code: (-101i32) as u32,
    });
    assert_eq!(app.test_editor().unwrap().selected_route_point, Some(1));
    let selected_second = app.test_picture_image().expect("painted").clone();
    assert!(differs_near(&selected_second, &selected_first, x0, y0));
    assert!(differs_near(&selected_second, &selected_first, x1, y1));

    // $WMPIC click arm repaints with erase; WMDRAW(..., 0) does not count as erase.
    let erases_before = app.test_picture_erase_count();
    app.test_click("$WMPIC");
    assert_eq!(app.test_picture_erase_count(), erases_before + 1);
    assert_eq!(
        app.test_picture_image().expect("painted").as_raw(),
        selected_second.as_raw()
    );
    app.test_redraw_picture(false);
    assert_eq!(app.test_picture_erase_count(), erases_before + 1);
    assert_eq!(
        app.test_picture_image().expect("painted").as_raw(),
        selected_second.as_raw(),
        "erase-free WMDRAW(..., 0) repaints the same route image"
    );
    // Erase step keeps the mapped flag slot visibility consistent.
    for slot in app.test_flag_slots() {
        assert_eq!(
            app.test_form().is_visible_var(slot.button_var),
            slot.visible
        );
        assert_eq!(app.test_form().is_visible_var(slot.label_var), slot.visible);
    }

    // $BTCLEAR: WMDRAW(..., 1) with an empty list restores the plain base map.
    app.test_clear_route();
    assert_eq!(app.test_form().listview_count("$WMLIST"), 0);
    assert_eq!(
        app.test_picture_image().expect("painted").as_raw(),
        base.as_raw(),
        "erase with empty $WMLIST restores the base image"
    );

    // Single waypoint: only the selection ellipse is painted (no line).
    app.test_add_route_point(MapPixel::new(300, 300))
        .expect("single waypoint");
    app.test_select_route_row(0);
    let single_image = app.test_picture_image().expect("painted").clone();
    assert_ne!(single_image.as_raw(), base.as_raw());
    assert!(differs_near(
        &single_image,
        &base,
        300 + MAP_PICTURE_OFFSET_X,
        300 + MAP_PICTURE_OFFSET_Y
    ));
    assert_eq!(
        single_image.get_pixel(900, 700),
        base.get_pixel(900, 700),
        "single point paints no polyline elsewhere"
    );

    let _ = app.test_close(false);
    assert_eq!(app.run_loop(), None);
}

/// Cross-editor `LOADOBJECT` handoff: a GUID whose `_tAll` template belongs to
/// a main editor queues the GUID (`app::request_load_guid`) and requests that
/// editor; unknown GUIDs keep the honest "not a session" notice.
#[test]
fn worldmap_cross_editor_guid_handoff_queues_guid_and_switches() {
    let _ = modtool_gui::app::take_pending_load_guid();
    let Some((_temp, texts_dir, layout)) = temp_layout() else {
        return;
    };
    let dir = tempfile::tempdir().expect("tempdir");
    let editor_files = dir.path().join("EditorFiles");
    std::fs::create_dir_all(editor_files.join("_tAll")).expect("_tAll");
    std::fs::write(
        editor_files.join("_tAll/1010262 [Grainfarm].xml"),
        "<ModOps><ModOp GUID=\"1010262\"><Asset><Template>FarmBuilding</Template></Asset></ModOp></ModOps>",
    )
    .expect("_tAll template");
    let mut opts = app_options(&texts_dir, None);
    opts.editor_files = Some(editor_files);
    let mut app =
        WorldMapApp::new_with_layout(opts, layout.clone()).expect("WorldMapApp::new_with_layout");
    app.test_set_import_result("999999999");
    app.test_key(0x78, false); // F9
    assert!(
        app.test_last_notice()
            .is_some_and(|notice| notice.contains("not a session")),
        "{:?}",
        app.test_last_notice()
    );
    app.test_set_import_result("1010262");
    app.test_key(0x78, false); // F9
    assert_eq!(app.run_loop(), Some(EditorKind::Farm));
    assert_eq!(
        modtool_gui::app::take_pending_load_guid().as_deref(),
        Some("1010262")
    );
}
