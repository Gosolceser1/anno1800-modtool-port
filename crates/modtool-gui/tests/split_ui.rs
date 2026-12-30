//! Native Asset Splitter dialog tests (`CREATESPLITASSETSGUI`, F50): real
//! Win32 creation from the F50 table, template export, asset split into a temp
//! directory, checkbox/options handling, language switch and the blocking
//! modal helper.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use modtool_features::export::{ExportTemplatesReport, SplitAssetsReport};
use modtool_features::translation::GameTextDictionary;
use modtool_gui::dialogs::{active_desaturation, set_desaturation_override};
use modtool_gui::form::{Lang, WindowSpec};
use modtool_gui::form_data_extra;
use modtool_gui::html_ui::{HTML_DEFAULT_HEIGHT, HTML_DEFAULT_WIDTH, HtmlCommand};
use modtool_gui::infomsg_ui::{ProgressKind, ProgressOverlay};
use modtool_gui::native::{
    CreateOptions, NativeForm, UiEvent, close_window, inspect, offscreen_ui_enabled,
};
use modtool_gui::resources::Resources;
use modtool_gui::split_ui::{
    FolderPicker, HELP_ANCHOR, NoticeKind, SPLIT_PROGRESS_PERCENTS, SplitAssetsDialog, SplitNotice,
    SplitOptions, SplitProgressStage, SplitResult, open_split_assets,
};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, GetWindowTextW, IsWindow, IsWindowVisible,
};

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn resources_with_modtool_dir(dir: &Path) -> Resources {
    let mut res = resources();
    res.modtool_dir = Some(dir.to_path_buf());
    res
}

fn write_help(dir: &Path, suffix: &str, html: &str) {
    let html_dir = dir.join("html").join(suffix);
    fs::create_dir_all(&html_dir).unwrap();
    fs::write(html_dir.join("modtool.htm"), html.as_bytes()).unwrap();
}

fn write_file(path: &Path, content: impl AsRef<[u8]>) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create fixture parent");
    }
    fs::write(path, content).expect("write fixture");
}

fn read_text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// Topmost toggles (`F49` SHOWHTML exclusive / `F38` WinSetOnTop) running
/// concurrently in one test process are racy on some desktops (see
/// `tests/html_ui.rs`), so the native splitter tests serialize.
static TOPMOST_TEST_LOCK: Mutex<()> = Mutex::new(());

fn topmost_guard() -> std::sync::MutexGuard<'static, ()> {
    TOPMOST_TEST_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}

fn window_rect(hwnd: HWND) -> (i32, i32, i32, i32) {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetWindowRect(hwnd, &mut rect);
    }
    (
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    )
}

fn relative_rect(form: &NativeForm, hwnd: HWND) -> (i32, i32, i32, i32) {
    let (wx, wy, _, _) = window_rect(form.hwnd);
    let (x, y, w, h) = window_rect(hwnd);
    (x - wx, y - wy, w, h)
}

/// Assert window size and, unless `MODTOOL_OFFSCREEN_UI` moved every form to
/// (-32000, -32000), the expected on-screen position.
fn assert_geometry(actual: (i32, i32, i32, i32), expected: (i32, i32, i32, i32)) {
    assert_eq!(
        (actual.2, actual.3),
        (expected.2, expected.3),
        "window size: {actual:?} vs {expected:?}"
    );
    if offscreen_ui_enabled() {
        // Owned windows follow their (offscreen) owner plus the source
        // offset, so only require that every form stays far off-screen.
        assert!(
            actual.0 <= -30_000 && actual.1 <= -30_000,
            "offscreen test position: {actual:?}"
        );
    } else {
        assert_eq!(
            (actual.0, actual.1),
            (expected.0, expected.1),
            "window position: {actual:?} vs {expected:?}"
        );
    }
}

fn assert_window_geometry(hwnd: HWND, expected: (i32, i32, i32, i32)) {
    assert_geometry(window_rect(hwnd), expected);
}

fn window_text(hwnd: HWND) -> String {
    let mut buffer = [0u16; 512];
    let len = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..len.max(0) as usize])
}

fn click(panel: &mut SplitAssetsDialog, var: &str) -> bool {
    let hwnd = panel.form.hwnd as isize;
    let id = panel
        .form
        .control_id_for_var(var)
        .unwrap_or_else(|| panic!("missing control {var}"));
    panel.handle_event(UiEvent::Command {
        window: hwnd,
        id,
        code: 0,
    })
}

fn press_key(panel: &mut SplitAssetsDialog, vk: u32) -> bool {
    panel.handle_event(UiEvent::Key {
        vk,
        ctrl: false,
        window: panel.form.hwnd as isize,
    })
}

fn control_by_line(panel: &SplitAssetsDialog, line: u32) -> HWND {
    let instance = panel
        .form
        .specs
        .iter()
        .find(|spec| spec.line == line)
        .unwrap_or_else(|| panic!("no spec for line {line}"))
        .instance;
    panel
        .form
        .hwnd_by_instance(instance)
        .unwrap_or_else(|| panic!("no hwnd for line {line}"))
}

const SPLIT_TEMPLATES: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Templates>
  <Group>
    <Name>TestTemplates</Name>
    <Template>
      <Name>Guildhouse</Name>
      <Properties>
        <Standard>
          <Comments />
          <InfoDescription>0</InfoDescription>
          <Version>main</Version>
        </Standard>
        <Building>
          <AssociatedRegions>Colony01</AssociatedRegions>
        </Building>
      </Properties>
    </Template>
    <Template>
      <Name>Product</Name>
      <Properties>
        <Standard>
          <Version>main</Version>
        </Standard>
        <Product>
          <Name />
        </Product>
      </Properties>
    </Template>
  </Group>
</Templates>
"#;

const SPLIT_PROPERTIES: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Properties>
  <Groups>
    <Group>
      <DefaultValues>
        <Standard>
          <Comments />
          <InfoDescription>0</InfoDescription>
          <Version>main</Version>
        </Standard>
        <TextPool>
          <Text>0</Text>
        </TextPool>
      </DefaultValues>
      <Name>Default</Name>
    </Group>
  </Groups>
</Properties>
"#;

const SPLIT_TEXTS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<TextExport>
  <Texts>
    <Text><GUID>1001</GUID><Text>Guildhouse Name</Text></Text>
    <Text><GUID>1003</GUID><Text>Product Name</Text></Text>
  </Texts>
</TextExport>
"#;

const SYNTHETIC_SPLIT_HELP_EN: &str = "<html><head><title>help</title><style>p { color: red; }</style></head><body>\
<p><a name=title></a><b>Manual</b></p><p>Welcome to the manual.</p>\
<p><a name=splitter></a><b>Splitter Help EN</b></p><p>Explains the Asset Splitter.</p>\
<p><a name=farmeditor></a><b>Farm Editor EN</b></p><p>Farm editor docs.</p>\
</body></html>";

const SYNTHETIC_SPLIT_HELP_DE: &str = "<html><head><title>hilfe</title></head><body>\
<p><a name=splitter></a><b>Splitter-Hilfe DE</b></p><p>Erklärt den Asset-Splitter.</p>\
<p><a name=farmeditor></a><b>Farm-Editor DE</b></p><p>Farm-Doku.</p>\
</body></html>";

const SPLIT_ASSETS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Assets>
  <Asset>
    <Template>Guildhouse</Template>
    <Values>
      <Standard>
        <GUID>1001</GUID>
        <Name>guild_origin</Name>
        <InfoDescription>1002</InfoDescription>
        <Version>custom</Version>
      </Standard>
      <Building>
        <AssociatedRegions>Colony01</AssociatedRegions>
      </Building>
    </Values>
  </Asset>
  <Asset>
    <Template>Product</Template>
    <Values>
      <Standard>
        <GUID>1003</GUID>
        <Name>product_origin</Name>
        <InfoDescription>1004</InfoDescription>
        <Version>custom</Version>
      </Standard>
      <Product>
        <Name>1005</Name>
      </Product>
    </Values>
  </Asset>
