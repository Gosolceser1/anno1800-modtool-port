//! Tests for the native `CREATEMOD` (`F14`) dialog and its packaging
//! pipeline: generated F14 inventory, real Win32 form creation (360/600 px),
//! non-blocking interaction through synthetic `UiEvent`s, name/modinfo
//! validation, duplicate-GUID handling, overwrite confirmation, auto-install
//! hook, language switch, Enter/Esc/Close and a full round trip through
//! `package_mod`/`render_export_outputs` into temporary directories.
//!
//! Nothing here writes into the shipped read-only `ModTool_5.5/` tree; every
//! write target is a `tempfile` directory and the read-only `res/` folder is
//! only used for bitmap/font resources.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use modtool_features::export::{
    ExportLayout, ExportRequest, ExtraResource, ModelDimensions, ModelRequest,
};
use modtool_gui::createmod_ui::{
    COL_BLUE, COL_RED, COL_SHADE, CreateModDialog, CreateModInfo, CreateModRequest, NoticeLevel,
    clean_mod_name, open_create_mod, parse_dlc_dependencies, parse_id_list, target_folder_name,
    target_mod_dir, validate_mod_name_input,
};
use modtool_gui::dialogs::{active_desaturation, set_desaturation_override};
use modtool_gui::form::{Lang, WindowSpec};
use modtool_gui::form_data_extra::form;
use modtool_gui::native::{CreateOptions, NativeForm, inspect};
use modtool_gui::packaging::LANGUAGE_TEXT_FILES;
use modtool_gui::resources::Resources;
use modtool_mods::{
    DlcDependant, DlcDependency, GuidRangeDeclaration, LegacyEditor, ModInfo, ModOpsDocument,
};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetClientRect, GetWindow,
    GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, IsWindow,
    IsWindowVisible, PostMessageW, SendMessageW, WM_CLOSE,
};

const FACTORY_GUID: &str = "1400001000";
const FACTORY_DESC_GUID: &str = "1400001002";
const LVM_GETCOLUMNWIDTH: u32 = 0x101D;
const LVM_GETEXTENDEDLISTVIEWSTYLE: u32 = 0x1037;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn shipped_modtool() -> PathBuf {
    workspace_root().join("ModTool_5.5").join("ModTool")
}

fn shipped_res() -> PathBuf {
    shipped_modtool().join("res")
}

struct Fixture {
    temp: tempfile::TempDir,
    app: PathBuf,
    new_mods: PathBuf,
    mods_dir: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().expect("tempdir");
        let app = temp.path().join("app");
        for dir in ["res", "EditorFiles/_tAll", "bin", "modgraphics"] {
            fs::create_dir_all(app.join(dir)).expect("create app fixture dir");
        }
        fs::write(app.join("res/modtool.tag"), b"[ModTool]\r\n").expect("write res tag");
        let new_mods = app.join("new_mods");
        let mods_dir = temp.path().join("game").join("mods");
        Self {
            temp,
            app,
            new_mods,
            mods_dir,
        }
    }

    fn layout(&self) -> ExportLayout {
        ExportLayout::new(&self.app)
            .with_new_mods_dir(&self.new_mods)
            .with_author("Test Author")
            .with_version("24.10.2022")
    }

    /// Resources found in the read-only shipped `res/` for bitmaps/font, but
    /// with the fixture `app` as the ModTool directory (no HTML help).
    fn resources(&self) -> Resources {
        let res = shipped_res();
        Resources::discover(None, Some(&res), None, None, Some(&self.app))
    }
}

fn factory_save_xml() -> String {
    format!(
        r#"<?xml version="1.0"?>
<ModOps>
  <ModOp GUID="100451" Type="addNextSibling">
    <Asset>
      <Template>FactoryBuilding7</Template>
      <Values>
        <Standard>
          <GUID>{FACTORY_GUID}</GUID>
          <Name>Test Factory</Name>
          <InfoDescription>{FACTORY_DESC_GUID}</InfoDescription>
        </Standard>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#
    )
}

fn factory_export(fixture: &Fixture) -> ExportRequest {
    ExportRequest::new(
        fixture.layout(),
        LegacyEditor::Factory,
        "Test Factory",
        FACTORY_GUID,
    )
    .with_description("A test factory", FACTORY_DESC_GUID)
    .with_region("Moderate")
    .with_save_xml(factory_save_xml())
}

fn write_model_fixture(app: &Path) {
    let base = app.join("modgraphics/data/graphics/test");
    fs::create_dir_all(&base).expect("create model fixture");
    fs::write(
        base.join("model.cfg"),
        b"<Model>\n  <ADJUST_TO_TERRAIN_HEIGHT>\n</Model>\n",
    )
    .expect("write cfg");
    fs::write(
        base.join("model.ifo"),
        b"<Info>\n  <Foo>bar</Foo>\n</Info>\n<Trailing>kept</Trailing>\n",
    )
    .expect("write ifo");
    fs::write(base.join("texture.dds"), b"fake texture").expect("write texture");
}

fn model_request() -> ModelRequest {
    ModelRequest {
        model_path: "data/graphics/test/model.cfg".to_owned(),
        dimensions: ModelDimensions::new(4.0, 6.0).expect("dimensions"),
        zero_terrain_height: true,
        copy_graphics_folder: false,
        add_build_blocker: true,
    }
}

fn write_duplicate_mod(fixture: &Fixture, folder: &str, guid: &str) {
    write_duplicate_mod_guids(fixture, folder, &[guid]);
}

fn write_duplicate_mod_guids(fixture: &Fixture, folder: &str, guids: &[&str]) {
    let dir = fixture
        .new_mods
        .join(folder)
        .join("data/config/export/main/asset");
    fs::create_dir_all(&dir).expect("create duplicate mod dir");
    let standards = guids
        .iter()
        .map(|guid| format!("        <Standard><GUID>{guid}</GUID></Standard>"))
        .collect::<Vec<_>>()
        .join("\n");
    let xml = format!(
        r#"<ModOps>
  <ModOp GUID="1" Type="replace" Path="/">
    <Asset>
      <Template>FactoryBuilding7</Template>
      <Values>
{standards}
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#
    );
    fs::write(dir.join("assets.xml"), xml).expect("write duplicate assets");
}

fn hwnd_text(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return String::new();
    }
    let mut buffer = vec![0u16; len as usize + 1];
    let copied = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
}

/// Text of a control identified by its F14 instance id (including anonymous
/// labels that have no AutoIt variable).
fn instance_text(dialog: &CreateModDialog, instance: &str) -> String {
    let hwnd = dialog
        .form
        .hwnd_by_instance(instance)
        .unwrap_or_else(|| panic!("{instance} exists"));
    hwnd_text(hwnd)
}

