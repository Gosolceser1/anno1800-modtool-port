//! Native Docklands editor application tests (`F51`, `CREATEDOCKLANDSGUI`).
//!
//! * Fast construction test without loading (`no_load`): combo items,
//!   defaults, trigger radio panel, Updown buddy attachment, `run_loop()`.
//! * Keyboard (`F1`–`F7`, ...) and sidebar editor switches.
//! * One real end-to-end pass over the shipped `EditorFiles/
//!   TradeContractFeature` corpus in an isolated temp workspace/mods root
//!   (the distribution stays read-only): bind, verify every bound widget
//!   group, edit modules/trade levels/waiting time/costs/trigger editor/dock
//!   trigger panel, goods context-menu commands, bonus toggle, language
//!   switch preserving state, `--dump-report`, `$BTTRADERSAVE` round trip,
//!   trigger save/new/delete/restore, trader add/delete/restore, `0Global`
//!   trade-route round trip, export → import round trip, `$BTCLOSE` autosave.

use std::fs;
use std::path::Path;

use modtool_features::docklands::{
    COST_SLOTS, DOCKLAND_MAIN_FILE, DOCKLANDS_TRIGGER_FILE, DocklandsConfig, DocklandsController,
    GOODS_SLOTS, MODULE_COUNT, MODULE_ROWS, TRADE_CONTRACT_FILE, TRADE_TRIGGER_TYPES, TradeLevel,
    TradeRarity, TradeRouteSettings,
};
use modtool_features::translation::GameTextDictionary;
use modtool_gui::app::{EditorKind, LaunchOptions};
use modtool_gui::docklands_app::DocklandsApp;
use modtool_gui::form::Lang;
use modtool_gui::native::UiEvent;
use modtool_gui::resources::Resources;
use modtool_mods::Guid;
use tempfile::tempdir;
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::Controls::UDM_GETBUDDY;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetClassNameW, GetWindow, IsWindow, PostMessageW, SendMessageW, WM_CLOSE,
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

fn config_in(root: &Path) -> DocklandsConfig {
    let resources = Resources::discover(None, None, None, None, None);
    let modtool = resources
        .modtool_dir
        .expect("shipped ModTool_5.5/ModTool distribution");
    let workspace = root.join("workspace");
    DocklandsConfig::new(&modtool)
        .with_source_dir(modtool.join("EditorFiles").join("TradeContractFeature"))
        .with_workspace_dir(&workspace)
        .with_editor_files_dir(workspace.join("EditorFiles"))
        .with_graphics_dir(workspace.join("modgraphics"))
        .with_mods_root(root.join("new_mods"))
}

fn updown_buddy(form: &modtool_gui::native::NativeForm, module: usize, row: usize) -> isize {
    let var = format!("$BTADDMODULES_INC[{module}][{row}]");
    let hwnd = form.hwnd_by_var(&var).unwrap_or_else(|| panic!("{var}"));
    unsafe { SendMessageW(hwnd, UDM_GETBUDDY, 0, 0) }
}

fn u32_value(guid: Guid) -> u32 {
    guid.value()
}

#[test]
fn docklands_editor_initialises_controls_without_loading() {
    let app = DocklandsApp::new(LaunchOptions {
        editor: EditorKind::Docklands,
        no_load: true,
        exit_after_bind: true,
        auto_close_ms: Some(30_000),
        x: Some(140),
        y: Some(90),
        ..LaunchOptions::default()
    })
    .expect("DocklandsApp::new (no_load)");
    assert!(!app.test_is_open());
    // `x` and `y` are both set → the window is positioned at (140, 90);
    // under `MODTOOL_OFFSCREEN_UI=1` every form is parked at (-32000, -32000).
    let mut rect = windows_sys::Win32::Foundation::RECT::default();
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(app.test_form().hwnd, &mut rect)
    };
    let expected_pos = if modtool_gui::native::offscreen_ui_enabled() {
        (-32000, -32000)
    } else {
        (140, 90)
    };
    assert_eq!((rect.left, rect.top), expected_pos);
    assert!(app.test_state().traders.is_empty());
    assert!(app.test_state().triggers.is_empty());
    assert_eq!(app.test_state().costs.slots.len(), COST_SLOTS);

    let form = app.test_form();
    // CREATEDOCKLANDSGUI combo: AlwaysTrue, ImportedGoodAmount,
    // ActiveTradeContracts (+ ExportedGoodAmount appended by UPDATEDOCKLANDS);
    // the initial selection is AlwaysTrue.
    assert_eq!(form.combo_selected("$IPLAYERCOUNTER"), Some(0));
    assert_eq!(form.text("$IPLAYERCOUNTER"), TRADE_TRIGGER_TYPES[0]);
    // $G_BONUS_MOD_DOCKLANDS = 1, $G_DOCKLANDS_AUTOSAVE = 0.
    assert!(form.is_checked("$CBBONUSMODS"));
    assert!(!form.is_checked("$CBAUTOSAVE"));
    // Default backend state is synchronised even without a workspace.
    for module in 0..MODULE_COUNT {
        for row in 0..MODULE_ROWS {
            assert_eq!(form.text(&format!("$ADDMODULES[{module}][{row}]")), "0");
        }
    }
    for row in 0..5 {
        assert_eq!(form.text(&format!("$TRADELEVELS[{row}][0]")), "");
        assert_eq!(form.text(&format!("$TRADELEVELS[{row}][1]")), "");
    }
    assert_eq!(form.text("$IWAITTIME"), "");
    assert_eq!(form.text("$LBTRADER"), "");
    assert_eq!(form.text("$ICONTEXTTEXT"), "");
    assert_eq!(form.text("$ICOUNTERAMOUNT"), "");
    assert_eq!(form.listview_count("$LTRADERLIST"), 0);
    assert_eq!(form.listview_count("$LTRIGGERLIST"), 0);
    for slot in 0..GOODS_SLOTS {
        assert_eq!(form.text(&format!("$BTDOCKLANDTRADERGOODS[{slot}]")), "");
    }
    for slot in 0..COST_SLOTS {
        assert_eq!(form.text(&format!("$COST_AMOUNTS[{slot}]")), "");
        assert_eq!(form.text(&format!("$COST_INGREDIENTSGUID[{slot}]")), "");
    }
    // Trigger editor buttons: AlwaysTrue disables the amount/context widgets
    // (UPDATETRIGGERBUTTONS on the empty editor).
    assert!(!form.is_enabled_var("$ICOUNTERAMOUNT"));
    assert!(!form.is_enabled_var("$LBLAMOUNT"));
    assert!(!form.is_enabled_var("$ICONTEXTTEXT"));
    assert!(!form.is_enabled_var("$LBLGOOD"));
    // Dock trigger panel: AlwaysTrue radio checked, all target widgets
    // disabled (HANDLETRIGGERRADIO($CTRIGGERTRUE)).
    assert!(form.is_checked("$CTRIGGERTRUE"));
    assert!(!form.is_checked("$CTRIGGERPOPULATION"));
    assert!(!form.is_checked("$CTRIGGEROBJECT"));
    assert!(!form.is_checked("$CTRIGGERUNLOCK"));
    assert!(!form.is_enabled_var("$LBLTRIG1"));
    assert!(!form.is_enabled_var("$LBLTRIG2"));
    assert!(!form.is_enabled_var("$BTTRIGGERUNHIDEOBJECT"));
    assert!(!form.is_enabled_var("$BTTRIGGERUNLOCKOBJECT"));
    assert!(!form.is_enabled_var("$ITRIGGERUNHIDEOBJECT"));
    assert!(!form.is_enabled_var("$ITRIGGERUNLOCKOBJECT"));
    assert!(!form.is_enabled_var("$BTTRIGGERUNHIDEPOPULATION"));
    assert!(!form.is_enabled_var("$BTTRIGGERUNLOCKPOPULATION"));
    assert!(!form.is_enabled_var("$ITRIGGERUNHIDEPOPULATION"));
    assert!(!form.is_enabled_var("$ITRIGGERUNLOCKPOPULATION"));

    // The 30 F51 Updown specs have no parent; DocklandsApp attached every
    // spin control to its $ADDMODULES[m][r] buddy (UDM_SETBUDDY).
    for module in 0..MODULE_COUNT {
        for row in 0..MODULE_ROWS {
            let buddy = form
                .hwnd_by_var(&format!("$ADDMODULES[{module}][{row}]"))
                .expect("buddy input");
            assert_eq!(
                updown_buddy(form, module, row),
                buddy as isize,
                "buddy of $BTADDMODULES_INC[{module}][{row}]"
            );
        }
    }

    // Default configuration points at the shipped source and keeps the
    // scratch workspace outside ModTool/Temp.
    let config = app.test_config();
    assert!(config.source_dir.ends_with("TradeContractFeature"));
    assert!(config.source_dir.join(DOCKLAND_MAIN_FILE).is_file());
    assert!(config.workspace_dir.ends_with("docklands_workspace"));
    assert!(
        !config
            .workspace_dir
            .starts_with(config.source_dir.parent().unwrap().parent().unwrap())
    );

    let mut app = app;
    assert_eq!(
        app.run_loop(),
        None,
        "exit_after_bind with no workspace returns no next editor"
    );
    assert!(!app.test_is_open());
}

