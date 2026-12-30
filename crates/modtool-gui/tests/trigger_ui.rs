//! Tests for the native trigger picker helpers (`src/trigger_ui.rs`): row
//! formatting, the `QUICKCHOICE` trigger chooser (selection/cancel/mapping
//! with sorting/Double-click/Enter/hook), the `TriggerChoiceAdapter` closure
//! bridge with `resolve_triggers`, the trigger import picker and candidate
//! discovery, `FILEDLG` manual XML import, cache candidate restore and the
//! import/find → `TriggerUiSnapshot` helpers. All fixture files live in temp
//! dirs.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use modtool_features::translation::GameTextDictionary;
use modtool_gui::form::{Lang, WindowSpec, translate};
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent};
use modtool_gui::picker_support::{filter_folders, quick_options};
use modtool_gui::pickers::{FileDlgDialog, QuickFromDictDialog};
use modtool_gui::resources::Resources;
use modtool_gui::texts::GameTexts;
use modtool_gui::trigger_output::{
    AssetPoolIndex, FirstCandidate, TriggerCacheStore, TriggerChoiceResolver,
    TriggerDefinitionFile, TriggerFindOutcome, TriggerFindReport, TriggerMatch, TriggerMatchSource,
    TriggerMode, TriggerRole, TriggerState, TriggerTarget, TriggerTargetKind, TriggerTextSource,
    handle_trigger_radio, resolve_triggers, trigger_ui_snapshot,
};
use modtool_gui::trigger_ui::{
    MANUAL_FILE_LABEL, TRIGGER_ALL_BUILDINGS_FILTER, TRIGGER_CHOICE_HEIGHT, TRIGGER_CHOICE_WIDTH,
    TRIGGER_IMPORT_HEIGHT, TRIGGER_IMPORT_WIDTH, TRIGGER_OBJECT_FILTER, TRIGGER_POPULATION_FILTER,
    TRIGGER_TARGET_PICKER_HEIGHT, TRIGGER_TARGET_PICKER_WIDTH, TriggerChoiceAdapter,
    TriggerChooser, TriggerImportCandidate, TriggerImportPickOptions, TriggerImportPicker,
    TriggerImportSelection, TriggerImportSource, apply_find_report, apply_import_outcome,
    choose_trigger_match, choose_trigger_match_for_role, choose_trigger_match_with_hook,
    import_from_candidate, pick_trigger_import_file_with_hook, pick_trigger_import_with_hook,
    pick_trigger_target, trigger_choice_entries, trigger_choice_label, trigger_import_candidates,
    trigger_import_entries, trigger_import_label, trigger_target_entries, trigger_target_filter,
    trigger_target_label, trigger_ui_update,
};
use modtool_mods::Guid;
use tempfile::tempdir;
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetClassNameW, GetWindow, GetWindowRect,
};

const WS_POPUP: u32 = 0x8000_0000;
const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const NM_DBLCLK: i32 = -3;
const LVN_ITEMCHANGED: i32 = -101;

fn g(value: u32) -> Guid {
    Guid::new(value)
}

fn target(guid: u32, amount: Option<u32>) -> TriggerTarget {
    TriggerTarget {
        guid: Some(g(guid)),
        amount,
    }
}

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn make_parent(title: &'static str) -> NativeForm {
    let window = WindowSpec {
        title,
        width: 400,
        height: 300,
        style: WS_POPUP,
        exstyle: 0,
        color_key: 0,
        background: 0x00DA_CFA7,
        function: "TRIGGER_UI_TEST_PARENT",
        source_line: 0,
    };
    NativeForm::create(
        &window,
        &[],
        &[],
        &resources(),
        Lang::English,
        CreateOptions {
            position: Some((40, 40)),
            owner: None,
            manual_guid: false,
            hidden: false,
            initial_text: &[],
            owner_offset: None,
        },
    )
    .expect("parent window")
}

fn owned_dialogs(parent: HWND) -> Vec<HWND> {
    struct Search {
        parent: HWND,
        found: Vec<HWND>,
    }
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> i32 {
        let search = unsafe { &mut *(lparam as *mut Search) };
        if unsafe { GetWindow(hwnd, GW_OWNER) } == search.parent {
            let mut class = [0u16; 64];
            let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
            let name = String::from_utf16_lossy(&class[..len.max(0) as usize]);
            if name == "ModToolNativeGui" {
                search.found.push(hwnd);
            }
        }
        1
    }
    let mut search = Search {
        parent,
        found: Vec::new(),
    };
    unsafe { EnumWindows(Some(callback), &mut search as *mut Search as LPARAM) };
    search.found
}

fn window_rect(hwnd: HWND) -> (i32, i32, i32, i32) {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetWindowRect(hwnd, &mut rect) };
    (
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    )
}

fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dir");
    }
    fs::write(path, content).expect("write fixture");
}

fn load_texts(dir: &Path, entries: &[(&str, &str)]) -> GameTexts {
    let mut xml = String::from("<TextExport><Texts>\n");
    for (guid, text) in entries {
        xml.push_str(&format!(
            "<Text><GUID>{guid}</GUID><Text>{text}</Text></Text>\n"
        ));
    }
    xml.push_str("</Texts></TextExport>");
    let path = dir.join("trigger_ui_texts.xml");
    write_file(&path, &xml);
    GameTexts::load(&path).expect("synthetic texts load")
}

fn match_entry(
    guid: u32,
    trigger_id: Option<u32>,
    name: &str,
    source: TriggerMatchSource,
    unlock: bool,
    unhide: bool,
) -> TriggerMatch {
    TriggerMatch {
        guid: g(guid),
        trigger_id: trigger_id.map(g),
        name: name.to_owned(),
        path: PathBuf::from(format!("{guid} [trigger].xml")),
        source,
        unlock,
        unhide,
    }
}

fn sample_matches() -> Vec<TriggerMatch> {
    vec![
        match_entry(
            1_600_000_101,
            Some(130_251),
            "Zeta Unlock",
            TriggerMatchSource::TriggerDefinition,
            true,
            false,
        ),
        match_entry(
            1_600_000_102,
            Some(130_249),
            "Alpha Unhide",
            TriggerMatchSource::TriggerDefinition,
            false,
            true,
        ),
        match_entry(
            1_500_000_020,
            None,
            "Beta Cached",
            TriggerMatchSource::Cache,
            true,
            true,
        ),
    ]
}

/// Select the dialog row whose entry column equals `entry`, send
/// `LVN_ITEMCHANGED` (enables `$OK`), then press `$OK`. Returns whether the
/// chooser finished.
fn accept_chooser_entry(chooser: &mut TriggerChooser, entry: &str) -> bool {
    let hwnd = chooser.form().hwnd as isize;
    let rows = chooser.form().listview_count("$QPICKLIST2");
    let row = (0..rows)
        .find(|row| chooser.form().listview_cell("$QPICKLIST2", *row, 1) == entry)
        .unwrap_or_else(|| panic!("entry {entry:?} not in chooser"));
    chooser.form().listview_select("$QPICKLIST2", row);
    let list_id = chooser.form().control_id_for_var("$QPICKLIST2").unwrap();
    assert!(!chooser.handle_event(UiEvent::Notify {
        window: hwnd,
        id: list_id,
        code: LVN_ITEMCHANGED as u32,
    }));
    let ok_id = chooser.form().control_id_for_var("$OK").unwrap();
    chooser.handle_event(UiEvent::Command {
        window: hwnd,
        id: ok_id,
        code: 0,
    })
}

/// Same selection sequence as [`accept_chooser_entry`] for the import picker.
fn accept_picker_entry(picker: &mut TriggerImportPicker, entry: &str) -> bool {
    let hwnd = picker.form().hwnd as isize;
    let rows = picker.form().listview_count("$QPICKLIST2");
    let row = (0..rows)
        .find(|row| picker.form().listview_cell("$QPICKLIST2", *row, 1) == entry)
        .unwrap_or_else(|| panic!("entry {entry:?} not in import picker"));
    picker.form().listview_select("$QPICKLIST2", row);
    let list_id = picker.form().control_id_for_var("$QPICKLIST2").unwrap();
    assert!(!picker.handle_event(UiEvent::Notify {
        window: hwnd,
        id: list_id,
        code: LVN_ITEMCHANGED as u32,
    }));
    let ok_id = picker.form().control_id_for_var("$OK").unwrap();
    picker.handle_event(UiEvent::Command {
        window: hwnd,
        id: ok_id,
        code: 0,
    })
}

// ---------------------------------------------------------------------------
// Row formatting
// ---------------------------------------------------------------------------