fn client_size(dialog: &CreateModDialog) -> (i32, i32) {
    let mut rect = RECT::default();
    unsafe {
        GetClientRect(dialog.form.hwnd, &mut rect);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

fn relative_rect(dialog: &CreateModDialog, instance: &str) -> (i32, i32, i32, i32) {
    let mut window_rect = RECT::default();
    unsafe {
        GetWindowRect(dialog.form.hwnd, &mut window_rect);
    }
    let hwnd = dialog
        .form
        .hwnd_by_instance(instance)
        .unwrap_or_else(|| panic!("{instance} exists")) as isize;
    let children = inspect::children(dialog.form.hwnd);
    let child = children
        .iter()
        .find(|child| child.hwnd == hwnd)
        .unwrap_or_else(|| panic!("{instance} is a real child window"));
    (
        child.rect.0 - window_rect.left,
        child.rect.1 - window_rect.top,
        child.rect.2,
        child.rect.3,
    )
}

fn make_parent(resources: &Resources, title: &'static str) -> NativeForm {
    let window = WindowSpec {
        title,
        width: 400,
        height: 300,
        style: 0x8000_0000, // WS_POPUP
        exstyle: 0,
        color_key: 0,
        background: 0x00DA_CF_A7,
        function: "CREATEMOD_TEST_PARENT",
        source_line: 0,
    };
    NativeForm::create(
        &window,
        &[],
        &[],
        resources,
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
    unsafe {
        EnumWindows(Some(callback), &mut search as *mut Search as LPARAM);
    }
    if search.found.is_null() {
        None
    } else {
        Some(search.found)
    }
}

fn wait_modal_dialog(parent: HWND) -> HWND {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(dialog) = find_owned_dialog(parent)
            && unsafe { IsWindowEnabled(parent) } == 0
        {
            return dialog;
        }
        assert!(
            Instant::now() < deadline,
            "modal dialog did not appear (parent {parent:p})"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn open_create_mod_blocking_helper_desaturates_parent() {
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let request = CreateModRequest::new(factory_export(&fixture));
    let parent = make_parent(&resources, "createmod-desaturation");
    // $G_DESATURATE_VALUE = -50: DESATURATEGUI_ON($PARENT, -50) (53065).
    set_desaturation_override(Some(-50));
    let parent_raw = parent.hwnd as isize;
    let driver = std::thread::spawn(move || {
        let parent = parent_raw as HWND;
        let dialog = wait_modal_dialog(parent);
        assert_eq!(unsafe { IsWindowEnabled(parent) }, 0, "parent disabled");
        assert_ne!(unsafe { IsWindowVisible(dialog) }, 0);
        let status = active_desaturation(parent).expect("CREATEMOD desaturation active");
        assert_eq!(status.parent, parent);
        assert_eq!((status.saturation, status.step), (-50, -20));
        unsafe {
            PostMessageW(dialog, WM_CLOSE, 0, 0);
        }
    });
    let result = open_create_mod(parent.hwnd, Lang::English, &resources, &request);
    driver.join().unwrap();
    assert!(result.is_none(), "cancel returns no result");
    assert_ne!(
        unsafe { IsWindowEnabled(parent.hwnd) },
        0,
        "parent re-enabled"
    );
    assert!(
        active_desaturation(parent.hwnd).is_none(),
        "CREATEMOD desaturation released"
    );
    assert!(find_owned_dialog(parent.hwnd).is_none());
    assert!(!fixture.new_mods.join("_test_factory_aw").exists());
    set_desaturation_override(None);
}

// ---------------------------------------------------------------------------
// F14 inventory and real Win32 creation
// ---------------------------------------------------------------------------

#[test]
fn f14_spec_matches_autoit_inventory() {
    let spec = form("F14").expect("F14 is registered");
    assert_eq!(spec.id, "F14");
    assert_eq!(spec.function, "CREATEMOD");
    assert_eq!(spec.kind, "dialog");
    assert_eq!(spec.inventory_total, 25);
    assert_eq!(spec.controls.len(), 24);
    assert_eq!(spec.menus.len(), 0);
    assert_eq!(spec.skipped.len(), 1);
    assert_eq!(spec.skipped[0].instance, "F14-I0015");
    assert_eq!(spec.skipped[0].kind, "ListViewItem");
    assert_eq!(spec.secondary_windows.len(), 1);
    assert_eq!(spec.secondary_windows[0].function, "SHOWINFOMSG");
    assert_eq!(spec.secondary_windows[0].source_line, 55457);
    assert_eq!(spec.window.title, "");
    assert_eq!(
        spec.window.width, 0,
        "unresolved $GUIW in the generated table"
    );
    assert_eq!(spec.window.height, 280);
    assert_eq!(spec.window.style, 0x8000_0000);
    assert_eq!(spec.window.exstyle, 0x0008_0000);
    assert_eq!(spec.window.color_key, 0x00FF_00FF);
    assert_eq!(spec.window.background, 0x00DA_CFA7);
    assert_eq!(spec.window.function, "CREATEMOD");
    assert_eq!(spec.window.source_line, 53103);

    let by_instance = |instance: &str| {
        spec.controls
            .iter()
            .find(|control| control.instance == instance)
            .unwrap_or_else(|| panic!("{instance} exists"))
    };

    let help = by_instance("F14-I0009");
    assert_eq!(help.var, "$BTHELPSAVE");
    assert_eq!(help.line, 53105);
    assert_eq!(help.image, "bt_help.bmp");
    assert_eq!(help.style_value, 128); // $BS_BITMAP

    let title = by_instance("F14-I0010");
    assert_eq!(title.text_en, "Export MOD");
    assert_eq!(title.text_de, "MOD exportieren");
    assert_eq!(title.font.pt, 20.0);
    assert_eq!(title.font.weight, 800);
    assert_eq!(title.font.face, "Bookman Old Style");
    assert_eq!(title.fg, 15_843_084);
    assert_eq!(title.bg, -2);

    let list = by_instance("F14-I0013");
    assert_eq!(list.var, "$G_DBLLIST");
    assert_eq!(list.text_en, "Affected mods");
    assert_eq!(list.text_de, "Betroffen");
    assert_eq!(
        (list.rect.x, list.rect.y, list.rect.w, list.rect.h),
        (368, 104, 208, 124)
    );
    assert_eq!(list.style_value, 9);
    assert_eq!(list.exstyle_value, 4);
    assert_eq!(list.bg, 14_735_028);

    let delete = by_instance("F14-I0014");
    assert_eq!(delete.var, "$BTDELETEDBL");
    assert_eq!(delete.text_en, "Delete selected");
    assert_eq!(delete.text_de, "Ausgewählte löschen");
    assert_eq!(delete.bg, 15_769_760);

    let warning = by_instance("F14-I0011");
    assert_eq!(warning.text_en, "Warning");
    assert_eq!(warning.text_de, "Warnung");
    assert_eq!(warning.fg, 8_388_608);
    let double = by_instance("F14-I0012");
    assert_eq!(double.text_en, "Double GUIDs found.");
    assert_eq!(double.text_de, "GUID bereits vorhanden.");

    let obj_name = by_instance("F14-I0017");
    assert_eq!(obj_name.var, "$IOBJNAME_SAVE");
    assert_eq!(obj_name.fg, 128);
    assert_eq!(obj_name.font.pt, 12.0);

    let mod_name = by_instance("F14-I0019");
    assert_eq!(mod_name.var, "$IMODNAME_SAVE");
    assert_eq!(mod_name.kind, modtool_gui::form::Kind::Input);
    assert_eq!(mod_name.bg, 16_445_383);
    assert_eq!(mod_name.rect.x, 118);

    let guids_edit = by_instance("F14-I0021");
    assert_eq!(guids_edit.var, "$IGUIDS_SAVE");
    assert_eq!(guids_edit.kind, modtool_gui::form::Kind::Edit);
    assert_eq!(guids_edit.style_value, 2112);
    assert_eq!(guids_edit.bg, 14_340_007);

    let cancel = by_instance("F14-I0022");
    assert_eq!(cancel.var, "$BTCANCEL_SAVE");
    assert_eq!(cancel.text_en, "Cancel");
    assert_eq!(cancel.text_de, "Abbruch");
    assert_eq!(cancel.bg, 16_752_800);

    let install = by_instance("F14-I0023");
    assert_eq!(install.var, "$CBSAVE_SAVEINSTALL");
    assert_eq!(install.text_en, "Install");
    assert_eq!(install.text_de, "Installieren");
    assert!(install.checked);
    assert!(install.enabled);
    assert_eq!(install.font.pt, 8.0);

    let model = by_instance("F14-I0024");
    assert_eq!(model.var, "$CBSAVE_SAVEINSTALLMODELS");
    assert_eq!(model.text_en, "Model");
    assert_eq!(model.text_de, "Modell");
    assert!(model.checked);
    assert!(!model.enabled);
    assert_eq!(
        model.tooltip_en,
        "Tick this if using a custom model or a model from another mod"
    );

    let save = by_instance("F14-I0025");
    assert_eq!(save.var, "$BTSAVE_SAVE");
    assert_eq!(save.text_en, "Save");
    assert_eq!(save.text_de, "Sichern");
    assert_eq!(save.style_value, 1); // $BS_DEFPUSHBUTTON
    assert_eq!(save.bg, 10_551_200);
    assert_eq!(
        (save.rect.x, save.rect.y, save.rect.w, save.rect.h),
        (264, 224, 76, 40)
    );

    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for control in spec.controls {
        *counts.entry(control.kind.inventory_kind()).or_default() += 1;
    }
    assert_eq!(counts.get("Pic").copied(), Some(8));
    assert_eq!(counts.get("Label").copied(), Some(7));
    assert_eq!(counts.get("Button").copied(), Some(4));
    assert_eq!(counts.get("Checkbox").copied(), Some(2));
    assert_eq!(counts.get("Input").copied(), Some(1));
    assert_eq!(counts.get("Edit").copied(), Some(1));
    assert_eq!(counts.get("ListView").copied(), Some(1));
}

#[test]
fn dialog_creates_real_f14_form_without_duplicates() {
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let request = CreateModRequest::new(factory_export(&fixture));
    let dialog = CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
        .expect("F14 dialog is created");
    let form = &dialog.form;

    // Window: WS_POPUP | WS_EX_LAYERED, 360x280, empty title.
    assert_eq!(client_size(&dialog), (360, 280));
    let style = unsafe { GetWindowLongPtrW(form.hwnd, GWL_STYLE) as u32 };
    let exstyle = unsafe { GetWindowLongPtrW(form.hwnd, GWL_EXSTYLE) as u32 };
    assert_eq!(style & 0x8000_0000, 0x8000_0000);
    assert_eq!(exstyle & 0x0008_0000, 0x0008_0000);
    assert_eq!(hwnd_text(form.hwnd), "");

    // 20 controls without the 4 duplicate-GUID controls; no ListView/header.
    let children = inspect::children(form.hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    assert_eq!(children.len(), 20, "{by_class:?}");
    assert_eq!(by_class.get("Static").copied(), Some(13));
    assert_eq!(by_class.get("Button").copied(), Some(5));
    assert_eq!(by_class.get("Edit").copied(), Some(2));
    assert_eq!(by_class.get("SysListView32").copied(), None);
    assert_eq!(by_class.get("SysHeader32").copied(), None);

    // Resolved texts and dynamic bindings.
    assert_eq!(instance_text(&dialog, "F14-I0010"), "Export MOD");
    assert_eq!(instance_text(&dialog, "F14-I0016"), "Name");
    assert_eq!(form.text("$IOBJNAME_SAVE"), "Test Factory");
    assert_eq!(instance_text(&dialog, "F14-I0018"), "Mod name");
    assert_eq!(form.text("$IMODNAME_SAVE"), "test_factory_aw");
    let label = instance_text(&dialog, "F14-I0020");
    assert_eq!(
        label,
        format!("GUIDs used ({} total)", dialog.plan().collector_guids.len())
    );
    let guids = form.text("$IGUIDS_SAVE");
    assert!(guids.contains(FACTORY_GUID), "{guids:?}");
    assert!(guids.contains(FACTORY_DESC_GUID), "{guids:?}");
    assert_eq!(form.text("$BTCANCEL_SAVE"), "Cancel");
    assert_eq!(form.text("$CBSAVE_SAVEINSTALL"), "Install");
    assert_eq!(form.text("$CBSAVE_SAVEINSTALLMODELS"), "Model");
    assert_eq!(form.text("$BTSAVE_SAVE"), "Save");

    // Initial states from the AutoIt globals / editor family.
    assert!(form.is_checked("$CBSAVE_SAVEINSTALL"));
    assert!(form.is_checked("$CBSAVE_SAVEINSTALLMODELS"));
    assert!(form.is_enabled_var("$CBSAVE_SAVEINSTALLMODELS"));
    assert!(form.is_enabled_var("$BTSAVE_SAVE"));
    assert!(form.is_visible_var("$BTSAVE_SAVE"));
    assert!(form.hwnd_by_var("$G_DBLLIST").is_none());
    assert_eq!(form.listview_row_color("$G_DBLLIST", 0), None);
    assert!(form.hwnd_by_instance("F14-I0011").is_none());
    assert!(form.hwnd_by_instance("F14-I0012").is_none());
    assert!(form.hwnd_by_instance("F14-I0014").is_none());

    // Resolved $GUIW geometry.
    assert_eq!(relative_rect(&dialog, "F14-I0001"), (0, 0, 310, 40)); // top_clear
    assert_eq!(relative_rect(&dialog, "F14-I0003"), (356, 40, 4, 240)); // back_e
    assert_eq!(relative_rect(&dialog, "F14-I0004"), (0, 276, 360, 4)); // back_s
    assert_eq!(relative_rect(&dialog, "F14-I0006"), (344, 264, 16, 16)); // back_se
    assert_eq!(relative_rect(&dialog, "F14-I0008"), (344, 0, 16, 16)); // back_ne
    assert_eq!(relative_rect(&dialog, "F14-I0009"), (310, 0, 50, 40)); // help
    assert_eq!(relative_rect(&dialog, "F14-I0010"), (16, 4, 252, 36)); // title
    assert_eq!(relative_rect(&dialog, "F14-I0019"), (118, 86, 219, 21)); // mod name
    assert_eq!(relative_rect(&dialog, "F14-I0021"), (24, 142, 233, 122)); // GUIDs edit
    assert_eq!(relative_rect(&dialog, "F14-I0025"), (264, 224, 76, 40)); // Save

    // Real control styles / fonts / colours from the spec.
    let child_style = |instance: &str| {
        let hwnd = form.hwnd_by_instance(instance).unwrap() as isize;
        children
            .iter()
            .find(|child| child.hwnd == hwnd)
            .unwrap()
            .style
    };
    assert_eq!(child_style("F14-I0025") & 0xF, 1, "BS_DEFPUSHBUTTON");
    let guids_style = child_style("F14-I0021");
    assert_ne!(guids_style & 0x800, 0, "ES_READONLY");
    assert_ne!(guids_style & 0x4, 0, "ES_MULTILINE forced on Edit");
    let spec_of = |instance: &str| {
        form.specs
            .iter()
            .find(|spec| spec.instance == instance)
            .unwrap()
    };
    assert_eq!(spec_of("F14-I0010").fg, 15_843_084);
    assert_eq!(spec_of("F14-I0010").font.pt, 20.0);
    assert_eq!(spec_of("F14-I0019").bg, 16_445_383);
    assert_eq!(spec_of("F14-I0021").bg, 14_340_007);
    assert_eq!(spec_of("F14-I0022").bg, 16_752_800);
    assert_eq!(spec_of("F14-I0025").bg, 10_551_200);
    assert_eq!(spec_of("F14-I0009").image, "bt_help.bmp");
    assert!(spec_of("F14-I0024").enabled);
    assert_eq!(
        spec_of("F14-I0024").tooltip_en,
        "Tick this if using a custom model or a model from another mod"
    );
    let (face, height) =
        inspect::font_face(form.hwnd_by_instance("F14-I0010").unwrap()).expect("title font");
    assert_eq!(face, "Bookman Old Style");
    assert_eq!(height, -27, "20pt at 96 DPI");
    let (face, _) =
        inspect::font_face(form.hwnd_by_var("$BTSAVE_SAVE").unwrap()).expect("button font");
    assert_eq!(face, "Bookman Old Style");

    assert!(dialog.notices().is_empty(), "{:?}", dialog.notices());
}

#[test]
fn dialog_creates_600px_form_with_duplicate_guid_list() {
    let fixture = Fixture::new();
    write_duplicate_mod(&fixture, "_other_mod", FACTORY_GUID);
    let resources = fixture.resources();
    let request = CreateModRequest::new(factory_export(&fixture));
    let dialog = CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
        .expect("F14 dialog with duplicate list is created");
    let form = &dialog.form;

    assert_eq!(dialog.plan().duplicate_guids, vec!["_other_mod"]);
    assert_eq!(dialog.duplicate_mods(), &["_other_mod".to_owned()]);
    assert_eq!(client_size(&dialog), (600, 280));

    let children = inspect::children(form.hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    // 24 controls + the ListView's SysHeader32.
    assert_eq!(children.len(), 25, "{by_class:?}");
    assert_eq!(by_class.get("Static").copied(), Some(15));
    assert_eq!(by_class.get("Button").copied(), Some(6));
    assert_eq!(by_class.get("Edit").copied(), Some(2));
    assert_eq!(by_class.get("SysListView32").copied(), Some(1));
    assert_eq!(by_class.get("SysHeader32").copied(), Some(1));

    // Resolved 600px right-hand geometry.
    assert_eq!(relative_rect(&dialog, "F14-I0001"), (0, 0, 550, 40));
    assert_eq!(relative_rect(&dialog, "F14-I0003"), (596, 40, 4, 240));
    assert_eq!(relative_rect(&dialog, "F14-I0004"), (0, 276, 600, 4));
    assert_eq!(relative_rect(&dialog, "F14-I0006"), (584, 264, 16, 16));
    assert_eq!(relative_rect(&dialog, "F14-I0008"), (584, 0, 16, 16));
    assert_eq!(relative_rect(&dialog, "F14-I0009"), (550, 0, 50, 40));
    assert_eq!(relative_rect(&dialog, "F14-I0010"), (16, 4, 492, 36));
    assert_eq!(relative_rect(&dialog, "F14-I0011"), (368, 56, 224, 21));
    assert_eq!(relative_rect(&dialog, "F14-I0012"), (368, 76, 224, 21));
    assert_eq!(relative_rect(&dialog, "F14-I0013"), (368, 104, 208, 124));
    assert_eq!(relative_rect(&dialog, "F14-I0014"), (368, 240, 208, 24));

    assert_eq!(instance_text(&dialog, "F14-I0011"), "Warning");
    assert_eq!(instance_text(&dialog, "F14-I0012"), "Double GUIDs found.");
    assert_eq!(form.text("$BTDELETEDBL"), "Delete selected");

    // ListView: REPORT | SHOWSELALWAYS, checkboxes, column 0 width 188,
    // background $COL_SHADE, one checked row "_other_mod".
    let list_hwnd = form.hwnd_by_var("$G_DBLLIST").expect("$G_DBLLIST");
    let lv_style = children
        .iter()
        .find(|child| child.hwnd == list_hwnd as isize)
        .unwrap()
        .style;
    assert_ne!(lv_style & 0x1, 0, "LVS_REPORT");
    assert_ne!(lv_style & 0x8, 0, "LVS_SHOWSELALWAYS");
    let ext = unsafe { SendMessageW(list_hwnd, LVM_GETEXTENDEDLISTVIEWSTYLE, 0, 0) } as u32;
    assert_ne!(ext & 0x4, 0, "LVS_EX_CHECKBOXES");
    let width = unsafe { SendMessageW(list_hwnd, LVM_GETCOLUMNWIDTH, 0, 0) };
    assert_eq!(width, 188);
    assert_eq!(form.listview_count("$G_DBLLIST"), 1);
    assert_eq!(form.listview_cell("$G_DBLLIST", 0, 0), "_other_mod");
    assert!(form.listview_is_checked("$G_DBLLIST", 0));
    // Duplicate row painted with $COL_SHADE; non-duplicate/out-of-range rows
    // have no per-row colour.
    assert_eq!(form.listview_row_color("$G_DBLLIST", 0), Some(COL_SHADE));
    assert_eq!(form.listview_row_color("$G_DBLLIST", 1), None);
    let list_spec = form
        .specs
        .iter()
        .find(|spec| spec.var == "$G_DBLLIST")
        .unwrap();
    assert_eq!(list_spec.bg, 14_735_028);
    assert_eq!(list_spec.kind, modtool_gui::form::Kind::ListView);
}

// ---------------------------------------------------------------------------
// Interaction and validation
// ---------------------------------------------------------------------------

#[test]
fn delete_selected_duplicates_scoped_to_new_mods() {
    let fixture = Fixture::new();
    write_duplicate_mod_guids(&fixture, "_dup_one", &[FACTORY_GUID, FACTORY_DESC_GUID]);
    write_duplicate_mod_guids(&fixture, "_dup_two", &[FACTORY_GUID, FACTORY_DESC_GUID]);
    let t_all = fixture.app.join("EditorFiles/_tAll");
    let mod_wrapper = t_all.join(format!("{FACTORY_GUID} [Test_MOD].xml"));
    let desc_wrapper = t_all.join(format!("{FACTORY_DESC_GUID} [Desc_MOD].xml"));
    let vanilla_wrapper = t_all.join("1010253 [Vanilla_MOD].xml");
    fs::write(&mod_wrapper, b"<Asset/>").unwrap();
    fs::write(&desc_wrapper, b"<Asset/>").unwrap();
    fs::write(&vanilla_wrapper, b"<Asset/>").unwrap();
    // Installed copies in the game mods directory must never be deleted here.
    let installed_one = fixture.mods_dir.join("_dup_one");
    let installed_two = fixture.mods_dir.join("_dup_two");
    fs::create_dir_all(&installed_one).unwrap();
    fs::create_dir_all(&installed_two).unwrap();
    fs::write(installed_one.join("marker.txt"), b"keep").unwrap();
    fs::write(installed_two.join("marker.txt"), b"keep").unwrap();

    let resources = fixture.resources();
    let request = CreateModRequest::new(factory_export(&fixture));
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");
    assert_eq!(
        dialog.duplicate_mods(),
        &["_dup_one".to_owned(), "_dup_two".to_owned()]
    );
    assert_eq!(dialog.form.listview_count("$G_DBLLIST"), 2);
    assert_eq!(
        dialog.form.listview_row_color("$G_DBLLIST", 0),
        Some(COL_SHADE)
    );
    assert_eq!(
        dialog.form.listview_row_color("$G_DBLLIST", 1),
        Some(COL_SHADE)
    );
    assert_eq!(dialog.form.listview_row_color("$G_DBLLIST", 2), None);

    // Uncheck the second row: it must survive the delete action.
    dialog.form.listview_set_checked("$G_DBLLIST", 1, false);
    assert!(!dialog.test_click("$BTDELETEDBL"));
    assert_eq!(dialog.form.listview_count("$G_DBLLIST"), 1);
    assert_eq!(dialog.form.listview_cell("$G_DBLLIST", 0, 0), "_dup_two");
    // Row colours are refreshed after deletion: the surviving duplicate row
    // stays shaded and the removed row index has no stale colour.
    assert_eq!(
        dialog.form.listview_row_color("$G_DBLLIST", 0),
        Some(COL_SHADE)
    );
    assert_eq!(dialog.form.listview_row_color("$G_DBLLIST", 1), None);
    assert_eq!(dialog.duplicate_mods(), &["_dup_two".to_owned()]);
    assert_eq!(dialog.removed_duplicates(), &["_dup_one".to_owned()]);
    assert!(!fixture.new_mods.join("_dup_one").exists());
    assert!(fixture.new_mods.join("_dup_two").exists());
    assert!(!mod_wrapper.exists());
    assert!(!desc_wrapper.exists());
    assert!(vanilla_wrapper.exists(), "vanilla GUID wrapper untouched");
    assert!(installed_one.join("marker.txt").is_file());
    assert!(installed_two.join("marker.txt").is_file());
    let notices = dialog.take_notices();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].level, NoticeLevel::Info);
    assert!(notices[0].text.contains("_dup_one"), "{notices:?}");
    assert!(notices[0].text.contains("left untouched"), "{notices:?}");
    assert!(notices[0].text.contains("_MOD wrapper"), "{notices:?}");

    // Delete the remaining checked row.
    dialog.form.listview_set_checked("$G_DBLLIST", 0, true);
    assert!(!dialog.test_click("$BTDELETEDBL"));
    assert_eq!(dialog.form.listview_count("$G_DBLLIST"), 0);
    assert_eq!(dialog.form.listview_row_color("$G_DBLLIST", 0), None);
    assert!(dialog.duplicate_mods().is_empty());
    assert!(!fixture.new_mods.join("_dup_two").exists());
    assert!(installed_two.join("marker.txt").is_file());
}

#[test]
fn invalid_and_cleaned_mod_names_drive_save_enabled() {
    assert_eq!(clean_mod_name("My Cool/Mod v1.2"), "my_cool_mod_v1_2");
    assert_eq!(clean_mod_name("ÄÖÜ ß"), "aeoeue_ss");
    assert_eq!(clean_mod_name("Test: Mod?"), "test_mod");
    assert_eq!(
        validate_mod_name_input("My Cool Mod", "_").unwrap(),
        "my_cool_mod"
    );
    assert_eq!(validate_mod_name_input("CON", "_").unwrap(), "con");
    assert!(validate_mod_name_input("CON", "").is_err());
    assert!(validate_mod_name_input("???", "_").is_err());
    assert!(validate_mod_name_input("", "_").is_err());
    assert!(validate_mod_name_input(&"a".repeat(256), "_").is_err());

    let fixture = Fixture::new();
    let layout = fixture.layout();
    assert_eq!(target_folder_name(&layout, "my_mod"), "_my_mod");
    assert_eq!(
        target_mod_dir(&layout, "my_mod"),
        fixture.new_mods.join("_my_mod")
    );

    let resources = fixture.resources();
    let request = CreateModRequest::new(factory_export(&fixture));
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");
    assert!(dialog.form.is_enabled_var("$BTSAVE_SAVE"));
    assert!(dialog.validate_current().is_ok());

    // Invalid cleaned name: Save disabled, EN_CHANGE records the error, Enter
    // and a synthetic click keep the dialog open and create nothing.
    dialog.test_edit_mod_name("???");
    assert!(!dialog.form.is_enabled_var("$BTSAVE_SAVE"));
    let error = dialog.last_error().expect("validation error");
    assert!(error.starts_with("Illegal name"), "{error}");
    assert!(!dialog.test_key(0x0D));
    assert!(!dialog.done);
    let notices = dialog.take_notices();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].level, NoticeLevel::Error);
    assert!(notices[0].text.starts_with("Illegal name"), "{notices:?}");
    assert!(!dialog.test_click("$BTSAVE_SAVE"));
    assert!(!dialog.done);
    assert!(!fixture.new_mods.join("_test_factory_aw").exists());

    // A valid edit re-enables Save and shows the CLEANSTRING result.
    dialog.test_edit_mod_name("My Cool Mod!");
    assert!(dialog.form.is_enabled_var("$BTSAVE_SAVE"));
    let (cleaned, _) = dialog.validate_current().expect("valid name");
    assert_eq!(cleaned, "my_cool_mod_");

    // Reserved Windows name without sorter prefix is rejected.
    let mut no_sorter = request.clone();
    no_sorter.export.layout = fixture.layout().with_modtool_first(false);
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &no_sorter)
            .expect("dialog opens without sorter");
    assert_eq!(dialog.form.text("$IMODNAME_SAVE"), "test_factory_aw");
    dialog.test_edit_mod_name("CON");
    assert!(!dialog.form.is_enabled_var("$BTSAVE_SAVE"));
    assert!(dialog.last_error().unwrap().contains("reserved"));
    dialog.test_edit_mod_name("My Mod");
    assert!(dialog.form.is_enabled_var("$BTSAVE_SAVE"));
    assert_eq!(dialog.validate_current().unwrap().0, "my_mod");
}

#[test]
fn modinfo_validation_and_parsers() {
    assert_eq!(
        parse_id_list("mod-a, mod-b; mod-c\n*").unwrap(),
        vec!["mod-a", "mod-b", "mod-c", "*"]
    );
    assert!(parse_id_list(" , ; \n").unwrap().is_empty());
    assert!(parse_id_list("bad\u{0001}id").is_err());

    let parsed = parse_dlc_dependencies(
        "ThePassage:required, Seatower:partly; BrightHarvest:atLeastOneRequired",
    )
    .expect("DLC list parses");
    assert_eq!(
        parsed,
        vec![
            DlcDependency::new("ThePassage", DlcDependant::Required),
            DlcDependency::new("Seatower", DlcDependant::Partly),
            DlcDependency::new("BrightHarvest", DlcDependant::AtLeastOneRequired),
        ]
    );
    assert!(parse_dlc_dependencies("ThePassage:maybe").is_err());
    assert!(parse_dlc_dependencies("ThePassage").is_err());
    assert!(parse_dlc_dependencies(":required").is_err());
    assert!(parse_dlc_dependencies("ThePassage:required, ThePassage:partly").is_err());

    let guid_ranges = vec![
        GuidRangeDeclaration::Name("Vadim".to_owned()),
        GuidRangeDeclaration::Range {
            start: 1_400_000_000,
            end: 1_400_000_099,
            owner: "Vadim".to_owned(),
        },
    ];
    let info = CreateModInfo::new("Buildings")
        .with_mod_id("test-mod")
        .with_version("2.1.0")
        .with_description("Explicit description")
        .with_creator("Vadim")
        .with_creator_contact("https://example.invalid/vadim")
        .with_mod_dependencies(["dep-mod", "other-mod"])
        .with_load_after_ids(["*"])
        .with_deprecate_ids(["old-mod"])
        .with_incompatible_ids(["bad-mod"])
        .with_dlc_dependencies(parsed.clone())
        .with_known_issue("Known issue")
        .with_modio_resource_id(42)
        .with_guid_ranges(guid_ranges.clone())
        .build("my_mod", "Fallback Author", "Fallback description")
        .expect("valid ModInfo");
    info.validate().expect("ModInfo validates");
    assert_eq!(info.anno, Some(modtool_mods::ANNO_1800));
    assert_eq!(info.mod_id, "test-mod");
    assert_eq!(info.version, "2.1.0");
    assert_eq!(info.category.english_text(), Some("Buildings"));
    assert_eq!(info.mod_name.english_text(), Some("my_mod"));
    assert_eq!(
        info.description.as_ref().unwrap().english_text(),
        Some("Explicit description")
    );
    assert_eq!(info.creator_name.as_deref(), Some("Vadim"));
    assert_eq!(
        info.creator_contact.as_deref(),
        Some("https://example.invalid/vadim")
    );
    assert_eq!(info.mod_dependencies, vec!["dep-mod", "other-mod"]);
    assert_eq!(info.load_after_ids, vec!["*"]);
    assert!(info.is_late_phase());
    assert_eq!(info.deprecate_ids, vec!["old-mod"]);
    assert_eq!(info.incompatible_ids, vec!["bad-mod"]);
    assert_eq!(info.dlc_dependencies, parsed);
    assert_eq!(info.known_issues.len(), 1);
    assert_eq!(info.known_issues[0].english_text(), Some("Known issue"));
    assert_eq!(info.modio_resource_id, Some(42));
    assert_eq!(info.guid_ranges, guid_ranges);

    // Defaults: ModID derives from the cleaned mod name, version 1.0.0.
    let defaults = CreateModInfo::new("Items")
        .build("cool_mod", "Author", "Default description")
        .expect("defaults validate");
    assert_eq!(defaults.mod_id, "modtool_cool_mod");
    assert_eq!(defaults.version, "1.0.0");
    assert_eq!(defaults.creator_name.as_deref(), Some("Author"));
    assert_eq!(
        defaults.description.as_ref().unwrap().english_text(),
        Some("Default description")
    );

    // Validation failures from ModInfo::validate.
    let error = CreateModInfo::new("Items")
        .with_version("1.0")
        .build("m", "A", "")
        .unwrap_err();
    assert!(error.contains("Version"), "{error}");
    let error = CreateModInfo::new("Items")
        .with_mod_id("")
        .build("m", "A", "")
        .unwrap_err();
    assert!(error.contains("ModID"), "{error}");
    let error = CreateModInfo::new("").build("m", "A", "").unwrap_err();
    assert!(error.contains("Category"), "{error}");
    let error = CreateModInfo::new("Items")
        .with_mod_dependencies([""])
        .build("m", "A", "")
        .unwrap_err();
    assert!(error.contains("ModDependencies"), "{error}");
    let error = CreateModInfo::new("Items")
        .with_dlc_dependencies(vec![
            DlcDependency::new("X", DlcDependant::Required),
            DlcDependency::new("X", DlcDependant::Partly),
        ])
        .build("m", "A", "")
        .unwrap_err();
    assert!(error.contains("duplicate DLC"), "{error}");

    // Invalid metadata disables Save in the real dialog and blocks Enter.
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let mut request = CreateModRequest::new(factory_export(&fixture));
    request.info = CreateModInfo::new("Buildings").with_version("1.0");
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens with invalid metadata");
    assert!(!dialog.form.is_enabled_var("$BTSAVE_SAVE"));
    assert!(
        dialog
            .notices()
            .iter()
            .any(|notice| notice.text.contains("Version")),
        "{:?}",
        dialog.notices()
    );
    dialog.take_notices();
    assert!(!dialog.test_key(0x0D));
    assert!(!dialog.done);
    let notices = dialog.take_notices();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].level, NoticeLevel::Error);
    assert!(notices[0].text.starts_with("modinfo.json:"), "{notices:?}");
    assert!(notices[0].text.contains("Version"), "{notices:?}");
    assert!(!fixture.new_mods.join("_test_factory_aw").exists());

    request.info = CreateModInfo::new("Buildings").with_version("1.2.3");
    let dialog = CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
        .expect("dialog opens with valid metadata");
    assert!(dialog.form.is_enabled_var("$BTSAVE_SAVE"));
}