#[test]
fn docklands_keyboard_and_sidebar_request_editors() {
    let make = || {
        DocklandsApp::new(LaunchOptions {
            editor: EditorKind::Docklands,
            no_load: true,
            exit_after_bind: true,
            auto_close_ms: Some(30_000),
            ..LaunchOptions::default()
        })
        .expect("DocklandsApp::new (no_load)")
    };
    let key_cases = [
        (0x70u32, EditorKind::Product),
        (0x71, EditorKind::Farm),
        (0x72, EditorKind::Factory),
        (0x73, EditorKind::Item),
        (0x74, EditorKind::Vehicle),
        (0x75, EditorKind::Public),
    ];
    for (vk, expected) in key_cases {
        let mut app = make();
        app.test_dispatch(UiEvent::Key {
            vk,
            ctrl: false,
            window: 0,
        });
        assert_eq!(app.run_loop(), Some(expected), "vk 0x{vk:02X}");
    }
    let click_cases = [
        ("$DEFPRODUCT", EditorKind::Product),
        ("$DEFFARM", EditorKind::Farm),
        ("$DEFFACTORY", EditorKind::Factory),
        ("$DEFITEM", EditorKind::Item),
        ("$DEFVEHICLE", EditorKind::Vehicle),
        ("$DEFPUBLIC", EditorKind::Public),
        ("$DEFRESEARCH", EditorKind::Research),
    ];
    for (var, expected) in click_cases {
        let mut app = make();
        app.test_click(var);
        assert_eq!(app.run_loop(), Some(expected), "{var}");
    }
    // $DEFDOCKLANDS is the current editor: a no-op.
    let mut app = make();
    app.test_click("$DEFDOCKLANDS");
    assert_eq!(app.test_next_editor(), None);
    assert_eq!(app.run_loop(), None);

    // F7 toggles the language (port convention) and rebuilds the form.
    let mut app = make();
    app.test_dispatch(UiEvent::Key {
        vk: 0x76,
        ctrl: false,
        window: 0,
    });
    assert_eq!(app.test_form().text("$LABEL21"), "Händler");
    app.test_dispatch(UiEvent::Key {
        vk: 0x76,
        ctrl: false,
        window: 0,
    });
    assert_eq!(app.test_form().text("$LABEL21"), "Traders");
    assert_eq!(app.run_loop(), None);

    // F9/Ctrl+O route through quickload::pick_import_object; with no working
    // set loaded (`--no-load`), a picked GUID reports the honest "not
    // available" notice (F8 opens the native XML search dialog, covered by
    // `docklands_xml_search_dialog_opens_and_selects_matching_rows`).
    for (vk, ctrl) in [(0x78u32, false), (0x4F, true)] {
        let mut app = make();
        app.test_suppress_dialogs();
        app.test_set_import_result("131819");
        app.test_dispatch(UiEvent::Key {
            vk,
            ctrl,
            window: 0,
        });
        let message = app.test_last_message().expect("import notice");
        assert!(
            message.contains("not available in the Docklands editor"),
            "{message}"
        );
        assert!(!message.contains("not ported"), "{message}");
    }
    // F10 / Ctrl+S open the export name prompt.
    for (vk, ctrl) in [(0x79u32, false), (0x53, true)] {
        let mut app = make();
        app.test_dispatch(UiEvent::Key {
            vk,
            ctrl,
            window: 0,
        });
        assert!(app.test_prompt_active(), "vk 0x{vk:02X} export prompt");
        assert!(app.test_prompt_cancel());
    }
    // Help buttons use the original anchors (#docklands, #trigger) and open
    // the in-process native help panel (`html_ui::HtmlPanel`, INFOBOX).
    let mut app = make();
    app.test_suppress_dialogs();
    app.test_click("$BTHELPDOCKLANDS");
    {
        let panel = app.test_help_panel().expect("help panel opened");
        assert!(panel.is_visible());
        assert_eq!(panel.current_tag(), "#docklands");
        assert!(!panel.content_text().is_empty());
    }
    app.test_click("$BTHELPTRIGGER");
    {
        let panel = app.test_help_panel().expect("help panel reused");
        assert_eq!(panel.current_tag(), "#trigger");
    }
    // Esc closes the panel (event consumed) and destroys its window.
    let panel_hwnd = app.test_help_panel().unwrap().hwnd();
    app.test_dispatch(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: 0,
    });
    assert!(app.test_help_panel().is_none());
    assert_eq!(unsafe { IsWindow(panel_hwnd) }, 0);
    // Reopen, F7 closes it; the next help click creates a German panel.
    app.test_click("$BTHELPDOCKLANDS");
    assert!(app.test_help_panel().is_some());
    app.test_switch_language();
    assert!(app.test_help_panel().is_none());
    app.test_click("$BTHELPDOCKLANDS");
    let exit_id = {
        let panel = app
            .test_help_panel()
            .expect("help panel reopened after language switch");
        assert_eq!(panel.lang, Lang::German);
        assert_eq!(panel.form.text("$LBHTMLTOP"), "Hilfe");
        assert_eq!(panel.current_tag(), "#docklands");
        panel.form.control_id_for_var("$IDBUTTON_EXIT").unwrap()
    };
    let panel_hwnd = app.test_help_panel().unwrap().hwnd() as isize;
    app.test_dispatch(UiEvent::Command {
        window: panel_hwnd,
        id: exit_id,
        code: 0,
    });
    assert!(app.test_help_panel().is_none());
    assert_eq!(app.run_loop(), None);
}

#[test]
fn docklands_xml_search_dialog_opens_and_selects_matching_rows() {
    // Blocking F8 path: the owned FILTERXML dialog opens and cancels via
    // WM_CLOSE from a helper thread; F8 no longer reports a not-ported notice.
    let mut app = DocklandsApp::new(LaunchOptions {
        editor: EditorKind::Docklands,
        no_load: true,
        exit_after_bind: true,
        auto_close_ms: Some(30_000),
        ..LaunchOptions::default()
    })
    .expect("DocklandsApp::new (no_load)");
    app.test_suppress_dialogs();
    let parent = app.test_form().hwnd as isize;
    let handle = std::thread::spawn(move || {
        let dialog = wait_modal_dialog(parent as HWND);
        unsafe {
            PostMessageW(dialog, WM_CLOSE, 0, 0);
        }
    });
    app.test_dispatch(UiEvent::Key {
        vk: 0x77,
        ctrl: false,
        window: 0,
    });
    handle.join().unwrap();
    assert_eq!(
        app.test_last_message(),
        None,
        "F8 no longer shows a not-ported notice"
    );
    assert!(find_owned_dialog(parent as HWND).is_none());
    let resources = Resources::discover(None, None, None, None, None);
    let presets = modtool_gui::settings_ui::settings_app_root(&resources)
        .join("filterxml")
        .join("filter_all.txt");
    assert!(presets.is_file(), "presets seeded at {}", presets.display());
    assert_eq!(app.run_loop(), None);

    // Search result GUIDs select a matching trader or trigger row; other
    // GUIDs are reported honestly.
    let dir = tempdir().expect("tempdir");
    let config = config_in(dir.path()).with_bonus_mod_docklands(false);
    let opts = LaunchOptions {
        editor: EditorKind::Docklands,
        lang: Lang::English,
        no_load: false,
        ..LaunchOptions::default()
    };
    let mut app = DocklandsApp::test_new_with_config(opts, config).expect("DocklandsApp::new");
    app.test_suppress_dialogs();
    let traders = app.test_state().traders.clone();
    assert!(traders.len() >= 2, "bundled Docklands traders");
    let target = traders[1].guid;
    app.test_load_search_result(&target.to_string());
    assert_eq!(app.test_state().selected_trader, Some(1));
    assert!(app.test_status().unwrap_or("").contains("trader"));
    if let Some(trigger) = app.test_state().triggers.first() {
        let trigger_guid = trigger.guid;
        app.test_load_search_result(&trigger_guid.to_string());
        assert_eq!(app.test_state().selected_trigger, Some(0));
    }
    app.test_load_search_result("999999999");
    let message = app.test_last_message().expect("honest notice");
    assert!(
        message.contains("not available in the Docklands editor"),
        "{message}"
    );
}

#[test]
fn docklands_auto_save_exports_without_prompts() {
    let dir = tempdir().expect("tempdir");
    let config = config_in(dir.path()).with_bonus_mod_docklands(false);
    let override_root = dir.path().join("auto_mods");
    let opts = LaunchOptions {
        editor: EditorKind::Docklands,
        lang: Lang::English,
        auto_save: Some(override_root.clone()),
        ..LaunchOptions::default()
    };
    let mut app = DocklandsApp::test_new_with_config(opts, config).expect("DocklandsApp::new");
    app.test_suppress_dialogs();
    assert_eq!(app.test_config().mods_root, override_root);
    // $BTEXPORT bypasses the mod-name prompt, the overwrite question and the
    // confirmation box when opts.auto_save is set.
    app.test_click("$BTEXPORT");
    assert!(!app.test_prompt_active());
    assert_eq!(app.test_last_message(), None, "no modal success box");
    let status = app.test_export_status().expect("export status").to_owned();
    assert!(status.contains("export_ok: true"), "{status}");
    assert!(status.contains("export_mod: dock_docklands"), "{status}");
    let assets = override_root
        .join("_dock_docklands")
        .join("data")
        .join("config")
        .join("export")
        .join("main")
        .join("asset")
        .join("assets.xml");
    assert!(assets.is_file(), "{}", assets.display());
    assert!(
        override_root
            .join("_dock_docklands")
            .join("modtool.tag")
            .is_file()
    );
    // A second export overwrites without asking.
    app.test_click("$BTEXPORT");
    assert!(!app.test_prompt_active());
    assert_eq!(app.test_last_message(), None);
    assert!(
        app.test_export_status()
            .unwrap()
            .contains("export_ok: true")
    );
}

