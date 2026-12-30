//! Native `MODCOLLECTGUIDS` (F46) tests: generated layout, reconstructed
//! `MODCOLLECTSCANNER`, checked-row state, base-GUID prompt/rescan, real
//! `mod_collect_fix_mod` fix run + `.guid` backups + structural XML checks,
//! purge question answers, cancel/Esc/close, language switch and the modal
//! blocking helper.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use modtool_features::modmanager::{ModFixOutcome, ModFixSkip};
use modtool_gui::collectguids_ui::{
    BASE_GUID_LOWEST, COLLECTGUIDS_HEIGHT, COLLECTGUIDS_OWNER_OFFSET, COLLECTGUIDS_WIDTH,
    CollectGuidsDialog, CollectGuidsOptions, HelpHandler, PURGE_QUESTION, ScanOptions,
    describe_skip, mod_collect_guids, scan_mods,
};
use modtool_gui::dialogs::{active_desaturation, set_desaturation_override};
use modtool_gui::form::{Lang, translate};
use modtool_gui::form_data_extra::form;
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent, inspect};
use modtool_gui::resources::Resources;
use tempfile::tempdir;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetWindowLongPtrW, GetWindowRect, SendMessageW,
};

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn class_counts(form: &NativeForm) -> (BTreeMap<String, usize>, usize) {
    let children = inspect::children(form.hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    (by_class, children.len())
}

fn window_rect(hwnd: windows_sys::Win32::Foundation::HWND) -> (i32, i32, i32, i32) {
    let mut rect = RECT::default();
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
    fs::write(path, content).expect("write fixture file");
}

fn assets_xml(guid: &str, info: &str) -> String {
    format!(
        r#"<?xml version="1.0"?>
<ModOps>
  <ModOp Type="addNextSibling" GUID="131764">
    <Asset>
      <Template>GuildhouseItem</Template>
      <Values>
        <Standard>
          <GUID>{guid}</GUID>
          <Name>Alien object</Name>
          <InfoDescription>{info}</InfoDescription>
        </Standard>
      </Values>
    </Asset>
  </ModOp>
</ModOps>"#
    )
}

fn texts_xml(entries: &[(&str, &str)]) -> String {
    let mut body = String::from(
        "<?xml version=\"1.0\"?>\n<ModOps>\n  <ModOp Type=\"add\" Path=\"/TextExport/Texts\">\n",
    );
    for (guid, text) in entries {
        body.push_str(&format!(
            "    <Text><GUID>{guid}</GUID><Text>{text}</Text></Text>\n"
        ));
    }
    body.push_str("  </ModOp>\n</ModOps>\n");
    body
}

fn make_parent(resources: &Resources) -> NativeForm {
    let window = modtool_gui::form::WindowSpec {
        title: "Parent",
        width: 400,
        height: 300,
        style: 0x8000_0000,
        exstyle: 0x0008_0000,
        color_key: 0x00FF_00FF,
        background: 0x00DA_CFA7,
        function: "TEST_PARENT",
        source_line: 0,
    };
    NativeForm::create(
        &window,
        &[],
        &[],
        resources,
        Lang::English,
        CreateOptions::default(),
    )
    .expect("parent form")
}

fn click(dialog: &mut CollectGuidsDialog, var: &str) -> bool {
    let id = dialog
        .form
        .control_id_for_var(var)
        .unwrap_or_else(|| panic!("{var} id"));
    let window = dialog.form.hwnd as isize;
    dialog.handle_event(UiEvent::Command {
        window,
        id,
        code: 0,
    })
}

fn no_help() -> Option<HelpHandler> {
    Some(Box::new(|_anchor: &str| {}))
}

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

#[test]
fn collectguids_window_matches_f46_layout() {
    let spec = form("F46").expect("F46 spec");
    assert_eq!(spec.inventory_total, 18);
    assert_eq!(spec.controls.len(), 16);
    assert_eq!(spec.skipped.len(), 2);
    assert!(spec.menus.is_empty());
    assert!(spec.skipped.iter().all(|row| row.kind == "ListViewItem"));

    let resources = resources();
    let form = NativeForm::create(
        &spec.window,
        spec.controls,
        spec.menus,
        &resources,
        Lang::English,
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    )
    .expect("native F46 form");
    let (by_class, total) = class_counts(&form);
    // 16 controls + 1 SysHeader32 of $LFIXERLIST = 17 children.
    assert_eq!(total, 17, "{by_class:?}");
    assert_eq!(
        by_class.get("Static").copied(),
        Some(9),
        "8 frame pics + title label"
    );
    assert_eq!(
        by_class.get("Button").copied(),
        Some(6),
        "$BTOK + $BTCANCEL + 4 side buttons"
    );
    assert_eq!(by_class.get("SysListView32").copied(), Some(1));
    assert_eq!(by_class.get("SysHeader32").copied(), Some(1));

    let style = unsafe { GetWindowLongPtrW(form.hwnd, GWL_STYLE) as u32 };
    let exstyle = unsafe { GetWindowLongPtrW(form.hwnd, GWL_EXSTYLE) as u32 };
    assert_eq!(style & 0x8000_0000, 0x8000_0000, "WS_POPUP");
    assert_eq!(exstyle & 0x0008_0000, 0x0008_0000, "WS_EX_LAYERED");
    let (_, _, width, height) = window_rect(form.hwnd);
    assert_eq!((width, height), (COLLECTGUIDS_WIDTH, COLLECTGUIDS_HEIGHT));

    assert_eq!(form.text("$BTOK"), "Fix mods");
    assert_eq!(form.text("$BTCANCEL"), "Cancel");
    assert_eq!(form.text("$BTIGNOREHELP"), "");
    assert_eq!(form.text("$LFIXERLIST"), "");
    assert!(form.is_enabled_var("$BTOK"));
    form.show();
    assert!(form.is_visible_var("$BTIGNOREHELP"));
    assert!(form.is_visible_var("$BTIGNOREDISABLE"));
    assert!(form.is_visible_var("$BTIGNORESELALL"));
    assert!(form.is_visible_var("$BTIGNORESELNONE"));
    assert!(form.hwnd_by_var("$LFIXERLIST").is_some());
    assert!(form.hwnd_by_var("$BTIGNOREHELP").is_some());
    drop(form);

    // German branch: translated buttons from the spec table.
    let form_de = NativeForm::create(
        &spec.window,
        spec.controls,
        spec.menus,
        &resources,
        Lang::German,
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    )
    .expect("native F46 form (German)");
    assert_eq!(form_de.text("$BTOK"), "Mods ändern");
    assert_eq!(form_de.text("$BTCANCEL"), "Abbruch");
    drop(form_de);
}

// ---------------------------------------------------------------------------
// Scanner (`MODCOLLECTSCANNER`)
// ---------------------------------------------------------------------------

fn write_full_scan_fixture(root: &Path) {
    let bad = root.join("alien_bad");
    write_file(
        &bad.join("data/config/export/main/asset/assets.xml"),
        r#"<?xml version="1.0"?>
<ModOps>
  <ModOp Type="addNextSibling" GUID="131764">
    <Asset><Values><Standard><GUID>1300000001</GUID><InfoDescription>1300000002</InfoDescription></Standard></Values></Asset>
  </ModOp>
  <ModOp Type="addPrevSibling" GUID="131764">
    <Asset><Values><Standard><GUID>1300000003</GUID><InfoDescription>1300000004</InfoDescription></Standard></Values></Asset>
  </ModOp>
  <ModOp Type="addNextSibling" GUID="1">
    <Asset><Values><Standard><GUID>1500000000</GUID><InfoDescription>5</InfoDescription></Standard></Values></Asset>
  </ModOp>
</ModOps>"#,
    );
    write_file(
        &bad.join("data/config/gui/texts_german.xml"),
        &texts_xml(&[
            ("1300000005", "Alien text"),
            ("1300000001", "Duplicate"),
            ("120008", "Original Wood"),
            ("1400000000", "At lowest"),
        ]),
    );
    // Clean alien: no GUID below lowest, only an original text GUID.
    let ok = root.join("alien_ok");
    write_file(
        &ok.join("data/config/export/main/asset/assets.xml"),
        &assets_xml("1500000001", "0"),
    );
    write_file(
        &ok.join("data/config/gui/texts_german.xml"),
        &texts_xml(&[("120008", "Original Wood")]),
    );
    // Tagged ModTool mod: skipped.
    let tagged = root.join("tagged_mod");
    write_file(
        &tagged.join("data/config/export/main/asset/assets.xml"),
        &assets_xml("1300000099", "1300000098"),
    );
    write_file(&tagged.join("modtool.tag"), "[ModTool]\nPublic\n");
    // Hidden / disabled folders and a plain file are not mod rows.
    write_file(
        &root.join(".hidden/data/config/export/main/asset/assets.xml"),
        &assets_xml("1300000097", "1300000096"),
    );
    write_file(
        &root.join("-disabled/data/config/export/main/asset/assets.xml"),
        &assets_xml("1300000095", "1300000094"),
    );
    write_file(&root.join("not_a_folder.txt"), "plain file");
}

#[test]
fn collectguids_scanner_finds_alien_mods_and_allocates_free_guids() {
    let dir = tempdir().expect("tempdir");
    write_full_scan_fixture(dir.path());
    let mut original = BTreeSet::new();
    original.insert(120_008u32);
    original.insert(999u32);
    let options = ScanOptions {
        lowest: BASE_GUID_LOWEST,
        language: "german".to_owned(),
        original_texts: original,
    };
    let result = scan_mods(dir.path(), &options);
    let names: Vec<&str> = result.rows.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, vec!["alien_bad", "alien_ok"]);
    assert_eq!(result.rows[0].origin, "Alien");
    assert_eq!(result.rows[1].origin, "Alien");
    assert!(result.rows[0].checked);
    assert!(!result.rows[1].checked);
    // 5 unique problem GUIDs + one duplicate occurrence in the texts file.
    assert_eq!(result.rows[0].problems, 6);
    assert_eq!(result.rows[1].problems, 0);
    // 1400000000 was seen in the texts file (at $LOWEST) and is therefore
    // reserved; the replacements start at 1400000001 (deviation 4).
    let expected: Vec<(u32, u32)> = vec![
        (1_300_000_001, 1_400_000_001),
        (1_300_000_002, 1_400_000_002),
        (1_300_000_003, 1_400_000_003),
        (1_300_000_004, 1_400_000_004),
        (1_300_000_005, 1_400_000_005),
    ];
    assert_eq!(result.mapping, expected);

    // Missing mod root → empty scan.
    let missing = scan_mods(&dir.path().join("nope"), &options);
    assert!(missing.rows.is_empty());
    assert!(missing.mapping.is_empty());

    // A folder without texts/assets yields an unchecked "Alien" row.
    let dir2 = tempdir().unwrap();
    fs::create_dir_all(dir2.path().join("empty_mod")).unwrap();
    let result2 = scan_mods(dir2.path(), &ScanOptions::default());
    assert_eq!(result2.rows.len(), 1);
    assert_eq!(result2.rows[0].name, "empty_mod");
    assert!(!result2.rows[0].checked);
    assert_eq!(result2.rows[0].problems, 0);
}