// ---------------------------------------------------------------------------
// Packaging round trip, overwrite, install, keys, language switch
// ---------------------------------------------------------------------------

#[test]
fn packaging_round_trip_writes_all_files_and_valid_metadata() {
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let icon = fixture.temp.path().join("icon.png");
    fs::write(&icon, b"\x89PNG\r\n\x1a\nsynthetic-icon").unwrap();
    let extra_file = fixture.temp.path().join("skin.png");
    fs::write(&extra_file, b"skin-bytes").unwrap();
    let extra_dir = fixture.temp.path().join("skins");
    fs::create_dir_all(&extra_dir).unwrap();
    fs::write(extra_dir.join("notes.txt"), b"skin notes").unwrap();

    let export = factory_export(&fixture)
        .with_icon(&icon)
        .with_extra_resources([
            ExtraResource::file(&extra_file, "data/extra/skin.png"),
            ExtraResource::directory(&extra_dir, "data/extra/skins"),
        ]);
    let mut request = CreateModRequest::new(export);
    request.info = CreateModInfo::new("Buildings")
        .with_mod_id("factory-test-vadim")
        .with_version("1.2.3")
        .with_description("Modern factory description")
        .with_creator("Vadim")
        .with_creator_contact("https://example.invalid/vadim")
        .with_mod_dependencies(["dep-mod", "other-mod"])
        .with_load_after_ids(["*"])
        .with_deprecate_ids(["old-mod"])
        .with_incompatible_ids(["bad-mod"])
        .with_dlc_dependencies(
            parse_dlc_dependencies("ThePassage:required, Seatower:partly").unwrap(),
        )
        .with_known_issue("Test issue");
    request.description = Some("Packaged factory mod".to_owned());
    request.install.auto_install = false;
    request.used_guids_total = Some(7);

    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");
    assert_eq!(instance_text(&dialog, "F14-I0020"), "GUIDs used (7 total)");
    assert!(!dialog.form.is_checked("$CBSAVE_SAVEINSTALL"));
    assert!(dialog.form.is_checked("$CBSAVE_SAVEINSTALLMODELS"));
    assert!(!dialog.form.is_enabled_var("$CBSAVE_SAVEINSTALLMODELS"));

    assert!(dialog.test_click("$BTSAVE_SAVE"));
    assert!(dialog.done);
    assert!(!dialog.cancelled);
    let result = dialog.result.take().expect("save result");

    assert_eq!(result.mod_name, "test_factory_aw");
    assert_eq!(result.folder_name, "_test_factory_aw");
    let mod_dir = fixture.new_mods.join("_test_factory_aw");
    assert_eq!(result.mod_dir, mod_dir);
    assert!(mod_dir.is_dir());
    assert_eq!(result.install_flag, 0);
    assert!(result.installed.is_none());
    assert!(result.install_error.is_none());
    assert!(result.icon_copied);
    assert!(result.icon_mirrored);
    assert_eq!(result.texts_entries, 2);
    assert_eq!(result.texts_files, 11);
    assert!(result.notes.is_empty(), "{:?}", result.notes);
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);

    // Expected file set.
    let mut expected: Vec<String> = [
        "data/config/export/main/asset/assets.xml",
        "modinfo.json",
        "modtool.tag",
        "modtool.desc",
        "data/modgraphics/icons/icon_test_factory.png",
        "data/extra/skin.png",
        "data/extra/skins/notes.txt",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    for file in LANGUAGE_TEXT_FILES {
        expected.push(format!("data/config/gui/{file}"));
    }
    expected.sort();
    assert_eq!(result.files, expected);
    for file in &expected {
        assert!(mod_dir.join(file).is_file(), "missing {file}");
    }
    assert_eq!(result.language_files().len(), 11);

    // assets.xml is valid ModOps with the <ModTool> round-trip block.
    let assets_text =
        fs::read_to_string(mod_dir.join("data/config/export/main/asset/assets.xml")).unwrap();
    let assets = ModOpsDocument::parse(&assets_text).expect("assets.xml parses");
    assert!(
        !assets.has_errors(),
        "{:?}",
        assets.errors().collect::<Vec<_>>()
    );
    assert!(assets_text.contains("<ModTool>"));
    assert!(assets_text.contains("<ModToolAuthor>Test Author</ModToolAuthor>"));
    assert!(assets_text.contains("<ModToolRegions>Moderate</ModToolRegions>"));
    assert!(assets_text.contains(FACTORY_GUID));

    // Legacy metadata.
    let tag = fs::read_to_string(mod_dir.join("modtool.tag")).unwrap();
    assert!(
        tag.starts_with("[ModTool]\nFactory\n\nGUIDs used:\n"),
        "{tag:?}"
    );
    assert!(tag.contains(FACTORY_GUID), "{tag:?}");
    assert_eq!(
        fs::read_to_string(mod_dir.join("modtool.desc")).unwrap(),
        "Packaged factory mod"
    );

    // Icon in the mod folder and the app mirror.
    assert_eq!(
        fs::read(mod_dir.join("data/modgraphics/icons/icon_test_factory.png")).unwrap(),
        fs::read(&icon).unwrap()
    );
    let mirror = fixture
        .app
        .join("modgraphics/data/modgraphics/icons/icon_test_factory.png");
    assert!(mirror.is_file());
    assert_eq!(fs::read(&mirror).unwrap(), fs::read(&icon).unwrap());

    // Extra resources.
    assert_eq!(
        fs::read(mod_dir.join("data/extra/skin.png")).unwrap(),
        b"skin-bytes"
    );
    assert_eq!(
        fs::read(mod_dir.join("data/extra/skins/notes.txt")).unwrap(),
        b"skin notes"
    );

    // Modern modinfo.json, validated through modtool-mods::ModInfo.
    let json = fs::read_to_string(mod_dir.join("modinfo.json")).unwrap();
    let info = ModInfo::from_json_str(&json).expect("modinfo.json is valid JSON");
    info.validate().expect("modinfo.json validates");
    assert!(ModInfo::unknown_top_level_fields(&json).unwrap().is_empty());
    assert_eq!(info.anno, Some(modtool_mods::ANNO_1800));
    assert_eq!(info.mod_id, "factory-test-vadim");
    assert_eq!(info.version, "1.2.3");
    assert_eq!(info.category.english_text(), Some("Buildings"));
    assert_eq!(info.mod_name.english_text(), Some("test_factory_aw"));
    assert_eq!(
        info.description.as_ref().unwrap().english_text(),
        Some("Modern factory description")
    );
    assert_eq!(info.creator_name.as_deref(), Some("Vadim"));
    assert_eq!(
        info.creator_contact.as_deref(),
        Some("https://example.invalid/vadim")
    );
    assert_eq!(info.mod_dependencies, vec!["dep-mod", "other-mod"]);
    assert_eq!(info.load_after_ids, vec!["*"]);
    assert!(info.is_late_phase());
    assert_eq!(info.deprecate_ids, vec!["old-mod"]);
    assert_eq!(info.incompatible_ids, vec!["bad-mod"]);
    assert_eq!(
        info.dlc_dependencies,
        vec![
            DlcDependency::new("ThePassage", DlcDependant::Required),
            DlcDependency::new("Seatower", DlcDependant::Partly),
        ]
    );
    assert_eq!(info.known_issues.len(), 1);
    assert_eq!(info.known_issues[0].english_text(), Some("Test issue"));
    assert_eq!(result.modinfo, info);

    // All 11 language files are valid ModOps XML with the name/description
    // texts. SAVELANGUAGE writes `<ModOp Type="add" Path="/TextExport/Texts">`
    // without a GUID attribute (legacy format), so the structural validator
    // reports that expected `MissingGuid` finding; parsing itself succeeds.
    for file in LANGUAGE_TEXT_FILES {
        let path = mod_dir.join("data/config/gui").join(file);
        let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{file}: {e}"));
        let document = ModOpsDocument::parse(&text).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert!(
            document
                .errors()
                .all(|issue| format!("{:?}", issue.code) == "MissingGuid"),
            "{file}: {:?}",
            document.errors().collect::<Vec<_>>()
        );
        assert!(
            text.contains(&format!("<GUID>{FACTORY_GUID}</GUID>")),
            "{file}"
        );
        assert!(text.contains("<Text>Test Factory</Text>"), "{file}");
        assert!(
            text.contains(&format!("<GUID>{FACTORY_DESC_GUID}</GUID>")),
            "{file}"
        );
        assert!(text.contains("<Text>A test factory</Text>"), "{file}");
    }

    // The packaged folder passes the offline updated-loader mod check.
    let check = modtool_mods::check_mod_path(&mod_dir, None);
    assert!(check.is_ok(), "{:?}", check.findings);

    // Report / summary honesty.
    let report = result.report();
    assert!(report.contains("createmod_ok: true"), "{report}");
    assert!(
        report.contains("createmod_folder_name: _test_factory_aw"),
        "{report}"
    );
    assert!(report.contains("createmod_texts_files: 11"), "{report}");
    assert!(
        report.contains("createmod_mod_id: factory-test-vadim"),
        "{report}"
    );
    assert!(report.contains("not_ported:"), "{report}");
    assert!(report.contains("WatchDog"), "{report}");
    assert!(report.contains("7-Zip"), "{report}");
    assert!(report.contains("installer"), "{report}");
    let summary = result.summary();
    assert!(summary.contains("MOD exported:"), "{summary}");
    assert!(summary.contains("Not invoked by CREATEMOD"), "{summary}");
}