</Assets>
"#;

/// Synthetic ModTool app folder with `source_xml/` and `bin/assetsplit.*`.
fn split_app(temp: &tempfile::TempDir) -> PathBuf {
    let app = temp.path().join("app");
    let source = app.join("source_xml");
    write_file(&source.join("assets.xml"), SPLIT_ASSETS);
    write_file(&source.join("templates.xml"), SPLIT_TEMPLATES);
    write_file(&source.join("properties.xml"), SPLIT_PROPERTIES);
    write_file(&source.join("texts_english.xml"), SPLIT_TEXTS);
    write_file(&app.join("bin/assetsplit.txt"), "Guildhouse\n");
    write_file(&app.join("bin/assetsplit.Backup"), "Guildhouse\nProduct\n");
    app
}

#[derive(Clone)]
struct StubFolderPicker {
    chosen: Arc<Mutex<Option<PathBuf>>>,
    calls: Arc<Mutex<Vec<(String, PathBuf)>>>,
}

impl StubFolderPicker {
    fn new(chosen: Option<PathBuf>) -> Self {
        Self {
            chosen: Arc::new(Mutex::new(chosen)),
            calls: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn set(&self, chosen: Option<PathBuf>) {
        *self.chosen.lock().unwrap() = chosen;
    }

    fn calls(&self) -> Vec<(String, PathBuf)> {
        self.calls.lock().unwrap().clone()
    }
}

impl FolderPicker for StubFolderPicker {
    fn choose(&self, _owner: HWND, title: &str, initial: &Path) -> Option<PathBuf> {
        self.calls
            .lock()
            .unwrap()
            .push((title.to_owned(), initial.to_path_buf()));
        self.chosen.lock().unwrap().clone()
    }
}

#[test]
fn native_window_matches_f50_inventory() {
    let _topmost_guard = topmost_guard();
    let table = form_data_extra::form("F50").expect("F50 form table");
    assert_eq!(table.function, "CREATESPLITASSETSGUI");
    assert_eq!(table.kind, "dialog");
    assert_eq!(table.inventory_total, 23);
    assert_eq!(table.controls.len(), 23);
    assert!(table.skipped.is_empty());
    assert!(table.menus.is_empty());
    assert_eq!(table.window.width, 420);
    assert_eq!(table.window.height, 440);
    assert_eq!(table.window.source_line, 68583);

    let temp = tempfile::tempdir().unwrap();
    let app = split_app(&temp);
    let target = temp.path().join("out");
    fs::create_dir_all(&target).unwrap();
    let resources = resources();
    let panel = SplitAssetsDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources,
        SplitOptions::new()
            .with_app_dir(&app)
            .with_target_dir(&target),
    )
    .expect("Asset Splitter window is created");
    let form = &panel.form;

    // GUICreate("", 420, 440, $G_GUI_X + (1600-420)/2, $G_GUI_Y + (692-440)/2, ...)
    // 68572-68583: empty title, centred over the canonical 1600x692 shell.
    assert_eq!(window_text(form.hwnd), "");
    assert_window_geometry(form.hwnd, (590, 126, 420, 440));
    assert_eq!(panel.window().title, "");
    assert_eq!(panel.window().width, 420);
    assert_eq!(panel.window().height, 440);
    assert_eq!(panel.window().style, 0x8000_0000);
    assert_eq!(panel.window().exstyle, 0x0008_0000);

    // Descendants: 23 controls, no ListView header.
    let children = inspect::children(form.hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    assert_eq!(children.len(), 23, "{by_class:?}");
    assert_eq!(by_class.get("Static").copied(), Some(12), "{by_class:?}");
    assert_eq!(by_class.get("Button").copied(), Some(10), "{by_class:?}");
    assert_eq!(by_class.get("Edit").copied(), Some(1), "{by_class:?}");

    // Title + help button (68585-68590).
    assert_eq!(form.text("$QTOP"), "Asset Splitter");
    let top = form.hwnd_by_var("$QTOP").unwrap();
    assert_eq!(relative_rect(form, top), (16, 4, 312, 36));
    let help = form.hwnd_by_var("$BTHELPSPLIT").unwrap();
    assert_eq!(relative_rect(form, help), (370, 0, 50, 40));

    // Target folder label / read-only input / "..." button (68591-68601).
    let target_label = control_by_line(&panel, 68592);
    assert_eq!(window_text(target_label), "Target folder");
    assert_eq!(relative_rect(form, target_label), (16, 56, 350, 24));
    let target_input = form.hwnd_by_var("$ITARGETDIR").unwrap();
    assert_eq!(relative_rect(form, target_input), (16, 80, 350, 24));
    assert_eq!(form.text("$ITARGETDIR"), target.to_string_lossy());
    let target_button = form.hwnd_by_var("$BTTARGETDIR").unwrap();
    assert_eq!(relative_rect(form, target_button), (368, 80, 24, 24));
    assert_eq!(form.text("$BTTARGETDIR"), "...");

    // Template filter label / Edit... / Standard / note (68602-68617).
    let filter_label = control_by_line(&panel, 68603);
    assert_eq!(window_text(filter_label), "Template filter");
    assert_eq!(relative_rect(form, filter_label), (16, 112, 350, 24));
    let edit_templates = form.hwnd_by_var("$BTLISTTEMPLATES").unwrap();
    assert_eq!(relative_rect(form, edit_templates), (16, 136, 276, 24));
    assert_eq!(form.text("$BTLISTTEMPLATES"), "Edit...");
    let standard = form.hwnd_by_var("$BTSTANDARD").unwrap();
    assert_eq!(relative_rect(form, standard), (294, 136, 96, 24));
    assert_eq!(form.text("$BTSTANDARD"), "Standard");
    let note = control_by_line(&panel, 68614);
    assert_eq!(relative_rect(form, note), (16, 168, 350, 72));
    assert!(
        window_text(note).starts_with("This list resides in \\bin\\AssetSplit.txt."),
        "{}",
        window_text(note)
    );

    // Checkboxes: all initially checked (68618-68632).
    for (var, expected) in [
        ("$CSUBFOLDERS", (16, 248, 388, 24)),
        ("$CTRANSLATE", (16, 280, 388, 24)),
        ("$CFIXBASE", (16, 312, 388, 24)),
    ] {
        let hwnd = form.hwnd_by_var(var).unwrap();
        assert_eq!(relative_rect(form, hwnd), expected, "{var}");
        assert!(form.is_checked(var), "{var} starts checked");
    }
    assert_eq!(form.text("$CSUBFOLDERS"), "Sort assets into subfolders");
    assert_eq!(form.text("$CTRANSLATE"), "Add translated GUIDs as comments");
    assert_eq!(form.text("$CFIXBASE"), "Complete assets with dependencies");

    // Action buttons (68633-68641).
    for (var, expected, text) in [
        (
            "$BTEXTRACTTEMPLATES",
            (16, 372, 180, 26),
            "Extract templates",
        ),
        ("$BTCREATESPLITS", (16, 400, 180, 26), "Extract assets"),
        ("$BTEXIT", (254, 400, 150, 26), "Close"),
    ] {
        let hwnd = form.hwnd_by_var(var).unwrap();
        assert_eq!(relative_rect(form, hwnd), expected, "{var}");
        assert_eq!(form.text(var), text, "{var}");
    }

    // Default `$ITARGETDIR` is @DesktopDir (non-empty).
    drop(panel);
    let default_panel = SplitAssetsDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources,
        SplitOptions::new().with_app_dir(&app),
    )
    .expect("default panel");
    assert!(!default_panel.target_dir().is_empty());
}

#[test]
fn templates_and_assets_extraction_workflow() {
    let _topmost_guard = topmost_guard();
    let temp = tempfile::tempdir().unwrap();
    let app = split_app(&temp);
    let out = temp.path().join("out");
    fs::create_dir_all(&out).unwrap();

    let mut dictionary = GameTextDictionary::new();
    dictionary.add_text("Guildhouse", "Guildhouse Localized");
    let notices: Arc<Mutex<Vec<SplitNotice>>> = Arc::new(Mutex::new(Vec::new()));
    let confirmed: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(Vec::new()));
    let opened: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(Vec::new()));
    let n = notices.clone();
    let c = confirmed.clone();
    let o = opened.clone();
    let mut panel = SplitAssetsDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources(),
        SplitOptions::new()
            .with_app_dir(&app)
            .with_target_dir(&out)
            .with_dictionary(dictionary)
            .with_editor_rect(0, 0, 1600, 692)
            .with_confirm_show_target(move |folder| {
                c.lock().unwrap().push(folder.to_path_buf());
                true
            })
            .with_shell_open(move |path| o.lock().unwrap().push(path.to_path_buf()))
            .with_notify(move |notice| n.lock().unwrap().push(notice.clone())),
    )
    .expect("Asset Splitter window");
    assert_window_geometry(panel.form.hwnd, (590, 126, 420, 440));

    // $BTEXTRACTTEMPLATES: export_templates into <target>/Templates with
    // dictionary comments; progress phase recorded; "Show target folder?" opens
    // the Templates folder.
    assert!(!click(&mut panel, "$BTEXTRACTTEMPLATES"));
    let report: ExportTemplatesReport =
        panel.templates_report().cloned().expect("templates report");
    assert_eq!(report.templates_dir, out.join("Templates"));
    assert_eq!(report.templates_written, 2);
    assert!(report.comments_inserted >= 1, "{report:?}");
    assert!(out.join("Templates/Guildhouse.xml").is_file());
    assert!(out.join("Templates/Product.xml").is_file());
    let guildhouse = read_text(&out.join("Templates/Guildhouse.xml"));
    assert!(guildhouse.contains("<Name>Guildhouse</Name>"));
    assert!(guildhouse.contains("<!-- Guildhouse Localized -->"));
    assert_eq!(panel.last_error(), None);
    assert_eq!(
        panel
            .last_notice()
            .map(|notice| (notice.kind, notice.text.as_str())),
        Some((NoticeKind::Success, "Success."))
    );
    assert_eq!(
        confirmed.lock().unwrap().as_slice(),
        &[out.join("Templates")]
    );
    assert_eq!(opened.lock().unwrap().as_slice(), &[out.join("Templates")]);
    assert!(!panel.is_busy());
    assert_eq!(panel.progress_log().len(), 1);
    assert_eq!(panel.progress_log()[0].title, "Extracting...");
    assert_eq!(panel.progress_log()[0].detail, "Reading templates.xml...");

    // $BTCREATESPLITS with default checkboxes (subfolders/fixes/comments on)
    // and bin/assetsplit.txt = "Guildhouse": only Guildhouse (1001) extracted
    // into <target>/Assets/Guildhouse, BaseAssetGUID removed.
    assert!(!click(&mut panel, "$BTCREATESPLITS"));
    let split: SplitAssetsReport = panel.split_report().cloned().expect("split report");
    assert_eq!(split.assets_dir, out.join("Assets"));
    assert_eq!(split.template_count, 1);
    assert_eq!(
        split.template_list_file,
        Some(app.join("bin/assetsplit.txt"))
    );
    assert_eq!(split.summary.assets_scanned, 2);
    assert_eq!(split.summary.assets_matched, 1);
    assert_eq!(split.summary.extracted_top_level, 1);
    assert!(split.base_asset_folder_removed);
    assert!(!out.join("Assets/BaseAssetGUID").exists());
    let guild_out = out.join("Assets/Guildhouse");
    let files: Vec<PathBuf> = fs::read_dir(&guild_out)
        .expect("Guildhouse output folder")
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1, "{files:?}");
    assert!(files[0].to_string_lossy().contains("1001"), "{files:?}");
    let wrapper = read_text(&files[0]);
    assert!(wrapper.contains("<Template>Guildhouse</Template>"));
    assert!(wrapper.contains("<AssociatedRegions>Colony01</AssociatedRegions>"));
    assert_eq!(panel.last_error(), None);
    assert_eq!(panel.last_notice().unwrap().kind, NoticeKind::Success);
    assert_eq!(panel.last_notice().unwrap().text, "Success.");
    // $BTCREATESPLITS opens the real output folder <target>/Assets (the source
    // opened <target>/Templates here - fixed defect).
    assert_eq!(confirmed.lock().unwrap().last(), Some(&out.join("Assets")));
    assert_eq!(opened.lock().unwrap().last(), Some(&out.join("Assets")));
    let titles: Vec<&str> = panel
        .progress_log()
        .iter()
        .map(|phase| phase.title.as_str())
        .collect();
    assert_eq!(
        titles,
        [
            "Extracting...",
            "Extracting XML data...",
            "Formatting XML data...",
            "Completing inheritances..."
        ]
    );
    assert_eq!(panel.progress_log()[1].detail, "Reading assets.xml...");
    assert!(!panel.is_busy());

    // Uncheck all three boxes, switch the template filter to Product and run
    // again: flat output in <target>/Assets (no subfolder), only 1003.
    panel.form.set_checked("$CSUBFOLDERS", false);
    panel.form.set_checked("$CTRANSLATE", false);
    panel.form.set_checked("$CFIXBASE", false);
    write_file(&app.join("bin/assetsplit.txt"), "Product\n");
    assert!(!click(&mut panel, "$BTCREATESPLITS"));
    let split = panel.split_report().cloned().expect("second split report");
    assert_eq!(split.summary.assets_matched, 1);
    assert_eq!(split.summary.extracted_top_level, 1);
    assert_eq!(split.template_count, 1);
    assert!(!out.join("Assets/Guildhouse").exists());
    let flat_files: Vec<PathBuf> = fs::read_dir(out.join("Assets"))
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    assert!(
        flat_files
            .iter()
            .any(|path| path.to_string_lossy().contains("1003")),
        "{flat_files:?}"
    );
    assert!(confirmed.lock().unwrap().last() == Some(&out.join("Assets")));

    // Language switch rebuilds the form in German keeping the target folder
    // text and checkbox states.
    panel.set_language(Lang::German).expect("German rebuild");
    assert_eq!(panel.lang, Lang::German);
    assert_eq!(panel.form.text("$QTOP"), "Asset-Splitter");
    assert_eq!(panel.form.text("$BTEXIT"), "Schließen");
    assert_eq!(
        panel.form.text("$BTEXTRACTTEMPLATES"),
        "Templates extrahieren"
    );
    assert_eq!(panel.form.text("$BTCREATESPLITS"), "Assets extrahieren");
    assert_eq!(panel.form.text("$BTLISTTEMPLATES"), "Bearbeiten...");
    assert!(
        window_text(control_by_line(&panel, 68614))
            .starts_with("Diese Liste liegt in \\bin\\AssetSplit.txt.")
    );
    assert_eq!(panel.target_dir(), out.to_string_lossy());
    assert!(!panel.form.is_checked("$CSUBFOLDERS"));
    assert!(!panel.form.is_checked("$CTRANSLATE"));
    assert!(!panel.form.is_checked("$CFIXBASE"));
    assert_window_geometry(panel.form.hwnd, (590, 126, 420, 440));
    panel.set_language(Lang::English).expect("English rebuild");
    assert_eq!(panel.form.text("$QTOP"), "Asset Splitter");
    assert_eq!(panel.form.text("$BTEXIT"), "Close");
    assert_eq!(panel.target_dir(), out.to_string_lossy());
}