#[test]
fn trigger_choice_entries_format_names_guids_sources_and_duplicates() {
    let dict = GameTextDictionary::new();
    let unlock = match_entry(
        1_600_000_101,
        Some(130_251),
        "Unlock Def",
        TriggerMatchSource::TriggerDefinition,
        true,
        false,
    );
    assert_eq!(
        trigger_choice_label(&unlock, &dict),
        "Unlock Def — 1600000101 (definition, unlock)"
    );
    let unhide = match_entry(
        1_600_000_102,
        Some(130_249),
        "Unhide Def",
        TriggerMatchSource::TriggerDefinition,
        false,
        true,
    );
    assert_eq!(
        trigger_choice_label(&unhide, &dict),
        "Unhide Def — 1600000102 (definition, unhide)"
    );
    let both = match_entry(
        1_600_000_103,
        Some(130_253),
        "Both Def",
        TriggerMatchSource::TriggerDefinition,
        true,
        true,
    );
    assert_eq!(
        trigger_choice_label(&both, &dict),
        "Both Def — 1600000103 (definition, unlock+unhide)"
    );
    let neither = match_entry(
        1_600_000_104,
        None,
        "Plain",
        TriggerMatchSource::TriggerDefinition,
        false,
        false,
    );
    assert_eq!(
        trigger_choice_label(&neither, &dict),
        "Plain — 1600000104 (definition)"
    );
    let cache = match_entry(
        1_500_000_020,
        None,
        "Cached Object",
        TriggerMatchSource::Cache,
        true,
        true,
    );
    assert_eq!(
        trigger_choice_label(&cache, &dict),
        "Cached Object — 1500000020 (cache, unlock+unhide)"
    );

    // Empty name falls back to the text dictionary, then the GUID.
    let mut translations = GameTextDictionary::new();
    translations.add_text("1600000105", "Translated Trigger");
    let unnamed = match_entry(
        1_600_000_105,
        None,
        "",
        TriggerMatchSource::TriggerDefinition,
        true,
        false,
    );
    assert_eq!(
        trigger_choice_label(&unnamed, &translations),
        "Translated Trigger — 1600000105 (definition, unlock)"
    );
    let unknown = match_entry(
        1_600_000_106,
        None,
        "",
        TriggerMatchSource::TriggerDefinition,
        false,
        true,
    );
    assert_eq!(
        trigger_choice_label(&unknown, &translations),
        "1600000106 — 1600000106 (definition, unhide)"
    );

    // Entries keep match order and make duplicate labels unique.
    let entries = trigger_choice_entries(
        &[unlock.clone(), unhide.clone(), both, unlock.clone(), unlock],
        &dict,
    );
    assert_eq!(
        entries,
        vec![
            "Unlock Def — 1600000101 (definition, unlock)".to_owned(),
            "Unhide Def — 1600000102 (definition, unhide)".to_owned(),
            "Both Def — 1600000103 (definition, unlock+unhide)".to_owned(),
            "Unlock Def — 1600000101 (definition, unlock) (#2)".to_owned(),
            "Unlock Def — 1600000101 (definition, unlock) (#3)".to_owned(),
        ]
    );
    let unique: std::collections::BTreeSet<&String> = entries.iter().collect();
    assert_eq!(unique.len(), entries.len());

    // Import candidate labels: Name — ID (source[, Template]).
    let definition = TriggerImportCandidate {
        trigger_id: "130249".to_owned(),
        name: "Population Unhide".to_owned(),
        path: Some(PathBuf::from("130249 [Population Unhide].xml")),
        source: TriggerImportSource::TriggerDefinition,
        template: Some("ConditionPlayerCounter".to_owned()),
        asset_guids: vec![g(1_500_000_020)],
        trigger_guid: Some(g(1_600_000_201)),
    };
    assert_eq!(
        trigger_import_label(&definition, &dict),
        "Population Unhide — 130249 (definition, ConditionPlayerCounter)"
    );
    let cache_candidate = TriggerImportCandidate {
        trigger_id: "1500000022".to_owned(),
        name: "Cached Object".to_owned(),
        path: Some(PathBuf::from("_tTriggers/1500000022.xml")),
        source: TriggerImportSource::Cache,
        template: None,
        asset_guids: vec![g(1_500_000_022)],
        trigger_guid: None,
    };
    assert_eq!(
        trigger_import_label(&cache_candidate, &dict),
        "Cached Object — 1500000022 (cache)"
    );
    // Empty name → text translation of the numeric ID, else the ID text.
    let caller = TriggerImportCandidate {
        trigger_id: "1600000105".to_owned(),
        name: String::new(),
        path: None,
        source: TriggerImportSource::Caller,
        template: Some("ConditionEvent".to_owned()),
        asset_guids: Vec::new(),
        trigger_guid: Some(g(1_600_000_105)),
    };
    assert_eq!(
        trigger_import_label(&caller, &translations),
        "Translated Trigger — 1600000105 (candidate, ConditionEvent)"
    );
    let unknown_candidate = TriggerImportCandidate {
        trigger_id: "999".to_owned(),
        name: String::new(),
        path: None,
        source: TriggerImportSource::Caller,
        template: None,
        asset_guids: Vec::new(),
        trigger_guid: None,
    };
    assert_eq!(
        trigger_import_label(&unknown_candidate, &translations),
        "999 — 999 (candidate)"
    );
    let import_entries =
        trigger_import_entries(&[definition.clone(), cache_candidate, definition], &dict);
    assert_eq!(import_entries.len(), 3);
    assert!(import_entries[2].ends_with("(#2)"));
    assert_eq!(
        import_entries[0],
        "Population Unhide — 130249 (definition, ConditionPlayerCounter)"
    );
    assert_eq!(import_entries[1], "Cached Object — 1500000022 (cache)");
}

// ---------------------------------------------------------------------------
// Trigger chooser
// ---------------------------------------------------------------------------