#[test]
fn overwrite_confirmation_yes_no_and_safe_default() {
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let existing = fixture.new_mods.join("_test_factory_aw");
    fs::create_dir_all(existing.join("data")).unwrap();
    fs::write(existing.join("data/marker.txt"), b"old").unwrap();
    let request = CreateModRequest::new(factory_export(&fixture));

    // 1. Callback answers "No": dialog closes without a result, folder intact.
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");
    assert!(dialog.plan().exists);
    let seen: Rc<RefCell<Vec<(String, Lang)>>> = Rc::new(RefCell::new(Vec::new()));
    let seen_cb = Rc::clone(&seen);
    dialog.set_overwrite_confirm(move |folder, lang| {
        seen_cb.borrow_mut().push((folder.to_owned(), lang));
        false
    });
    assert!(dialog.test_click("$BTSAVE_SAVE"));
    assert!(dialog.done && dialog.cancelled && dialog.result.is_none());
    assert_eq!(
        seen.borrow().as_slice(),
        &[("_test_factory_aw".to_owned(), Lang::English)]
    );
    assert!(existing.join("data/marker.txt").is_file());
    assert!(!existing.join("modinfo.json").exists());

    // 2. Without a callback the safe default denies overwriting.
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");
    assert!(dialog.test_click("$BTSAVE_SAVE"));
    assert!(dialog.done && dialog.cancelled && dialog.result.is_none());
    assert!(existing.join("data/marker.txt").is_file());

    // 3. Callback answers "Yes" (Enter saves): folder replaced atomically.
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");
    dialog.set_overwrite_confirm(|folder, _lang| folder == "_test_factory_aw");
    assert!(dialog.test_key(0x0D));
    let result = dialog.result.take().expect("replaced result");
    assert!(result.replaced_existing);
    assert!(!existing.join("data/marker.txt").exists());
    assert!(existing.join("modinfo.json").is_file());
    assert!(
        result
            .notes
            .iter()
            .any(|note| note.contains("_tAll") && note.contains("not removed")),
        "{:?}",
        result.notes
    );
    assert!(
        result
            .warnings
            .iter()
            .any(|warning| warning.contains("not configured")),
        "Install checked with no mods_dir reports honestly: {:?}",
        result.warnings
    );
    assert!(result.install_error.is_some());
}