// ---------------------------------------------------------------------------
// Dialog events + real `mod_collect_fix_mod`
// ---------------------------------------------------------------------------

#[test]
fn collectguids_dialog_scan_prompt_help_and_cancel() {
    let resources = resources();
    let parent = make_parent(&resources);
    let dir = tempdir().expect("tempdir");
    // 1450000000 is above the default lowest; only a raised base GUID makes it
    // problematic.
    write_file(
        &dir.path()
            .join("alien_mid/data/config/export/main/asset/assets.xml"),
        &assets_xml("1450000000", "0"),
    );
    let help_calls: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let help_sink = Arc::clone(&help_calls);
    let options = CollectGuidsOptions {
        mod_root: dir.path().to_path_buf(),
        lowest: 0,
        language: "german".to_owned(),
        original_texts: Some(BTreeSet::new()),
        modal: true,
        open_help: Some(Box::new(move |anchor: &str| {
            help_sink.lock().unwrap().push(anchor.to_owned());
        })),
        on_opened: None,
    };
    let mut dialog =
        CollectGuidsDialog::open(parent.hwnd, Lang::English, &resources, options).expect("open");
    // Column widths from 67101–67104 ($GUIW-128 / $GUIW-64).
    let list_hwnd = dialog.form.hwnd_by_var("$LFIXERLIST").unwrap();
    let width0 = unsafe {
        SendMessageW(list_hwnd, 0x101D /* LVM_GETCOLUMNWIDTH */, 0, 0)
    };
    let width1 = unsafe { SendMessageW(list_hwnd, 0x101D, 1, 0) };
    assert_eq!(width0 as i32, COLLECTGUIDS_WIDTH - 128);
    assert_eq!(width1 as i32, COLLECTGUIDS_WIDTH - 64);

    // Window centred on the 400x300 parent via owner_offset (550, 46).
    let (px, py, _, _) = window_rect(parent.hwnd);
    let (x, y, w, h) = window_rect(dialog.form.hwnd);
    assert_eq!((w, h), (COLLECTGUIDS_WIDTH, COLLECTGUIDS_HEIGHT));
    if !modtool_gui::native::offscreen_ui_enabled() {
        assert_eq!(
            (x, y),
            (
                px + COLLECTGUIDS_OWNER_OFFSET.0,
                py + COLLECTGUIDS_OWNER_OFFSET.1
            )
        );
    }

    assert_eq!(dialog.lowest(), BASE_GUID_LOWEST);
    assert_eq!(dialog.rows().len(), 1);
    assert_eq!(dialog.rows()[0].name, "alien_mid");
    assert!(!dialog.rows()[0].checked, "1450000000 is not < 1400000000");
    assert!(dialog.mapping().is_empty());
    assert_eq!(dialog.form.listview_count("$LFIXERLIST"), 1);
    assert_eq!(dialog.form.listview_cell("$LFIXERLIST", 0, 0), "alien_mid");
    assert_eq!(dialog.form.listview_cell("$LFIXERLIST", 0, 1), "Alien");
    assert!(!dialog.form.listview_is_checked("$LFIXERLIST", 0));

    // Select-all / select-none side buttons.
    click(&mut dialog, "$BTIGNORESELALL");
    assert!(dialog.form.listview_is_checked("$LFIXERLIST", 0));
    click(&mut dialog, "$BTIGNORESELNONE");
    assert!(!dialog.form.listview_is_checked("$LFIXERLIST", 0));

    // Help button: INFOBOX("#fixguids") via the injected handler.
    click(&mut dialog, "$BTIGNOREHELP");
    assert_eq!(dialog.last_help_anchor(), Some("#fixguids"));
    assert_eq!(*help_calls.lock().unwrap(), vec!["#fixguids".to_owned()]);

    // Base-GUID prompt: "Enter a valid GUID to start with".
    click(&mut dialog, "$BTIGNOREDISABLE");
    assert!(dialog.prompt_active());
    assert!(!dialog.form.is_enabled());
    // Non-numeric text leaves $LOWEST unchanged (AutoIt Int("abc") = 0 = "").
    assert!(dialog.submit_base_guid("abc"));
    assert!(!dialog.prompt_active());
    assert!(dialog.form.is_enabled());
    assert_eq!(dialog.lowest(), BASE_GUID_LOWEST);
    assert!(!dialog.form.listview_is_checked("$LFIXERLIST", 0));
    // Value below $G_BASEGUIDLOWEST is clamped to 1400000000.
    click(&mut dialog, "$BTIGNOREDISABLE");
    assert!(dialog.submit_base_guid("100"));
    assert_eq!(dialog.lowest(), BASE_GUID_LOWEST);
    // Raising the base GUID above 1450000000 rescans and flags the mod.
    click(&mut dialog, "$BTIGNOREDISABLE");
    assert!(dialog.submit_base_guid("1460000000"));
    assert_eq!(dialog.lowest(), 1_460_000_000);
    assert!(dialog.rows()[0].checked);
    assert!(dialog.form.listview_is_checked("$LFIXERLIST", 0));
    assert_eq!(dialog.mapping(), &[(1_450_000_000, 1_460_000_000)]);
    // Prompt cancel keeps the current lowest.
    click(&mut dialog, "$BTIGNOREDISABLE");
    assert!(dialog.cancel_base_guid_prompt());
    assert_eq!(dialog.lowest(), 1_460_000_000);
    assert_eq!(dialog.mapping(), &[(1_450_000_000, 1_460_000_000)]);

    // Language switch keeps rows/mapping/selection and swaps spec texts.
    dialog
        .set_language(parent.hwnd, Lang::German)
        .expect("German form");
    assert_eq!(dialog.form.text("$BTOK"), "Mods ändern");
    assert_eq!(dialog.form.text("$BTCANCEL"), "Abbruch");
    assert_eq!(dialog.rows().len(), 1);
    assert!(dialog.form.listview_is_checked("$LFIXERLIST", 0));
    assert_eq!(dialog.mapping(), &[(1_450_000_000, 1_460_000_000)]);

    // Cancel button → finished, not accepted (source Return 0).
    assert!(click(&mut dialog, "$BTCANCEL"));
    assert!(dialog.is_finished());
    assert!(!dialog.is_accepted());
    let result = dialog.result();
    assert!(!result.accepted);
    assert_eq!(result.fixed_mods, 0);

    // Esc and window close also cancel.
    let make = || {
        let options = CollectGuidsOptions {
            mod_root: dir.path().to_path_buf(),
            original_texts: Some(BTreeSet::new()),
            open_help: no_help(),
            ..CollectGuidsOptions::default()
        };
        CollectGuidsDialog::open(parent.hwnd, Lang::English, &resources, options).unwrap()
    };
    let mut esc_dialog = make();
    assert!(esc_dialog.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: 0,
    }));
    assert!(!esc_dialog.is_accepted());
    let mut close_dialog = make();
    let hwnd = close_dialog.form.hwnd as isize;
    assert!(close_dialog.handle_event(UiEvent::Close { window: hwnd }));
    assert!(!close_dialog.is_accepted());
}