#[test]
fn trigger_chooser_dialog_select_cancel_double_click_and_mapping() {
    let resources = resources();
    let parent = make_parent("trigger-ui-chooser");
    let texts = GameTexts::default();
    let matches = sample_matches();
    let entries = trigger_choice_entries(&matches, &texts);

    // Empty matches and single-match short-circuits open no dialog.
    assert_eq!(owned_dialogs(parent.hwnd).len(), 0);
    assert_eq!(
        choose_trigger_match(parent.hwnd, Lang::English, &resources, &[], &texts),
        None
    );
    assert_eq!(
        owned_dialogs(parent.hwnd).len(),
        0,
        "no dialog for empty matches"
    );
    assert_eq!(
        choose_trigger_match(
            parent.hwnd,
            Lang::English,
            &resources,
            &matches[..1],
            &texts
        ),
        Some(0)
    );
    assert_eq!(
        owned_dialogs(parent.hwnd).len(),
        0,
        "no dialog for one match"
    );

    // --- Non-blocking core: select Alpha (match index 1; row sorted second) ---
    let mut chooser = TriggerChooser::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &matches,
        &texts,
        "Multiple triggers found",
        "Select unlock trigger",
    )
    .expect("chooser opens");
    {
        let form = chooser.form();
        assert!(form.is_visible());
        assert_eq!(form.text("$QTITLE0"), "Multiple triggers found");
        assert_eq!(form.text("$QTITLE1"), "Select unlock trigger");
        assert_eq!(form.listview_count("$QPICKLIST2"), 3);
        let (_, _, width, height) = window_rect(form.hwnd);
        assert_eq!(
            (width, height),
            (TRIGGER_CHOICE_WIDTH, TRIGGER_CHOICE_HEIGHT)
        );
    }
    assert_eq!(chooser.entries(), entries.as_slice());
    // Rows are sorted ascending by the formatted label (Alpha, Beta, Zeta).
    let sorted_first = chooser.form().listview_cell("$QPICKLIST2", 0, 1);
    assert_eq!(sorted_first, entries[1], "Alpha label sorts first");
    let done = accept_chooser_entry(&mut chooser, &entries[1]);
    assert!(done);
    assert!(chooser.is_finished());
    assert!(chooser.is_accepted());
    assert_eq!(
        chooser.chosen_index(),
        Some(1),
        "label maps back to match index 1"
    );
    drop(chooser);

    // --- Cancel via Esc, Cancel button and window close ---
    let mut chooser = TriggerChooser::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &matches,
        &texts,
        "T0",
        "T1",
    )
    .unwrap();
    assert!(chooser.handle_event(UiEvent::Key {
        vk: VK_ESCAPE,
        ctrl: false,
        window: 0,
    }));
    assert!(chooser.is_finished());
    assert!(!chooser.is_accepted());
    assert_eq!(chooser.chosen_index(), None);
    drop(chooser);

    let mut chooser = TriggerChooser::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &matches,
        &texts,
        "T0",
        "T1",
    )
    .unwrap();
    let hwnd = chooser.form().hwnd as isize;
    let cancel_id = chooser.form().control_id_for_var("$CANCEL").unwrap();
    assert!(chooser.handle_event(UiEvent::Command {
        window: hwnd,
        id: cancel_id,
        code: 0,
    }));
    assert_eq!(chooser.chosen_index(), None);
    drop(chooser);

    let mut chooser = TriggerChooser::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &matches,
        &texts,
        "T0",
        "T1",
    )
    .unwrap();
    let hwnd = chooser.form().hwnd as isize;
    assert!(chooser.handle_event(UiEvent::Close { window: hwnd }));
    assert_eq!(chooser.chosen_index(), None);
    drop(chooser);

    // --- Double-click accepts the selected row (after OK was enabled) ---
    let mut chooser = TriggerChooser::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &matches,
        &texts,
        "T0",
        "T1",
    )
    .unwrap();
    {
        let form = chooser.form();
        let hwnd = form.hwnd as isize;
        let rows = form.listview_count("$QPICKLIST2");
        let row = (0..rows)
            .find(|row| form.listview_cell("$QPICKLIST2", *row, 1) == entries[2])
            .expect("Beta row");
        form.listview_select("$QPICKLIST2", row);
        let list_id = form.control_id_for_var("$QPICKLIST2").unwrap();
        assert!(!chooser.handle_event(UiEvent::Notify {
            window: hwnd,
            id: list_id,
            code: LVN_ITEMCHANGED as u32,
        }));
        assert!(chooser.handle_event(UiEvent::Notify {
            window: hwnd,
            id: list_id,
            code: NM_DBLCLK as u32,
        }));
    }
    assert_eq!(chooser.chosen_index(), Some(2));
    drop(chooser);

    // --- Enter accepts the selected row after LVN_ITEMCHANGED ---
    let mut chooser = TriggerChooser::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &matches,
        &texts,
        "T0",
        "T1",
    )
    .unwrap();
    {
        let form = chooser.form();
        let hwnd = form.hwnd as isize;
        let rows = form.listview_count("$QPICKLIST2");
        let row = (0..rows)
            .find(|row| form.listview_cell("$QPICKLIST2", *row, 1) == entries[0])
            .expect("Zeta row");
        form.listview_select("$QPICKLIST2", row);
        let list_id = form.control_id_for_var("$QPICKLIST2").unwrap();
        assert!(!chooser.handle_event(UiEvent::Notify {
            window: hwnd,
            id: list_id,
            code: LVN_ITEMCHANGED as u32,
        }));
        assert!(chooser.handle_event(UiEvent::Key {
            vk: VK_RETURN,
            ctrl: false,
            window: 0,
        }));
    }
    assert_eq!(chooser.chosen_index(), Some(0));
    drop(chooser);

    // --- Blocking helper with hook: modal disable, selection, re-enable ---
    let parent_raw = parent.hwnd as isize;
    let disabled_in_hook = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&disabled_in_hook);
    let results = Arc::new(std::sync::Mutex::new(Vec::new()));
    let result_sink = Arc::clone(&results);
    let target_entry = entries[2].clone();
    let mut hook = move |chooser: &mut TriggerChooser| {
        flag.store(
            unsafe { IsWindowEnabled(parent_raw as HWND) == 0 },
            Ordering::SeqCst,
        );
        assert_eq!(chooser.form().text("$QTITLE0"), "Hook Title");
        assert_eq!(chooser.form().text("$QTITLE1"), "Hook Subtitle");
        let done = accept_chooser_entry(chooser, &target_entry);
        result_sink.lock().unwrap().push(done);
    };
    let outcome = choose_trigger_match_with_hook(
        parent.hwnd,
        Lang::English,
        &resources,
        &matches,
        &texts,
        "Hook Title",
        "Hook Subtitle",
        Some(&mut hook),
    );
    assert_eq!(outcome, Some(2));
    assert!(
        disabled_in_hook.load(Ordering::SeqCst),
        "parent disabled while modal"
    );
    assert_eq!(results.lock().unwrap().as_slice(), &[true]);
    assert!(unsafe { IsWindowEnabled(parent.hwnd) != 0 });
    assert_eq!(owned_dialogs(parent.hwnd).len(), 0, "dialog dropped");

    // --- Language texts: German role titles through the blocking helper ---
    let mut cancel_hook = |chooser: &mut TriggerChooser| {
        assert_eq!(chooser.form().text("$QTITLE0"), "Mehrere Trigger gefunden");
        assert_eq!(chooser.form().text("$QTITLE1"), "Unlock-Trigger wählen");
        assert!(chooser.handle_event(UiEvent::Key {
            vk: VK_ESCAPE,
            ctrl: false,
            window: 0,
        }));
    };
    let outcome = choose_trigger_match_with_hook(
        parent.hwnd,
        Lang::German,
        &resources,
        &matches,
        &texts,
        &translate(Lang::German, "Multiple triggers found"),
        &translate(Lang::German, "Select unlock trigger"),
        Some(&mut cancel_hook),
    );
    assert_eq!(outcome, None, "cancel returns None");
    assert!(unsafe { IsWindowEnabled(parent.hwnd) != 0 });
    assert_eq!(owned_dialogs(parent.hwnd).len(), 0);

    let mut unhide_hook = |chooser: &mut TriggerChooser| {
        assert_eq!(chooser.form().text("$QTITLE1"), "Unhide-Trigger wählen");
        assert!(chooser.handle_event(UiEvent::Key {
            vk: VK_ESCAPE,
            ctrl: false,
            window: 0,
        }));
    };
    let outcome = choose_trigger_match_with_hook(
        parent.hwnd,
        Lang::German,
        &resources,
        &matches,
        &texts,
        &translate(Lang::German, "Multiple triggers found"),
        &translate(Lang::German, "Select unhide trigger"),
        Some(&mut unhide_hook),
    );
    assert_eq!(outcome, None);

    // Verify the same titles through a direct German open.
    let chooser_de = TriggerChooser::open(
        parent.hwnd,
        Lang::German,
        &resources,
        &matches,
        &texts,
        &translate(Lang::German, "Multiple triggers found"),
        &translate(Lang::German, "Select unlock trigger"),
    )
    .unwrap();
    assert_eq!(
        chooser_de.form().text("$QTITLE0"),
        "Mehrere Trigger gefunden"
    );
    assert_eq!(chooser_de.form().text("$QTITLE1"), "Unlock-Trigger wählen");
    drop(chooser_de);

    // `choose_trigger_match_for_role` on empty matches still returns None.
    assert_eq!(
        choose_trigger_match_for_role(
            parent.hwnd,
            Lang::German,
            &resources,
            &[],
            &texts,
            TriggerRole::Unhide,
        ),
        None
    );
    assert_eq!(owned_dialogs(parent.hwnd).len(), 0);
}

// ---------------------------------------------------------------------------
// Adapter + resolve_triggers composition
// ---------------------------------------------------------------------------

fn population_definition_xml(
    trigger_guid: u32,
    name: &str,
    container: &str,
    target_asset: u32,
    amount: u32,
) -> String {
    format!(
        "<ModOps>\n<ModOp Type=\"addnextSibling\" GUID=\"130248\">\n<Asset>\n<Template>Trigger</Template>\n<Values>\n<Standard><GUID>{trigger_guid}</GUID><Name>{name}</Name></Standard>\n<Trigger>\n<TriggerCondition><Template>ConditionPlayerCounter</Template><Values><Condition/><ConditionPlayerCounter><PlayerCounter>PopulationByLevel</PlayerCounter><Context>15000002</Context><CounterAmount>{amount}</CounterAmount></ConditionPlayerCounter></Values></TriggerCondition>\n<TriggerActions><Item><TriggerAction><Template>ActionUnlockAsset</Template><Values><Action/><ActionUnlockAsset><{container}><Item><Asset>{target_asset}</Asset></Item></{container}></ActionUnlockAsset></Values></TriggerAction></Item></TriggerActions>\n</Trigger>\n</Values>\n</Asset>\n</ModOp>\n</ModOps>\n"
    )
}

fn make_resolve_fixture(dir: &Path) -> PathBuf {
    let editor_files = dir.join("EditorFiles");
    let trigger_dir = editor_files.join("Trigger");
    write_file(
        &trigger_dir.join("130251 [Unlock A].xml"),
        &population_definition_xml(1_600_000_101, "Unlock A", "UnlockAssets", 601_470, 750),
    );
    write_file(
        &trigger_dir.join("130252 [Unlock B].xml"),
        &population_definition_xml(1_600_000_103, "Unlock B", "UnlockAssets", 601_470, 100),
    );
    write_file(
        &trigger_dir.join("130249 [Unhide Def].xml"),
        &population_definition_xml(1_600_000_102, "Unhide Def", "UnhideAssets", 601_470, 250),
    );
    editor_files
}