#[test]
fn auto_install_copies_to_mods_dir_and_respects_model_checkbox() {
    let fixture = Fixture::new();
    write_model_fixture(&fixture.app);
    let resources = fixture.resources();
    let mut request = CreateModRequest::new(factory_export(&fixture).with_model(model_request()));
    request.install.mods_dir = Some(fixture.mods_dir.clone());

    // Install checked + Model checked -> GINSTALLFLAG = 2, graphics folder
    // copied into the mod and into the installed copy.
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");
    assert!(dialog.form.is_checked("$CBSAVE_SAVEINSTALL"));
    assert!(dialog.form.is_checked("$CBSAVE_SAVEINSTALLMODELS"));
    assert!(dialog.form.is_enabled_var("$CBSAVE_SAVEINSTALLMODELS"));
    assert!(dialog.test_click("$BTSAVE_SAVE"));
    let result = dialog.result.take().expect("install result");
    assert_eq!(result.install_flag, 2);
    assert!(result.auto_install_models);
    assert!(result.install_error.is_none(), "{:?}", result.install_error);
    let model = result.model.as_ref().expect("model report");
    assert!(model.copied_cfg && model.copied_ifo && model.copied_graphics_folder);
    assert_eq!(model.graphics_files_copied, 3);
    assert!(model.terrain_height_zeroed >= 1);
    assert!(model.build_blocker_added);
    let cfg = fs::read_to_string(result.mod_dir.join("data/graphics/test/model.cfg")).unwrap();
    assert!(cfg.contains("<ADJUST_TO_TERRAIN_HEIGHT>0</ADJUST_TO_TERRAIN_HEIGHT>"));
    let ifo = fs::read_to_string(result.mod_dir.join("data/graphics/test/model.ifo")).unwrap();
    assert!(ifo.contains("<BuildBlocker>"));
    let installed = result.installed.as_ref().expect("install outcome");
    assert_eq!(installed.target, fixture.mods_dir.join("_test_factory_aw"));
    assert!(installed.target.join("modinfo.json").is_file());
    assert!(installed.target.join("modtool.tag").is_file());
    assert!(
        installed
            .target
            .join("data/graphics/test/model.cfg")
            .is_file()
    );
    assert!(
        installed
            .target
            .join("data/graphics/test/texture.dds")
            .is_file()
    );

    // Install checked + Model unchecked -> GINSTALLFLAG = 1, only .cfg/.ifo.
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");
    dialog.set_overwrite_confirm(|_, _| true);
    dialog.test_toggle("$CBSAVE_SAVEINSTALLMODELS");
    assert!(!dialog.form.is_checked("$CBSAVE_SAVEINSTALLMODELS"));
    assert!(dialog.form.is_enabled_var("$CBSAVE_SAVEINSTALLMODELS"));
    assert!(dialog.test_click("$BTSAVE_SAVE"));
    let result = dialog.result.take().expect("install result without models");
    assert_eq!(result.install_flag, 1);
    assert!(!result.auto_install_models);
    let model = result.model.as_ref().expect("model report");
    assert!(model.copied_cfg && model.copied_ifo);
    assert!(!model.copied_graphics_folder);
    assert_eq!(model.graphics_files_copied, 0);
    assert!(
        !result
            .mod_dir
            .join("data/graphics/test/texture.dds")
            .exists()
    );
    let installed = result.installed.as_ref().expect("install outcome");
    assert!(
        !installed
            .target
            .join("data/graphics/test/texture.dds")
            .exists()
    );
    assert!(
        installed
            .target
            .join("data/graphics/test/model.cfg")
            .is_file()
    );

    // Install toggling disables/enables the Model checkbox (53224–53228).
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");
    dialog.set_overwrite_confirm(|_, _| true);
    dialog.test_toggle("$CBSAVE_SAVEINSTALL");
    assert!(!dialog.form.is_checked("$CBSAVE_SAVEINSTALL"));
    assert!(!dialog.form.is_enabled_var("$CBSAVE_SAVEINSTALLMODELS"));
    dialog.test_toggle("$CBSAVE_SAVEINSTALL");
    assert!(dialog.form.is_checked("$CBSAVE_SAVEINSTALL"));
    assert!(dialog.form.is_enabled_var("$CBSAVE_SAVEINSTALLMODELS"));
    dialog.test_toggle("$CBSAVE_SAVEINSTALL");
    assert!(dialog.test_click("$BTSAVE_SAVE"));
    let result = dialog.result.take().expect("no-install result");
    assert_eq!(result.install_flag, 0);
    assert!(result.installed.is_none());
    assert!(result.install_error.is_none());
    assert!(
        result.auto_install_models,
        "unchanged global when Install is off"
    );
}