#[test]
fn docklands_editor_bind_edit_save_export_roundtrip() {
    let dir = tempdir().expect("tempdir");
    let config = config_in(dir.path());
    let workspace = config.workspace_dir.clone();
    let mods_root = config.mods_root.clone();
    let report_path = dir.path().join("docklands-report.txt");
    let opts = LaunchOptions {
        editor: EditorKind::Docklands,
        lang: Lang::English,
        exit_after_bind: true,
        dump_report: Some(report_path.clone()),
        auto_close_ms: Some(120_000),
        ..LaunchOptions::default()
    };
    let mut app =
        DocklandsApp::test_new_with_config(opts, config.clone()).expect("DocklandsApp::new");
    app.test_suppress_dialogs();
    assert!(app.test_is_open(), "workspace opened synchronously");
    assert_eq!(app.test_config().source_dir, config.source_dir);

    // ------------------------------------------------------------------
    // A. Initial bind (bonus source: 9 traders, 37 trigger definitions)
    // ------------------------------------------------------------------
    let state = app.test_state().clone();
    assert_eq!(state.traders.len(), 9, "bonus source traders");
    assert_eq!(state.triggers.len(), 37);
    assert_eq!(state.selected_trader, Some(0));
    assert_eq!(state.transfer_time_text, "20:00");
    assert_eq!(state.costs.slots.len(), COST_SLOTS);
    assert!(!state.goods.is_empty());

    let form = app.test_form();
    // Trader list rows Name | GUID | Desc and selection.
    assert_eq!(form.listview_count("$LTRADERLIST"), 9);
    assert_eq!(form.listview_selected("$LTRADERLIST"), Some(0));
    for (index, row) in state.traders.iter().enumerate() {
        assert_eq!(form.listview_cell("$LTRADERLIST", index, 0), row.name);
        assert_eq!(
            form.listview_cell("$LTRADERLIST", index, 1),
            row.guid.to_string()
        );
        assert_eq!(form.listview_cell("$LTRADERLIST", index, 2), row.desc);
    }
    let bonus_index = state
        .traders
        .iter()
        .position(|row| row.guid.value() == 1_610_000_000)
        .expect("bonus trader 1610000000");
    assert_eq!(state.traders[bonus_index].name, "Pogobuckels Kramladen");
    assert_eq!(
        state.traders[bonus_index].desc_text,
        "Alles für den modernen Großstadtmenschen."
    );
    assert_eq!(
        app.test_form().text("$LBTRADER"),
        state.trader_display.as_ref().unwrap().name
    );
    let first_trader_name = state.trader_display.as_ref().unwrap().name.clone();

    // Trigger list rows Name | GUID and selection.
    assert_eq!(form.listview_count("$LTRIGGERLIST"), 37);
    for (index, row) in state.triggers.iter().enumerate() {
        assert_eq!(form.listview_cell("$LTRIGGERLIST", index, 0), row.name);
        assert_eq!(
            form.listview_cell("$LTRIGGERLIST", index, 1),
            row.guid.to_string()
        );
    }
    // Trigger editor widgets.
    let editor = &state.trigger_editor;
    let type_index = TRADE_TRIGGER_TYPES
        .iter()
        .position(|name| *name == editor.type_name);
    if let Some(index) = type_index {
        assert_eq!(form.combo_selected("$IPLAYERCOUNTER"), Some(index));
    }
    assert_eq!(form.text("$ICOUNTERAMOUNT"), editor.amount);
    assert_eq!(form.text("$ICONTEXT"), editor.context);
    assert_eq!(form.text("$ICONTEXTTEXT"), editor.context_text);
    assert_eq!(
        form.is_enabled_var("$ICOUNTERAMOUNT"),
        editor.amount_enabled
    );
    assert_eq!(form.is_enabled_var("$LBLAMOUNT"), editor.amount_enabled);
    assert_eq!(form.is_enabled_var("$ICONTEXTTEXT"), editor.context_enabled);
    assert_eq!(form.is_enabled_var("$LBLGOOD"), editor.good_label_enabled);
    assert!(
        !editor.type_name.is_empty(),
        "first trigger definition loaded or AlwaysTrue default"
    );

    // Module grid 6 x 5 and trade upgrades 5 x 2.
    for (module, rows) in state.modules.values.iter().enumerate() {
        for (row, value) in rows.iter().enumerate() {
            assert_eq!(
                form.text(&format!("$ADDMODULES[{module}][{row}]")),
                value.to_string(),
                "module {module} row {row}"
            );
            assert_eq!(
                updown_buddy(form, module, row),
                form.hwnd_by_var(&format!("$ADDMODULES[{module}][{row}]"))
                    .unwrap() as isize
            );
        }
    }
    assert_eq!(state.modules.base_limit(1), 5, "Storage base limit");
    assert_eq!(state.modules.base_limit(5), 2, "Item base limit");
    assert_eq!(form.text("$ADDMODULES[1][4]"), "5");
    assert_eq!(form.text("$ADDMODULES[5][4]"), "2");
    for (row, upgrade) in state.trade_upgrades.rows.iter().enumerate() {
        assert_eq!(
            form.text(&format!("$TRADELEVELS[{row}][0]")),
            upgrade.factor.clone().unwrap_or_default()
        );
        assert_eq!(
            form.text(&format!("$TRADELEVELS[{row}][1]")),
            upgrade.needed_amount.clone().unwrap_or_default()
        );
    }
    assert_eq!(
        state
            .trade_upgrades
            .get(TradeRarity::Common)
            .maximum_allowed_goods
            .as_deref(),
        Some("-1")
    );
    assert_eq!(
        state
            .trade_upgrades
            .get(TradeRarity::Legendary)
            .needed_amount
            .as_deref(),
        Some("7000")
    );
    assert_eq!(form.text("$TRADELEVELS[0][1]"), "7000");
    // `$TRADELEVELS[$T][$Z]` only has the two inputs Factor | NeededAmount
    // (columns 0/1); Common has no NeededAmount (`MaximumAllowedGoods = -1`
    // is kept in backend state but has no F51 widget).
    assert_eq!(form.text("$TRADELEVELS[4][1]"), "");

    // Waiting time and cost editor.
    assert_eq!(form.text("$IWAITTIME"), "20:00");
    for (slot, cost) in state.costs.slots.iter().enumerate() {
        assert_eq!(
            form.text(&format!("$COST_AMOUNTS[{slot}]")),
            cost.amount
                .map(|value| value.to_string())
                .unwrap_or_default()
        );
        assert_eq!(
            form.text(&format!("$COST_INGREDIENTSGUID[{slot}]")),
            cost.ingredient
                .map(|guid| guid.to_string())
                .unwrap_or_default()
        );
    }
    assert_eq!(state.costs.slots[0].amount, Some(25000));
    assert_eq!(
        state.costs.slots[0].ingredient.map(u32_value),
        Some(1_010_017)
    );
    assert_eq!(state.costs.slots[1].amount, Some(20));
    assert_eq!(state.costs.slots[2].amount, Some(60));
    assert_eq!(state.costs.slots[3].amount, Some(50));
    assert_eq!(state.costs.slots[4].amount, Some(30));
    assert_eq!(
        state.costs.slots[5].ingredient.map(u32_value),
        Some(1_010_202)
    );
    assert_eq!(state.costs.slots[5].amount, None);

    // Goods grid: 20 buttons with `good|level|unlock` captions and selector
    // strips driven by state.selector.
    for slot in 0..GOODS_SLOTS {
        let expected = state
            .goods
            .get(slot)
            .map(|entry| format!("{}|{}|{}", entry.good, entry.level.as_str(), entry.unlock))
            .unwrap_or_default();
        assert_eq!(
            form.text(&format!("$BTDOCKLANDTRADERGOODS[{slot}]")),
            expected,
            "goods slot {slot}"
        );
    }
    // Dock trigger panel: RESTOREDOCKLANDS sets the default population state
    // (population 15000002, unhide amount 1, unlock amount 250) and refresh
    // reads the shipped DocklandsTrigger.xml.
    let trigger = state.trigger_state;
    assert_eq!(
        trigger.mode,
        modtool_features::triggers::TriggerMode::Population
    );
    assert_eq!(
        trigger.unhide_population.guid.map(u32_value),
        Some(15_000_002)
    );
    assert_eq!(trigger.unhide_population.amount, Some(1));
    assert_eq!(
        trigger.unlock_population.guid.map(u32_value),
        Some(15_000_002)
    );
    assert_eq!(trigger.unlock_population.amount, Some(250));
    assert!(form.is_checked("$CTRIGGERPOPULATION"));
    assert!(!form.is_checked("$CTRIGGERTRUE"));
    assert!(!form.is_checked("$CTRIGGEROBJECT"));
    assert!(!form.is_checked("$CTRIGGERUNLOCK"));
    assert!(form.is_enabled_var("$LBLTRIG1"));
    assert!(form.is_enabled_var("$LBLTRIG2"));
    assert!(form.is_visible_var("$BTTRIGGERUNHIDEPOPULATION"));
    assert!(form.is_enabled_var("$BTTRIGGERUNHIDEPOPULATION"));
    assert!(!form.is_visible_var("$BTTRIGGERUNHIDEOBJECT"));
    assert!(!form.is_visible_var("$ITRIGGERUNHIDEOBJECT"));
    assert_eq!(form.text("$ITRIGGERUNHIDEPOPULATIONGUID"), "15000002");
    assert_eq!(form.text("$ITRIGGERUNLOCKPOPULATIONGUID"), "15000002");
    assert_eq!(form.text("$ITRIGGERUNHIDEPOPULATION"), "1");
    assert_eq!(form.text("$ITRIGGERUNLOCKPOPULATION"), "250");
    assert_eq!(form.text("$BTTRIGGERUNHIDEPOPULATION"), "Artisans");
    assert_eq!(form.text("$BTTRIGGERUNLOCKPOPULATION"), "Artisans");

    // Trader switching: $BTTRADEUPDATE uses the ListView selection; the
    // bonus trader row binds the header label and its goods grid.
    app.test_form().listview_select("$LTRADERLIST", bonus_index);
    app.test_click("$BTTRADEUPDATE");
    assert_eq!(app.test_state().selected_trader, Some(bonus_index));
    assert_eq!(app.test_form().text("$LBTRADER"), "Pogobuckels Kramladen");
    app.test_form().listview_select("$LTRADERLIST", 1);
    app.test_click("$BTTRADEUPDATE");
    assert_eq!(app.test_state().selected_trader, Some(1));
    assert_eq!(
        app.test_form().text("$LBTRADER"),
        app.test_state().trader_display.as_ref().unwrap().name
    );
    // NM_CLICK on the first row (shared notify → $BTTRADEUPDATE).
    assert!(app.test_select_trader(0));
    assert_eq!(app.test_state().selected_trader, Some(0));
    assert_eq!(app.test_form().text("$LBTRADER"), first_trader_name);

    // ------------------------------------------------------------------
    // B. Edits commit into backend state (and the form)
    // ------------------------------------------------------------------
    app.test_commit("$ADDMODULES[0][4]", "7");
    assert_eq!(app.test_state().modules.values[0][4], 7);
    assert_eq!(app.test_state().modules.base_limit(0), 7);
    app.test_commit("$ADDMODULES[1][0]", "3");
    assert_eq!(app.test_state().modules.additional(1, 0), 3);
    app.test_commit("$ADDMODULES[5][3]", "2");
    assert_eq!(app.test_state().modules.additional(5, 3), 2);
    // Invalid/empty module text falls back to 0 like AutoIt Int().
    app.test_commit("$ADDMODULES[2][1]", "abc");
    assert_eq!(app.test_state().modules.values[2][1], 0);
    app.test_commit("$ADDMODULES[2][1]", "4");
    assert_eq!(app.test_state().modules.values[2][1], 4);

    app.test_commit("$TRADELEVELS[4][0]", "1.25");
    app.test_commit("$TRADELEVELS[4][1]", "500");
    assert_eq!(
        app.test_state()
            .trade_upgrades
            .get(TradeRarity::Common)
            .factor
            .as_deref(),
        Some("1.25")
    );
    assert_eq!(
        app.test_state()
            .trade_upgrades
            .get(TradeRarity::Common)
            .needed_amount
            .as_deref(),
        Some("500")
    );
    app.test_commit("$TRADELEVELS[0][0]", "2.5");
    assert_eq!(
        app.test_state()
            .trade_upgrades
            .get(TradeRarity::Legendary)
            .factor
            .as_deref(),
        Some("2.5")
    );

    app.test_commit("$IWAITTIME", "12:30");
    assert_eq!(app.test_state().transfer_time_text, "12:30");

    app.test_commit("$COST_AMOUNTS[0]", "42");
    assert_eq!(app.test_state().costs.slots[0].amount, Some(42));
    app.test_commit("$COST_AMOUNTS[0]", "");
    assert_eq!(app.test_state().costs.slots[0].amount, None);
    app.test_commit("$COST_AMOUNTS[0]", "42");
    app.test_commit("$COST_INGREDIENTSGUID[1]", "1010195");
    assert_eq!(
        app.test_state().costs.slots[1].ingredient.map(u32_value),
        Some(1_010_195)
    );
    assert_eq!(app.test_form().text("$COST_INGREDIENTSGUID[1]"), "1010195");
    app.test_commit("$COST_INGREDIENTSGUID[2]", "0");
    assert_eq!(app.test_state().costs.slots[2].ingredient, None);

    // Cost ingredient picker (CHECKCOSTS → QUICKLOAD("#_pProducts", ...)).
    app.test_click("$COST_INGREDIENTS[2]");
    assert!(app.test_quickload_active());
    assert!(app.test_quickload_accept("1010195"));
    assert_eq!(
        app.test_state().costs.slots[2].ingredient.map(u32_value),
        Some(1_010_195)
    );
    assert_eq!(app.test_form().text("$COST_INGREDIENTSGUID[2]"), "1010195");
    // Cancelling the picker leaves the slot unchanged.
    let before3 = app.test_state().costs.slots[3].ingredient;
    app.test_click("$COST_INGREDIENTS[3]");
    assert!(app.test_quickload_cancel());
    assert_eq!(app.test_state().costs.slots[3].ingredient, before3);

    // Trigger editor: type + amount + context product picker.
    app.test_select_combo("$IPLAYERCOUNTER", 1); // ImportedGoodAmount
    let editor = app.test_state().trigger_editor.clone();
    assert_eq!(editor.type_name, "ImportedGoodAmount");
    assert!(editor.amount_enabled);
    assert!(editor.context_enabled);
    assert!(editor.good_label_enabled);
    assert!(app.test_form().is_enabled_var("$ICOUNTERAMOUNT"));
    assert!(app.test_form().is_enabled_var("$LBLAMOUNT"));
    assert!(app.test_form().is_enabled_var("$ICONTEXTTEXT"));
    assert!(app.test_form().is_enabled_var("$LBLGOOD"));
    app.test_commit("$ICOUNTERAMOUNT", "5");
    assert_eq!(app.test_state().trigger_editor.amount, "5");
    app.test_click("$ICONTEXTTEXT");
    assert!(app.test_quickload_active());
    assert!(app.test_quickload_accept("120008"));
    assert_eq!(app.test_state().trigger_editor.context, "120008");
    assert_eq!(app.test_state().trigger_editor.context_text, "Wood");
    assert_eq!(app.test_form().text("$ICONTEXTTEXT"), "Wood");
    assert_eq!(app.test_form().text("$ICONTEXT"), "120008");
    // Selecting ActiveTradeContracts keeps the amount box enabled but clears
    // the import-good context label.
    app.test_select_combo("$IPLAYERCOUNTER", 2);
    let editor = app.test_state().trigger_editor.clone();
    assert_eq!(editor.type_name, "ActiveTradeContracts");
    assert!(editor.amount_enabled);
    assert!(!editor.context_enabled);
    assert_eq!(editor.context_text, "");
    assert_eq!(app.test_form().text("$ICONTEXTTEXT"), "");
    assert!(!app.test_form().is_enabled_var("$ICONTEXTTEXT"));
    assert!(!app.test_form().is_enabled_var("$LBLGOOD"));
    // Back to ImportedGoodAmount for the save round-trip.
    app.test_select_combo("$IPLAYERCOUNTER", 1);
    assert_eq!(
        app.test_state().trigger_editor.type_name,
        "ImportedGoodAmount"
    );
    assert!(app.test_state().trigger_editor.amount_enabled);

    // Dock trigger panel: radio, bind, population/object target pickers.
    app.test_radio_click("$CTRIGGERPOPULATION");
    let trigger = app.test_state().trigger_state;
    assert_eq!(
        trigger.mode,
        modtool_features::triggers::TriggerMode::Population
    );
    assert!(app.test_form().is_checked("$CTRIGGERPOPULATION"));
    assert!(!app.test_form().is_checked("$CTRIGGERTRUE"));
    assert!(app.test_form().is_enabled_var("$LBLTRIG1"));
    assert!(app.test_form().is_enabled_var("$LBLTRIG2"));
    assert!(app.test_form().is_visible_var("$BTTRIGGERUNHIDEPOPULATION"));
    assert!(app.test_form().is_enabled_var("$BTTRIGGERUNHIDEPOPULATION"));
    assert!(app.test_form().is_enabled_var("$ITRIGGERUNHIDEPOPULATION"));
    assert!(!app.test_form().is_visible_var("$BTTRIGGERUNHIDEOBJECT"));
    assert!(!app.test_form().is_visible_var("$ITRIGGERUNHIDEOBJECT"));
    // Bind toggle switches the button image (state flag).
    assert!(!app.test_trigger_bind());
    app.test_click("$BTTRIGGERBIND");
    assert!(app.test_trigger_bind());
    app.test_click("$BTTRIGGERUNHIDEPOPULATION");
    assert!(app.test_quickload_active());
    assert!(app.test_quickload_accept("15000002"));
    let trigger = app.test_state().trigger_state;
    assert_eq!(
        trigger.unhide_population.guid.map(u32_value),
        Some(15_000_002)
    );
    assert_eq!(trigger.unhide_population.amount, Some(1));
    // $G_BIND_TRIGGERS mirrors the pick into the unlock target.
    assert_eq!(
        trigger.unlock_population.guid.map(u32_value),
        Some(15_000_002)
    );
    assert_eq!(trigger.unlock_population.amount, Some(1));
    assert_eq!(
        app.test_form().text("$ITRIGGERUNHIDEPOPULATIONGUID"),
        "15000002"
    );
    assert_eq!(
        app.test_form().text("$ITRIGGERUNLOCKPOPULATIONGUID"),
        "15000002"
    );
    assert_eq!(app.test_form().text("$ITRIGGERUNHIDEPOPULATION"), "1");
    assert_eq!(
        app.test_form().text("$BTTRIGGERUNHIDEPOPULATION"),
        "Artisans"
    );
    app.test_click("$BTTRIGGERBIND");
    assert!(!app.test_trigger_bind());

    // Objects mode: object widgets shown, population widgets hidden.
    app.test_radio_click("$CTRIGGEROBJECT");
    assert_eq!(
        app.test_state().trigger_state.mode,
        modtool_features::triggers::TriggerMode::Objects
    );
    assert!(app.test_form().is_checked("$CTRIGGEROBJECT"));
    assert!(!app.test_form().is_checked("$CTRIGGERPOPULATION"));
    assert!(app.test_form().is_visible_var("$BTTRIGGERUNHIDEOBJECT"));
    assert!(app.test_form().is_visible_var("$BTTRIGGERUNLOCKOBJECT"));
    assert!(app.test_form().is_visible_var("$ITRIGGERUNHIDEOBJECT"));
    assert!(app.test_form().is_enabled_var("$ITRIGGERUNHIDEOBJECT"));
    assert!(!app.test_form().is_visible_var("$BTTRIGGERUNHIDEPOPULATION"));
    app.test_click("$BTTRIGGERUNLOCKOBJECT");
    assert!(app.test_quickload_active());
    assert!(app.test_quickload_accept("Tattershire Farms->131819"));
    let trigger = app.test_state().trigger_state;
    assert_eq!(trigger.unlock_object.guid.map(u32_value), Some(131_819));
    assert_eq!(trigger.unlock_object.amount, Some(1));
    // The unhide target was empty, so the pick is mirrored there too.
    assert_eq!(trigger.unhide_object.guid.map(u32_value), Some(131_819));
    assert_eq!(trigger.unhide_object.amount, Some(1));
    assert_eq!(
        app.test_form().text("$BTTRIGGERUNLOCKOBJECT"),
        "Tattershire Farms"
    );
    assert_eq!(app.test_form().text("$ITRIGGERUNLOCKOBJECTGUID"), "131819");
    // Unlock mode: object buttons visible, amount inputs hidden.
    app.test_radio_click("$CTRIGGERUNLOCK");
    assert_eq!(
        app.test_state().trigger_state.mode,
        modtool_features::triggers::TriggerMode::Unlock
    );
    assert!(app.test_form().is_visible_var("$BTTRIGGERUNHIDEOBJECT"));
    assert!(!app.test_form().is_visible_var("$ITRIGGERUNHIDEOBJECT"));
    assert!(!app.test_form().is_visible_var("$ITRIGGERUNLOCKOBJECT"));
    // Manual amount edit through the hidden input still commits.
    app.test_radio_click("$CTRIGGEROBJECT");
    app.test_commit("$ITRIGGERUNLOCKOBJECT", "250");
    assert_eq!(
        app.test_state().trigger_state.unlock_object.amount,
        Some(250)
    );
    app.test_commit("$ITRIGGERUNHIDEOBJECTGUID", "131819");
    assert_eq!(
        app.test_state()
            .trigger_state
            .unhide_object
            .guid
            .map(u32_value),
        Some(131_819)
    );

    // Bonus toggle copies the other TradeContractFeature source and refreshes
    // (discards unsaved edits).
    app.test_check("$CBBONUSMODS", false);
    assert!(!app.test_config().bonus_mod_docklands);
    assert_eq!(app.test_state().traders.len(), 8, "normal source traders");
    assert_eq!(app.test_state().traders[0].guid.value(), 131_819);
    assert_eq!(app.test_state().traders[0].name, "Tattershire Farms");
    assert_eq!(app.test_state().goods.len(), 14);
    assert_eq!(app.test_form().listview_count("$LTRADERLIST"), 8);
    assert_eq!(app.test_form().text("$LBTRADER"), "Tattershire Farms");
    assert_eq!(app.test_form().text("$IWAITTIME"), "20:00");
    // The unsaved edit (Export base 7) was discarded by the refresh; the
    // shipped source value 2 is shown again.
    assert_eq!(app.test_form().text("$ADDMODULES[0][4]"), "2");
    assert_eq!(app.test_state().modules.values[0][4], 2);
    // Back to bonus (9 traders), then re-apply the edits needed later.
    app.test_check("$CBBONUSMODS", true);
    assert!(app.test_config().bonus_mod_docklands);
    assert_eq!(app.test_state().traders.len(), 9);
    assert_eq!(app.test_form().listview_count("$LTRADERLIST"), 9);
    app.test_commit("$ADDMODULES[0][4]", "7");
    app.test_commit("$ADDMODULES[1][0]", "3");
    app.test_commit("$TRADELEVELS[4][0]", "1.25");
    app.test_commit("$TRADELEVELS[4][1]", "500");
    app.test_commit("$IWAITTIME", "12:30");
    app.test_commit("$COST_AMOUNTS[0]", "42");
    app.test_commit("$COST_INGREDIENTSGUID[1]", "1010195");
    app.test_select_combo("$IPLAYERCOUNTER", 1);
    app.test_commit("$ICOUNTERAMOUNT", "5");
    app.test_click("$ICONTEXTTEXT");
    assert!(app.test_quickload_accept("120008"));
    app.test_radio_click("$CTRIGGEROBJECT");
    app.test_click("$BTTRIGGERUNLOCKOBJECT");
    assert!(app.test_quickload_accept("Tattershire Farms->131819"));
    assert_eq!(app.test_state().trigger_state.unlock_object.amount, Some(1));

    // ------------------------------------------------------------------
    // C. Language switch preserves unsaved state and relocalizes names
    // ------------------------------------------------------------------
    assert_eq!(app.test_form().text("$ICONTEXTTEXT"), "Wood");
    app.test_switch_language();
    let form = app.test_form();
    assert_eq!(form.text("$LABEL21"), "Händler");
    assert_eq!(form.text("$LABEL22"), "Freischaltungen");
    assert_eq!(form.text("$BTADDNEWTRADER"), "Neuer Händler");
    assert_eq!(form.text("$BTTRADERSAVE"), "Speichern");
    assert_eq!(form.text("$BTCLOSE"), "Schließen");
    assert_eq!(form.text("$BTEXPORT"), "MOD exportieren");
    // Unsaved edits survived the rebuild.
    assert_eq!(app.test_state().modules.values[0][4], 7);
    assert_eq!(app.test_state().modules.values[1][0], 3);
    assert_eq!(form.text("$ADDMODULES[0][4]"), "7");
    assert_eq!(form.text("$TRADELEVELS[4][0]"), "1.25");
    assert_eq!(form.text("$IWAITTIME"), "12:30");
    assert_eq!(app.test_state().costs.slots[0].amount, Some(42));
    assert_eq!(form.text("$COST_AMOUNTS[0]"), "42");
    assert_eq!(
        app.test_state().trigger_editor.context_text,
        "Holz",
        "context label re-localized"
    );
    assert_eq!(form.text("$ICONTEXTTEXT"), "Holz");
    assert_eq!(form.text("$IPLAYERCOUNTER"), "ImportedGoodAmount");
    assert_eq!(
        app.test_state().trigger_state.mode,
        modtool_features::triggers::TriggerMode::Objects
    );
    assert!(form.is_checked("$CTRIGGEROBJECT"));
    assert_eq!(form.text("$BTTRIGGERUNLOCKOBJECT"), "Tattershire Farms");
    assert_eq!(form.listview_count("$LTRADERLIST"), 9);
    // Updown buddies were re-attached on the rebuilt form.
    for module in 0..MODULE_COUNT {
        for row in 0..MODULE_ROWS {
            assert_eq!(
                updown_buddy(form, module, row),
                form.hwnd_by_var(&format!("$ADDMODULES[{module}][{row}]"))
                    .unwrap() as isize
            );
        }
    }
    // Back to English.
    app.test_switch_language();
    let form = app.test_form();
    assert_eq!(form.text("$LABEL21"), "Traders");
    assert_eq!(form.text("$ICONTEXTTEXT"), "Wood");
    assert_eq!(app.test_state().trigger_editor.context_text, "Wood");
    assert_eq!(app.test_state().modules.values[0][4], 7);
    assert_eq!(form.text("$ADDMODULES[0][4]"), "7");

    // ------------------------------------------------------------------
    // D. Goods slot click (CHECKGOODSBUTTONS) and context-menu commands
    // ------------------------------------------------------------------
    let state = app.test_state().clone();
    let (slot, unlock) = state
        .goods
        .slots
        .iter()
        .enumerate()
        .find_map(|(index, entry)| {
            let entry = entry.as_ref()?;
            state
                .triggers
                .iter()
                .position(|row| row.guid == entry.unlock)
                .map(|trigger_index| (index, (trigger_index, entry.unlock)))
        })
        .expect("a goods slot with a shipped unlock trigger");
    let (trigger_index, trigger_guid) = unlock;
    app.test_click(&format!("$BTDOCKLANDTRADERGOODS[{slot}]"));
    assert_eq!(app.test_state().selected_trigger, Some(trigger_index));
    assert!(app.test_state().selector[slot], "clicked slot highlighted");
    assert_eq!(
        app.test_form().listview_selected("$LTRIGGERLIST"),
        Some(trigger_index)
    );
    let trigger_guid_text = trigger_guid.to_string();
    // Select a trigger definition by clicking its row (NM_CLICK → $BTTRIGGERUPDATE).
    assert!(app.test_select_trigger(trigger_index));
    assert_eq!(app.test_state().selected_trigger, Some(trigger_index));
    assert_eq!(
        app.test_form()
            .listview_cell("$LTRIGGERLIST", trigger_index, 1),
        trigger_guid_text
    );

    // Goods context-menu commands decoded from the AutoIt command ids.
    let before_good = app.test_state().goods.get(slot).cloned().unwrap();
    app.test_goods_menu(12400 + slot as u32); // Epic
    let updated = app.test_state().goods.get(slot).cloned().unwrap();
    assert_eq!(updated.level, TradeLevel::Epic);
    assert_eq!(updated.good, before_good.good);
    assert_eq!(updated.unlock, before_good.unlock);
    assert!(
        app.test_form()
            .text(&format!("$BTDOCKLANDTRADERGOODS[{slot}]"))
            .contains("|Epic|")
    );
    // Choose... (10000+slot) opens the product QuickLoad picker.
    app.test_goods_menu(10000 + slot as u32);
    assert!(app.test_quickload_active());
    assert!(app.test_quickload_accept("1010195"));
    let replaced = app.test_state().goods.get(slot).cloned().unwrap();
    assert_eq!(replaced.good.value(), 1_010_195);
    assert_eq!(replaced.level, TradeLevel::Epic);
    // Insert... (10100+slot) on an empty slot adds one good (pick a product
    // GUID that is not yet in the grid; duplicates are rejected).
    let state = app.test_state().clone();
    let goods_before = state.goods.len();
    let empty_slot = state
        .goods
        .slots
        .iter()
        .rposition(|entry| entry.is_none())
        .expect("bonus trader grid has an empty slot");
    let insert_good = [
        1_010_202u32,
        1_010_017,
        1_200_008,
        1_010_253,
        1_010_254,
        1_010_255,
        1_010_196,
    ]
    .into_iter()
    .map(Guid::new)
    .find(|candidate| {
        !state
            .goods
            .slots
            .iter()
            .flatten()
            .any(|entry| entry.good == *candidate)
    })
    .expect("unused product GUID");
    app.test_goods_menu(10100 + empty_slot as u32);
    assert!(app.test_quickload_active());
    assert!(app.test_quickload_accept(&insert_good.to_string()));
    assert_eq!(app.test_state().goods.len(), goods_before + 1);
    // The save/reload compacts goods by trigger group, so the inserted good
    // lands in its group's next free slot instead of necessarily `empty_slot`.
    assert_eq!(
        app.test_state()
            .goods
            .slots
            .iter()
            .flatten()
            .filter(|entry| entry.good == insert_good)
            .count(),
        1
    );
    // Move right (14000+slot) swaps an occupied slot with an occupied right
    // neighbour (an empty neighbour is a no-op, as in the original).
    let grid_before = app.test_state().goods.clone();
    let right_slot = (0..GOODS_SLOTS - 1)
        .find(|index| {
            grid_before.slots[*index].is_some() && grid_before.slots[*index + 1].is_some()
        })
        .expect("two adjacent occupied slots to move");
    let moving = grid_before.slots[right_slot].clone().unwrap();
    let neighbour = grid_before.slots[right_slot + 1].clone();
    app.test_goods_menu(14000 + right_slot as u32);
    let grid_after = app.test_state().goods.clone();
    assert_eq!(grid_after.slots[right_slot + 1], Some(moving.clone()));
    assert_eq!(grid_after.slots[right_slot], neighbour);
    // Move left (13000+slot) swaps the pair back.
    app.test_goods_menu(13000 + (right_slot as u32 + 1));
    let grid_back = app.test_state().goods.clone();
    assert_eq!(grid_back.slots[right_slot], Some(moving));
    assert_eq!(grid_back.slots[right_slot + 1], neighbour);
    let count_before_remove = grid_back.len();
    // Remove a slot other than the edited Epic/Potatoes slot 0, so the later
    // save round trip can still check that good and its level.
    let occupied = (0..GOODS_SLOTS)
        .rev()
        .find(|index| *index != 0 && grid_back.slots[*index].is_some())
        .unwrap();
    let removed_good = grid_back.slots[occupied].clone().unwrap().good;
    app.test_goods_menu(14200 + occupied as u32);
    assert_eq!(app.test_state().goods.len(), count_before_remove - 1);
    assert!(
        !app.test_state()
            .goods
            .slots
            .iter()
            .flatten()
            .any(|entry| entry.good == removed_good)
    );

    // The goods-slot click (CHECKGOODSBUTTONS) selected the slot's trigger
    // (AlwaysTrue), replacing the trigger editor; restore the ImportedGood
    // editor for the report and the later trigger tests.
    app.test_select_combo("$IPLAYERCOUNTER", 1);
    app.test_commit("$ICOUNTERAMOUNT", "5");
    app.test_click("$ICONTEXTTEXT");
    assert!(app.test_quickload_accept("120008"));
    assert_eq!(
        app.test_state().trigger_editor.type_name,
        "ImportedGoodAmount"
    );

    // ------------------------------------------------------------------
    // E. run_loop() writes --dump-report and exits (exit_after_bind)
    // ------------------------------------------------------------------
    assert_eq!(app.run_loop(), None);
    let report = fs::read_to_string(&report_path).expect("report written");
    for expected in [
        "editor: Docklands (Docklands)",
        "form_id: F51",
        "form_function: CREATEDOCKLANDSGUI",
        "inventory_total: 228 controls: 216 skipped_instances: 12 menus: 0 secondary_windows: 1",
        "skipped_detail: 0 Group, 12 runtime ListViewItem rows; native Group controls: 1",
        "workspace_opened: true",
        "main_child_windows: 219",
        "# bound editor state",
        "traders: 9",
        "triggers: 37",
        "selected_trader: Some(0)",
        "trader_display:",
        "goods_count:",
        "transfer_time: 12:30",
        "module: m=0 name=DocklandModuleExport rows=[2, 1, 1, 1, 7]",
        "module: m=1 name=DocklandModuleStorage rows=[3, 2, 2, 2, 5]",
        "trade_level: row=4 rarity=Common factor=Some(\"1.25\") needed_amount=Some(\"500\") maximum_allowed_goods=Some(\"-1\")",
        "cost: slot=0 ingredient=1010017 amount=42",
        "cost: slot=1 ingredient=1010195 amount=20",
        "trigger_editor: type=ImportedGoodAmount amount=\"5\" context=\"120008\" context_text=\"Wood\" amount_enabled=true context_enabled=true good_label_enabled=true",
        "trigger_state: mode=Objects",
        "warnings:",
        "trade_route: max_good_transfer_amount_normal=50",
        "available_mods: 0",
        "trigger_bind: false",
        "auto_export: false",
    ] {
        assert!(
            report.contains(expected),
            "report missing {expected:?}:\n{report}"
        );
    }
    // The report lists every F51 instance in the TSV control list with class
    // names and AutoIt instance ids.
    for (var, class) in [
        ("$BTHELPDOCKLANDS", "Button"),
        ("$BTADDMODULES_INC[0][0]", "msctls_updown32"),
        ("$ADDMODULES[0][0]", "Edit"),
        ("$ICONTEXT", "Edit"),
        ("$LTRADERLIST", "SysListView32"),
        ("$LTRIGGERLIST", "SysListView32"),
        ("$IPLAYERCOUNTER", "ComboBox"),
        ("$BTDOCKLANDTRADERGOODS[19]", "Button"),
    ] {
        let form_ref = app.test_form();
        let id = form_ref
            .control_id_for_var(var)
            .unwrap_or_else(|| panic!("{var} id"));
        let instance = form_ref
            .instance_by_control_id(id)
            .unwrap_or_else(|| panic!("{var} instance"));
        let needle = format!("{instance}\t{var}\tclass={class}\t");
        assert!(
            report.contains(&needle),
            "report missing TSV row {needle:?}"
        );
    }

    // ------------------------------------------------------------------
    // F. $BTTRADERSAVE: SAVEDOCKLANDS + SAVETRADETRADER round trip
    // ------------------------------------------------------------------
    app.test_click("$BTTRADERSAVE");
    let status = app.test_status().expect("status after save");
    assert!(status.starts_with("saved: costs=6"), "{status}");
    assert!(status.contains("trader "), "{status}");
    let main_path = workspace.join(DOCKLAND_MAIN_FILE);
    let trade_path = workspace.join(TRADE_CONTRACT_FILE);
    let trigger_path = workspace.join(DOCKLANDS_TRIGGER_FILE);
    let cache_path = workspace
        .join("EditorFiles")
        .join("_tTriggers")
        .join("601470.xml");
    for path in [&main_path, &trade_path, &trigger_path, &cache_path] {
        assert!(path.is_file(), "{} written by save", path.display());
    }
    let main_xml = fs::read_to_string(&main_path).unwrap();
    let trade_xml = fs::read_to_string(&trade_path).unwrap();
    let trigger_xml = fs::read_to_string(&trigger_path).unwrap();
    assert!(
        main_xml.contains("<Amount>42</Amount>"),
        "cost amount saved"
    );
    assert!(trade_xml.contains("<!--AlwaysTrue-->"));
    assert!(trigger_xml.contains("1400000023") || trigger_xml.contains("1400000024"));
    // Fresh backend controller over the same workspace reads back the saved
    // values (costs, modules, upgrades, transfer time).
    let mut reader = DocklandsController::with_names(
        config_in(dir.path()).with_bonus_mod_docklands(true),
        GameTextDictionary::new(),
    );
    let summary = reader.refresh().expect("refresh saved workspace");
    assert_eq!(summary.trader_count, 9);
    assert_eq!(summary.trigger_count, 37);
    let saved = reader.state();
    assert_eq!(saved.modules.values[0][4], 7, "Export base limit");
    assert_eq!(saved.modules.values[1][0], 3, "Storage Legendary");
    assert_eq!(saved.modules.values[2][1], 1, "Pier Epic (shipped value)");
    assert_eq!(saved.modules.base_limit(1), 5);
    assert_eq!(saved.costs.slots[0].amount, Some(42));
    assert_eq!(
        saved.costs.slots[1].ingredient.map(u32_value),
        Some(1_010_195)
    );
    assert_eq!(
        saved
            .trade_upgrades
            .get(TradeRarity::Common)
            .factor
            .as_deref(),
        Some("1.25")
    );
    assert_eq!(
        saved
            .trade_upgrades
            .get(TradeRarity::Common)
            .needed_amount
            .as_deref(),
        Some("500")
    );
    // Transfer time: the first bonus trader is saved with "12:30" → 750 s;
    // refresh selects it again and reads the saved value back.
    assert_eq!(saved.transfer_time_text, "12:30");
    let first_guid = saved.traders[0].guid;
    let selection = reader.select_trader(first_guid).unwrap();
    assert!(selection.goods_count > 0);
    assert_eq!(reader.state().transfer_time_text, "12:30");
    // Trigger editor edits were saved on the trader trigger groups.
    let goods_text = reader
        .state()
        .goods
        .slots
        .iter()
        .flatten()
        .map(|entry| format!("{}|{}|{}", entry.good, entry.level.as_str(), entry.unlock))
        .collect::<Vec<_>>()
        .join(";");
    assert!(goods_text.contains("|Epic|"), "{goods_text}");
    assert!(goods_text.contains("1010195|"), "{goods_text}");

    // ------------------------------------------------------------------
    // G. Trigger definition editor: select row, save, new, delete, restore
    // ------------------------------------------------------------------
    // Select the first trigger row via a real ListView click.
    assert!(app.test_select_trigger(0));
    let selected_guid = app.test_state().triggers[0].guid;
    app.test_select_combo("$IPLAYERCOUNTER", 1); // ImportedGoodAmount
    app.test_commit("$ICOUNTERAMOUNT", "180");
    app.test_commit("$ICONTEXT", "1010195");
    assert_eq!(app.test_form().text("$ICONTEXTTEXT"), "Potatoes");
    app.test_click("$BTTRIGGERSAVE");
    let status = app.test_status().expect("trigger save status");
    assert!(status.starts_with("trigger saved:"), "{status}");
    assert!(status.contains("type=ImportedGoodAmount"), "{status}");
    // Re-select the row from disk: the saved condition round-trips.
    assert!(app.test_select_trigger(0));
    let editor = app.test_state().trigger_editor.clone();
    assert_eq!(editor.type_name, "ImportedGoodAmount");
    assert_eq!(editor.amount, "180");
    assert_eq!(editor.context, "1010195");
    assert_eq!(editor.context_text, "Potatoes");
    let trigger_file = app
        .test_state()
        .triggers
        .iter()
        .find(|row| row.guid == selected_guid)
        .map(|row| row.path.clone())
        .expect("trigger path");
    let trigger_file_xml = fs::read_to_string(&trigger_file).unwrap();
    assert!(trigger_file_xml.contains("ImportedGoodAmount"));
    assert!(trigger_file_xml.contains("<CounterAmount>180</CounterAmount>"));
    assert!(trigger_file_xml.contains("<Context>1010195</Context>"));

    // New trigger (prompt → SAVENEWTRADETRIGGER), then delete it.
    let triggers_before = app.test_state().triggers.len();
    app.test_click("$BTTRIGGERSAVEAS");
    assert!(app.test_prompt_active());
    assert!(app.test_prompt_accept("My Test Trigger"));
    assert_eq!(app.test_state().triggers.len(), triggers_before + 1);
    assert_eq!(
        app.test_form().listview_count("$LTRIGGERLIST"),
        triggers_before + 1
    );
    // The trigger list is sorted by file name: locate the created trigger by
    // the selection (new_trade_trigger selects it), not by last row.
    let new_index = app
        .test_state()
        .selected_trigger
        .expect("new trigger selected");
    let new_row = app.test_state().triggers[new_index].clone();
    assert!(new_row.path.is_file(), "new trigger file written");
    assert_eq!(
        new_row.name, "my_test_trigger",
        "CLEANSTRING lower-case name"
    );
    assert_eq!(
        app.test_form().listview_cell("$LTRIGGERLIST", new_index, 1),
        new_row.guid.to_string()
    );
    assert_eq!(
        app.test_form().listview_selected("$LTRIGGERLIST"),
        Some(new_index)
    );
    assert!(
        new_row
            .path
            .to_string_lossy()
            .ends_with(&format!("[ImportTrader_{}].xml", new_row.name)),
        "{}",
        new_row.path.display()
    );
    // Cancel path of the prompt does not create a trigger.
    app.test_click("$BTTRIGGERSAVEAS");
    assert!(app.test_prompt_cancel());
    assert_eq!(app.test_state().triggers.len(), triggers_before + 1);
    // Delete the new trigger (BTTRIGGERREMOVE → DELETETRIGGER).
    app.test_click("$BTTRIGGERREMOVE");
    assert_eq!(app.test_state().triggers.len(), triggers_before);
    assert!(!new_row.path.exists(), "deleted trigger file removed");
    assert_eq!(
        app.test_status().unwrap(),
        format!("trigger deleted: {}", new_row.guid)
    );

    // Restore the saved first trigger from source (BTTRIGGERRESTORE).
    assert!(app.test_select_trigger(0));
    app.test_click("$BTTRIGGERRESTORE");
    assert!(app.test_status().unwrap().starts_with("trigger restored:"));
    let restored = app.test_state().trigger_editor.clone();
    assert_ne!(
        (restored.type_name.as_str(), restored.amount.as_str()),
        ("ImportedGoodAmount", "180"),
        "restored trigger condition differs from the edited one"
    );

    // ------------------------------------------------------------------
    // H. Trader add / delete / restore settings
    // ------------------------------------------------------------------
    let traders_before = app.test_state().traders.len();
    app.test_click("$BTADDNEWTRADER");
    assert!(app.test_prompt_active());
    assert!(app.test_prompt_accept("Test Trader|A description for tests"));
    assert_eq!(app.test_state().traders.len(), traders_before + 1);
    assert_eq!(
        app.test_form().listview_count("$LTRADERLIST"),
        traders_before + 1
    );
    let added = app.test_state().traders.last().unwrap().clone();
    assert_eq!(added.name, "Test Trader");
    assert_eq!(added.desc_text, "A description for tests");
    assert_eq!(app.test_state().selected_trader, Some(traders_before));
    let texts_path = workspace
        .join("data")
        .join("config")
        .join("gui")
        .join("texts_german.xml");
    let texts_xml = fs::read_to_string(&texts_path).expect("workspace texts");
    assert!(texts_xml.contains("Test Trader"), "{texts_xml}");
    assert!(texts_xml.contains("A description for tests"));
    // Cancel path of ADDTRADER.
    app.test_click("$BTADDNEWTRADER");
    assert!(app.test_prompt_cancel());
    assert_eq!(app.test_state().traders.len(), traders_before + 1);

    // Delete the new trader (confirmation box recorded).
    app.test_click("$BTDELETETRADER");
    assert_eq!(
        app.test_last_message().as_deref(),
        Some("Really delete this trader?")
    );
    assert_eq!(app.test_state().traders.len(), traders_before);
    assert_eq!(
        app.test_form().listview_count("$LTRADERLIST"),
        traders_before
    );
    let texts_xml = fs::read_to_string(&texts_path).unwrap();
    assert!(!texts_xml.contains("Test Trader"), "{texts_xml}");

    // Restore all settings (confirm → RESTORETRADERS + RESTOREDOCKLANDS +
    // UPDATEDOCKLANDS): edits since the last save are reset to the source.
    app.test_commit("$ADDMODULES[0][4]", "99");
    app.test_click("$BTTRADERRESTORE");
    assert_eq!(
        app.test_last_message().as_deref(),
        Some("Really restore all settings?")
    );
    assert!(app.test_status().unwrap().starts_with("settings restored:"));
    assert_eq!(app.test_state().traders.len(), 9);
    assert_eq!(app.test_state().traders[0].guid.value(), 131_819);
    assert_eq!(
        app.test_state().modules.values[0][4],
        2,
        "source Export limit"
    );
    assert_eq!(app.test_form().text("$ADDMODULES[0][4]"), "2");
    assert_eq!(app.test_state().transfer_time_text, "20:00");
    assert_eq!(app.test_form().text("$IWAITTIME"), "20:00");
    assert_eq!(app.test_state().triggers.len(), 37);
    assert_eq!(app.test_state().costs.slots[0].amount, Some(25000));
    // Restore all triggers (confirm).
    app.test_click("$BTTRIGGERRESTOREALL");
    assert_eq!(
        app.test_last_message().as_deref(),
        Some("Really restore all triggers?")
    );
    assert!(app.test_status().unwrap().starts_with("triggers restored:"));
    assert_eq!(app.test_state().triggers.len(), 37);

    // ------------------------------------------------------------------
    // I. $BTEXPORT → $BTTRADERLOAD round trip (pack / unpack / mod export)
    // ------------------------------------------------------------------
    app.test_commit("$ADDMODULES[0][4]", "7");
    app.test_commit("$COST_AMOUNTS[0]", "42");
    app.test_click("$BTEXPORT");
    assert!(app.test_prompt_active(), "BTEXPORT asks for the mod name");
    assert!(app.test_prompt_accept("Docklands"));
    let export_status = app.test_export_status().expect("export status").to_owned();
    assert!(export_status.contains("export_ok: true"), "{export_status}");
    assert!(
        export_status.contains("export_mod: dock_docklands"),
        "{export_status}"
    );
    assert!(export_status.contains("AUTOINSTALL"), "{export_status}");
    let package_dir = mods_root.join("_dock_docklands");
    let assets_path = package_dir
        .join("data")
        .join("config")
        .join("export")
        .join("main")
        .join("asset")
        .join("assets.xml");
    let tag_path = package_dir.join("modtool.tag");
    assert!(assets_path.is_file(), "{}", assets_path.display());
    assert!(tag_path.is_file(), "{}", tag_path.display());
    assert!(package_dir.join("data").join("config").join("gui").exists());
    let tag = fs::read_to_string(&tag_path).unwrap();
    assert!(tag.contains("Docklands, Trades, Triggers"), "{tag}");
    let packed_assets = fs::read_to_string(&assets_path).unwrap();
    assert!(packed_assets.contains("<ModOps"), "{packed_assets}");
    assert!(packed_assets.contains("601470"));
    assert!(packed_assets.contains("DocklandsTrigger.xml"));
    let confirmation = app.test_last_message().unwrap();
    assert!(
        confirmation.contains("Exported Docklands mod:"),
        "{confirmation}"
    );
    assert!(confirmation.contains("Install MOD?"), "{confirmation}");
    assert!(confirmation.contains("modinfo.json"), "{confirmation}");
    // The exported mod is the only `available_mods` entry (`_dock_docklands`).
    let mods = app.test_state().traders.clone(); // ensure app still alive
    assert_eq!(mods.len(), 9);
    // Overwrite flow: second $BTEXPORT answers "Mod exists. Overwrite?" with
    // yes (dialog suppressed) and exports again.
    app.test_click("$BTEXPORT");
    assert!(app.test_prompt_accept("Docklands"));
    let confirmation = app.test_last_message().unwrap();
    assert!(
        confirmation.contains("Exported Docklands mod:"),
        "{confirmation}"
    );
    assert!(
        app.test_export_status()
            .unwrap()
            .contains("export_ok: true")
    );

    // Change the in-memory state, then import the exported mod: the workspace
    // is replaced by the packed mod and the saved value 7 comes back.
    app.test_commit("$ADDMODULES[0][4]", "3");
    assert_eq!(app.test_state().modules.values[0][4], 3);
    app.test_click("$BTTRADERLOAD");
    assert!(
        app.test_quickchoice_active(),
        "mod chooser lists _dock_docklands"
    );
    assert!(app.test_quickchoice_choose(0));
    assert!(!app.test_quickchoice_active());
    let status = app.test_status().unwrap();
    assert!(status.starts_with("mod imported:"), "{status}");
    assert_eq!(app.test_state().modules.values[0][4], 7);
    assert_eq!(app.test_form().text("$ADDMODULES[0][4]"), "7");
    assert_eq!(app.test_state().costs.slots[0].amount, Some(42));

    // ------------------------------------------------------------------
    // J. Trade-route (`0Global`) settings round trip
    // ------------------------------------------------------------------
    let settings = TradeRouteSettings {
        max_good_transfer_amount_normal: 77,
        max_trade_actions_per_station_normal: 9,
        max_good_transfer_amount_oil: 350,
        max_trade_actions_per_station_oil: 2,
        max_good_transfer_amount_charter: 44,
        harbour_construction_area_radius: 31,
        trader_item_reroll_cost: 6000,
        trader_item_reroll_cost_increase: 2500,
        auto_adjust_ship_cargo: false,
    };
    app.test_set_trade_route(settings.clone());
    let route = app.test_save_trade_route().expect("0Global saved");
    assert_eq!(route.package_dir, mods_root.join("_0Global"));
    assert!(route.assets_path.is_file());
    assert!(route.tag_path.is_file());
    let route_tag = fs::read_to_string(&route.tag_path).unwrap();
    assert!(route_tag.contains("Global Settings"), "{route_tag}");
    let route_assets = fs::read_to_string(&route.assets_path).unwrap();
    assert!(route_assets.contains("<ModOps"), "{route_assets}");
    // Wait: MaxGoodTransferAmountNormal is written as an Override value.
    assert!(route_assets.contains("77"), "{route_assets}");
    app.test_set_trade_route(TradeRouteSettings::default());
    let loaded = app
        .test_load_trade_route()
        .expect("load 0Global")
        .expect("0Global exists");
    assert_eq!(loaded, settings);
    assert_eq!(app.test_trade_route(), &settings);

    // ------------------------------------------------------------------
    // K. $BTCLOSE autosave
    // ------------------------------------------------------------------
    app.test_check("$CBAUTOSAVE", true);
    assert!(app.test_autosave());
    app.test_commit("$ADDMODULES[0][4]", "9");
    app.test_click("$BTCLOSE");
    let status = app.test_status().unwrap();
    assert!(status.starts_with("saved:"), "{status}");
    let mut reader = DocklandsController::with_names(
        config_in(dir.path()).with_bonus_mod_docklands(true),
        GameTextDictionary::new(),
    );
    reader.refresh().expect("refresh after autosave");
    assert_eq!(reader.state().modules.values[0][4], 9);
    // $BTCLOSE after autosave + report rewrite includes the export state.
    app.test_write_report();
    let report = fs::read_to_string(&report_path).unwrap();
    assert!(report.contains("available_mods: 1"), "{report}");
    assert!(report.contains("mod: _dock_docklands"), "{report}");
    assert!(report.contains("# export status"), "{report}");
    assert!(report.contains("export_ok: true"), "{report}");
    assert!(report.contains("# trade route status"), "{report}");
    assert!(report.contains("trade_route_ok: true"), "{report}");
    assert!(report.contains("autosave: true"), "{report}");
    assert!(report.contains("status: saved:"), "{report}");
    assert!(
        report.contains("module: m=0 name=DocklandModuleExport rows=[2, 1, 1, 1, 9]"),
        "{report}"
    );
}