#[test]
fn chooser_closure_with_resolve_triggers_and_adapter() {
    let resources = resources();
    let parent = make_parent("trigger-ui-resolve");
    let texts = GameTexts::default();
    let dir = tempdir().expect("tempdir");
    let editor_files = make_resolve_fixture(dir.path());
    let store = TriggerCacheStore::new(&editor_files);
    let pools = AssetPoolIndex::default();
    let target_guid = g(601_470);

    // --- Closure wrapping choose_trigger_match_with_hook selects Unlock B ---
    let seen: Arc<std::sync::Mutex<Vec<Vec<String>>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen_sink = Arc::clone(&seen);
    let parent_raw = parent.hwnd as isize;
    let mut picker = |matches: &[TriggerMatch]| -> Option<usize> {
        seen_sink
            .lock()
            .unwrap()
            .push(matches.iter().map(|item| item.name.clone()).collect());
        // Unlock role has two candidates; Unhide role has one candidate and
        // never reaches the chooser (backend pick_trigger).
        assert_eq!(
            matches.len(),
            2,
            "chooser only for multiple unlock candidates"
        );
        assert!(matches.iter().all(|item| item.unlock && !item.unhide));
        assert!(
            matches
                .iter()
                .all(|item| item.source == TriggerMatchSource::TriggerDefinition)
        );
        let entries = trigger_choice_entries(matches, &texts);
        let wanted = entries[1].clone(); // Unlock B (match index 1)
        let mut hook = |chooser: &mut TriggerChooser| {
            assert!(unsafe { IsWindowEnabled(parent_raw as HWND) == 0 });
            assert_eq!(chooser.form().text("$QTITLE0"), "Multiple triggers found");
            assert_eq!(chooser.form().text("$QTITLE1"), "Select unlock trigger");
            let done = accept_chooser_entry(chooser, &wanted);
            assert!(done);
        };
        choose_trigger_match_with_hook(
            parent_raw as HWND,
            Lang::English,
            &resources,
            matches,
            &texts,
            &translate(Lang::English, "Multiple triggers found"),
            &translate(Lang::English, "Select unlock trigger"),
            Some(&mut hook),
        )
    };
    let mut adapter = TriggerChoiceAdapter::with_texts(&mut picker, &texts);
    let report = resolve_triggers(
        &store,
        &pools,
        target_guid,
        true,
        &TriggerState::default(),
        &mut adapter,
        &texts,
    )
    .expect("resolve with chooser closure");
    assert_eq!(
        seen.lock().unwrap().len(),
        1,
        "only the unlock role had >1 candidate"
    );
    assert_eq!(
        seen.lock().unwrap()[0],
        vec!["Unlock A".to_owned(), "Unlock B".to_owned()]
    );
    assert!(matches!(
        report.outcome,
        TriggerFindOutcome::Resolved { .. }
    ));
    let state = report.state.expect("resolved state");
    assert_eq!(state.mode, TriggerMode::Population);
    // Unlock B (amount 100) imported with mode 0 binds both halves to 100,
    // then the single Unhide Def (amount 250) overrides the unhide half.
    assert_eq!(state.unhide_population, target(15_000_002, Some(250)));
    assert_eq!(state.unlock_population, target(15_000_002, Some(100)));
    assert!(unsafe { IsWindowEnabled(parent.hwnd) != 0 });
    assert_eq!(owned_dialogs(parent.hwnd).len(), 0);
    // The import outcome from the report converts to a UI snapshot.
    let update = apply_find_report(&report, &texts).expect("find report has state");
    assert_eq!(update.state, state);
    assert_eq!(update.snapshot.mode, TriggerMode::Population);
    assert_eq!(update.snapshot.checked_radio, "$CTRIGGERPOPULATION");
    assert_eq!(update.snapshot.unhide_population.amount, "250");
    assert_eq!(update.snapshot.unlock_population.amount, "100");
    assert_eq!(update.snapshot.unlock_population.guid, "15000002");
    let direct = trigger_ui_update(state, &texts);
    assert_eq!(direct, update);
    assert_eq!(direct.snapshot, trigger_ui_snapshot(&state, &texts));

    // --- Cancel (closure returns None) → backend falls back to candidate 0 ---
    let dir2 = tempdir().unwrap();
    let editor_files2 = make_resolve_fixture(dir2.path());
    let store2 = TriggerCacheStore::new(&editor_files2);
    let mut cancel_picker = |_matches: &[TriggerMatch]| -> Option<usize> { None };
    let mut adapter2 = TriggerChoiceAdapter::new(&mut cancel_picker);
    let report = resolve_triggers(
        &store2,
        &pools,
        target_guid,
        true,
        &TriggerState::default(),
        &mut adapter2,
        &texts,
    )
    .unwrap();
    let state = report.state.unwrap();
    // First unlock candidate (Unlock A, 750) binds both halves; unhide 250.
    assert_eq!(state.unhide_population, target(15_000_002, Some(250)));
    assert_eq!(state.unlock_population, target(15_000_002, Some(750)));

    // --- Out-of-range closure result also falls back to candidate 0 ---
    let dir3 = tempdir().unwrap();
    let editor_files3 = make_resolve_fixture(dir3.path());
    let store3 = TriggerCacheStore::new(&editor_files3);
    let mut bad_picker = |_matches: &[TriggerMatch]| -> Option<usize> { Some(99) };
    let mut adapter3 = TriggerChoiceAdapter::new(&mut bad_picker);
    let report = resolve_triggers(
        &store3,
        &pools,
        target_guid,
        true,
        &TriggerState::default(),
        &mut adapter3,
        &texts,
    )
    .unwrap();
    assert_eq!(
        report.state.unwrap().unlock_population,
        target(15_000_002, Some(750))
    );

    // --- Adapter name fallback: GameTexts translation for an unnamed definition ---
    let dir4 = tempdir().unwrap();
    let texts4 = load_texts(dir4.path(), &[("1600000202", "Translated Trigger")]);
    let definition = TriggerDefinitionFile {
        path: dir4.path().join("130260 [Unnamed].xml"),
        trigger_id: Some(g(130_260)),
        trigger_guid: Some(g(1_600_000_202)),
        name: None,
    };
    let observed: Arc<std::sync::Mutex<Vec<TriggerMatch>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let observed_sink = Arc::clone(&observed);
    let mut record = |matches: &[TriggerMatch]| -> Option<usize> {
        observed_sink.lock().unwrap().extend_from_slice(matches);
        Some(0)
    };
    let mut adapter4 = TriggerChoiceAdapter::with_texts(&mut record, &texts4);
    assert_eq!(
        adapter4.choose(TriggerRole::Unhide, std::slice::from_ref(&definition)),
        Some(0)
    );
    let captured = observed.lock().unwrap();
    assert_eq!(captured.len(), 1);
    assert_eq!(captured[0].name, "Translated Trigger");
    assert_eq!(captured[0].guid, g(1_600_000_202));
    assert_eq!(captured[0].trigger_id, Some(g(130_260)));
    assert_eq!(captured[0].source, TriggerMatchSource::TriggerDefinition);
    assert!(captured[0].unhide && !captured[0].unlock);
    assert_eq!(captured[0].path, definition.path);
    // Empty candidates → None without calling the closure.
    let called = Arc::new(AtomicBool::new(false));
    let called_sink = Arc::clone(&called);
    let mut empty_picker = |_matches: &[TriggerMatch]| -> Option<usize> {
        called_sink.store(true, Ordering::SeqCst);
        Some(0)
    };
    let mut adapter5 = TriggerChoiceAdapter::new(&mut empty_picker);
    assert_eq!(adapter5.choose(TriggerRole::Unlock, &[]), None);
    assert!(!called.load(Ordering::SeqCst));
    // FirstCandidate still works through resolve_triggers for comparison.
    let dir5 = tempdir().unwrap();
    let editor_files5 = make_resolve_fixture(dir5.path());
    let store5 = TriggerCacheStore::new(&editor_files5);
    let report = resolve_triggers(
        &store5,
        &pools,
        target_guid,
        true,
        &TriggerState::default(),
        &mut FirstCandidate,
        &texts,
    )
    .unwrap();
    assert_eq!(
        report.state.unwrap().unlock_population,
        target(15_000_002, Some(750))
    );
}

// ---------------------------------------------------------------------------
// Trigger import candidates / picker / manual file
// ---------------------------------------------------------------------------

struct ImportFixture {
    editor_files: PathBuf,
    texts: GameTexts,
    population_file: PathBuf,
    objects_file: PathBuf,
    cache_path: PathBuf,
    cache_state: TriggerState,
    population_trigger_guid: Guid,
    objects_trigger_guid: Guid,
}

fn objects_definition_xml(
    trigger_guid: u32,
    name: &str,
    target_asset: u32,
    unhide: u32,
    unlock: u32,
) -> String {
    format!(
        "<ModOps>\n<ModOp Type=\"addnextSibling\" GUID=\"130248\">\n<Asset>\n<Template>Trigger</Template>\n<Values>\n<Standard><GUID>{trigger_guid}</GUID><Name>{name}</Name></Standard>\n<Trigger>\n<TriggerCondition><Template>ConditionEvent</Template><Values><Condition/><ConditionEvent><ConditionEvent>ObjectBuilt</ConditionEvent><ContextAsset>1010195</ContextAsset><EventCount>{unhide}</EventCount></ConditionEvent></Values></TriggerCondition>\n<TriggerCondition><Template>ConditionEvent</Template><Values><Condition/><ConditionEvent><ConditionEvent>ObjectBuilt</ConditionEvent><ContextAsset>1010195</ContextAsset><EventCount>{unlock}</EventCount></ConditionEvent></Values></TriggerCondition>\n<TriggerActions><Item><TriggerAction><Template>ActionUnlockAsset</Template><Values><Action/><ActionUnlockAsset><UnlockAssets><Item><Asset>{target_asset}</Asset></Item></UnlockAssets></ActionUnlockAsset></Values></TriggerAction></Item></TriggerActions>\n</Trigger>\n</Values>\n</Asset>\n</ModOp>\n</ModOps>\n"
    )
}

