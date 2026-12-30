//! Real Win32 tests for the `NativeForm` quick-save adapter in
//! `quicksave.rs`: `capture_quick_state` / `apply_quick_state` /
//! `save_form_quick` / `load_form_quick` (`DEFSAVE`/`DEFLOAD`,
//! `_WINCONTROLS_SAVE`/`_WINCONTROLS_LOAD`, `LISTVIEWTOFILE`/`LISTVIEWFROMFILE`).
//!
//! The forms are built with `NativeForm::create` from `ControlSpec`s in
//! temporary workspaces only; the shipped `ModTool_5.5/` tree is never
//! written.

#![allow(clippy::field_reassign_with_default)]

use std::fs;
use std::path::PathBuf;

use modtool_gui::form::{Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WindowSpec};
use modtool_gui::native::{CreateOptions, NativeForm};
use modtool_gui::quicksave::{
    ApplyQuickReport, QuickControl, QuickListView, QuickSave, QuickSaveKind, QuickSaveWorkspace,
    apply_quick_state, capture_quick_controls, capture_quick_state, load_form_quick, load_quick,
    save_form_quick,
};
use modtool_gui::resources::Resources;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;

const TEST_WINDOW: WindowSpec = WindowSpec {
    title: "QuickSave Form Adapter",
    width: 640,
    height: 480,
    style: 0x8000_0000, // WS_POPUP
    exstyle: 0,
    color_key: 0,
    background: 0x00DA_CFA7,
    function: "TEST_QUICKSAVE_FORM",
    source_line: 1,
};

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn control(
    instance: &'static str,
    kind: Kind,
    var: &'static str,
    text: &'static str,
    visible: bool,
    style_value: i32,
) -> ControlSpec {
    ControlSpec {
        instance,
        line: 1,
        function: "TEST_QUICKSAVE_FORM",
        kind,
        var,
        text_key: "",
        text_en: text,
        text_de: text,
        rect: Rect::new(0, 0, 120, 24),
        style_value,
        style_expr: "",
        exstyle_value: -1,
        exstyle_expr: "",
        parent: "",
        image: "",
        images: &[],
        dynamic_image: false,
        tooltip_key: "",
        tooltip_en: "",
        tooltip_de: "",
        font: FontSpec::new(10.0, 400, "Bookman Old Style"),
        fg: -1,
        bg: -3,
        visible,
        enabled: true,
        checked: false,
        condition: Condition::None,
        init_kinds: &[],
        init_lines: &[],
    }
}

/// Main test form: Static label, visible + hidden Edit, Checkbox, tri-state
/// Checkbox, ComboBox, ComboBoxEx32, ListView (2 columns) and push Button.
fn main_specs() -> &'static [ControlSpec] {
    Box::leak(
        vec![
            control("QS-I0001", Kind::Label, "$LBL", "Initial label", true, -1),
            control("QS-I0002", Kind::Edit, "$EDIT1", "", true, -1),
            control("QS-I0003", Kind::Edit, "$EDIT2", "", false, -1),
            control("QS-I0004", Kind::Checkbox, "$CHK", "Enabled", true, -1),
            control("QS-I0005", Kind::Checkbox, "$TRI", "Tri", true, 6),
            control("QS-I0006", Kind::Combo, "$COMBO", "", true, -1),
            control("QS-I0007", Kind::ComboBoxEx, "$COMBOEX", "", true, -1),
            control("QS-I0008", Kind::ListView, "$LIST", "Name|GUID", true, -1),
            control("QS-I0009", Kind::Button, "$BTN", "Save", true, -1),
        ]
        .into_boxed_slice(),
    )
}

fn create_form(specs: &'static [ControlSpec]) -> NativeForm {
    let resources = resources();
    NativeForm::create(
        &TEST_WINDOW,
        specs,
        &[],
        &resources,
        Lang::English,
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    )
    .expect("test form is created")
}

fn header_column_count(form: &NativeForm, var: &str) -> usize {
    let Some(hwnd) = form.hwnd_by_var(var) else {
        return 0;
    };
    let header = unsafe {
        SendMessageW(hwnd, 0x101F /* LVM_GETHEADER */, 0, 0)
    } as HWND;
    if header.is_null() {
        return 0;
    }
    unsafe {
        SendMessageW(header, 0x1200 /* HDM_GETITEMCOUNT */, 0, 0)
    }
    .max(0) as usize
}