#[test]
fn standard_edit_picker_help_and_error_paths() {
    let _topmost_guard = topmost_guard();
    let temp = tempfile::tempdir().unwrap();
    let app = split_app(&temp);
    let out = temp.path().join("out");
    let out2 = temp.path().join("out2");
    fs::create_dir_all(&out).unwrap();
    fs::create_dir_all(&out2).unwrap();

    let picker = StubFolderPicker::new(Some(out2.clone()));
    let opened: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(Vec::new()));
    let notices: Arc<Mutex<Vec<SplitNotice>>> = Arc::new(Mutex::new(Vec::new()));
    let o = opened.clone();
    let n = notices.clone();
    let mut panel = SplitAssetsDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources(),
        SplitOptions::new()
            .with_app_dir(&app)
            .with_target_dir(&out)
            .with_folder_picker(Box::new(picker.clone()))
            .with_confirm_show_target(|_| false)
            .with_shell_open(move |path| o.lock().unwrap().push(path.to_path_buf()))
            .with_notify(move |notice| n.lock().unwrap().push(notice.clone())),
    )
    .expect("Asset Splitter window");

    // $BTSTANDARD restores bin/assetsplit.txt from bin/assetsplit.Backup.
    assert!(!click(&mut panel, "$BTSTANDARD"));
    assert_eq!(
        read_text(&app.join("bin/assetsplit.txt")),
        "Guildhouse\nProduct\n"
    );
    assert_eq!(
        panel
            .last_notice()
            .map(|notice| (notice.kind, notice.text.as_str())),
        Some((NoticeKind::Success, "Success."))
    );

    // Missing backup reports "Error restoring backup.".
    fs::remove_file(app.join("bin/assetsplit.Backup")).unwrap();
    assert!(!click(&mut panel, "$BTSTANDARD"));
    assert_eq!(
        panel
            .last_notice()
            .map(|notice| (notice.kind, notice.text.as_str())),
        Some((NoticeKind::Error, "Error restoring backup."))
    );
    assert_eq!(
        read_text(&app.join("bin/assetsplit.txt")),
        "Guildhouse\nProduct\n"
    );

    // $BTLISTTEMPLATES opens bin/assetsplit.txt via ShellExecute.
    assert!(!click(&mut panel, "$BTLISTTEMPLATES"));
    assert_eq!(
        opened.lock().unwrap().last(),
        Some(&app.join("bin/assetsplit.txt"))
    );

    // $BTTARGETDIR: existing directory updates the read-only input; a
    // non-existing folder is ignored (If FileExists($SFOLDER), 68659).
    assert!(!click(&mut panel, "$BTTARGETDIR"));
    assert_eq!(panel.target_dir(), out2.to_string_lossy());
    assert_eq!(
        picker.calls(),
        vec![("Select output folder".to_owned(), out.clone())]
    );
    picker.set(Some(temp.path().join("does-not-exist")));
    assert!(!click(&mut panel, "$BTTARGETDIR"));
    assert_eq!(panel.target_dir(), out2.to_string_lossy());

    // $BTHELPSPLIT → INFOBOX("#splitter") (68662-68663) opens the in-process
    // F49 HtmlPanel at #splitter instead of ShellExecute on the help URL.
    assert!(!click(&mut panel, "$BTHELPSPLIT"));
    assert!(panel.is_help_visible(), "help panel visible");
    let help = panel.help_panel().expect("in-process help panel");
    assert_eq!(help.lang, Lang::English);
    assert_eq!(help.current_tag(), HELP_ANCHOR);
    assert!(
        help.current_target().contains("modtool.htm#splitter"),
        "{}",
        help.current_target()
    );
    assert!(
        matches!(
            panel.last_help_command(),
            Some(HtmlCommand::Navigate { tag, .. }) if tag == "#splitter"
        ),
        "{:?}",
        panel.last_help_command()
    );
    assert_eq!(
        opened.lock().unwrap().last(),
        Some(&app.join("bin/assetsplit.txt")),
        "help must not call ShellExecute"
    );
    // Esc hides and destroys the panel and is consumed; the dialog stays open
    // for the following error-path checks.
    assert!(!press_key(&mut panel, 0x1B));
    assert!(!panel.is_finished());
    assert!(!panel.is_help_visible());
    assert!(panel.help_panel().is_none());
    assert_eq!(panel.last_help_command(), Some(&HtmlCommand::Hide));

    // Invalid output folder: both extract buttons show "Invalid output folder.".
    panel.set_target_dir(&temp.path().join("missing-output"));
    assert!(!click(&mut panel, "$BTEXTRACTTEMPLATES"));
    assert_eq!(
        panel
            .last_notice()
            .map(|notice| (notice.kind, notice.text.as_str())),
        Some((NoticeKind::Error, "Invalid output folder."))
    );
    assert!(!click(&mut panel, "$BTCREATESPLITS"));
    assert_eq!(
        panel
            .last_notice()
            .map(|notice| (notice.kind, notice.text.as_str())),
        Some((NoticeKind::Error, "Invalid output folder."))
    );
    assert!(panel.templates_report().is_none());
    assert!(panel.split_report().is_none());

    // Missing templates.xml: EXPORTTEMPLATES errors are reported honestly
    // instead of the source's unconditional "Success.".
    panel.set_target_dir(&out);
    fs::remove_file(app.join("source_xml/templates.xml")).unwrap();
    let opened_before_error = opened.lock().unwrap().len();
    assert!(!click(&mut panel, "$BTEXTRACTTEMPLATES"));
    assert_eq!(panel.last_notice().unwrap().kind, NoticeKind::Error);
    assert!(
        panel
            .last_notice()
            .unwrap()
            .text
            .starts_with("Extracting...:"),
        "{}",
        panel.last_notice().unwrap().text
    );
    assert!(panel.templates_report().is_none());
    assert!(panel.last_error().is_some());
    // No "Show target folder?" prompt or ShellExecute happened after the error.
    assert_eq!(opened.lock().unwrap().len(), opened_before_error);

    // Missing SOURCE_XML/assets.xml: honest notice about the unported RDA
    // extraction (RDAEXTRACTFILE) instead of starting an external tool.
    fs::remove_file(app.join("source_xml/assets.xml")).unwrap();
    assert!(!click(&mut panel, "$BTCREATESPLITS"));
    let notice = panel.last_notice().unwrap();
    assert_eq!(notice.kind, NoticeKind::Error);
    assert!(
        notice.text.contains("Source file missing"),
        "{}",
        notice.text
    );
    assert!(notice.text.contains("RDAEXTRACTFILE"), "{}", notice.text);
    assert!(panel.split_report().is_none());
    assert!(panel.last_error().is_some());

    // Esc closes the dialog ($BTEXIT, 68684-68687).
    assert!(press_key(&mut panel, 0x1B));
    assert!(panel.is_finished());
    assert!(!panel.form.is_visible());

    // $BTEXIT button closes and hides.
    let mut close_panel = SplitAssetsDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources(),
        SplitOptions::new()
            .with_app_dir(&app)
            .with_target_dir(&out)
            .with_notify(|_| {}),
    )
    .expect("close panel");
    assert!(click(&mut close_panel, "$BTEXIT"));
    assert!(close_panel.is_finished());
    assert!(!close_panel.form.is_visible());

    // WM_CLOSE closes as well.
    let mut wm_close_panel = SplitAssetsDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources(),
        SplitOptions::new()
            .with_app_dir(&app)
            .with_target_dir(&out)
            .with_notify(|_| {}),
    )
    .expect("wm close panel");
    assert!(wm_close_panel.handle_event(UiEvent::Close {
        window: wm_close_panel.form.hwnd as isize,
    }));
    assert!(wm_close_panel.is_finished());
}