#[test]
fn collectguids_fixes_checked_mods_with_backups_and_purge_question() {
    let resources = resources();
    let parent = make_parent(&resources);
    let dir = tempdir().expect("tempdir");
    let mod_root = dir.path().join("mods");
    let folder = mod_root.join("alien_fix");
    let assets_path = folder.join("data/config/export/main/asset/assets.xml");
    let texts_path = folder.join("data/config/gui/texts_german.xml");
    let assets_original = assets_xml("1300000010", "1300000011");
    let texts_original = texts_xml(&[("1300000010", "Alien name"), ("1300000011", "Alien desc")]);
    write_file(&assets_path, &assets_original);
    write_file(&texts_path, &texts_original);

    let options = CollectGuidsOptions {
        mod_root: mod_root.clone(),
        lowest: BASE_GUID_LOWEST,
        language: "german".to_owned(),
        original_texts: Some(BTreeSet::new()),
        modal: true,
        open_help: no_help(),
        on_opened: None,
    };
    let mut dialog =
        CollectGuidsDialog::open(parent.hwnd, Lang::English, &resources, options).expect("open");
    assert_eq!(dialog.rows().len(), 1);
    assert!(dialog.rows()[0].checked);
    // 2 occurrences in assets.xml + 2 in texts_german.xml.
    assert_eq!(dialog.rows()[0].problems, 4);
    assert_eq!(
        dialog.mapping(),
        &[
            (1_300_000_010, 1_400_000_000),
            (1_300_000_011, 1_400_000_001)
        ]
    );
    assert!(dialog.form.listview_is_checked("$LFIXERLIST", 0));

    // $BTOK runs MODCOLLECTFIXMOD and asks the purge question.
    assert!(!click(&mut dialog, "$BTOK"));
    assert!(!dialog.is_finished(), "waiting for the purge answer");
    assert_eq!(
        dialog.pending_purge_question(),
        Some(translate(Lang::English, PURGE_QUESTION).as_str())
    );
    assert_eq!(
        dialog.pending_purge_question(),
        Some("You should purge cache files now. Do it?")
    );
    assert_eq!(dialog.fix_records().len(), 1);
    assert_eq!(dialog.fix_records()[0].mod_name, "alien_fix");
    match &dialog.fix_records()[0].outcome {
        Ok(ModFixOutcome::Fixed(report)) => {
            assert_eq!(report.texts_file, texts_path);
            assert_eq!(report.texts_replacements, 2);
            assert_eq!(report.assets_file.as_deref(), Some(assets_path.as_path()));
            assert_eq!(report.assets_replacements, 2);
            assert_eq!(report.backups_created.len(), 2);
        }
        other => panic!("expected Fixed report, got {other:?}"),
    }
    // Files were fixed structurally (parsed, not string-matched) and backups
    // keep the original bytes.
    let assets_fixed = fs::read_to_string(&assets_path).unwrap();
    let assets_doc = modtool_core::asset_xml::Document::parse_bytes(assets_fixed.as_bytes())
        .expect("fixed assets.xml is well-formed");
    let root = assets_doc.root_element().unwrap();
    let mut seen_standard = Vec::new();
    for standard in assets_doc.descendants_named(root, "Standard") {
        seen_standard.push(
            assets_doc
                .child_text(standard, "GUID")
                .map(|text| text.into_owned())
                .unwrap_or_default(),
        );
        seen_standard.push(
            assets_doc
                .child_text(standard, "InfoDescription")
                .map(|text| text.into_owned())
                .unwrap_or_default(),
        );
    }
    assert_eq!(seen_standard, vec!["1400000000", "1400000001"]);
    assert!(!assets_fixed.contains(">1300000010<"));
    assert!(!assets_fixed.contains(">1300000011<"));
    let texts_fixed = fs::read_to_string(&texts_path).unwrap();
    let texts_doc = modtool_core::asset_xml::Document::parse_bytes(texts_fixed.as_bytes())
        .expect("fixed texts_german.xml is well-formed");
    let text_root = texts_doc.root_element().unwrap();
    let guids: Vec<String> = texts_doc
        .descendants_named(text_root, "Text")
        .filter_map(|node| texts_doc.child_text(node, "GUID"))
        .map(|text| text.into_owned())
        .collect();
    assert_eq!(guids, vec!["1400000000", "1400000001"]);
    assert_eq!(
        fs::read_to_string(assets_path.with_extension("xml.guid")).unwrap(),
        assets_original
    );
    assert_eq!(
        fs::read_to_string(texts_path.with_extension("xml.guid")).unwrap(),
        texts_original
    );

    // Answer no to the purge question: accepted, no purge request, no notice.
    dialog.answer_purge(false);
    assert!(dialog.is_finished());
    assert!(dialog.is_accepted());
    assert!(!dialog.purge_requested());
    assert!(dialog.notice().is_none());
    let result = dialog.result();
    assert!(result.accepted);
    assert_eq!(result.fixed_mods, 1);
    assert!(!result.purge_requested);
    assert!(result.notice.is_none());

    // Fresh fixture: answering yes records the honest cache-purge notice.
    let dir2 = tempdir().unwrap();
    let mod_root2 = dir2.path().join("mods");
    write_file(
        &mod_root2.join("alien_two/data/config/export/main/asset/assets.xml"),
        &assets_xml("1300000020", "0"),
    );
    write_file(
        &mod_root2.join("alien_two/data/config/gui/texts_german.xml"),
        &texts_xml(&[("1300000020", "Alien two")]),
    );
    let options = CollectGuidsOptions {
        mod_root: mod_root2,
        original_texts: Some(BTreeSet::new()),
        open_help: no_help(),
        ..CollectGuidsOptions::default()
    };
    let mut dialog2 =
        CollectGuidsDialog::open(parent.hwnd, Lang::English, &resources, options).unwrap();
    assert!(!click(&mut dialog2, "$BTOK"));
    assert!(dialog2.pending_purge_question().is_some());
    // Enter during the pending question answers yes.
    assert!(dialog2.handle_event(UiEvent::Key {
        vk: 0x0D,
        ctrl: false,
        window: 0,
    }));
    assert!(dialog2.is_finished());
    assert!(dialog2.is_accepted());
    assert!(dialog2.purge_requested());
    let notice = dialog2.notice().expect("honest notice");
    assert!(notice.contains("not ported"), "{notice}");
    assert!(notice.contains("RELOADAPP"), "{notice}");
    let result2 = dialog2.result();
    assert!(result2.purge_requested);
    assert!(result2.notice.unwrap().contains("not ported"));
}