#[test]
fn enter_saves_escape_close_and_cancel_button_cancel() {
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let request = CreateModRequest::new(factory_export(&fixture));
    let open = || {
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens")
    };

    // Esc cancels.
    let mut dialog = open();
    assert!(dialog.test_key(0x1B));
    assert!(dialog.done && dialog.cancelled && dialog.result.is_none());

    // WM_CLOSE cancels.
    let mut dialog = open();
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(modtool_gui::native::UiEvent::Close { window: hwnd }));
    assert!(dialog.done && dialog.cancelled && dialog.result.is_none());

    // Cancel button cancels.
    let mut dialog = open();
    assert!(dialog.test_click("$BTCANCEL_SAVE"));
    assert!(dialog.done && dialog.cancelled && dialog.result.is_none());
    assert!(!fixture.new_mods.join("_test_factory_aw").exists());

    // Enter saves (legacy bug fixed: 53212–53213 mapped Enter to Cancel).
    let mut dialog = open();
    assert!(dialog.test_key(0x0D));
    assert!(dialog.done && !dialog.cancelled);
    let result = dialog.result.expect("Enter saved the mod");
    assert_eq!(result.folder_name, "_test_factory_aw");
    assert!(
        fixture
            .new_mods
            .join("_test_factory_aw/modinfo.json")
            .is_file()
    );
}

#[test]
fn language_switch_rebuilds_german_form_and_preserves_state() {
    let fixture = Fixture::new();
    write_duplicate_mod(&fixture, "_other_mod", FACTORY_GUID);
    let resources = fixture.resources();
    let request = CreateModRequest::new(factory_export(&fixture));
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");

    assert_eq!(instance_text(&dialog, "F14-I0010"), "Export MOD");
    assert_eq!(dialog.form.text("$BTSAVE_SAVE"), "Save");
    assert_eq!(dialog.form.text("$BTCANCEL_SAVE"), "Cancel");
    assert_eq!(dialog.form.text("$CBSAVE_SAVEINSTALL"), "Install");
    assert_eq!(dialog.form.text("$CBSAVE_SAVEINSTALLMODELS"), "Model");
    assert_eq!(instance_text(&dialog, "F14-I0011"), "Warning");
    assert_eq!(instance_text(&dialog, "F14-I0012"), "Double GUIDs found.");
    assert_eq!(dialog.form.text("$BTDELETEDBL"), "Delete selected");

    // Pending edits and duplicate list check state.
    dialog.test_edit_mod_name("Mein Mod");
    dialog.test_toggle("$CBSAVE_SAVEINSTALL"); // off -> Model disabled
    dialog.form.listview_set_checked("$G_DBLLIST", 0, false);
    let old_hwnd = dialog.form.hwnd;
    let guids_before = dialog.form.text("$IGUIDS_SAVE");
    let save_enabled_before = dialog.form.is_enabled_var("$BTSAVE_SAVE");
    assert!(save_enabled_before);

    // F7 -> German.
    assert!(!dialog.test_key(0x76));
    assert_eq!(dialog.lang, Lang::German);
    assert_ne!(dialog.form.hwnd, old_hwnd, "form was rebuilt");
    assert_eq!(instance_text(&dialog, "F14-I0010"), "MOD exportieren");
    assert_eq!(dialog.form.text("$BTSAVE_SAVE"), "Sichern");
    assert_eq!(dialog.form.text("$BTCANCEL_SAVE"), "Abbruch");
    assert_eq!(dialog.form.text("$CBSAVE_SAVEINSTALL"), "Installieren");
    assert_eq!(dialog.form.text("$CBSAVE_SAVEINSTALLMODELS"), "Modell");
    assert_eq!(instance_text(&dialog, "F14-I0011"), "Warnung");
    assert_eq!(
        instance_text(&dialog, "F14-I0012"),
        "GUID bereits vorhanden."
    );
    assert_eq!(instance_text(&dialog, "F14-I0014"), "Ausgewählte löschen");
    assert!(instance_text(&dialog, "F14-I0020").starts_with("Benutzte GUIDs ("));
    assert_eq!(
        dialog
            .form
            .specs
            .iter()
            .find(|spec| spec.instance == "F14-I0013")
            .unwrap()
            .text(Lang::German),
        "Betroffen"
    );
    assert_eq!(dialog.form.text("$IMODNAME_SAVE"), "Mein Mod");
    assert!(!dialog.form.is_checked("$CBSAVE_SAVEINSTALL"));
    assert!(!dialog.form.is_enabled_var("$CBSAVE_SAVEINSTALLMODELS"));
    assert_eq!(dialog.form.listview_count("$G_DBLLIST"), 1);
    assert_eq!(dialog.form.listview_cell("$G_DBLLIST", 0, 0), "_other_mod");
    assert!(!dialog.form.listview_is_checked("$G_DBLLIST", 0));
    // The rebuilt duplicate list keeps the $COL_SHADE row colour.
    assert_eq!(
        dialog.form.listview_row_color("$G_DBLLIST", 0),
        Some(COL_SHADE)
    );
    assert_eq!(dialog.form.listview_row_color("$G_DBLLIST", 1), None);
    assert_eq!(dialog.form.text("$IGUIDS_SAVE"), guids_before);
    assert!(dialog.form.is_enabled_var("$BTSAVE_SAVE"));

    // F7 back to English keeps the state.
    assert!(!dialog.test_key(0x76));
    assert_eq!(dialog.lang, Lang::English);
    assert_eq!(instance_text(&dialog, "F14-I0010"), "Export MOD");
    assert_eq!(dialog.form.text("$BTSAVE_SAVE"), "Save");
    assert_eq!(dialog.form.text("$IMODNAME_SAVE"), "Mein Mod");
    assert!(!dialog.form.is_checked("$CBSAVE_SAVEINSTALL"));
    assert!(!dialog.form.is_enabled_var("$CBSAVE_SAVEINSTALLMODELS"));
    assert!(!dialog.form.listview_is_checked("$G_DBLLIST", 0));
    assert_eq!(
        dialog.form.listview_row_color("$G_DBLLIST", 0),
        Some(COL_SHADE)
    );
}

#[test]
fn compat_lint_and_missing_icon_notes_are_reported_honestly() {
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let save = factory_save_xml().replace(
        "</ModOps>",
        "  <ModOp GUID=\"10\" Type=\"explode\" Path=\"/Values/X\" />\n</ModOps>",
    );
    let icon = fixture.temp.path().join("missing_icon.png");
    let export = ExportRequest::new(
        fixture.layout(),
        LegacyEditor::Factory,
        "Test Factory",
        FACTORY_GUID,
    )
    .with_description("A test factory", FACTORY_DESC_GUID)
    .with_region("Moderate")
    .with_save_xml(save)
    .with_icon(&icon);
    let mut request = CreateModRequest::new(export);
    request.install.auto_install = false;
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");
    assert!(dialog.test_click("$BTSAVE_SAVE"));
    let result = dialog.result.take().expect("save result with notes");
    assert!(
        result
            .notes
            .iter()
            .any(|note| note.contains("unknown_type") && note.contains("warning")),
        "{:?}",
        result.notes
    );
    assert!(
        result
            .warnings
            .iter()
            .any(|warning| warning.contains("icon source is missing")),
        "{:?}",
        result.warnings
    );
    assert!(!result.icon_copied);
    assert!(!result.icon_mirrored);
    assert!(
        !result
            .mod_dir
            .join("data/modgraphics/icons/icon_test_factory.png")
            .exists()
    );
    let report = result.report();
    assert!(report.contains("unknown_type"), "{report}");
    assert!(report.contains("icon source is missing"), "{report}");
}

#[test]
fn vanilla_guid_export_still_writes_eleven_text_files() {
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let save = r#"<?xml version="1.0"?>
<ModOps>
  <ModOp GUID="1010253" Type="replace" Path="/">
    <Asset>
      <Template>GuildhouseItem</Template>
      <Values>
        <Standard>
          <GUID>1010253</GUID>
          <Name>Test Item</Name>
        </Standard>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#;
    let export = ExportRequest::new(fixture.layout(), LegacyEditor::Item, "Test Item", "1010253")
        .with_save_xml(save);
    let mut request = CreateModRequest::new(export);
    request.description = Some("Legacy vanilla item export".to_owned());
    request.install.auto_install = false;
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("Item dialog opens");
    assert_eq!(dialog.form.text("$IMODNAME_SAVE"), "test_item");
    assert!(dialog.test_click("$BTSAVE_SAVE"));
    let result = dialog.result.take().expect("Item save result");
    assert_eq!(result.mod_name, "test_item");
    assert_eq!(result.folder_name, "_test_item");
    assert_eq!(result.texts_entries, 0);
    assert_eq!(result.texts_files, 11);
    assert_eq!(result.files.len(), 4 + 11, "{:?}", result.files);
    for file in LANGUAGE_TEXT_FILES {
        let path = result.mod_dir.join("data/config/gui").join(file);
        let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{file}: {e}"));
        let document = ModOpsDocument::parse(&text).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert!(
            document
                .errors()
                .all(|issue| format!("{:?}", issue.code) == "MissingGuid"),
            "{file}: {:?}",
            document.errors().collect::<Vec<_>>()
        );
    }
    assert!(
        result
            .notes
            .iter()
            .any(|note| note.contains("SAVELANGUAGES wrote all 11")),
        "{:?}",
        result.notes
    );
    let info =
        ModInfo::from_json_str(&fs::read_to_string(result.mod_dir.join("modinfo.json")).unwrap())
            .expect("modinfo.json parses");
    info.validate().expect("modinfo.json validates");
    assert_eq!(
        info.description.unwrap().english_text(),
        Some("Legacy vanilla item export")
    );
    let tag = fs::read_to_string(result.mod_dir.join("modtool.tag")).unwrap();
    assert!(tag.starts_with("[ModTool]\nItem\n"), "{tag:?}");
    assert!(tag.contains("1010253"), "{tag:?}");
}