fn make_import_fixture(root: &Path) -> ImportFixture {
    let editor_files = root.join("EditorFiles");
    let trigger_dir = editor_files.join("Trigger");
    let texts = load_texts(
        root,
        &[
            ("15000002", "Artisans"),
            ("1010195", "Potatoes"),
            ("1500000022", "Cached Object"),
        ],
    );
    let population_file = trigger_dir.join("130249 [Population Unhide].xml");
    write_file(
        &population_file,
        &population_definition_xml(
            1_600_000_201,
            "MOD Trigger",
            "UnhideAssets",
            1_500_000_020,
            250,
        ),
    );
    let objects_file = trigger_dir.join("130251 [Objects Unlock].xml");
    write_file(
        &objects_file,
        &objects_definition_xml(1_600_000_211, "Objects Trigger", 1_500_000_021, 1, 2),
    );
    // Broken file is listed with its file stem and no template.
    write_file(&trigger_dir.join("130255 [Broken].xml"), "<ModOps><broken");
    let mut cache_state = TriggerState::new(TriggerMode::Objects);
    cache_state.unhide_object = target(1_010_195, Some(2));
    cache_state.unlock_object = target(1_010_195, Some(1));
    let cache_guid = g(1_500_000_022);
    let store = TriggerCacheStore::new(&editor_files);
    let saved = store.save_state(cache_guid, &cache_state, true).unwrap();
    let cache_path = saved.saved_path().expect("cache written").to_path_buf();
    ImportFixture {
        editor_files,
        texts,
        population_file,
        objects_file,
        cache_path,
        cache_state,
        population_trigger_guid: g(1_600_000_201),
        objects_trigger_guid: g(1_600_000_211),
    }
}