#[test]
fn docklands_import_without_mods_and_empty_trigger_cache_notices() {
    let dir = tempdir().expect("tempdir");
    let config = config_in(dir.path()).with_bonus_mod_docklands(false);
    let opts = LaunchOptions {
        editor: EditorKind::Docklands,
        lang: Lang::English,
        no_load: false,
        ..LaunchOptions::default()
    };
    let mut app = DocklandsApp::test_new_with_config(opts, config).expect("DocklandsApp::new");
    app.test_suppress_dialogs();
    assert_eq!(app.test_state().traders.len(), 8);
    assert_eq!(app.test_state().traders[0].name, "Tattershire Farms");
    // No mods exported yet: $BTTRADERLOAD shows the SEPMODLOAD "No mods found."
    // notice instead of opening the chooser.
    assert!(app.test_state().traders.len() == 8);
    let mods_root = app.test_config().mods_root.clone();
    assert!(
        !mods_root.exists()
            || fs::read_dir(&mods_root)
                .map(|mut d| d.next().is_none())
                .unwrap_or(true)
    );
    app.test_click("$BTTRADERLOAD");
    assert!(!app.test_quickchoice_active());
    assert_eq!(app.test_status(), Some("No mods found."));

    // $BTFINDTRIGGER without a cache: honest note (discovery not ported).
    app.test_click("$BTFINDTRIGGER");
    let message = app.test_last_message().expect("trigger cache notice");
    assert!(
        message.contains("No trigger cache for asset 601470"),
        "{message}"
    );
    assert!(message.contains("not ported"), "{message}");

    // $BTIMPORTTRIGGER opens the QuickLoad picker; accepting a GUID without a
    // cache reports the same honest notice.
    app.test_click("$BTIMPORTTRIGGER");
    assert!(app.test_quickload_active());
    assert!(app.test_quickload_accept("Tattershire Farms->131819"));
    let message = app.test_last_message().expect("import trigger notice");
    assert!(
        message.contains("No trigger cache for asset 131819"),
        "{message}"
    );

    // $BTIMPORTTRIGGER cancel leaves the panel untouched: the default
    // RESTOREDOCKLANDS state (population 15000002, unlock amount 250).
    app.test_click("$BTIMPORTTRIGGER");
    assert!(app.test_quickload_cancel());
    let trigger = app.test_state().trigger_state;
    assert_eq!(
        trigger.mode,
        modtool_features::triggers::TriggerMode::Population
    );
    assert_eq!(
        trigger.unlock_population.guid.map(u32_value),
        Some(15_000_002)
    );
    assert_eq!(trigger.unlock_population.amount, Some(250));
    assert_eq!(app.test_form().text("$ITRIGGERUNLOCKPOPULATION"), "250");

    // Trigger cache present: $COST_BT_SAVE runs SAVEDOCKLANDS (which writes
    // EditorFiles/_tTriggers/601470.xml), then $BTFINDTRIGGER loads the cache
    // state back into the panel (FINDTRIGGERS("601470", 1) cache branch).
    app.test_radio_click("$CTRIGGERPOPULATION");
    app.test_click("$BTTRIGGERUNLOCKPOPULATION");
    assert!(app.test_quickload_active());
    assert!(app.test_quickload_accept("15000002"));
    app.test_click("$COST_BT_SAVE");
    assert!(
        app.test_status().unwrap().starts_with("docklands saved:"),
        "{:?}",
        app.test_status()
    );
    assert!(
        app.test_config()
            .editor_files_dir
            .join("_tTriggers")
            .join("601470.xml")
            .is_file()
    );
    app.test_radio_click("$CTRIGGEROBJECT");
    app.test_click("$BTFINDTRIGGER");
    assert!(
        app.test_status()
            .unwrap()
            .starts_with("trigger cache loaded:"),
        "{:?}",
        app.test_status()
    );
    assert_eq!(
        app.test_state().trigger_state.mode,
        modtool_features::triggers::TriggerMode::Population
    );
    assert_eq!(
        app.test_state()
            .trigger_state
            .unlock_population
            .guid
            .map(u32_value),
        Some(15_000_002)
    );
    assert!(app.test_form().is_checked("$CTRIGGERPOPULATION"));
    assert_eq!(
        app.test_form().text("$ITRIGGERUNLOCKPOPULATIONGUID"),
        "15000002"
    );
    assert_eq!(
        app.test_form().text("$BTTRIGGERUNLOCKPOPULATION"),
        "Artisans"
    );

    // $COST_BT_RESTORE reloads the cost rows from the pristine source file
    // (the port's replacement for the missing _tAll backup) and saves.
    app.test_commit("$COST_AMOUNTS[0]", "1");
    assert_eq!(app.test_state().costs.slots[0].amount, Some(1));
    app.test_click("$COST_BT_RESTORE");
    assert_eq!(app.test_state().costs.slots[0].amount, Some(25000));
    assert_eq!(app.test_form().text("$COST_AMOUNTS[0]"), "25000");
    assert!(app.test_state().costs.slots[0].ingredient.is_some());

    // $DEFIMPORT / F9 / Ctrl+O route through quickload::pick_import_object
    // and apply the chosen GUID via load_search_result_guid.
    let trader_guids: Vec<Guid> = app
        .test_state()
        .traders
        .iter()
        .map(|row| row.guid)
        .collect();
    let current = app.test_state().selected_trader;
    let target_index = (0..trader_guids.len())
        .find(|&index| Some(index) != current)
        .expect("another trader row");
    let target_guid = trader_guids[target_index].to_string();
    app.test_set_import_result(&target_guid);
    app.test_dispatch(UiEvent::Key {
        vk: 0x78, // F9
        ctrl: false,
        window: 0,
    });
    assert_eq!(app.test_state().selected_trader, Some(target_index));
    assert!(
        app.test_status()
            .is_some_and(|status| status.starts_with("asset selected: trader")),
        "{:?}",
        app.test_status()
    );

    let trigger_guid = app.test_state().triggers[0].guid.to_string();
    app.test_set_import_result(&trigger_guid);
    app.test_dispatch(UiEvent::Key {
        vk: 0x4F, // Ctrl+O
        ctrl: true,
        window: 0,
    });
    assert_eq!(app.test_state().selected_trigger, Some(0));
    assert!(
        app.test_status()
            .is_some_and(|status| status.starts_with("asset selected: trigger")),
        "{:?}",
        app.test_status()
    );

    app.test_set_import_result(&target_guid);
    app.test_click("$DEFIMPORT");
    assert_eq!(app.test_state().selected_trader, Some(target_index));

    app.test_set_import_result("999999999");
    app.test_click("$DEFIMPORT");
    let message = app.test_last_message().expect("unknown import notice");
    assert!(
        message.contains("not available in the Docklands editor"),
        "{message}"
    );
    assert!(!message.contains("not ported"), "{message}");

    // Source guard: the import/FilterXml notice went away; only the
    // documented non-ported items (cursor-cache discovery / export notes)
    // remain as plain text, never a `not_ported` helper call.
    let source = include_str!("../src/docklands_app.rs");
    assert!(!source.contains("not_ported("));
    assert!(source.contains("quickload::pick_import_object"));
}