#[test]
fn product_skips_fixmodel_and_shipped_tree_is_refused() {
    let fixture = Fixture::new();
    write_model_fixture(&fixture.app);
    let resources = fixture.resources();
    let save = r#"<?xml version="1.0"?>
<ModOps>
  <ModOp GUID="114341" Type="addNextSibling">
    <Asset>
      <Template>Product</Template>
      <Values>
        <Standard>
          <GUID>1400002000</GUID>
          <Name>Test Product</Name>
          <InfoDescription>1400002002</InfoDescription>
        </Standard>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#;
    let export = ExportRequest::new(
        fixture.layout(),
        LegacyEditor::Product,
        "Test Product",
        "1400002000",
    )
    .with_description("A test product", "1400002002")
    .with_region("Moderate")
    .with_save_xml(save)
    .with_model(model_request());
    let mut request = CreateModRequest::new(export);
    request.install.auto_install = false;
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("Product dialog opens");
    assert_eq!(dialog.form.text("$IMODNAME_SAVE"), "test_product_aw");
    assert!(dialog.test_click("$BTSAVE_SAVE"));
    let result = dialog.result.take().expect("Product save result");
    assert_eq!(result.folder_name, "_test_product_aw");
    // 53277: FIXMODEL is skipped for Product and Item.
    assert!(result.model.is_none());
    assert!(!result.mod_dir.join("data/graphics/test/model.cfg").exists());

    // The blocking dialog core refuses layouts inside the shipped tree.
    let shipped = shipped_modtool();
    if shipped.is_dir() {
        let shipped_layout =
            ExportLayout::new(&shipped).with_new_mods_dir(shipped.join("new_mods"));
        let export = ExportRequest::new(
            shipped_layout,
            LegacyEditor::Factory,
            "Test Factory",
            FACTORY_GUID,
        )
        .with_description("A test factory", FACTORY_DESC_GUID)
        .with_region("Moderate")
        .with_save_xml(factory_save_xml());
        let request = CreateModRequest::new(export);
        let error =
            CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
                .err()
                .expect("shipped tree is refused");
        assert!(error.contains("read-only shipped ModTool tree"), "{error}");
    }
}

#[test]
fn help_and_invalid_save_xml_are_reported_honestly() {
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let request = CreateModRequest::new(factory_export(&fixture));
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");
    // `$BTHELPSAVE` without bundled HTML: honest Info notice, no browser.
    assert!(!dialog.test_click("$BTHELPSAVE"));
    let notices = dialog.take_notices();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].level, NoticeLevel::Info);
    assert!(notices[0].text.contains("INFOBOX #savemod"), "{notices:?}");
    assert!(notices[0].text.contains("not found"), "{notices:?}");

    // Invalid save XML fails the preflight instead of opening a broken form.
    let export = ExportRequest::new(
        fixture.layout(),
        LegacyEditor::Factory,
        "Test Factory",
        FACTORY_GUID,
    )
    .with_save_xml("<ModOps><ModOp>");
    let request = CreateModRequest::new(export);
    let error = CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
        .err()
        .expect("invalid save XML rejected");
    assert!(error.contains("preflight"), "{error}");
}

#[test]
fn help_button_opens_native_html_panel_at_savemod() {
    let fixture = Fixture::new();
    let html_dir = fixture.app.join("html").join("eng");
    fs::create_dir_all(&html_dir).unwrap();
    fs::write(
        html_dir.join("modtool.htm"),
        b"<html><body><p><a name=savemod></a><b>Save MOD</b></p><p>Native help text.</p></body></html>",
    )
    .unwrap();
    let resources = fixture.resources();
    let request = CreateModRequest::new(factory_export(&fixture));
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");
    // $BTHELPSAVE: INFOBOX("#savemod") opens the native F49 HtmlPanel at
    // #savemod (no browser launch), no notice.
    assert!(!dialog.test_click("$BTHELPSAVE"));
    assert!(dialog.take_notices().is_empty());
    let panel = dialog.help_panel().expect("native help panel");
    assert!(panel.is_visible());
    assert_eq!(panel.current_tag(), "#savemod");
    assert!(panel.current_target().ends_with("modtool.htm#savemod"));
    assert!(panel.content_text().contains("Native help text."));
    // Esc closes only the help panel; the dialog remains open.
    assert!(!dialog.handle_event(modtool_gui::native::UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: 0,
    }));
    assert!(dialog.help_panel().is_none());
    assert!(!dialog.done);
    // Reopen and use the panel's Close button ($IDBUTTON_EXIT).
    assert!(!dialog.test_click("$BTHELPSAVE"));
    let panel = dialog.help_panel().expect("native help panel");
    let panel_hwnd = panel.hwnd() as isize;
    let exit_id = panel.form.control_id_for_var("$IDBUTTON_EXIT").unwrap();
    assert!(!dialog.handle_event(modtool_gui::native::UiEvent::Command {
        window: panel_hwnd,
        id: exit_id,
        code: 0,
    }));
    assert!(dialog.help_panel().is_none());
    assert!(!dialog.done);
    assert!(dialog.test_click("$BTCANCEL_SAVE"));
    assert!(dialog.cancelled);
}

// ---------------------------------------------------------------------------
// SHOWINFOMSG overlays, native help toolbar routing and MODDELETE cleanup
// ---------------------------------------------------------------------------

/// Click `var` on the help panel and feed the `WM_COMMAND` to the dialog.
fn help_panel_command(dialog: &mut CreateModDialog, var: &str) -> bool {
    let panel = dialog.help_panel().expect("help panel open");
    let hwnd = panel.hwnd() as isize;
    let id = panel
        .form
        .control_id_for_var(var)
        .unwrap_or_else(|| panic!("help panel control {var} exists"));
    dialog.handle_event(modtool_gui::native::UiEvent::Command {
        window: hwnd,
        id,
        code: 0,
    })
}

#[test]
fn showinfomsg_overlays_track_save_and_install_outcomes() {
    // 1. Install unchecked: "Saving..." (53260, COL_BLUE, $FORGET = 1) is shown
    // during the save and hidden by HIDEINFOMSG; no live overlay remains.
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let mut request = CreateModRequest::new(factory_export(&fixture));
    request.install.auto_install = false;
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");
    assert!(dialog.test_click("$BTSAVE_SAVE"));
    assert!(dialog.done && !dialog.cancelled);
    assert!(dialog.info_overlay().is_none());
    let history = dialog.overlay_history().to_vec();
    assert_eq!(history.len(), 1, "{history:?}");
    assert_eq!(history[0].text, "Saving...");
    assert_eq!(history[0].close_ms, 0);
    assert_eq!(history[0].color, COL_BLUE);
    assert!(history[0].forget && history[0].shown);
    let saving_hwnd = history[0].hwnd.expect("Saving overlay window");
    assert_eq!(
        unsafe { IsWindow(saving_hwnd) },
        0,
        "Saving overlay destroyed after HIDEINFOMSG"
    );
    drop(dialog);

    // 2. Install configured: "Saving..." is replaced by "MOD installed."
    // (54400: COL_BLUE, 1000 ms auto-hide, non-modal, no OK button).
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let mut request = CreateModRequest::new(factory_export(&fixture));
    request.install.mods_dir = Some(fixture.mods_dir.clone());
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");
    assert!(dialog.test_click("$BTSAVE_SAVE"));
    let history = dialog.overlay_history().to_vec();
    assert_eq!(history.len(), 2, "{history:?}");
    assert_eq!(history[0].text, "Saving...");
    assert!(history[0].shown && history[0].forget);
    assert_eq!(
        unsafe { IsWindow(history[0].hwnd.expect("saving hwnd")) },
        0,
        "Saving overlay replaced by the result overlay"
    );
    assert_eq!(history[1].text, "MOD installed.");
    assert_eq!(history[1].close_ms, 1000);
    assert_eq!(history[1].color, COL_BLUE);
    assert!(!history[1].forget && history[1].shown);
    let overlay = dialog.info_overlay().expect("MOD installed. overlay");
    assert!(overlay.is_visible());
    assert_eq!(overlay.layout.text, "MOD installed.");
    assert!(overlay.layout.header.is_none());
    assert_eq!(overlay.color(), COL_BLUE);
    assert_eq!(overlay.close_ms, Some(1000));
    assert!(!overlay.is_modal());
    assert!(overlay.layout.ok_rect.is_none());
    let overlay_hwnd = overlay.hwnd();
    assert_eq!(overlay_hwnd, history[1].hwnd.expect("installed hwnd"));
    assert_ne!(unsafe { IsWindowVisible(overlay_hwnd) }, 0);
    // No editor parent in this test -> owned by the dialog form.
    assert_eq!(
        unsafe { GetWindow(overlay_hwnd, GW_OWNER) },
        dialog.form.hwnd
    );
    let opened = overlay.opened;
    let overlay_mut = dialog.info_overlay_mut().unwrap();
    assert!(!overlay_mut.tick_at(opened + Duration::from_millis(999)));
    assert!(overlay_mut.is_visible());
    assert!(overlay_mut.tick_at(opened + Duration::from_millis(1000)));
    assert!(overlay_mut.is_closed() && !overlay_mut.is_visible());
    drop(dialog.take_info_overlay());
    assert_eq!(
        unsafe { IsWindow(overlay_hwnd) },
        0,
        "overlay window destroyed after take/drop"
    );
    drop(dialog);

    // 3. Install checked without mods_dir: "Error installing MOD!" (54404:
    // COL_RED, 1600 ms auto-hide). Dropping the dialog destroys the window.
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let request = CreateModRequest::new(factory_export(&fixture));
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");
    assert!(dialog.test_click("$BTSAVE_SAVE"));
    let history = dialog.overlay_history().to_vec();
    assert_eq!(history.len(), 2, "{history:?}");
    assert_eq!(history[1].text, "Error installing MOD!");
    assert_eq!(history[1].close_ms, 1600);
    assert_eq!(history[1].color, COL_RED);
    assert!(!history[1].forget && history[1].shown);
    let overlay = dialog.info_overlay().expect("error overlay");
    assert!(overlay.is_visible());
    assert_eq!(overlay.layout.text, "Error installing MOD!");
    assert!(overlay.layout.header.is_none());
    assert_eq!(overlay.color(), COL_RED);
    assert_eq!(overlay.close_ms, Some(1600));
    assert!(!overlay.is_modal());
    assert!(overlay.layout.ok_rect.is_none());
    let overlay_hwnd = overlay.hwnd();
    let opened = overlay.opened;
    let overlay_mut = dialog.info_overlay_mut().unwrap();
    assert!(!overlay_mut.tick_at(opened + Duration::from_millis(1599)));
    assert!(overlay_mut.is_visible());
    assert!(overlay_mut.tick_at(opened + Duration::from_millis(1600)));
    assert!(overlay_mut.is_closed());
    drop(dialog);
    assert_eq!(
        unsafe { IsWindow(overlay_hwnd) },
        0,
        "dropped dialog destroys the F17 overlay window"
    );

    // 4. German translations of the Saving... and Error installing MOD!
    // overlays (GUI_TRANSLATE).
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let request = CreateModRequest::new(factory_export(&fixture));
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::German, &resources, &request)
            .expect("German dialog opens");
    assert!(dialog.test_click("$BTSAVE_SAVE"));
    let history = dialog.overlay_history().to_vec();
    assert_eq!(history.len(), 2, "{history:?}");
    assert_eq!(history[0].text, "Speichern...");
    assert_eq!(history[1].text, "Fehler: Mod NICHT installiert");
    assert_eq!(history[1].color, COL_RED);
    assert_eq!(
        dialog.info_overlay().unwrap().layout.text,
        "Fehler: Mod NICHT installiert"
    );
    drop(dialog);

    // 5. Save failure after "Saving..." (the icon source is a directory, so
    // `fs::read` fails inside perform_export): overlay hidden, honest error
    // notice, dialog stays open (no lingering F17 window).
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let icon_dir = fixture.temp.path().join("icon-dir");
    fs::create_dir_all(&icon_dir).unwrap();
    let export = factory_export(&fixture).with_icon(&icon_dir);
    let request = CreateModRequest::new(export);
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");
    assert!(!dialog.test_click("$BTSAVE_SAVE"));
    assert!(!dialog.done && dialog.result.is_none());
    let history = dialog.overlay_history().to_vec();
    assert_eq!(history.len(), 1, "{history:?}");
    assert_eq!(history[0].text, "Saving...");
    assert!(history[0].shown && history[0].forget);
    assert_eq!(
        unsafe { IsWindow(history[0].hwnd.expect("saving hwnd")) },
        0,
        "Saving overlay hidden on error"
    );
    assert!(
        dialog.info_overlay().is_none(),
        "Saving overlay hidden on error"
    );
    let notices = dialog.take_notices();
    assert!(
        notices
            .iter()
            .any(|notice| notice.level == NoticeLevel::Error
                && notice.text.contains("Export MOD failed")),
        "{notices:?}"
    );
    drop(dialog);
}