#[test]
fn trigger_import_candidates_picker_and_import_roundtrip() {
    let resources = resources();
    let parent = make_parent("trigger-ui-import");
    let dir = tempdir().expect("tempdir");
    let fixture = make_import_fixture(dir.path());
    let editor_files = fixture.editor_files.clone();
    let texts = &fixture.texts;

    // --- Candidate discovery: definitions in file order, then cache rows ---
    let candidates = trigger_import_candidates(&editor_files, None, texts);
    let names: Vec<&str> = candidates.iter().map(|c| c.name.as_str()).collect();
    let ids: Vec<&str> = candidates.iter().map(|c| c.trigger_id.as_str()).collect();
    assert_eq!(ids, vec!["130249", "130251", "130255", "1500000022"]);
    assert_eq!(
        names,
        vec![
            "MOD Trigger",
            "Objects Trigger",
            "130255 [Broken]",
            "Cached Object"
        ]
    );
    assert_eq!(candidates[0].source, TriggerImportSource::TriggerDefinition);
    assert_eq!(
        candidates[0].path.as_deref(),
        Some(fixture.population_file.as_path())
    );
    assert_eq!(
        candidates[0].template.as_deref(),
        Some("ConditionPlayerCounter")
    );
    assert_eq!(candidates[0].asset_guids, vec![g(1_500_000_020)]);
    assert_eq!(
        candidates[0].trigger_guid,
        Some(fixture.population_trigger_guid)
    );
    assert_eq!(candidates[1].template.as_deref(), Some("ConditionEvent"));
    assert_eq!(candidates[1].asset_guids, vec![g(1_500_000_021)]);
    assert_eq!(
        candidates[1].trigger_guid,
        Some(fixture.objects_trigger_guid)
    );
    // Broken definition: listed with the file stem and no template.
    assert_eq!(candidates[2].template, None);
    assert_eq!(candidates[2].asset_guids, Vec::<Guid>::new());
    assert_eq!(candidates[2].trigger_guid, None);
    assert_eq!(candidates[2].source, TriggerImportSource::TriggerDefinition);
    // Cache row.
    assert_eq!(candidates[3].source, TriggerImportSource::Cache);
    assert_eq!(
        candidates[3].path.as_deref(),
        Some(fixture.cache_path.as_path())
    );
    assert_eq!(candidates[3].asset_guids, vec![g(1_500_000_022)]);
    assert_eq!(candidates[3].template, None);
    assert_eq!(candidates[3].trigger_guid, None);
    let entries = trigger_import_entries(&candidates, texts);
    assert_eq!(
        entries,
        vec![
            "MOD Trigger — 130249 (definition, ConditionPlayerCounter)".to_owned(),
            "Objects Trigger — 130251 (definition, ConditionEvent)".to_owned(),
            "130255 [Broken] — 130255 (definition)".to_owned(),
            "Cached Object — 1500000022 (cache)".to_owned(),
        ]
    );

    // Target filter: definitions whose action assets contain the GUID, cache
    // row only for its own GUID.
    let filtered = trigger_import_candidates(&editor_files, Some(g(1_500_000_021)), texts);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].trigger_id, "130251");
    let filtered = trigger_import_candidates(&editor_files, Some(g(1_500_000_022)), texts);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].source, TriggerImportSource::Cache);
    assert!(trigger_import_candidates(&editor_files, Some(g(601_470)), texts).is_empty());
    // Missing EditorFiles root: empty candidate list, no error.
    assert!(trigger_import_candidates(&dir.path().join("nope"), None, texts).is_empty());

    // --- Non-blocking picker: definitions, cache and manual rows ---
    let mut picker = TriggerImportPicker::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &candidates,
        true,
        TriggerRole::Unlock,
        texts,
    )
    .expect("import picker opens");
    {
        let form = picker.form();
        assert!(form.is_visible());
        assert_eq!(form.text("$QTITLE0"), "Import original trigger");
        assert_eq!(form.text("$QTITLE1"), "Select unlock trigger");
        let (_, _, width, height) = window_rect(form.hwnd);
        assert_eq!(
            (width, height),
            (TRIGGER_IMPORT_WIDTH, TRIGGER_IMPORT_HEIGHT)
        );
        assert_eq!(form.listview_count("$QPICKLIST2"), 5);
    }
    assert_eq!(picker.candidates(), candidates.as_slice());
    let picker_entries = picker.entries().to_vec();
    assert_eq!(picker_entries.len(), 5);
    assert_eq!(picker_entries[4], MANUAL_FILE_LABEL);
    // Select the first candidate (130249).
    let done = accept_picker_entry(&mut picker, &picker_entries[0]);
    assert!(done);
    assert!(picker.is_finished());
    assert!(picker.is_accepted());
    assert_eq!(
        picker.selected(),
        Some(TriggerImportSelection::Candidate(0))
    );
    drop(picker);

    // Cancel via Esc.
    let mut picker = TriggerImportPicker::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &candidates,
        true,
        TriggerRole::Unlock,
        texts,
    )
    .unwrap();
    assert!(picker.handle_event(UiEvent::Key {
        vk: VK_ESCAPE,
        ctrl: false,
        window: 0,
    }));
    assert!(picker.is_finished());
    assert!(!picker.is_accepted());
    assert_eq!(picker.selected(), None);
    drop(picker);

    // Select the manual XML row.
    let mut picker = TriggerImportPicker::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &candidates,
        true,
        TriggerRole::Unlock,
        texts,
    )
    .unwrap();
    let manual_label = picker.entries()[4].clone();
    let done = accept_picker_entry(&mut picker, &manual_label);
    assert!(done);
    assert_eq!(picker.selected(), Some(TriggerImportSelection::ManualFile));
    drop(picker);

    // No candidates and no manual row → open error; empty options skip dialog.
    let err = TriggerImportPicker::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &[],
        false,
        TriggerRole::Unlock,
        texts,
    )
    .err()
    .expect("empty picker is rejected");
    assert!(err.contains("no trigger candidates"), "{err}");
    let initial = TriggerState::default();
    let options = TriggerImportPickOptions {
        candidates: &[],
        role: TriggerRole::Unlock,
        state: &initial,
        editor_files: &editor_files,
        allow_manual_file: false,
        manual_folder: None,
    };
    assert_eq!(
        pick_trigger_import_with_hook(
            parent.hwnd,
            Lang::English,
            &resources,
            &options,
            texts,
            None
        ),
        None
    );
    assert_eq!(owned_dialogs(parent.hwnd).len(), 0);

    // German titles (role Unhide).
    let picker_de = TriggerImportPicker::open(
        parent.hwnd,
        Lang::German,
        &resources,
        &candidates,
        false,
        TriggerRole::Unhide,
        texts,
    )
    .unwrap();
    assert_eq!(
        picker_de.form().text("$QTITLE0"),
        "Importiere Trigger von anderem Objekt"
    );
    assert_eq!(picker_de.form().text("$QTITLE1"), "Unhide-Trigger wählen");
    assert_eq!(picker_de.entries().len(), 4, "no manual row when disabled");
    drop(picker_de);

    // --- Blocking picker with hook: definition candidate import + snapshot ---
    let parent_raw = parent.hwnd as isize;
    let disabled = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&disabled);
    let want_first = picker_entries[0].clone();
    let mut hook = move |picker: &mut TriggerImportPicker| {
        flag.store(
            unsafe { IsWindowEnabled(parent_raw as HWND) == 0 },
            Ordering::SeqCst,
        );
        let done = accept_picker_entry(picker, &want_first);
        assert!(done);
    };
    let options =
        TriggerImportPickOptions::new(&candidates, TriggerRole::Unlock, &initial, &editor_files);
    assert!(options.allow_manual_file);
    assert_eq!(options.manual_folder, None);
    let outcome = pick_trigger_import_with_hook(
        parent.hwnd,
        Lang::English,
        &resources,
        &options,
        texts,
        Some(&mut hook),
    )
    .expect("definition import outcome");
    assert!(disabled.load(Ordering::SeqCst));
    assert!(unsafe { IsWindowEnabled(parent.hwnd) != 0 });
    assert_eq!(owned_dialogs(parent.hwnd).len(), 0);
    assert_eq!(outcome.file, fixture.population_file);
    assert_eq!(outcome.role, TriggerRole::Unlock);
    assert_eq!(outcome.template.as_deref(), Some("ConditionPlayerCounter"));
    assert_eq!(outcome.mode, Some(TriggerMode::Population));
    assert_eq!(outcome.trigger_guid, Some(fixture.population_trigger_guid));
    assert_eq!(outcome.trigger_name.as_deref(), Some("MOD Trigger"));
    assert_eq!(outcome.asset_guids, vec![g(1_500_000_020)]);
    assert!(outcome.update.is_some());
    assert!(outcome.warnings.is_empty());
    // Mode 0 binds both halves to the first condition (250).
    assert_eq!(outcome.state.mode, TriggerMode::Population);
    assert_eq!(
        outcome.state.unhide_population,
        target(15_000_002, Some(250))
    );
    assert_eq!(
        outcome.state.unlock_population,
        target(15_000_002, Some(250))
    );
    // Import outcome → UI snapshot.
    let update = apply_import_outcome(&outcome, texts);
    assert_eq!(update.state, outcome.state);
    assert_eq!(update.snapshot.mode, TriggerMode::Population);
    assert_eq!(update.snapshot.checked_radio, "$CTRIGGERPOPULATION");
    assert_eq!(update.snapshot.unhide_population.button_text, "Artisans");
    assert_eq!(update.snapshot.unhide_population.amount, "250");
    assert_eq!(update.snapshot.unhide_population.guid, "15000002");
    assert_eq!(update.snapshot.unlock_population.amount, "250");
    assert_eq!(
        update.snapshot.layout,
        handle_trigger_radio(TriggerMode::Population)
    );

    // --- Cache candidate: restores the saved state without role binding ---
    let cache_outcome = import_from_candidate(
        &candidates[3],
        &editor_files,
        TriggerRole::Unhide,
        &TriggerState::default(),
    )
    .expect("cache import")
    .expect("cache outcome");
    assert_eq!(cache_outcome.role, TriggerRole::Unhide);
    assert_eq!(cache_outcome.file, fixture.cache_path);
    assert_eq!(cache_outcome.template, None);
    assert_eq!(cache_outcome.mode, Some(TriggerMode::Objects));
    assert_eq!(cache_outcome.state, fixture.cache_state);
    assert!(cache_outcome.update.is_none());
    assert!(cache_outcome.trigger_guids.is_empty());
    assert_eq!(cache_outcome.asset_guids, vec![g(1_500_000_022)]);
    let cache_update = apply_import_outcome(&cache_outcome, texts);
    assert_eq!(cache_update.snapshot.checked_radio, "$CTRIGGEROBJECT");
    assert_eq!(cache_update.snapshot.unhide_object.button_text, "Potatoes");
    assert_eq!(cache_update.snapshot.unhide_object.amount, "2");
    assert_eq!(cache_update.snapshot.unlock_object.amount, "1");

    // Selecting the cache row through the blocking picker yields the same.
    let want_cache = picker_entries[3].clone();
    let mut cache_hook = move |picker: &mut TriggerImportPicker| {
        let done = accept_picker_entry(picker, &want_cache);
        assert!(done);
    };
    let cache_via_picker = pick_trigger_import_with_hook(
        parent.hwnd,
        Lang::English,
        &resources,
        &options,
        texts,
        Some(&mut cache_hook),
    )
    .expect("cache selection outcome");
    assert_eq!(cache_via_picker.state, fixture.cache_state);
    assert_eq!(cache_via_picker.mode, Some(TriggerMode::Objects));

    // --- import_from_candidate edge cases: by ID, missing ID, malformed file ---
    // By ID only (no path) resolves through FILENAMEWILD in Trigger/.
    let by_id = TriggerImportCandidate {
        trigger_id: "130251".to_owned(),
        name: "Objects Trigger".to_owned(),
        path: None,
        source: TriggerImportSource::Caller,
        template: None,
        asset_guids: Vec::new(),
        trigger_guid: None,
    };
    let outcome = import_from_candidate(&by_id, &editor_files, TriggerRole::Unlock, &initial)
        .unwrap()
        .expect("resolved by ID");
    assert_eq!(outcome.file, fixture.objects_file);
    assert_eq!(outcome.mode, Some(TriggerMode::Objects));
    assert_eq!(outcome.state.unhide_object, target(1_010_195, Some(1)));
    assert_eq!(outcome.state.unlock_object, target(1_010_195, Some(1)));
    assert_eq!(outcome.asset_guids, vec![g(1_500_000_021)]);
    // Unknown ID → Ok(None) (FILENAMEWILD finds nothing).
    let unknown = TriggerImportCandidate {
        trigger_id: "999999".to_owned(),
        name: "Missing".to_owned(),
        path: None,
        source: TriggerImportSource::Caller,
        template: None,
        asset_guids: Vec::new(),
        trigger_guid: None,
    };
    assert_eq!(
        import_from_candidate(&unknown, &editor_files, TriggerRole::Unlock, &initial),
        Ok(None)
    );
    // No path and no ID → honest error.
    let empty = TriggerImportCandidate {
        trigger_id: String::new(),
        name: "Empty".to_owned(),
        path: None,
        source: TriggerImportSource::Caller,
        template: None,
        asset_guids: Vec::new(),
        trigger_guid: None,
    };
    let err =
        import_from_candidate(&empty, &editor_files, TriggerRole::Unlock, &initial).unwrap_err();
    assert!(
        err.contains("neither a file nor a numeric trigger ID"),
        "{err}"
    );
    // Malformed file path → Err with the file name.
    let err = import_from_candidate(&candidates[2], &editor_files, TriggerRole::Unlock, &initial)
        .unwrap_err();
    assert!(err.contains("130255 [Broken].xml"), "{err}");
    // Cache candidate with missing cache file → Err.
    let missing_cache = TriggerImportCandidate {
        trigger_id: "1500000099".to_owned(),
        name: "Missing Cache".to_owned(),
        path: None,
        source: TriggerImportSource::Cache,
        template: None,
        asset_guids: Vec::new(),
        trigger_guid: None,
    };
    let err = import_from_candidate(&missing_cache, &editor_files, TriggerRole::Unlock, &initial)
        .unwrap_err();
    assert!(err.contains("missing"), "{err}");
    // A report without a state converts to None.
    let no_state = TriggerFindReport {
        outcome: TriggerFindOutcome::NoTriggerDefinitions,
        state: None,
        matches: Vec::new(),
        warnings: Vec::new(),
        cache_path: None,
    };
    assert!(apply_find_report(&no_state, texts).is_none());
}