fn combo_items(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

fn set_source_values(form: &NativeForm) {
    form.set_text("$LBL", "Source label");
    form.set_text("$EDIT1", "Hello");
    form.set_text("$EDIT2", "Hidden value");
    form.set_check_state("$CHK", 1);
    form.set_check_state("$TRI", 2);
    form.set_text("$BTN", "Save");
    let items = combo_items(&["Alpha", "Beta", "Gamma"]);
    form.combo_set_items("$COMBO", &items, Some(2));
    form.comboex_set_items("$COMBOEX", &items, Some(1));
    form.listview_add_row("$LIST", &["Alpha".to_owned(), "1010253".to_owned()]);
    form.listview_add_row("$LIST", &["Beta".to_owned(), "1010256".to_owned()]);
    form.listview_select("$LIST", 1);
    form.update_tip("$CHK", "Enable tip");
    assert_eq!(form.tip_text("$CHK").as_deref(), Some("Enable tip"));
}

fn set_target_values(form: &NativeForm) {
    form.set_text("$LBL", "Target label");
    form.set_text("$EDIT1", "Old");
    form.set_text("$EDIT2", "Old hidden");
    form.set_check_state("$CHK", 0);
    form.set_check_state("$TRI", 0);
    form.set_text("$BTN", "Cancel");
    let items = combo_items(&["One", "Two", "Three"]);
    form.combo_set_items("$COMBO", &items, Some(0));
    form.comboex_set_items("$COMBOEX", &items, Some(0));
    form.listview_add_row("$LIST", &["Old".to_owned(), "0".to_owned()]);
    form.listview_select("$LIST", 0);
}

#[test]
fn form_quick_save_load_roundtrip_restores_controls_and_listview() {
    let specs = main_specs();
    let source = create_form(specs);
    set_source_values(&source);
    assert!(!source.is_visible_var("$EDIT2"));

    // Capture: classes in first-appearance order, instances 1..N per class.
    let captured = capture_quick_state(&source, QuickSaveKind::Product, "C:/ModTool/icon.png")
        .expect("capture succeeds");
    assert_eq!(captured.kind, QuickSaveKind::Product);
    assert_eq!(captured.current_icon, "C:/ModTool/icon.png");
    let (controls, views) = capture_quick_controls(&source).expect("capture controls");
    assert_eq!(captured.controls, controls);
    assert_eq!(captured.list_views, views);
    assert_eq!(
        controls
            .iter()
            .map(|control| (control.class_name.as_str(), control.instance))
            .collect::<Vec<_>>(),
        vec![
            ("Static", 1),
            ("Edit", 1),
            ("Edit", 2),
            ("Button", 1),
            ("Button", 2),
            ("Button", 3),
            ("ComboBox", 1),
            ("ComboBoxEx32", 1),
            ("SysListView32", 1),
        ]
    );
    assert_eq!(captured.control("Static", 1).unwrap().text, "Source label");
    assert_eq!(captured.control("Edit", 1).unwrap().text, "Hello");
    assert_eq!(captured.control("Edit", 2).unwrap().text, "Hidden value");
    assert_eq!(captured.control("Edit", 2).unwrap().state, "4");
    assert_eq!(captured.control("Button", 1).unwrap().text, "Enabled");
    assert_eq!(captured.control("Button", 1).unwrap().state, "1");
    assert_eq!(captured.control("Button", 1).unwrap().tip, "Enable tip");
    assert_eq!(captured.control("Button", 2).unwrap().state, "2");
    assert_eq!(captured.control("Button", 3).unwrap().text, "Save");
    assert_eq!(captured.control("Button", 3).unwrap().state, "4");
    assert_eq!(captured.control("ComboBox", 1).unwrap().state, "2");
    assert_eq!(
        captured.control("ComboBox", 1).unwrap().text,
        source.text("$COMBO")
    );
    assert_eq!(captured.control("ComboBoxEx32", 1).unwrap().state, "1");
    assert_eq!(
        captured.control("ComboBoxEx32", 1).unwrap().text,
        source.text("$COMBOEX")
    );
    assert_eq!(captured.control("SysListView32", 1).unwrap().state, "4");
    assert_eq!(
        captured.list_views,
        vec![QuickListView {
            instance: 1,
            rows: vec![
                vec!["Alpha".to_owned(), "1010253".to_owned()],
                vec!["Beta".to_owned(), "1010256".to_owned()],
            ],
        }]
    );

    // DEFSAVE into a temp workspace (sandbox-only; shipped tree untouched).
    let temp = tempfile::tempdir().expect("tempdir");
    let workspace = QuickSaveWorkspace::new(temp.path().join("ModTool"));
    let shipped = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../ModTool_5.5/ModTool/Temp/products.quick");
    let shipped_before = shipped.exists();
    let report = save_form_quick(
        &source,
        &workspace,
        QuickSaveKind::Product,
        "C:/ModTool/icon.png",
    )
    .expect("save_form_quick");
    assert_eq!(report.controls, 9);
    assert_eq!(report.list_view_files.len(), 1);
    assert_eq!(report.path, workspace.quick_path(QuickSaveKind::Product));
    assert!(report.path.starts_with(temp.path()));
    assert!(
        report
            .list_view_files
            .iter()
            .all(|path| path.starts_with(temp.path()))
    );
    assert_eq!(
        fs::read_to_string(&report.list_view_files[0]).unwrap(),
        "2\r\nAlpha|1010253\r\nBeta|1010256\r\n"
    );
    let main_text = fs::read_to_string(&report.path).unwrap();
    assert!(main_text.starts_with("C:\\ModTool\\icon.png\r\n"));
    assert!(main_text.contains("Button_1|Enabled|1|Enable tip\r\n"));
    assert!(main_text.contains("Button_2|Tri|2|\r\n"));
    assert!(main_text.contains("ComboBoxEx32_1|"));
    assert_eq!(shipped.exists(), shipped_before);

    // DEFLOAD into a different form with differing initial values.
    let target = create_form(specs);
    set_target_values(&target);
    assert_eq!(target.listview_selected("$LIST"), Some(0));
    assert_eq!(target.combo_selected("$COMBO"), Some(0));
    assert_eq!(target.comboex_selected("$COMBOEX"), Some(0));
    let applied =
        load_form_quick(&target, &workspace, QuickSaveKind::Product).expect("load_form_quick");
    assert!(applied.loaded);
    assert_eq!(applied.kind, Some(QuickSaveKind::Product));
    assert_eq!(
        applied.current_icon.as_deref(),
        Some("C:\\ModTool\\icon.png")
    );
    assert_eq!(applied.applied_controls, 9);
    assert_eq!(applied.skipped_controls, 0);
    assert_eq!(applied.applied_edits, 3);
    assert_eq!(applied.applied_buttons, 3);
    assert_eq!(applied.applied_combos, 1);
    assert_eq!(applied.applied_comboex, 1);
    assert_eq!(applied.applied_list_views, 1);
    assert_eq!(applied.rows_restored, 2);
    assert_eq!(applied.skipped_unknown, 0);
    assert_eq!(applied.skipped_unsupported, 0);
    assert_eq!(applied.skipped_invalid, 0);
    assert!(applied.skipped_keys.is_empty());

    assert_eq!(target.text("$LBL"), "Source label");
    assert_eq!(target.text("$EDIT1"), "Hello");
    assert_eq!(target.text("$EDIT2"), "Hidden value");
    assert!(!target.is_visible_var("$EDIT2"));
    assert_eq!(target.check_state("$CHK"), 1);
    assert_eq!(target.check_state("$TRI"), 2);
    assert_eq!(target.text("$BTN"), "Save");
    assert_eq!(target.check_state("$BTN"), 0);
    assert_eq!(target.combo_selected("$COMBO"), Some(2));
    assert_eq!(target.comboex_selected("$COMBOEX"), Some(1));
    assert_eq!(target.listview_count("$LIST"), 2);
    assert_eq!(
        target.listview_cells("$LIST", 0, 2),
        vec!["Alpha".to_owned(), "1010253".to_owned()]
    );
    assert_eq!(
        target.listview_cells("$LIST", 1, 2),
        vec!["Beta".to_owned(), "1010256".to_owned()]
    );
    // LISTVIEWFROMFILE resets content and adds rows only: no selection is
    // restored, existing columns stay intact; $TIP is not restored either.
    assert_eq!(target.listview_selected("$LIST"), None);
    assert_eq!(header_column_count(&target, "$LIST"), 2);
    assert_eq!(target.tip_text("$CHK"), None);

    // DEFLOAD consume semantics: main file and sidecar are removed.
    assert!(!workspace.quick_path(QuickSaveKind::Product).exists());
    assert!(!workspace.list_view_path(QuickSaveKind::Product, 1).exists());
    let missing = load_form_quick(&target, &workspace, QuickSaveKind::Product)
        .expect("missing quick file is not an error");
    assert!(!missing.loaded);
    assert_eq!(missing.kind, Some(QuickSaveKind::Product));
    assert_eq!(missing.current_icon, None);
    assert_eq!(missing.applied_controls, 0);
    assert_eq!(missing.skipped_controls, 0);
}

#[test]
fn apply_quick_state_skips_missing_controls_and_handles_changed_combo_items() {
    let specs = main_specs();
    let source = create_form(specs);
    set_source_values(&source);
    let temp = tempfile::tempdir().expect("tempdir");
    let workspace = QuickSaveWorkspace::new(temp.path().join("ModTool"));
    save_form_quick(&source, &workspace, QuickSaveKind::Farm, "farm_icon.png")
        .expect("save_form_quick");
    let save: QuickSave = load_quick(&workspace, QuickSaveKind::Farm)
        .expect("load quick")
        .expect("quick file exists");

    // Target form omits the ListView class; ComboBox/ComboBoxEx now have only
    // one item while the saved selection indices are 2 and 1.
    let partial_specs: Vec<ControlSpec> = specs
        .iter()
        .copied()
        .filter(|spec| spec.var != "$LIST")
        .collect();
    let partial_specs: &'static [ControlSpec] = Box::leak(partial_specs.into_boxed_slice());
    let target = create_form(partial_specs);
    target.set_text("$EDIT1", "Unchanged");
    target.combo_set_items("$COMBO", &combo_items(&["Only"]), Some(0));
    target.comboex_set_items("$COMBOEX", &combo_items(&["OnlyEx"]), Some(0));
    target.listview_clear("$LIST");

    let report = apply_quick_state(&target, &save);
    assert!(report.loaded);
    assert_eq!(report.kind, Some(QuickSaveKind::Farm));
    assert_eq!(report.applied_controls, 8);
    assert_eq!(report.skipped_controls, 1);
    assert_eq!(report.skipped_unknown, 1);
    assert_eq!(report.skipped_unsupported, 0);
    assert_eq!(report.skipped_invalid, 0);
    assert_eq!(report.applied_list_views, 0);
    assert_eq!(report.applied_combos, 1);
    assert_eq!(report.applied_comboex, 1);
    assert_eq!(
        report.skipped_keys,
        vec!["SysListView32_1 (not present on form)".to_owned()]
    );
    assert_eq!(target.text("$EDIT1"), "Hello");
    assert_eq!(target.text("$EDIT2"), "Hidden value");
    assert_eq!(target.check_state("$CHK"), 1);
    assert_eq!(target.check_state("$TRI"), 2);
    // Out-of-range selections are cleared safely (no stale selection/panic).
    assert_eq!(target.combo_selected("$COMBO"), None);
    assert_eq!(target.comboex_selected("$COMBOEX"), None);
    // apply_quick_state is read-only for the files; DEFLOAD consumes them.
    assert!(workspace.quick_path(QuickSaveKind::Farm).is_file());
    assert!(workspace.list_view_path(QuickSaveKind::Farm, 1).is_file());
    let applied = load_form_quick(&target, &workspace, QuickSaveKind::Farm)
        .expect("load_form_quick consumes");
    assert_eq!(applied.applied_controls, 8);
    assert_eq!(applied.skipped_unknown, 1);
    assert!(!workspace.quick_path(QuickSaveKind::Farm).exists());
    assert!(!workspace.list_view_path(QuickSaveKind::Farm, 1).exists());
}

#[test]
fn apply_quick_state_reports_unsupported_invalid_and_unknown_controls() {
    let mut specs_vec = main_specs().to_vec();
    specs_vec.push(control("QS-I0010", Kind::Tab, "$TAB", "", true, -1));
    let specs: &'static [ControlSpec] = Box::leak(specs_vec.into_boxed_slice());
    let form = create_form(specs);
    form.set_text("$EDIT1", "Keep");
    form.set_text("$CHK", "Keep button");
    form.listview_add_row("$LIST", &["Keep".to_owned(), "0".to_owned()]);

    let save = QuickSave {
        kind: QuickSaveKind::Product,
        path: PathBuf::from("unused.quick"),
        current_icon: "icon.png".to_owned(),
        controls: vec![
            QuickControl::new("Edit", 1, "Changed", "4", ""),
            QuickControl::new("Button", 1, "Bad", "bogus", ""),
            QuickControl::new("SysTabControl32", 1, "", "4", ""),
            QuickControl::new("CustomClass", 1, "x", "4", ""),
            QuickControl::new("SysListView32", 1, "", "4", ""),
        ],
        list_views: vec![],
    };
    let report = apply_quick_state(&form, &save);
    assert!(report.loaded);
    assert_eq!(report.applied_controls, 2);
    assert_eq!(report.skipped_controls, 3);
    assert_eq!(report.applied_edits, 1);
    assert_eq!(report.applied_buttons, 0);
    assert_eq!(report.applied_list_views, 1);
    assert_eq!(report.rows_restored, 0);
    assert_eq!(report.skipped_unknown, 1);
    assert_eq!(report.skipped_unsupported, 1);
    assert_eq!(report.skipped_invalid, 1);
    assert_eq!(
        report.skipped_keys,
        vec![
            "Button_1 (invalid Button state \"bogus\")".to_owned(),
            "SysTabControl32_1 (class SysTabControl32 is not restorable)".to_owned(),
            "CustomClass_1 (not present on form)".to_owned(),
        ]
    );
    assert_eq!(form.text("$EDIT1"), "Changed");
    // Invalid Button state skips text/state mutation; Tab stays untouched.
    assert_eq!(form.text("$CHK"), "Keep button");
    assert_eq!(form.check_state("$CHK"), 0);
    // ListView control was applied with no sidecar rows: items cleared, header
    // columns preserved.
    assert_eq!(form.listview_count("$LIST"), 0);
    assert_eq!(header_column_count(&form, "$LIST"), 2);
}

#[test]
fn load_form_quick_missing_malformed_and_sidecar_errors_leave_files() {
    let specs = main_specs();
    let form = create_form(specs);
    form.set_text("$EDIT1", "Original");
    let temp = tempfile::tempdir().expect("tempdir");
    let workspace = QuickSaveWorkspace::new(temp.path().join("ModTool"));

    // Missing quick file: Ok with loaded == false, no changes.
    let missing: ApplyQuickReport =
        load_form_quick(&form, &workspace, QuickSaveKind::Product).expect("missing is Ok");
    assert!(!missing.loaded);
    assert_eq!(missing.applied_controls, 0);
    assert_eq!(missing.skipped_controls, 0);
    assert_eq!(form.text("$EDIT1"), "Original");

    // Malformed main line: Err, file stays on disk, form untouched.
    fs::create_dir_all(workspace.temp_dir()).expect("Temp dir");
    fs::write(
        workspace.quick_path(QuickSaveKind::Product),
        "icon.png\r\nEdit_1|only|three\r\n",
    )
    .expect("write malformed quick");
    let error = load_form_quick(&form, &workspace, QuickSaveKind::Product)
        .expect_err("malformed quick file fails");
    assert!(error.contains("line 2"), "{error}");
    assert!(error.contains("4"), "{error}");
    assert!(workspace.quick_path(QuickSaveKind::Product).is_file());
    assert_eq!(form.text("$EDIT1"), "Original");

    // Valid save with a ListView sidecar, then remove the sidecar: Err and the
    // main quick file stays untouched (no partial consume).
    let source = create_form(specs);
    set_source_values(&source);
    let report = save_form_quick(
        &source,
        &workspace,
        QuickSaveKind::Product,
        "C:/ModTool/icon.png",
    )
    .expect("save valid state");
    assert_eq!(report.list_view_files.len(), 1);
    fs::remove_file(&report.list_view_files[0]).expect("remove sidecar");
    let error = load_form_quick(&form, &workspace, QuickSaveKind::Product)
        .expect_err("missing sidecar fails");
    assert!(error.contains("sidecar"), "{error}");
    assert!(workspace.quick_path(QuickSaveKind::Product).is_file());
    assert_eq!(form.text("$EDIT1"), "Original");

    // Capture validation: a field containing the quick-file separator is an
    // error before any file is written.
    form.set_text("$EDIT1", "A|B");
    let error = save_form_quick(&form, &workspace, QuickSaveKind::Vehicle, "icon.png")
        .expect_err("separator in control text is rejected");
    assert!(error.contains("'|'"), "{error}");
    assert!(!workspace.quick_path(QuickSaveKind::Vehicle).exists());
}