#[test]
fn blocking_open_split_assets_modal_loop() {
    let _topmost_guard = topmost_guard();
    let resources = resources();
    let parent_window = WindowSpec {
        title: "parent",
        width: 1600,
        height: 692,
        style: 0x8000_0000, // $WS_POPUP
        exstyle: 0,
        color_key: 0,
        background: 0x00DA_CFA7,
        function: "TEST",
        source_line: 0,
    };
    let parent_form = NativeForm::create(
        &parent_window,
        &[],
        &[],
        &resources,
        Lang::English,
        CreateOptions {
            position: Some((100, 50)),
            owner: None,
            manual_guid: false,
            hidden: false,
            initial_text: &[],
            owner_offset: None,
        },
    )
    .expect("parent window");
    let parent_hwnd = parent_form.hwnd;

    let temp = tempfile::tempdir().unwrap();
    let app = split_app(&temp);
    let out = temp.path().join("out");
    fs::create_dir_all(&out).unwrap();
    // $G_DESATURATE_VALUE = -50: DESATURATEGUI_ON($PARENT, -50) (68581).
    set_desaturation_override(Some(-50));
    let notices: Arc<Mutex<Vec<SplitNotice>>> = Arc::new(Mutex::new(Vec::new()));
    let disabled_in_hook = Arc::new(AtomicBool::new(false));
    let flag = disabled_in_hook.clone();
    let n = notices.clone();
    let hook_app = app.clone();
    let hook_out = out.clone();
    let options = SplitOptions::new()
        .with_app_dir(&app)
        .with_target_dir(&out)
        .with_confirm_show_target(|_| false)
        .with_shell_open(|_| {})
        .with_notify(move |notice| n.lock().unwrap().push(notice.clone()))
        .with_on_opened(move |panel: &mut SplitAssetsDialog| {
            flag.store(
                unsafe { IsWindowEnabled(parent_hwnd) == 0 },
                Ordering::SeqCst,
            );
            assert!(
                panel.desaturation_active(),
                "splitter desaturation active during the modal loop"
            );
            let guard = panel.desaturation().expect("guard exposed");
            assert_eq!(guard.parent(), parent_hwnd);
            assert_eq!((guard.saturation(), guard.step()), (-50, -20));
            let status = active_desaturation(parent_hwnd).expect("guard registered");
            assert_eq!((status.saturation, status.step), (-50, -20));
            // owner_offset (590, 126) relative to the 1600x692 parent at (100, 50).
            assert_window_geometry(panel.form.hwnd, (690, 176, 420, 440));
            assert_eq!(panel.app_dir(), hook_app.as_path());
            assert_eq!(panel.target_dir(), hook_out.to_string_lossy());
            assert!(!click(panel, "$BTEXTRACTTEMPLATES"));
            assert!(!click(panel, "$BTCREATESPLITS"));
            assert!(click(panel, "$BTEXIT"));
        });
    let result: SplitResult =
        open_split_assets(parent_form.hwnd, Lang::English, &resources, options)
            .expect("splitter result");
    assert!(disabled_in_hook.load(Ordering::SeqCst));
    assert!(unsafe { IsWindowEnabled(parent_form.hwnd) != 0 });
    assert!(
        active_desaturation(parent_form.hwnd).is_none(),
        "splitter desaturation released"
    );
    assert_eq!(result.target_dir, out.to_string_lossy());
    let templates = result.templates.expect("templates report");
    assert_eq!(templates.templates_written, 2);
    let split = result.split.expect("split report");
    assert_eq!(split.summary.extracted_top_level, 1);
    assert_eq!(result.notices.len(), 2);
    assert!(
        result
            .notices
            .iter()
            .all(|notice| notice.kind == NoticeKind::Success)
    );

    // Closing the dialog with a real WM_CLOSE posted from the hook is handled
    // by the pump loop; the parent is re-enabled and the result carries no runs.
    let options = SplitOptions::new()
        .with_app_dir(&app)
        .with_target_dir(&out)
        .with_notify(|_| {})
        .with_on_opened(move |panel: &mut SplitAssetsDialog| {
            assert!(panel.desaturation_active());
            let guard = panel.desaturation().expect("guard exposed");
            assert_eq!((guard.saturation(), guard.step()), (-50, -20));
            close_window(panel.form.hwnd);
        });
    let result = open_split_assets(parent_form.hwnd, Lang::English, &resources, options)
        .expect("closed splitter result");
    assert!(result.templates.is_none());
    assert!(result.split.is_none());
    assert!(result.notices.is_empty());
    assert!(unsafe { IsWindowEnabled(parent_form.hwnd) != 0 });
    assert!(active_desaturation(parent_form.hwnd).is_none());
    set_desaturation_override(None);
}