#[test]
fn trigger_ui_manual_file_dialog_and_language_titles() {
    let resources = resources();
    let parent = make_parent("trigger-ui-file");
    let dir = tempdir().expect("tempdir");
    let folder = dir.path().join("Trigger");
    let texts = load_texts(
        dir.path(),
        &[("1010195", "Potatoes"), ("15000002", "Artisans")],
    );
    let manual_file = folder.join("manual_trigger.xml");
    write_file(
        &manual_file,
        &objects_definition_xml(1_600_000_301, "Manual Trigger", 1_500_000_030, 1, 2),
    );
    write_file(&folder.join("ignored.txt"), "not xml");
    let initial = TriggerState::default();
    let parent_raw = parent.hwnd as isize;

    let disabled = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&disabled);
    let mut hook = move |dialog: &mut FileDlgDialog| {
        flag.store(
            unsafe { IsWindowEnabled(parent_raw as HWND) == 0 },
            Ordering::SeqCst,
        );
        assert_eq!(dialog.form.text("$LTITLE"), "Import original trigger");
        // FILEDLG lists only *.xml files of the folder.
        assert_eq!(dialog.form.listview_count("$LIST"), 1);
        assert_eq!(
            dialog.form.listview_cell("$LIST", 0, 0),
            "manual_trigger.xml"
        );
        dialog.form.set_text("$INPUT", "manual_trigger.xml");
        let hwnd = dialog.form.hwnd as isize;
        let ok_id = dialog.form.control_id_for_var("$BT_OK").unwrap();
        assert!(dialog.handle_event(UiEvent::Command {
            window: hwnd,
            id: ok_id,
            code: 0,
        }));
    };
    let outcome = pick_trigger_import_file_with_hook(
        parent.hwnd,
        Lang::English,
        &resources,
        &folder,
        TriggerRole::Unlock,
        &initial,
        Some(&mut hook),
    )
    .expect("manual import outcome");
    assert!(
        disabled.load(Ordering::SeqCst),
        "parent disabled while FILEDLG runs"
    );
    assert!(unsafe { IsWindowEnabled(parent.hwnd) != 0 });
    assert_eq!(owned_dialogs(parent.hwnd).len(), 0, "FILEDLG dropped");
    assert_eq!(outcome.file, manual_file);
    assert_eq!(outcome.role, TriggerRole::Unlock);
    assert_eq!(outcome.template.as_deref(), Some("ConditionEvent"));
    assert_eq!(outcome.mode, Some(TriggerMode::Objects));
    assert_eq!(outcome.trigger_name.as_deref(), Some("Manual Trigger"));
    assert_eq!(outcome.asset_guids, vec![g(1_500_000_030)]);
    assert_eq!(outcome.state.unhide_object, target(1_010_195, Some(1)));
    assert_eq!(outcome.state.unlock_object, target(1_010_195, Some(1)));
    // Snapshot from the manual import outcome uses the text dictionary names.
    let update = apply_import_outcome(&outcome, &texts);
    assert_eq!(update.snapshot.checked_radio, "$CTRIGGEROBJECT");
    assert_eq!(update.snapshot.unhide_object.button_text, "Potatoes");
    assert_eq!(update.snapshot.unhide_object.amount, "1");
    assert_eq!(update.snapshot.unhide_object.guid, "1010195");
    assert_eq!(
        update.snapshot.layout,
        handle_trigger_radio(TriggerMode::Objects)
    );
    // The objects definition has only UnlockAssets actions, so the role
    // Unhide variant keeps the unlock half from the initial state.
    let initial_unhide = TriggerState {
        unlock_object: target(333_333, Some(9)),
        ..TriggerState::default()
    };
    let mut unhide_hook = |dialog: &mut FileDlgDialog| {
        dialog.form.set_text("$INPUT", "manual_trigger.xml");
        let hwnd = dialog.form.hwnd as isize;
        let ok_id = dialog.form.control_id_for_var("$BT_OK").unwrap();
        assert!(dialog.handle_event(UiEvent::Command {
            window: hwnd,
            id: ok_id,
            code: 0,
        }));
    };
    let outcome = pick_trigger_import_file_with_hook(
        parent.hwnd,
        Lang::English,
        &resources,
        &folder,
        TriggerRole::Unhide,
        &initial_unhide,
        Some(&mut unhide_hook),
    )
    .expect("manual unhide import");
    assert_eq!(outcome.state.unhide_object, target(1_010_195, Some(1)));
    assert_eq!(outcome.state.unlock_object, target(333_333, Some(9)));

    // Cancel path: Cancel button closes FILEDLG, returns None, re-enables.
    let mut cancel_hook = |dialog: &mut FileDlgDialog| {
        let hwnd = dialog.form.hwnd as isize;
        let cancel_id = dialog.form.control_id_for_var("$BT_CANCEL").unwrap();
        assert!(dialog.handle_event(UiEvent::Command {
            window: hwnd,
            id: cancel_id,
            code: 0,
        }));
    };
    assert_eq!(
        pick_trigger_import_file_with_hook(
            parent.hwnd,
            Lang::English,
            &resources,
            &folder,
            TriggerRole::Unlock,
            &initial,
            Some(&mut cancel_hook),
        ),
        None
    );
    assert!(unsafe { IsWindowEnabled(parent.hwnd) != 0 });
    assert_eq!(owned_dialogs(parent.hwnd).len(), 0);

    // `TriggerImportPickOptions::new` enables the manual row and uses the
    // default `<editor_files>/Trigger` folder (`manual_folder = None`).
    let default_editor_files = dir.path().join("EditorFiles");
    let options =
        TriggerImportPickOptions::new(&[], TriggerRole::Unlock, &initial, &default_editor_files);
    assert!(options.allow_manual_file);
    assert_eq!(options.manual_folder, None);

    // Language keys used by the picker/chooser titles exist in German.
    assert_eq!(
        translate(Lang::German, "Multiple triggers found"),
        "Mehrere Trigger gefunden"
    );
    assert_eq!(
        translate(Lang::German, "Select unlock trigger"),
        "Unlock-Trigger wählen"
    );
    assert_eq!(
        translate(Lang::German, "Select unhide trigger"),
        "Unhide-Trigger wählen"
    );
    assert_eq!(
        translate(Lang::German, "Import original trigger"),
        "Importiere Trigger von anderem Objekt"
    );
    // GameTexts and GameTextDictionary both implement TriggerTextSource.
    let dict = GameTextDictionary::new();
    let texts = GameTexts::default();
    assert_eq!(TriggerTextSource::text_for_id(&dict, "1010195"), "1010195");
    assert_eq!(TriggerTextSource::text_for_id(&texts, "1010195"), "1010195");
}

// ---------------------------------------------------------------------------
// Trigger target pickers (CHECKTRIGGERRADIO 52262–52321 / TEXTFORID)
// ---------------------------------------------------------------------------

#[test]
fn trigger_target_filters_and_labels_match_autoit_source() {
    // Exact QUICKLOAD filters from CHECKTRIGGERRADIO 52263/52281 and
    // 52299/52311; $FLTALLBUILDINGS is defined at 39320.
    assert_eq!(TRIGGER_ALL_BUILDINGS_FILTER, "_tPublicAll;_bMonument");
    assert_eq!(TRIGGER_POPULATION_FILTER, "_lPopulation");
    assert_eq!(
        TRIGGER_OBJECT_FILTER,
        "_tFarmsAll;_tFactoriesAll;_tPublicAll;_bMonument;_sShipsAll;_tFarmsMods;_tFactoriesMods;_sShipsMods;_tPublicMods"
    );
    assert_eq!(
        trigger_target_filter(TriggerTargetKind::UnhidePopulation),
        TRIGGER_POPULATION_FILTER
    );
    assert_eq!(
        trigger_target_filter(TriggerTargetKind::UnlockPopulation),
        TRIGGER_POPULATION_FILTER
    );
    assert_eq!(
        trigger_target_filter(TriggerTargetKind::UnhideObject),
        TRIGGER_OBJECT_FILTER
    );
    assert_eq!(
        trigger_target_filter(TriggerTargetKind::UnlockObject),
        TRIGGER_OBJECT_FILTER
    );
    assert_eq!(
        (TRIGGER_TARGET_PICKER_WIDTH, TRIGGER_TARGET_PICKER_HEIGHT),
        (400, 300)
    );

    // TEXTFORID (44854–44868): empty and "0" return ""; known IDs translate;
    // unknown IDs fall back to the raw value.
    let dir = tempdir().expect("tempdir");
    let texts = load_texts(
        dir.path(),
        &[
            ("15000002", "Artisans"),
            ("1010195", "Potatoes"),
            ("0", "Should not be used"),
        ],
    );
    assert_eq!(trigger_target_label(&texts, "15000002"), "Artisans");
    assert_eq!(trigger_target_label(&texts, " 1010195 "), "Potatoes");
    assert_eq!(trigger_target_label(&texts, "999999"), "999999");
    assert_eq!(trigger_target_label(&texts, ""), "");
    assert_eq!(trigger_target_label(&texts, "   "), "");
    assert_eq!(trigger_target_label(&texts, "0"), "");
    // German list labels resolve through the same TEXTFORID helper.
    assert_eq!(
        trigger_target_label(&texts, "15000002"),
        texts.text_for_id("15000002")
    );
}