#[test]
fn collectguids_skipped_mods_do_not_count_as_fixed() {
    let resources = resources();
    let parent = make_parent(&resources);
    let dir = tempdir().expect("tempdir");
    // assets.xml with a problem GUID but no texts_<language>.xml: the backend
    // returns ModFixOutcome::Skipped(MissingTexts).
    write_file(
        &dir.path()
            .join("alien_notexts/data/config/export/main/asset/assets.xml"),
        &assets_xml("1300000030", "1300000031"),
    );
    let options = CollectGuidsOptions {
        mod_root: dir.path().to_path_buf(),
        original_texts: Some(BTreeSet::new()),
        open_help: no_help(),
        ..CollectGuidsOptions::default()
    };
    let mut dialog =
        CollectGuidsDialog::open(parent.hwnd, Lang::English, &resources, options).unwrap();
    assert!(dialog.rows()[0].checked);
    assert!(click(&mut dialog, "$BTOK"));
    assert!(dialog.is_finished(), "no purge question without fixed mods");
    assert!(dialog.is_accepted());
    assert!(dialog.pending_purge_question().is_none());
    assert!(
        dialog.fix_records()[0].outcome == Ok(ModFixOutcome::Skipped(ModFixSkip::MissingTexts))
    );
    let result = dialog.result();
    assert_eq!(result.fixed_mods, 0);
    assert!(result.accepted);
    assert!(!result.purge_requested);
    assert_eq!(
        describe_skip(ModFixSkip::MissingTexts),
        "missing texts file"
    );
}