// ---------------------------------------------------------------------------
// F38 progress overlay (`_PROGRESSON` / `_PROGRESSSET` / `_PROGRESSOFF`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct OverlayRecord {
    stage: SplitProgressStage,
    kind: ProgressKind,
    percent: i32,
    main_text: String,
    sub_text: String,
    label_main: String,
    label_sub: String,
    progress_rect: Option<(i32, i32, i32, i32)>,
    back_rect: Option<(i32, i32, i32, i32)>,
    hwnd: isize,
    window_exists: bool,
    visible: bool,
    topmost: bool,
    closed: bool,
    rect: (i32, i32, i32, i32),
    dialog_enabled: bool,
}

/// Builds a `SplitOptions::progress_hook` closure that snapshots the live
/// `ProgressOverlay` at every lifecycle stage. `dialog_hwnd` is filled in
/// after `SplitAssetsDialog::open` returns so the hook can verify that the
/// splitter dialog is disabled while the overlay is open.
fn overlay_recorder(
    records: Arc<Mutex<Vec<OverlayRecord>>>,
    dialog_hwnd: Arc<Mutex<isize>>,
) -> impl FnMut(&ProgressOverlay, SplitProgressStage) + 'static {
    move |overlay: &ProgressOverlay, stage: SplitProgressStage| {
        let dialog = *dialog_hwnd.lock().unwrap() as HWND;
        records.lock().unwrap().push(OverlayRecord {
            stage,
            kind: overlay.kind,
            percent: overlay.percent,
            main_text: overlay.main_text.clone(),
            sub_text: overlay.sub_text.clone(),
            label_main: overlay.form.text("$PROGMAINTEXT"),
            label_sub: overlay.form.text("$PROGSUBTEXT"),
            progress_rect: overlay.progress_rect,
            back_rect: overlay.back_rect,
            hwnd: overlay.hwnd() as isize,
            window_exists: unsafe { IsWindow(overlay.hwnd()) != 0 },
            visible: overlay.form.is_visible(),
            topmost: overlay.is_topmost(),
            closed: overlay.is_closed(),
            rect: window_rect(overlay.hwnd()),
            dialog_enabled: dialog.is_null() || unsafe { IsWindowEnabled(dialog) != 0 },
        });
    }
}