#[test]
fn trigger_target_entries_read_shipped_caches_and_empty_resources_return_none() {
    let resources = resources();
    let texts = GameTexts::default();
    if resources
        .editor_files
        .as_deref()
        .is_some_and(|editor_files| editor_files.is_dir())
    {
        // Population filter: shipped `_lPopulation/xml.list` (13 rows).
        let population =
            trigger_target_entries(&resources, &texts, TriggerTargetKind::UnhidePopulation);
        assert!(!population.is_empty(), "shipped _lPopulation entries");
        assert!(population.iter().any(|entry| entry.guid == "15000002"));
        assert!(population.iter().any(|entry| entry.guid == "112642"));
        let population_unlock =
            trigger_target_entries(&resources, &texts, TriggerTargetKind::UnlockPopulation);
        assert_eq!(population_unlock, population);

        // Object filter expands to the nine explicit folders (MOD folders last,
        // matching the source string; absent/empty shipped MOD folders add no
        // entries).
        let folders = filter_folders(
            &resources,
            trigger_target_filter(TriggerTargetKind::UnhideObject),
        );
        assert_eq!(
            folders,
            vec![
                "_tFarmsAll",
                "_tFactoriesAll",
                "_tPublicAll",
                "_bMonument",
                "_sShipsAll",
                "_tFarmsMods",
                "_tFactoriesMods",
                "_sShipsMods",
                "_tPublicMods",
            ]
        );
        let objects = trigger_target_entries(&resources, &texts, TriggerTargetKind::UnhideObject);
        assert!(
            objects.len() > 300,
            "object filter merges farms/factories/public/monument/ships: {}",
            objects.len()
        );
        for guid in ["100654", "124737", "118940", "100237"] {
            assert!(
                objects.iter().any(|entry| entry.guid == guid),
                "missing object entry {guid}"
            );
        }
        let mut guids: Vec<&str> = objects.iter().map(|entry| entry.guid.as_str()).collect();
        let total = guids.len();
        guids.sort_unstable();
        guids.dedup();
        assert_eq!(guids.len(), total, "filter entries de-duplicated by GUID");
        assert!(objects.iter().all(|entry| !entry.name.is_empty()));
        let objects_unlock =
            trigger_target_entries(&resources, &texts, TriggerTargetKind::UnlockObject);
        assert_eq!(objects_unlock.len(), objects.len());

        // TEXTFORID replaces raw cache names where game texts exist.
        let text_dir = tempdir().expect("tempdir");
        let named = load_texts(
            text_dir.path(),
            &[("15000002", "Artisans"), ("100654", "Paprika Farm")],
        );
        let population_named =
            trigger_target_entries(&resources, &named, TriggerTargetKind::UnhidePopulation);
        assert!(
            population_named
                .iter()
                .any(|entry| entry.guid == "15000002" && entry.name == "Artisans")
        );
        let objects_named =
            trigger_target_entries(&resources, &named, TriggerTargetKind::UnlockObject);
        assert!(
            objects_named
                .iter()
                .any(|entry| entry.guid == "100654" && entry.name == "Paprika Farm")
        );
    } else {
        eprintln!("SKIP: shipped EditorFiles missing");
    }

    // Empty resources: no entries, and pick_trigger_target returns None
    // without opening a dialog.
    let empty = Resources::default();
    assert!(trigger_target_entries(&empty, &texts, TriggerTargetKind::UnhidePopulation).is_empty());
    assert!(trigger_target_entries(&empty, &texts, TriggerTargetKind::UnlockObject).is_empty());
    let parent = make_parent("trigger-target-empty");
    assert_eq!(
        pick_trigger_target(
            parent.hwnd,
            Lang::English,
            &empty,
            &texts,
            TriggerTargetKind::UnhidePopulation,
            "15000002",
        ),
        None
    );
    assert_eq!(
        pick_trigger_target(
            parent.hwnd,
            Lang::English,
            &empty,
            &texts,
            TriggerTargetKind::UnlockObject,
            "",
        ),
        None
    );
    assert_eq!(
        owned_dialogs(parent.hwnd).len(),
        0,
        "empty target list opens no dialog"
    );
}

#[test]
fn trigger_target_picker_options_dialog_selects_guid_and_cancels() {
    let parent = make_parent("trigger-target-picker");
    let dir = tempdir().expect("tempdir");
    let texts = load_texts(
        dir.path(),
        &[
            ("15000000", "Farmers"),
            ("15000002", "Artisans"),
            ("1010195", "Potatoes"),
        ],
    );
    let editor_files = dir.path().join("EditorFiles");
    write_file(
        &editor_files.join("_lPopulation/xml.list"),
        "15000000 [Bauern].xml\n15000002 [Handwerker].xml\n1010195 [Kartoffeln].xml\n",
    );
    let mut resources = Resources::default();
    resources.editor_files = Some(editor_files);

    let entries = trigger_target_entries(&resources, &texts, TriggerTargetKind::UnhidePopulation);
    assert_eq!(entries.len(), 3);
    let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, vec!["Farmers", "Artisans", "Potatoes"]);
    let choices: Vec<String> = entries.iter().map(|entry| entry.guid.clone()).collect();

    // Non-blocking F07 options dialog (what pick_trigger_target passes to
    // picker_support::pick_from_filter) in English.
    let title = translate(Lang::English, "Choose Object");
    let options = quick_options(
        &texts,
        "",
        &title,
        &choices,
        TRIGGER_TARGET_PICKER_WIDTH,
        TRIGGER_TARGET_PICKER_HEIGHT,
        true,
    );
    let mut dialog = QuickFromDictDialog::open(&resources, Lang::English, parent.hwnd, &options)
        .expect("F07 dialog opens");
    {
        let form = &dialog.form;
        assert!(form.is_visible());
        let (_, _, width, height) = window_rect(form.hwnd);
        assert_eq!(
            (width, height),
            (TRIGGER_TARGET_PICKER_WIDTH, TRIGGER_TARGET_PICKER_HEIGHT)
        );
        assert_eq!(form.text("$QTITLE0"), "");
        assert_eq!(form.text("$QTITLE1"), "Choose Object");
        assert_eq!(form.listview_count("$QPICKLIST2"), 3);
        // Sorted by Name: Artisans (15000002), Farmers (15000000), Potatoes (1010195).
        assert_eq!(form.listview_cell("$QPICKLIST2", 0, 0), "Artisans");
        assert_eq!(form.listview_cell("$QPICKLIST2", 0, 1), "15000002");
        assert_eq!(form.listview_cell("$QPICKLIST2", 1, 0), "Farmers");
        assert_eq!(form.listview_cell("$QPICKLIST2", 1, 1), "15000000");
        assert_eq!(form.listview_cell("$QPICKLIST2", 2, 0), "Potatoes");
        assert_eq!(form.listview_cell("$QPICKLIST2", 2, 1), "1010195");
    }
    dialog.form.listview_select("$QPICKLIST2", 0);
    let ok_id = dialog.form.control_id_for_var("$OK").expect("$OK id");
    let window = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Command {
        window,
        id: ok_id,
        code: 0,
    }));
    assert!(dialog.done && dialog.accepted);
    assert_eq!(dialog.result.as_deref(), Some("15000002"));
    drop(dialog);
    assert_eq!(owned_dialogs(parent.hwnd).len(), 0, "dialog dropped");

    // Esc cancels: no result, no dialog remains.
    let mut dialog = QuickFromDictDialog::open(&resources, Lang::English, parent.hwnd, &options)
        .expect("F07 dialog opens");
    assert!(dialog.handle_event(UiEvent::Key {
        vk: VK_ESCAPE,
        ctrl: false,
        window: dialog.form.hwnd as isize,
    }));
    assert!(dialog.done && !dialog.accepted);
    assert_eq!(dialog.result, None);
    drop(dialog);
    assert_eq!(owned_dialogs(parent.hwnd).len(), 0);

    // German caption through the same options builder.
    let title_de = translate(Lang::German, "Choose Object");
    assert_eq!(title_de, "Auswählen");
    let options_de = quick_options(
        &texts,
        "",
        &title_de,
        &choices,
        TRIGGER_TARGET_PICKER_WIDTH,
        TRIGGER_TARGET_PICKER_HEIGHT,
        true,
    );
    let dialog_de = QuickFromDictDialog::open(&resources, Lang::German, parent.hwnd, &options_de)
        .expect("German F07 dialog opens");
    assert_eq!(dialog_de.form.text("$QTITLE1"), "Auswählen");
    assert_eq!(dialog_de.form.listview_count("$QPICKLIST2"), 3);
    drop(dialog_de);

    // Missing target filter folder → empty entries / no dialog.
    let mut missing = Resources::default();
    missing.editor_files = Some(dir.path().join("NoSuchEditorFiles"));
    assert!(
        trigger_target_entries(&missing, &texts, TriggerTargetKind::UnlockPopulation).is_empty()
    );
    assert_eq!(
        pick_trigger_target(
            parent.hwnd,
            Lang::English,
            &missing,
            &texts,
            TriggerTargetKind::UnlockPopulation,
            "15000002",
        ),
        None
    );
    assert_eq!(owned_dialogs(parent.hwnd).len(), 0);
}