// ---------------------------------------------------------------------------
// Blocking helper
// ---------------------------------------------------------------------------

#[test]
fn collectguids_blocking_helper_modal_hook_cancel_and_skip() {
    let resources = resources();
    let parent = make_parent(&resources);
    let parent_raw = parent.hwnd as isize;
    let dir = tempdir().expect("tempdir");
    write_file(
        &dir.path()
            .join("alien_notexts/data/config/export/main/asset/assets.xml"),
        &assets_xml("1300000040", "1300000041"),
    );

    // Accepted path with 0 fixed mods (skipped): hook clicks $BTOK; loop ends
    // without a purge dialog. $G_DESATURATE_VALUE = -50:
    // DESATURATEGUI_ON($PARENT, -50) (67087).
    set_desaturation_override(Some(-50));
    let disabled = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = Arc::clone(&disabled);
    let options = CollectGuidsOptions {
        mod_root: dir.path().to_path_buf(),
        original_texts: Some(BTreeSet::new()),
        modal: true,
        open_help: no_help(),
        on_opened: Some(Box::new(move |dialog: &mut CollectGuidsDialog| {
            flag.store(
                unsafe { IsWindowEnabled(parent_raw as _) == 0 },
                std::sync::atomic::Ordering::SeqCst,
            );
            assert!(
                dialog.desaturation_active(),
                "collect-GUIDs desaturation active during the modal loop"
            );
            let guard = dialog.desaturation().expect("guard exposed");
            assert_eq!(guard.parent(), parent_raw as _);
            assert_eq!((guard.saturation(), guard.step()), (-50, -20));
            let status =
                active_desaturation(parent_raw as _).expect("collect-GUIDs guard registered");
            assert_eq!((status.saturation, status.step), (-50, -20));
            let (px, py, _, _) = window_rect(parent_raw as _);
            let (x, y, w, h) = window_rect(dialog.form.hwnd);
            assert_eq!((w, h), (COLLECTGUIDS_WIDTH, COLLECTGUIDS_HEIGHT));
            if !modtool_gui::native::offscreen_ui_enabled() {
                assert_eq!(
                    (x, y),
                    (
                        px + COLLECTGUIDS_OWNER_OFFSET.0,
                        py + COLLECTGUIDS_OWNER_OFFSET.1
                    )
                );
            }
            assert_eq!(dialog.rows().len(), 1);
            let id = dialog.form.control_id_for_var("$BTOK").unwrap();
            let window = dialog.form.hwnd as isize;
            dialog.handle_event(UiEvent::Command {
                window,
                id,
                code: 0,
            });
        })),
        ..CollectGuidsOptions::default()
    };
    let result = mod_collect_guids(parent.hwnd, Lang::English, &resources, options);
    assert!(result.accepted);
    assert_eq!(result.fixed_mods, 0);
    assert_eq!(result.records.len(), 1);
    assert!(result.records[0].outcome == Ok(ModFixOutcome::Skipped(ModFixSkip::MissingTexts)));
    assert!(
        disabled.load(std::sync::atomic::Ordering::SeqCst),
        "parent disabled during the modal loop"
    );
    assert!(unsafe { IsWindowEnabled(parent.hwnd) != 0 });
    assert!(
        active_desaturation(parent.hwnd).is_none(),
        "collect-GUIDs desaturation released"
    );

    // Cancel path: hook clicks $BTCANCEL. `modal: false` skips both the
    // parent disable and the desaturation guard.
    let options = CollectGuidsOptions {
        mod_root: dir.path().to_path_buf(),
        original_texts: Some(BTreeSet::new()),
        modal: false,
        open_help: no_help(),
        on_opened: Some(Box::new(move |dialog: &mut CollectGuidsDialog| {
            assert!(
                unsafe { IsWindowEnabled(parent_raw as _) != 0 },
                "non-modal"
            );
            assert!(!dialog.desaturation_active());
            assert!(dialog.desaturation().is_none());
            assert!(active_desaturation(parent_raw as _).is_none());
            let id = dialog.form.control_id_for_var("$BTCANCEL").unwrap();
            let window = dialog.form.hwnd as isize;
            dialog.handle_event(UiEvent::Command {
                window,
                id,
                code: 0,
            });
        })),
        ..CollectGuidsOptions::default()
    };
    let result = mod_collect_guids(parent.hwnd, Lang::English, &resources, options);
    assert!(!result.accepted);
    assert_eq!(result.fixed_mods, 0);
    assert!(result.records.is_empty());
    assert!(active_desaturation(parent.hwnd).is_none());
    set_desaturation_override(None);
}