#[test]
fn progress_overlay_drives_extract_and_split_and_closes_on_error() {
    let _topmost_guard = topmost_guard();
    let temp = tempfile::tempdir().unwrap();
    let app = split_app(&temp);
    let out = temp.path().join("out");
    fs::create_dir_all(&out).unwrap();
    let records: Arc<Mutex<Vec<OverlayRecord>>> = Arc::new(Mutex::new(Vec::new()));
    let dialog_hwnd: Arc<Mutex<isize>> = Arc::new(Mutex::new(0));
    let notices: Arc<Mutex<Vec<SplitNotice>>> = Arc::new(Mutex::new(Vec::new()));
    let n = notices.clone();
    let resources = resources();
    let mut panel = SplitAssetsDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources,
        SplitOptions::new()
            .with_app_dir(&app)
            .with_target_dir(&out)
            .with_editor_rect(0, 0, 1600, 692)
            .with_confirm_show_target(|_| false)
            .with_shell_open(|_| {})
            .with_notify(move |notice| n.lock().unwrap().push(notice.clone()))
            .with_progress_hook(overlay_recorder(records.clone(), dialog_hwnd.clone())),
    )
    .expect("Asset Splitter window");
    *dialog_hwnd.lock().unwrap() = panel.form.hwnd as isize;
    assert_window_geometry(panel.form.hwnd, (590, 126, 420, 440));
    assert!(!panel.is_busy());
    // --- $BTEXTRACTTEMPLATES: _PROGRESSON → EXPORTTEMPLATES → _PROGRESSOFF ---
    assert!(!click(&mut panel, "$BTEXTRACTTEMPLATES"));
    assert!(panel.templates_report().is_some());
    assert!(panel.last_error().is_none());
    assert!(panel.progress_overlay_error().is_none());
    assert!(unsafe { IsWindowEnabled(panel.form.hwnd) != 0 });
    let extract = records.lock().unwrap().clone();
    assert_eq!(extract.len(), 2, "{extract:?}");
    // Opened: F38 main overlay 460x87 at the source's default -1/-1 position
    // (editor origin + (1600-460)/2, (692-87)/2 - 46 = 570, 256), topmost,
    // splitter dialog disabled while open (63162-63185, 68667).
    let opened = &extract[0];
    assert_eq!(opened.stage, SplitProgressStage::Opened);
    assert_eq!(opened.kind, ProgressKind::Main);
    assert_eq!(opened.percent, 0);
    assert_eq!(opened.main_text, "Extracting...");
    assert_eq!(opened.sub_text, "Reading templates.xml...");
    assert_eq!(opened.label_main, "Extracting...");
    assert_eq!(opened.label_sub, "Reading templates.xml...");
    assert_eq!(opened.progress_rect, None, "open paints no bar yet");
    assert_eq!(opened.back_rect, None);
    assert_geometry(opened.rect, (570, 256, 460, 87));
    assert!(opened.window_exists && opened.visible && opened.topmost);
    assert!(!opened.closed && !opened.dialog_enabled);
    // Closed: hidden, dialog re-enabled; the window is alive inside the hook
    // and destroyed once the command returns.
    let closed = &extract[1];
    assert_eq!(closed.stage, SplitProgressStage::Closed);
    assert_eq!(closed.hwnd, opened.hwnd);
    assert!(closed.window_exists && !closed.visible && closed.closed);
    assert!(closed.dialog_enabled, "dialog re-enabled at _PROGRESSOFF");
    assert_eq!(
        unsafe { IsWindow(opened.hwnd as HWND) },
        0,
        "overlay window destroyed"
    );
    assert_eq!(panel.progress_log().len(), 1);
    assert_eq!(panel.progress_log()[0].title, "Extracting...");
    assert_eq!(panel.progress_log()[0].detail, "Reading templates.xml...");
    // --- $BTCREATESPLITS: _PROGRESSON + three _PROGRESSSET + _PROGRESSOFF ---
    records.lock().unwrap().clear();
    assert!(!click(&mut panel, "$BTCREATESPLITS"));
    assert!(panel.split_report().is_some());
    assert!(panel.last_error().is_none());
    assert!(panel.progress_overlay_error().is_none());
    let split = records.lock().unwrap().clone();
    assert_eq!(split.len(), 5, "{split:?}");
    assert!(split.iter().all(|record| record.kind == ProgressKind::Main));
    assert!(split.iter().all(|record| record.hwnd == split[0].hwnd));
    assert!(split.iter().all(|record| record.window_exists));
    // SPLITASSETS centres on the active splitter dialog (590,126,420,440):
    // (590 + (420-460)/2, 126 + (440-87)/2) = (570, 302) (68708).
    for record in &split {
        assert_geometry(record.rect, (570, 302, 460, 87));
    }
    assert_eq!(
        split.iter().map(|record| record.stage).collect::<Vec<_>>(),
        vec![
            SplitProgressStage::Opened,
            SplitProgressStage::Updated,
            SplitProgressStage::Updated,
            SplitProgressStage::Updated,
            SplitProgressStage::Closed,
        ]
    );
    // Opened with $TEXT1/$S_TEXT1 (68708).
    assert_eq!(split[0].percent, 0);
    assert_eq!(split[0].main_text, "Extracting XML data...");
    assert_eq!(split[0].sub_text, "Reading assets.xml...");
    assert_eq!(split[0].label_main, "Extracting XML data...");
    assert_eq!(split[0].label_sub, "Reading assets.xml...");
    assert_eq!(split[0].progress_rect, None);
    assert!(split[0].visible && split[0].topmost && !split[0].closed);
    assert!(!split[0].dialog_enabled, "dialog disabled while split runs");
    // _PROGRESSSET #1: Extracting XML data... / Reading assets.xml... at 0%.
    assert_eq!(split[1].percent, SPLIT_PROGRESS_PERCENTS[0]);
    assert_eq!(split[1].main_text, "Extracting XML data...");
    assert_eq!(split[1].label_main, "Extracting XML data...");
    assert_eq!(split[1].label_sub, "Reading assets.xml...");
    assert_eq!(split[1].progress_rect, Some((13, 60, 0, 12)));
    assert_eq!(split[1].back_rect, Some((13, 60, 434, 12)));
    assert!(split[1].visible && !split[1].dialog_enabled);
    // _PROGRESSSET #2: Formatting XML data... / " " at 50%.
    assert_eq!(split[2].percent, 50);
    assert_eq!(split[2].main_text, "Formatting XML data...");
    assert_eq!(split[2].sub_text, " ");
    assert_eq!(split[2].label_main, "Formatting XML data...");
    assert_eq!(split[2].label_sub, " ");
    assert_eq!(split[2].progress_rect, Some((13, 60, 217, 12)));
    assert_eq!(split[2].back_rect, Some((230, 60, 217, 12)));
    // _PROGRESSSET #3: Completing inheritances... / " " at 100%.
    assert_eq!(split[3].percent, 100);
    assert_eq!(split[3].main_text, "Completing inheritances...");
    assert_eq!(split[3].sub_text, " ");
    assert_eq!(split[3].label_main, "Completing inheritances...");
    assert_eq!(split[3].label_sub, " ");
    assert_eq!(split[3].progress_rect, Some((13, 60, 434, 12)));
    assert_eq!(split[3].back_rect, Some((447, 60, 0, 12)));
    // _PROGRESSOFF.
    assert!(split[4].closed && !split[4].visible && split[4].dialog_enabled);
    assert_eq!(
        unsafe { IsWindow(split[0].hwnd as HWND) },
        0,
        "overlay window destroyed"
    );
    assert!(unsafe { IsWindowEnabled(panel.form.hwnd) != 0 });
    // The phase log keeps the empty details for phases 2/3 (68700-68701 used
    // a single space only for the overlay subtext).
    let split_log = &panel.progress_log()[1..];
    assert_eq!(
        split_log
            .iter()
            .map(|phase| phase.title.as_str())
            .collect::<Vec<_>>(),
        [
            "Extracting XML data...",
            "Formatting XML data...",
            "Completing inheritances..."
        ]
    );
    assert_eq!(split_log[0].detail, "Reading assets.xml...");
    assert_eq!(split_log[1].detail, "");
    assert_eq!(split_log[2].detail, "");
    assert_eq!(
        panel.last_progress().unwrap().title,
        "Completing inheritances..."
    );
    assert!(!panel.is_busy());
    // --- Failure path: EXPORTTEMPLATES error still closes the overlay ---
    fs::remove_file(app.join("source_xml/templates.xml")).unwrap();
    records.lock().unwrap().clear();
    assert!(!click(&mut panel, "$BTEXTRACTTEMPLATES"));
    let failed = records.lock().unwrap().clone();
    assert_eq!(failed.len(), 2, "{failed:?}");
    assert_eq!(failed[0].stage, SplitProgressStage::Opened);
    assert_eq!(failed[0].main_text, "Extracting...");
    assert_eq!(failed[0].sub_text, "Reading templates.xml...");
    assert_geometry(failed[0].rect, (570, 256, 460, 87));
    assert!(!failed[0].dialog_enabled);
    assert_eq!(failed[1].stage, SplitProgressStage::Closed);
    assert_eq!(failed[1].hwnd, failed[0].hwnd);
    assert!(failed[1].closed && failed[1].dialog_enabled);
    assert_eq!(
        unsafe { IsWindow(failed[0].hwnd as HWND) },
        0,
        "overlay destroyed on error"
    );
    assert!(panel.last_error().is_some());
    assert_eq!(panel.last_notice().unwrap().kind, NoticeKind::Error);
    assert!(unsafe { IsWindowEnabled(panel.form.hwnd) != 0 });
    assert_eq!(panel.progress_log().len(), 5);
    // --- German phase titles (`GUI_TRANSLATE`, 68695-68699) ---
    write_file(&app.join("source_xml/templates.xml"), SPLIT_TEMPLATES);
    panel.set_language(Lang::German).expect("German rebuild");
    *dialog_hwnd.lock().unwrap() = panel.form.hwnd as isize;
    records.lock().unwrap().clear();
    assert!(!click(&mut panel, "$BTCREATESPLITS"));
    let german = records.lock().unwrap().clone();
    assert_eq!(german.len(), 5);
    assert_eq!(german[0].main_text, "XML-Daten extrahieren...");
    assert_eq!(german[0].sub_text, "Lese ASSETS.XML...");
    assert_eq!(german[1].main_text, "XML-Daten extrahieren...");
    assert_eq!(german[2].main_text, "XML-Daten formatieren...");
    assert_eq!(german[3].main_text, "Vererbungen zusammenführen...");
    assert_eq!(german[4].stage, SplitProgressStage::Closed);
    assert!(german[4].closed && german[4].dialog_enabled);
    assert_eq!(unsafe { IsWindow(german[0].hwnd as HWND) }, 0);
    // --- Headless seam: progress_overlay = false creates no F38 window ---
    let disabled_records: Arc<Mutex<Vec<OverlayRecord>>> = Arc::new(Mutex::new(Vec::new()));
    let disabled_dialog: Arc<Mutex<isize>> = Arc::new(Mutex::new(0));
    let mut headless = SplitAssetsDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources,
        SplitOptions::new()
            .with_app_dir(&app)
            .with_target_dir(&out)
            .with_editor_rect(0, 0, 1600, 692)
            .with_confirm_show_target(|_| false)
            .with_shell_open(|_| {})
            .with_notify(|_| {})
            .with_progress_overlay(false)
            .with_progress_hook(overlay_recorder(
                disabled_records.clone(),
                disabled_dialog.clone(),
            )),
    )
    .expect("headless splitter");
    *disabled_dialog.lock().unwrap() = headless.form.hwnd as isize;
    assert!(!click(&mut headless, "$BTEXTRACTTEMPLATES"));
    assert!(!click(&mut headless, "$BTCREATESPLITS"));
    assert!(
        disabled_records.lock().unwrap().is_empty(),
        "no overlay window or hook call when disabled"
    );
    assert!(headless.progress_overlay_error().is_none());
    assert_eq!(headless.progress_log().len(), 4);
    assert!(headless.templates_report().is_some());
    assert!(headless.split_report().is_some());
}