#[test]
fn overwrite_removes_old_guid_wrappers_and_keeps_others() {
    let old_guid = "1400009999";

    // Sandbox old mod folder (different GUID from the new export's
    // FACTORY_GUID 1400001000) with an assets.xml + marker file.
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let existing = fixture.new_mods.join("_test_factory_aw");
    let old_assets_dir = existing.join("data/config/export/main/asset");
    fs::create_dir_all(&old_assets_dir).unwrap();
    fs::write(
        old_assets_dir.join("assets.xml"),
        format!(
            "<ModOps><ModOp GUID=\"1\" Type=\"replace\" Path=\"/\"><Asset>\
             <Template>FactoryBuilding7</Template><Values>\
             <Standard><GUID>{old_guid}</GUID><Name>Old Factory</Name></Standard>\
             </Values></Asset></ModOp></ModOps>"
        ),
    )
    .unwrap();
    fs::write(existing.join("data/marker.txt"), b"old").unwrap();

    let editor_files = fixture.app.join("EditorFiles");
    let old_t_all = editor_files
        .join("_tAll")
        .join(format!("{old_guid} [Old Factory_MOD].xml"));
    let old_nested = editor_files
        .join("_pProductsMODs/nested")
        .join(format!("{old_guid} [Old Product_MOD].xml"));
    let old_original = editor_files
        .join("_tAll")
        .join(format!("{old_guid} [Old Factory].xml"));
    let other_mod = editor_files.join("_tAll/1400001001 [Other Mod_MOD].xml");
    let new_guid_wrapper = editor_files
        .join("_tAll")
        .join(format!("{FACTORY_GUID} [Test Factory_MOD].xml"));
    let longer_guid = editor_files
        .join("_tAll")
        .join(format!("{old_guid}0 [Longer_MOD].xml"));
    for path in [
        &old_t_all,
        &old_nested,
        &old_original,
        &other_mod,
        &new_guid_wrapper,
        &longer_guid,
    ] {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, b"<Asset/>").unwrap();
    }

    let request = CreateModRequest::new(factory_export(&fixture));
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");
    dialog.set_overwrite_confirm(|_, _| true);
    assert!(dialog.test_click("$BTSAVE_SAVE"));
    let result = dialog.result.take().expect("replaced result");
    assert!(result.replaced_existing);
    assert_eq!(result.overwritten_guid.as_deref(), Some(old_guid));
    assert_eq!(result.removed_wrappers, 2);
    assert!(!old_t_all.exists(), "old GUID _MOD wrapper removed");
    assert!(!old_nested.exists(), "nested old GUID _MOD wrapper removed");
    assert!(old_original.exists(), "original non-_MOD wrapper untouched");
    assert!(other_mod.exists(), "other mod GUID wrapper untouched");
    assert!(
        new_guid_wrapper.exists(),
        "new GUID wrapper untouched (only the old GUID is cleaned)"
    );
    assert!(longer_guid.exists(), "longer GUID prefix untouched");
    assert!(!existing.join("data/marker.txt").exists());
    assert!(existing.join("modinfo.json").is_file());
    assert!(
        result.notes.iter().any(|note| note.contains(old_guid)
            && note.contains("removed 2 EditorFiles _MOD wrapper(s)")
            && note.contains("MODDELETE")),
        "{:?}",
        result.notes
    );
    let report = result.report();
    assert!(
        report.contains(&format!("createmod_overwritten_guid: {old_guid}")),
        "{report}"
    );
    assert!(report.contains("createmod_removed_wrappers: 2"), "{report}");
    // Only the sandbox EditorFiles tree was touched; the shipped distribution
    // has no such wrapper.
    assert!(
        !shipped_modtool()
            .join("EditorFiles/_tAll")
            .join(format!("{old_guid} [Old Factory_MOD].xml"))
            .exists()
    );
    drop(dialog);

    // 2. Overwrite answer "No": the target folder and wrappers stay untouched
    // and no Saving... overlay is started.
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let existing = fixture.new_mods.join("_test_factory_aw");
    fs::create_dir_all(existing.join("data/config/export/main/asset")).unwrap();
    fs::write(
        existing.join("data/config/export/main/asset/assets.xml"),
        format!(
            "<ModOps><ModOp GUID=\"1\" Type=\"replace\" Path=\"/\"><Asset>\
             <Template>FactoryBuilding7</Template><Values>\
             <Standard><GUID>{old_guid}</GUID></Standard>\
             </Values></Asset></ModOp></ModOps>"
        ),
    )
    .unwrap();
    fs::write(existing.join("data/marker.txt"), b"old").unwrap();
    let old_wrapper = fixture
        .app
        .join("EditorFiles/_tAll")
        .join(format!("{old_guid} [Old Factory_MOD].xml"));
    fs::write(&old_wrapper, b"<Asset/>").unwrap();
    let request = CreateModRequest::new(factory_export(&fixture));
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");
    dialog.set_overwrite_confirm(|_, _| false);
    assert!(dialog.test_click("$BTSAVE_SAVE"));
    assert!(dialog.done && dialog.cancelled && dialog.result.is_none());
    assert!(
        dialog.overlay_history().is_empty(),
        "Saving overlay must not start when overwrite is declined"
    );
    assert!(dialog.info_overlay().is_none());
    assert!(old_wrapper.is_file(), "declined overwrite keeps wrappers");
    assert!(existing.join("data/marker.txt").is_file());
    assert!(!existing.join("modinfo.json").exists());
    drop(dialog);
}

#[test]
fn help_panel_routes_toolbar_and_closes_on_language_switch_and_drop() {
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let html_dir = fixture.app.join("html/eng");
    fs::create_dir_all(&html_dir).unwrap();
    fs::write(
        html_dir.join("modtool.htm"),
        b"<html><body><p><a name=savemod></a><b>Save MOD</b></p><p><a name=content></a>Content.</p></body></html>",
    )
    .unwrap();
    let request = CreateModRequest::new(factory_export(&fixture));
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");
    // `$BTHELPSAVE`: INFOBOX("#savemod") over the native F49 HtmlPanel.
    assert!(!dialog.test_click("$BTHELPSAVE"));
    let panel = dialog.help_panel().expect("native help panel");
    assert!(panel.is_visible());
    assert_eq!(panel.current_tag(), "#savemod");
    let panel_hwnd = dialog.help_panel_hwnd().expect("help panel hwnd");

    // Toolbar Home / Content / Back / Forward are routed through
    // html_ui::dispatch_info_box by CreateModDialog::handle_event.
    for (var, expected_tag) in [
        ("$IDBUTTON_CONTENT", "#content"),
        ("$IDBUTTON_HOME", "#title"),
        ("$IDBUTTON_BACK", "#content"),
        ("$IDBUTTON_FORWARD", "#title"),
    ] {
        assert!(!help_panel_command(&mut dialog, var));
        assert_eq!(
            dialog.help_panel().unwrap().current_tag(),
            expected_tag,
            "{var}"
        );
        assert_eq!(dialog.help_panel_hwnd(), Some(panel_hwnd));
        assert!(!dialog.done);
    }

    // Esc closes the visible help panel first; the dialog stays open.
    assert!(!dialog.handle_event(modtool_gui::native::UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: 0,
    }));
    assert!(dialog.help_panel().is_none());
    assert!(!dialog.done);
    assert_eq!(unsafe { IsWindow(panel_hwnd) }, 0);

    // Reopen; set_language (F7 rebuild) closes the help panel.
    assert!(!dialog.test_click("$BTHELPSAVE"));
    let panel_hwnd = dialog.help_panel_hwnd().expect("help panel reopened");
    dialog
        .set_language(Lang::German)
        .expect("language switch rebuilds the form");
    assert!(dialog.help_panel().is_none());
    assert_eq!(unsafe { IsWindow(panel_hwnd) }, 0);
    drop(dialog);

    // Dropping the dialog destroys an open help panel without cancel().
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let html_dir = fixture.app.join("html/eng");
    fs::create_dir_all(&html_dir).unwrap();
    fs::write(
        html_dir.join("modtool.htm"),
        b"<html><body><p><a name=savemod></a>Save MOD</p></body></html>",
    )
    .unwrap();
    let request = CreateModRequest::new(factory_export(&fixture));
    let mut dialog =
        CreateModDialog::open(std::ptr::null_mut(), Lang::English, &resources, &request)
            .expect("dialog opens");
    assert!(!dialog.test_click("$BTHELPSAVE"));
    let panel_hwnd = dialog.help_panel_hwnd().expect("help panel hwnd");
    assert!(dialog.help_panel().is_some());
    drop(dialog);
    assert_eq!(unsafe { IsWindow(panel_hwnd) }, 0);
}