#[test]
fn collectguids_help_opens_native_html_panel() {
    let resources = resources();
    let parent = make_parent(&resources);
    let dir = tempdir().expect("tempdir");
    let options = CollectGuidsOptions {
        mod_root: dir.path().to_path_buf(),
        lowest: 0,
        language: "german".to_owned(),
        original_texts: Some(BTreeSet::new()),
        modal: true,
        open_help: None,
        on_opened: None,
    };
    let mut dialog =
        CollectGuidsDialog::open(parent.hwnd, Lang::English, &resources, options).expect("open");
    // INFOBOX("#fixguids") default path: native F49 HtmlPanel at #fixguids.
    assert!(!click(&mut dialog, "$BTIGNOREHELP"));
    assert_eq!(dialog.last_help_anchor(), Some("#fixguids"));
    assert!(dialog.notice().is_none(), "{:?}", dialog.notice());
    let panel = dialog.help_panel().expect("native help panel");
    assert!(panel.is_visible());
    assert_eq!(panel.current_tag(), "#fixguids");
    // Esc closes only the help panel.
    assert!(!dialog.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: 0,
    }));
    assert!(dialog.help_panel().is_none());
    assert!(!dialog.is_finished());
    // Panel Close button ($IDBUTTON_EXIT) also hides it.
    assert!(!click(&mut dialog, "$BTIGNOREHELP"));
    let panel = dialog.help_panel().expect("native help panel");
    let panel_hwnd = panel.hwnd() as isize;
    let exit_id = panel.form.control_id_for_var("$IDBUTTON_EXIT").unwrap();
    assert!(!dialog.handle_event(UiEvent::Command {
        window: panel_hwnd,
        id: exit_id,
        code: 0,
    }));
    assert!(dialog.help_panel().is_none());
    assert!(!dialog.is_finished());
}