// ---------------------------------------------------------------------------
// In-process F49 help panel (`$BTHELPSPLIT` → `INFOBOX("#splitter")`)
// ---------------------------------------------------------------------------

#[test]
fn help_button_uses_in_process_html_panel_and_closes() {
    let _topmost_guard = topmost_guard();
    let temp = tempfile::tempdir().unwrap();
    let app = split_app(&temp);
    let out = temp.path().join("out");
    fs::create_dir_all(&out).unwrap();
    write_help(temp.path(), "eng", SYNTHETIC_SPLIT_HELP_EN);
    write_help(temp.path(), "ger", SYNTHETIC_SPLIT_HELP_DE);
    let resources = resources_with_modtool_dir(temp.path());

    let opened: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(Vec::new()));
    let notices: Arc<Mutex<Vec<SplitNotice>>> = Arc::new(Mutex::new(Vec::new()));
    let o = opened.clone();
    let n = notices.clone();
    let mut panel = SplitAssetsDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources,
        SplitOptions::new()
            .with_app_dir(&app)
            .with_target_dir(&out)
            .with_editor_rect(0, 0, 1600, 692)
            .with_shell_open(move |path| o.lock().unwrap().push(path.to_path_buf()))
            .with_notify(move |notice| n.lock().unwrap().push(notice.clone())),
    )
    .expect("Asset Splitter window");
    assert!(panel.help_panel().is_none());
    assert!(!panel.is_help_visible());

    // $BTHELPSPLIT → INFOBOX("#splitter") opens the F49 HtmlPanel at the
    // #splitter anchor (in-process, no ShellExecute on the help URL).
    assert!(!click(&mut panel, "$BTHELPSPLIT"));
    assert!(
        opened.lock().unwrap().is_empty(),
        "help must not call ShellExecute"
    );
    assert!(panel.notices().is_empty());
    let help = panel.help_panel().expect("help panel");
    let help_hwnd = help.hwnd();
    assert!(panel.is_help_visible());
    assert!(help.is_visible());
    assert!(help.help_on());
    assert_eq!(help.lang, Lang::English);
    assert_eq!(help.form.text("$LBHTMLTOP"), "Help");
    assert_eq!(help.current_tag(), HELP_ANCHOR);
    assert_eq!(
        help.current_target(),
        format!("{}#splitter", help.home_address())
    );
    assert!(
        help.content_text().contains("Splitter Help EN"),
        "{}",
        help.content_text()
    );
    assert_eq!(help.anchor_found(), Some(true));
    assert!(!help.content_is_fallback());
    assert!(help.is_topmost(), "SHOWHTML exclusive=1");
    // INITHTML centred on the editor origin (0,0): (1600-640)/2, (692-590)/2.
    assert_window_geometry(help_hwnd, (480, 51, 640, 590));
    assert_eq!((HTML_DEFAULT_WIDTH, HTML_DEFAULT_HEIGHT), (640, 590));
    assert!(unsafe { IsWindowVisible(help_hwnd) } != 0);
    assert_eq!(
        panel.last_help_command(),
        Some(&HtmlCommand::Navigate {
            address: help.home_address(),
            tag: "#splitter".to_owned(),
        })
    );

    // Panel button clicks are forwarded through the dialog (`CHECKHTML`):
    // Farm navigates the same panel, Back returns to #splitter.
    let farm_id = help.form.control_id_for_var("$IDBUTTON_FARM").unwrap();
    assert!(!panel.handle_event(UiEvent::Command {
        window: help_hwnd as isize,
        id: farm_id,
        code: 0,
    }));
    let help = panel.help_panel().expect("panel stays open");
    assert_eq!(help.hwnd(), help_hwnd);
    assert_eq!(help.current_tag(), "#farmeditor");
    assert!(
        help.content_text().contains("Farm Editor EN"),
        "{}",
        help.content_text()
    );
    assert!(matches!(
        panel.last_help_command(),
        Some(HtmlCommand::Navigate { tag, .. }) if tag == "#farmeditor"
    ));
    let back_id = help.form.control_id_for_var("$IDBUTTON_BACK").unwrap();
    assert!(!panel.handle_event(UiEvent::Command {
        window: help_hwnd as isize,
        id: back_id,
        code: 0,
    }));
    assert_eq!(panel.help_panel().unwrap().current_tag(), "#splitter");
    assert_eq!(panel.last_help_command(), Some(&HtmlCommand::Back));

    // Esc hides and destroys the help panel and is consumed (dialog stays).
    assert!(!press_key(&mut panel, 0x1B));
    assert!(!panel.is_finished());
    assert!(!panel.is_help_visible());
    assert!(panel.help_panel().is_none());
    assert_eq!(panel.last_help_command(), Some(&HtmlCommand::Hide));
    assert_eq!(unsafe { IsWindow(help_hwnd) }, 0, "panel window destroyed");
    assert!(panel.notices().is_empty());

    // Re-open help: fresh panel at #splitter; the Close button
    // ($IDBUTTON_EXIT → HIDEHTML) hides and destroys it too.
    assert!(!click(&mut panel, "$BTHELPSPLIT"));
    let help = panel.help_panel().expect("reopened help panel");
    let help_hwnd = help.hwnd();
    assert!(help.is_visible() && help.help_on());
    assert_eq!(help.current_tag(), "#splitter");
    let exit_id = help.form.control_id_for_var("$IDBUTTON_EXIT").unwrap();
    assert!(!panel.handle_event(UiEvent::Command {
        window: help_hwnd as isize,
        id: exit_id,
        code: 0,
    }));
    assert!(panel.help_panel().is_none());
    assert_eq!(panel.last_help_command(), Some(&HtmlCommand::Hide));
    assert_eq!(unsafe { IsWindow(help_hwnd) }, 0);
    assert!(!panel.is_finished());

    // UiEvent::Close (WM_CLOSE / Alt+F4 on the frameless panel) also hides
    // and destroys the panel.
    assert!(!click(&mut panel, "$BTHELPSPLIT"));
    let help_hwnd = panel.help_panel_hwnd().expect("help panel handle");
    assert!(!panel.handle_event(UiEvent::Close {
        window: help_hwnd as isize,
    }));
    assert!(panel.help_panel().is_none());
    assert_eq!(panel.last_help_command(), Some(&HtmlCommand::Hide));
    assert_eq!(unsafe { IsWindow(help_hwnd) }, 0);
    assert!(!panel.is_finished());

    // Reuse while open: navigating away and clicking help again keeps the
    // same panel and navigates back to #splitter.
    assert!(!click(&mut panel, "$BTHELPSPLIT"));
    let help_hwnd = panel.help_panel_hwnd().expect("help panel handle");
    let farm_id = panel
        .help_panel()
        .unwrap()
        .form
        .control_id_for_var("$IDBUTTON_FARM")
        .unwrap();
    assert!(!panel.handle_event(UiEvent::Command {
        window: help_hwnd as isize,
        id: farm_id,
        code: 0,
    }));
    assert_eq!(panel.help_panel().unwrap().current_tag(), "#farmeditor");
    assert!(!click(&mut panel, "$BTHELPSPLIT"));
    let help = panel.help_panel().expect("reused help panel");
    assert_eq!(help.hwnd(), help_hwnd);
    assert_eq!(help.current_tag(), "#splitter");
    assert!(
        help.content_text().contains("Splitter Help EN"),
        "{}",
        help.content_text()
    );

    // Language switch closes the help panel (SETLANG destroys $HTMLGUI); the
    // next help click opens html/ger/modtool.htm with the German title.
    panel.set_language(Lang::German).expect("German rebuild");
    assert!(panel.help_panel().is_none());
    assert_eq!(unsafe { IsWindow(help_hwnd) }, 0);
    assert!(!click(&mut panel, "$BTHELPSPLIT"));
    let help = panel.help_panel().expect("German help panel");
    let de_hwnd = help.hwnd();
    assert_eq!(help.lang, Lang::German);
    assert_eq!(help.form.text("$LBHTMLTOP"), "Hilfe");
    assert_eq!(help.current_tag(), "#splitter");
    assert!(
        help.current_address()
            .is_some_and(|address| address.replace('\\', "/").ends_with("html/ger/modtool.htm")),
        "{:?}",
        help.current_address()
    );
    assert!(
        help.content_text().contains("Splitter-Hilfe DE"),
        "{}",
        help.content_text()
    );
    assert_window_geometry(de_hwnd, (480, 51, 640, 590));

    // Closing the dialog closes the help panel as well.
    assert!(click(&mut panel, "$BTEXIT"));
    assert!(panel.is_finished());
    assert!(panel.help_panel().is_none());
    assert_eq!(
        unsafe { IsWindow(de_hwnd) },
        0,
        "help panel closed with the dialog"
    );
    assert!(
        opened.lock().unwrap().is_empty(),
        "help never used ShellExecute"
    );
}