/// Cross-editor `LOADOBJECT` handoff: a GUID whose `_tAll` template belongs to
/// a main editor queues the GUID (`app::request_load_guid`) and requests that
/// editor; unknown GUIDs keep the honest "not available" notice.
#[test]
fn docklands_cross_editor_guid_handoff_queues_guid_and_switches() {
    let _ = modtool_gui::app::take_pending_load_guid();
    let dir = tempdir().expect("tempdir");
    let editor_files = dir.path().join("EditorFiles");
    fs::create_dir_all(editor_files.join("_tAll")).expect("_tAll");
    fs::write(
        editor_files.join("_tAll/1010262 [Grainfarm].xml"),
        "<ModOps><ModOp GUID=\"1010262\"><Asset><Template>FarmBuilding</Template></Asset></ModOp></ModOps>",
    )
    .expect("_tAll template");
    let config = config_in(dir.path()).with_bonus_mod_docklands(false);
    let opts = LaunchOptions {
        editor: EditorKind::Docklands,
        lang: Lang::English,
        editor_files: Some(editor_files),
        ..LaunchOptions::default()
    };
    let mut app = DocklandsApp::test_new_with_config(opts, config).expect("DocklandsApp::new");
    app.test_suppress_dialogs();
    // Unknown GUID: honest notice, no editor switch.
    app.test_load_search_result("999999999");
    assert!(
        app.test_last_message()
            .is_some_and(|message| message.contains("not available in the Docklands editor")),
        "{:?}",
        app.test_last_message()
    );
    assert_eq!(app.test_next_editor(), None);
    // FarmBuilding GUID: handed off to the Farm editor with the queued GUID.
    app.test_load_search_result("1010262");
    assert_eq!(app.test_next_editor(), Some(EditorKind::Farm));
    assert_eq!(app.run_loop(), Some(EditorKind::Farm));
    assert_eq!(
        modtool_gui::app::take_pending_load_guid().as_deref(),
        Some("1010262")
    );
}