#[test]
fn missing_help_file_reports_error_without_panel_or_shell_open() {
    let _topmost_guard = topmost_guard();
    let temp = tempfile::tempdir().unwrap();
    let app = split_app(&temp);
    let out = temp.path().join("out");
    fs::create_dir_all(&out).unwrap();

    // modtool_dir exists but has no html/<lang>/modtool.htm (and no ger
    // fallback): honest error notice, no panel, no ShellExecute.
    let empty_modtool = temp.path().join("no_help");
    fs::create_dir_all(&empty_modtool).unwrap();
    let empty_resources = resources_with_modtool_dir(&empty_modtool);
    let opened: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(Vec::new()));
    let notices: Arc<Mutex<Vec<SplitNotice>>> = Arc::new(Mutex::new(Vec::new()));
    let o = opened.clone();
    let n = notices.clone();
    let mut panel = SplitAssetsDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &empty_resources,
        SplitOptions::new()
            .with_app_dir(&app)
            .with_target_dir(&out)
            .with_shell_open(move |path| o.lock().unwrap().push(path.to_path_buf()))
            .with_notify(move |notice| n.lock().unwrap().push(notice.clone())),
    )
    .expect("Asset Splitter window");
    assert!(!click(&mut panel, "$BTHELPSPLIT"));
    assert!(panel.help_panel().is_none());
    assert!(!panel.is_help_visible());
    assert!(panel.last_help_command().is_none());
    let notice = panel.last_notice().expect("missing help notice");
    assert_eq!(notice.kind, NoticeKind::Error);
    assert!(
        notice.text.contains("Help page not found"),
        "{}",
        notice.text
    );
    assert!(notice.text.contains("modtool.htm"), "{}", notice.text);
    assert!(opened.lock().unwrap().is_empty(), "no ShellExecute");
    assert_eq!(notices.lock().unwrap().len(), 1);
    assert_eq!(panel.notices().len(), 1);
    assert!(!panel.is_finished());

    // No modtool_dir at all (resources without a ModTool tree): same error.
    let mut no_dir_resources = resources();
    no_dir_resources.modtool_dir = None;
    let notices2: Arc<Mutex<Vec<SplitNotice>>> = Arc::new(Mutex::new(Vec::new()));
    let n2 = notices2.clone();
    let mut panel2 = SplitAssetsDialog::open(
        std::ptr::null_mut(),
        Lang::German,
        &no_dir_resources,
        SplitOptions::new()
            .with_app_dir(&app)
            .with_target_dir(&out)
            .with_notify(move |notice| n2.lock().unwrap().push(notice.clone())),
    )
    .expect("Asset Splitter window without modtool_dir");
    assert!(!click(&mut panel2, "$BTHELPSPLIT"));
    assert!(panel2.help_panel().is_none());
    assert_eq!(panel2.last_notice().unwrap().kind, NoticeKind::Error);
    assert!(
        panel2
            .last_notice()
            .unwrap()
            .text
            .contains("Help page not found")
    );
    assert_eq!(notices2.lock().unwrap().len(), 1);

    // INFOBOX fallback (68270-68272): English request falls back to
    // html/ger/modtool.htm when the English help file is missing.
    let fallback = temp.path().join("ger_only");
    write_help(&fallback, "ger", SYNTHETIC_SPLIT_HELP_DE);
    let fallback_resources = resources_with_modtool_dir(&fallback);
    let notified: Arc<Mutex<Vec<SplitNotice>>> = Arc::new(Mutex::new(Vec::new()));
    let n3 = notified.clone();
    let mut panel3 = SplitAssetsDialog::open(
        std::ptr::null_mut(),
        Lang::English,
        &fallback_resources,
        SplitOptions::new()
            .with_app_dir(&app)
            .with_target_dir(&out)
            .with_notify(move |notice| n3.lock().unwrap().push(notice.clone())),
    )
    .expect("Asset Splitter window with ger fallback");
    assert!(!click(&mut panel3, "$BTHELPSPLIT"));
    let help = panel3.help_panel().expect("fallback help panel");
    assert_eq!(help.lang, Lang::English);
    assert_eq!(help.form.text("$LBHTMLTOP"), "Help");
    assert_eq!(help.current_tag(), "#splitter");
    assert!(
        help.current_address()
            .is_some_and(|address| address.replace('\\', "/").ends_with("html/ger/modtool.htm")),
        "{:?}",
        help.current_address()
    );
    assert!(
        help.content_text().contains("Splitter-Hilfe DE"),
        "{}",
        help.content_text()
    );
    assert!(notified.lock().unwrap().is_empty());
    assert!(click(&mut panel3, "$BTEXIT"));
    assert!(panel3.help_panel().is_none());
}
