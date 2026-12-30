//! Tests for the native in-process model viewer (`MODELVIEWER`) and chooser
//! (`GETMODEL`): real Win32 creation, control classes/texts/title, 2D preview
//! bitmap vs placeholder, wrapper resolution, `set_model`, language rebuild,
//! close/Esc/`$BTCLOSE`, `_lModels` list builder and QuickLoad-backed chooser.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use image::{ImageFormat, Rgba, RgbaImage};
use modtool_gui::form::{Lang, WindowSpec};
use modtool_gui::model_viewer::{
    DEFAULT_HEIGHT, DEFAULT_WIDTH, GENERIC_PREVIEW_FALLBACK, MIN_HEIGHT, MIN_WIDTH,
    MODELVIEWER_FUNCTION, ModelChooser, ModelViewer, ModelViewerOptions, PLACEHOLDER_EN,
    WINDOW_STYLE, WINDOW_TITLE_DE, WINDOW_TITLE_EN, choose_model_with_hook, find_preview_file,
    load_model_entries, model_entries, model_viewer_button_image, open_model_viewer,
    resolve_model_file, viewer_layout,
};
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent, inspect};
use modtool_gui::resources::Resources;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetClientRect, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, SendMessageW,
};

const GUID_A: &str = "1010304";
const GUID_B: &str = "1010305";
const GUID_FARM: &str = "114440";
const STM_GETIMAGE: u32 = 0x0173;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn shipped_res() -> PathBuf {
    workspace_root().join("ModTool_5.5/ModTool/res")
}

fn save_png(path: &Path, rgb: [u8; 3]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let image = RgbaImage::from_pixel(64, 64, Rgba([rgb[0], rgb[1], rgb[2], 255]));
    image.save_with_format(path, ImageFormat::Png).unwrap();
}

fn write_texts(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    fs::write(
        dir.join("texts_english.xml"),
        "<TextExport><Texts>\n\
         <Text><GUID>1010304</GUID><Text>Coal Mine</Text></Text>\n\
         <Text><GUID>1010305</GUID><Text>Steel Mill</Text></Text>\n\
         <Text><GUID>100416</GUID><Text>Clay Pit</Text></Text>\n\
         </Texts></TextExport>",
    )
    .unwrap();
    fs::write(
        dir.join("texts_german.xml"),
        "<TextExport><Texts>\n\
         <Text><GUID>1010304</GUID><Text>Kohlemine</Text></Text>\n\
         <Text><GUID>1010305</GUID><Text>Stahlwerk</Text></Text>\n\
         </Texts></TextExport>",
    )
    .unwrap();
}

struct Fixture {
    temp: tempfile::TempDir,
    app_dir: PathBuf,
    res_dir: PathBuf,
    editor_files: PathBuf,
    texts_dir: PathBuf,
    model_a: PathBuf,
    preview_a: PathBuf,
    model_b: PathBuf,
    preview_b: PathBuf,
    model_no_preview: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let app_dir = temp.path().join("ModTool");
        let res_dir = app_dir.join("res");
        fs::create_dir_all(&res_dir).unwrap();
        let editor_files = app_dir.join("EditorFiles");
        let t_all = editor_files.join("_tAll");
        fs::create_dir_all(&t_all).unwrap();
        let model_a = app_dir.join("modgraphics/data/harbor/harbor_02.cfg");
        let preview_a = app_dir.join("modgraphics/data/harbor/harbor_02.png");
        let model_b = app_dir.join("modgraphics/data/mine/mine_01.fc");
        let preview_b = app_dir.join("modgraphics/data/mine/mine_01_icon.png");
        let model_no_preview = app_dir.join("modgraphics/data/plain/plain.cfg");
        for model in [&model_a, &model_b, &model_no_preview] {
            fs::create_dir_all(model.parent().unwrap()).unwrap();
            fs::write(model, "synthetic model placeholder").unwrap();
        }
        save_png(&preview_a, [220, 40, 40]);
        save_png(&preview_b, [40, 80, 220]);
        let wrapper = |filename: &str| {
            format!(
                "<Object><Variations><Item><Filename>{filename}</Filename></Item></Variations></Object>"
            )
        };
        fs::write(
            t_all.join(format!("{GUID_A} [Kohlemine].xml")),
            wrapper("data/harbor/harbor_02.cfg"),
        )
        .unwrap();
        fs::write(
            t_all.join(format!("{GUID_A} [Kohlemine_MOD].xml")),
            wrapper("data/mine/mine_01.fc"),
        )
        .unwrap();
        fs::write(
            t_all.join(format!("{GUID_B} [Stahlwerk].xml")),
            wrapper("data/mine/mine_01.fc"),
        )
        .unwrap();

        fs::create_dir_all(editor_files.join("_lModelsFactory")).unwrap();
        fs::create_dir_all(editor_files.join("_lModelsFarm")).unwrap();
        fs::create_dir_all(editor_files.join("_lModelsAll")).unwrap();
        fs::write(
            editor_files.join("_lModelsFactory/xml.list"),
            "1010304 [Kohlemine].xml\n100416 [Lehmgrube].xml\n1010305 [Eisenmine].xml\n",
        )
        .unwrap();
        fs::write(
            editor_files.join("_lModelsFarm/xml.list"),
            "114440 [Saline].xml\n1010305 [Eisenmine_MOD].xml\n",
        )
        .unwrap();
        fs::write(
            editor_files.join("_lModelsAll/xml.list"),
            "999999 [ShouldBeIgnored].xml\n",
        )
        .unwrap();

        let texts_dir = temp.path().join("texts");
        write_texts(&texts_dir);
        Self {
            temp,
            app_dir,
            res_dir,
            editor_files,
            texts_dir,
            model_a,
            preview_a,
            model_b,
            preview_b,
            model_no_preview,
        }
    }

    fn resources(&self) -> Resources {
        Resources::discover(
            None,
            Some(&self.res_dir),
            Some(&self.editor_files),
            Some(&self.texts_dir),
            Some(&self.app_dir),
        )
    }

    fn resources_with_shipped_res(&self) -> Resources {
        let res = shipped_res();
        Resources::discover(
            None,
            Some(&res),
            Some(&self.editor_files),
            Some(&self.texts_dir),
            Some(&self.app_dir),
        )
    }

    fn options_for_a(&self) -> ModelViewerOptions {
        ModelViewerOptions::for_file(Lang::English, self.model_a.clone())
            .with_model_guid(GUID_A)
            .with_region("Old World")
            .with_position(120, 90)
    }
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

fn window_rect(hwnd: HWND) -> (i32, i32, i32, i32) {
    let mut rect = RECT::default();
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

fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut rect = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut rect);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

fn class_counts(viewer: &ModelViewer) -> BTreeMap<String, usize> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for child in inspect::children(viewer.hwnd()) {
        *counts.entry(child.class).or_default() += 1;
    }
    counts
}

fn preview_bitmap(viewer: &ModelViewer) -> isize {
    let hwnd = viewer.form.hwnd_by_var("$MV_PREVIEW").unwrap();
    unsafe { SendMessageW(hwnd, STM_GETIMAGE, 0, 0) }
}

#[test]
fn pure_layout_preview_and_model_entries() {
    let layout = viewer_layout(100, 100);
    assert_eq!(layout.width, MIN_WIDTH);
    assert_eq!(layout.height, MIN_HEIGHT);
    assert_eq!(layout.placeholder, layout.preview);
    assert!(layout.preview.w > 0 && layout.preview.h > 0);
    assert!(layout.preview.x + layout.preview.w <= layout.width);
    assert!(layout.preview.y + layout.preview.h < layout.status.y);
    assert_eq!(model_viewer_button_image(true), "bt_modelview.bmp");
    assert_eq!(model_viewer_button_image(false), "bt_modelview_d.bmp");

    let fixture = Fixture::new();
    let entries = load_model_entries(&fixture.editor_files);
    let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, vec!["Eisenmine", "Kohlemine", "Lehmgrube", "Saline"]);
    assert_eq!(
        entries.iter().filter(|entry| entry.guid == GUID_B).count(),
        1,
        "duplicate model GUIDs are deduplicated"
    );
    assert!(!entries.iter().any(|entry| entry.guid == "999999"));
    let resources = fixture.resources();
    assert_eq!(model_entries(&resources), entries);

    // Wrapper resolution (`MODGETMODEL`): explicit file, wrapper GUID and
    // prefer-mods wrapper preference.
    let options =
        ModelViewerOptions::for_model_guid(Lang::English, GUID_A).with_app_dir(&fixture.app_dir);
    assert_eq!(
        resolve_model_file(&resources, &options).as_deref(),
        Some(fixture.model_a.as_path())
    );
    let preferred = ModelViewerOptions::for_model_guid(Lang::English, GUID_A)
        .with_app_dir(&fixture.app_dir)
        .with_prefer_mods(true);
    assert_eq!(
        resolve_model_file(&resources, &preferred).as_deref(),
        Some(fixture.model_b.as_path())
    );
    assert!(
        resolve_model_file(
            &resources,
            &ModelViewerOptions::for_model_guid(Lang::English, "999999999")
        )
        .is_none()
    );

    // Preview search order: explicit, sibling, generic shipped fallback, none.
    assert_eq!(
        find_preview_file(
            &resources,
            Some(&fixture.model_a),
            Some(&fixture.preview_a),
            None
        )
        .as_deref(),
        Some(fixture.preview_a.as_path())
    );
    let missing_explicit = fixture.temp.path().join("missing.png");
    assert!(
        find_preview_file(
            &resources,
            Some(&fixture.model_a),
            Some(&missing_explicit),
            None
        )
        .is_none()
    );
    assert_eq!(
        find_preview_file(&resources, Some(&fixture.model_a), None, None).as_deref(),
        Some(fixture.preview_a.as_path())
    );
    assert_eq!(
        find_preview_file(&resources, Some(&fixture.model_no_preview), None, None),
        None
    );
    let shipped = fixture.resources_with_shipped_res();
    let fallback = find_preview_file(&shipped, Some(&fixture.model_no_preview), None, None)
        .expect("shipped fallback exists");
    assert_eq!(
        fallback.file_name().and_then(|name| name.to_str()),
        Some(GENERIC_PREVIEW_FALLBACK)
    );
}

#[test]
fn open_viewer_real_win32_form_preview_set_model_and_languages() {
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let options = fixture.options_for_a();
    let mut viewer = open_model_viewer(&resources, &options)
        .expect("viewer opens")
        .expect("viewer shown");
    let hwnd = viewer.hwnd();
    assert_eq!(hwnd_text(hwnd), WINDOW_TITLE_EN);
    assert_eq!(client_size(hwnd), (DEFAULT_WIDTH, DEFAULT_HEIGHT));
    let (x, y, outer_w, outer_h) = window_rect(hwnd);
    // `MODTOOL_OFFSCREEN_UI=1` parks every native form at (-32000, -32000).
    let expected_pos = if modtool_gui::native::offscreen_ui_enabled() {
        (-32000, -32000)
    } else {
        (120, 90)
    };
    assert_eq!((x, y), expected_pos);
    assert!(outer_w > DEFAULT_WIDTH && outer_h > DEFAULT_HEIGHT);
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 };
    assert_ne!(style & WINDOW_STYLE & 0x0004_0000, 0, "WS_THICKFRAME");
    assert_ne!(style & 0x00C0_0000, 0, "WS_CAPTION");
    assert!(viewer.is_visible());
    assert_eq!(viewer.button_image(), "bt_modelview.bmp");

    let counts = class_counts(&viewer);
    assert_eq!(counts.get("Static").copied(), Some(13), "{counts:?}");
    assert_eq!(counts.get("Edit").copied(), Some(1), "{counts:?}");
    assert_eq!(counts.get("Button").copied(), Some(1), "{counts:?}");
    assert_eq!(inspect::children(hwnd).len(), 15);

    assert_eq!(viewer.form.text("$MV_TITLE"), WINDOW_TITLE_EN);
    assert_eq!(viewer.form.text("$MV_NAME"), "Coal Mine");
    assert_eq!(viewer.form.text("$MV_GUID"), GUID_A);
    assert_eq!(viewer.form.text("$MV_REGION"), "Old World");
    assert_eq!(
        viewer.form.text("$MV_FILE"),
        fixture.model_a.display().to_string()
    );
    assert_eq!(viewer.form.text("$MV_MODEL_LABEL"), "Model:");
    assert_eq!(viewer.form.text("$MV_FILE_LABEL"), "Model file:");
    assert_eq!(viewer.form.text("$BTCLOSE"), "Close");
    assert_eq!(
        viewer.form.text("$MV_DETAILS"),
        "In-process 2D preview (external ModelView.exe is not used)"
    );
    assert_eq!(viewer.model_guid, GUID_A);
    assert_eq!(
        viewer.model_file.as_deref(),
        Some(fixture.model_a.as_path())
    );
    assert!(viewer.model_found);
    assert_eq!(
        viewer.preview_path.as_deref(),
        Some(fixture.preview_a.as_path())
    );
    assert!(viewer.preview_loaded);
    assert!(!viewer.preview_fallback);
    assert!(viewer.notice.is_none());
    assert!(!viewer.form.is_visible_var("$MV_PLACEHOLDER"));
    assert_ne!(preview_bitmap(&viewer), 0, "STM_SETIMAGE on $MV_PREVIEW");

    // `set_model` updates labels, file, region and the preview bitmap.
    let second = ModelViewerOptions::for_file(Lang::English, fixture.model_b.clone())
        .with_model_guid(GUID_B)
        .with_model_name("Steel Mill B")
        .with_region("Arctic");
    viewer.set_model(&resources, &second);
    assert_eq!(viewer.model_guid, GUID_B);
    assert_eq!(viewer.model_name, "Steel Mill B");
    assert_eq!(viewer.region.as_deref(), Some("Arctic"));
    assert_eq!(
        viewer.preview_path.as_deref(),
        Some(fixture.preview_b.as_path())
    );
    assert_eq!(viewer.form.text("$MV_NAME"), "Steel Mill B");
    assert_eq!(viewer.form.text("$MV_GUID"), GUID_B);
    assert_eq!(viewer.form.text("$MV_REGION"), "Arctic");
    assert_eq!(
        viewer.form.text("$MV_FILE"),
        fixture.model_b.display().to_string()
    );
    assert!(viewer.preview_loaded);
    assert_ne!(preview_bitmap(&viewer), 0);

    // `set_language` rebuilds the native form in German with model preserved.
    let old_hwnd = viewer.hwnd();
    viewer
        .set_language(&resources, Lang::German)
        .expect("German rebuild");
    let new_hwnd = viewer.hwnd();
    assert_ne!(new_hwnd, old_hwnd);
    assert_eq!(hwnd_text(new_hwnd), WINDOW_TITLE_DE);
    assert_eq!(viewer.form.text("$MV_TITLE"), WINDOW_TITLE_DE);
    assert_eq!(viewer.form.text("$MV_MODEL_LABEL"), "Modell:");
    assert_eq!(viewer.form.text("$MV_FILE_LABEL"), "Modelldatei:");
    assert_eq!(viewer.form.text("$BTCLOSE"), "Schließen");
    assert_eq!(viewer.form.text("$MV_NAME"), "Steel Mill B");
    assert_eq!(viewer.form.text("$MV_GUID"), GUID_B);
    assert!(viewer.preview_loaded);
    assert_ne!(preview_bitmap(&viewer), 0);
    drop(viewer);
}

#[test]
fn viewer_wrapper_lookup_generic_fallback_and_placeholder_notices() {
    let fixture = Fixture::new();
    let resources = fixture.resources();

    // GUID-only options resolve the `_tAll` wrapper filename and translated name.
    let guid_options = ModelViewerOptions::for_model_guid(Lang::English, GUID_A)
        .with_app_dir(&fixture.app_dir)
        .with_position(80, 70);
    let viewer = open_model_viewer(&resources, &guid_options)
        .unwrap()
        .expect("GUID viewer");
    assert_eq!(
        viewer.model_file.as_deref(),
        Some(fixture.model_a.as_path())
    );
    assert_eq!(viewer.form.text("$MV_NAME"), "Coal Mine");
    assert_eq!(viewer.form.text("$MV_GUID"), GUID_A);
    assert_eq!(viewer.form.text("$MV_REGION"), "-");
    assert!(viewer.preview_loaded);
    assert!(!viewer.preview_fallback);
    drop(viewer);

    // Existing model with no sibling image and empty res/ -> placeholder label.
    let no_preview = ModelViewerOptions::for_file(Lang::English, fixture.model_no_preview.clone())
        .with_position(80, 70);
    let viewer = open_model_viewer(&resources, &no_preview)
        .unwrap()
        .expect("placeholder viewer");
    assert!(viewer.model_found);
    assert_eq!(viewer.preview_path, None);
    assert!(!viewer.preview_loaded);
    assert!(viewer.notice.is_none());
    assert!(viewer.form.is_visible_var("$MV_PLACEHOLDER"));
    assert_eq!(viewer.form.text("$MV_PLACEHOLDER"), PLACEHOLDER_EN);
    assert_eq!(viewer.form.text("$MV_STATUS"), PLACEHOLDER_EN);
    assert_eq!(preview_bitmap(&viewer), 0);
    // Name falls back to the model file stem when no text/wrapper name exists.
    assert_eq!(viewer.form.text("$MV_NAME"), "plain");
    drop(viewer);

    // Shipped res/ has back_factory.bmp as the honest generic 2D fallback.
    let shipped = fixture.resources_with_shipped_res();
    let viewer = open_model_viewer(&shipped, &no_preview)
        .unwrap()
        .expect("fallback viewer");
    assert!(viewer.preview_loaded);
    assert!(viewer.preview_fallback);
    assert!(
        viewer
            .preview_path
            .as_ref()
            .is_some_and(|path| path.ends_with(GENERIC_PREVIEW_FALLBACK))
    );
    assert!(!viewer.form.is_visible_var("$MV_PLACEHOLDER"));
    assert!(viewer.form.text("$MV_STATUS").contains("generic fallback"));
    assert_ne!(preview_bitmap(&viewer), 0);
    drop(viewer);

    // Missing model file -> honest in-window notice, still opens, placeholder.
    let missing_path = fixture.temp.path().join("missing/missing.cfg");
    let missing = ModelViewerOptions::for_file(Lang::English, missing_path.clone())
        .with_model_name("Missing Model")
        .with_position(80, 70);
    let viewer = open_model_viewer(&resources, &missing)
        .unwrap()
        .expect("missing-file viewer");
    assert!(!viewer.model_found);
    assert_eq!(viewer.model_file.as_deref(), Some(missing_path.as_path()));
    assert!(
        viewer
            .notice
            .as_deref()
            .is_some_and(|notice| notice.contains("Model file not found"))
    );
    assert!(!viewer.preview_loaded);
    assert!(viewer.form.is_visible_var("$MV_PLACEHOLDER"));
    assert_eq!(viewer.form.text("$MV_PLACEHOLDER"), PLACEHOLDER_EN);
    assert!(
        viewer
            .form
            .text("$MV_STATUS")
            .contains("Model file not found")
    );
    drop(viewer);

    // No wrapper for an unknown GUID -> notice "No model file resolved".
    let unknown = ModelViewerOptions::for_model_guid(Lang::English, "999999999")
        .with_app_dir(&fixture.app_dir)
        .with_position(80, 70);
    let viewer = open_model_viewer(&resources, &unknown)
        .unwrap()
        .expect("unknown guid viewer");
    assert_eq!(viewer.model_file, None);
    assert!(
        viewer
            .notice
            .as_deref()
            .is_some_and(|notice| notice.contains("No model file resolved"))
    );
    assert!(viewer.form.is_visible_var("$MV_PLACEHOLDER"));
    drop(viewer);

    // Disabled option returns Ok(None) silently.
    let disabled = fixture.options_for_a().with_enabled(false);
    assert!(open_model_viewer(&resources, &disabled).unwrap().is_none());
}

#[test]
fn viewer_close_keys_button_and_parent_centering() {
    let fixture = Fixture::new();
    let resources = fixture.resources();
    let options = fixture.options_for_a();

    let mut viewer = open_model_viewer(&resources, &options).unwrap().unwrap();
    let hwnd = viewer.hwnd();
    assert!(!viewer.handle_event(UiEvent::Destroyed {
        window: hwnd as isize + 1
    }));
    assert!(viewer.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: hwnd as isize,
    }));
    assert!(viewer.is_closed());
    assert!(!viewer.is_visible());
    assert_eq!(viewer.button_image(), "bt_modelview_d.bmp");
    assert!(viewer.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: hwnd as isize,
    }));
    drop(viewer);

    let mut viewer = open_model_viewer(&resources, &options).unwrap().unwrap();
    let hwnd = viewer.hwnd();
    let close_id = viewer.form.control_id_for_var("$BTCLOSE").unwrap();
    assert!(viewer.handle_event(UiEvent::Command {
        window: hwnd as isize,
        id: close_id,
        code: 0,
    }));
    assert!(viewer.is_closed());
    drop(viewer);

    let mut viewer = open_model_viewer(&resources, &options).unwrap().unwrap();
    let hwnd = viewer.hwnd();
    assert!(viewer.handle_event(UiEvent::Close {
        window: hwnd as isize,
    }));
    assert!(viewer.is_closed());
    drop(viewer);

    // Owner window centring: viewer is offset by ((1600-outer_w)/2, (692-outer_h)/2)
    // relative to the owner window rectangle.
    let parent_window = WindowSpec {
        title: "Parent Editor",
        width: 800,
        height: 600,
        style: WINDOW_STYLE,
        exstyle: 0,
        color_key: 0,
        background: 0x00DA_CFA7,
        function: "TEST_PARENT",
        source_line: 0,
    };
    let parent = NativeForm::create(
        &parent_window,
        &[],
        &[],
        &resources,
        Lang::English,
        CreateOptions {
            position: Some((60, 70)),
            hidden: false,
            ..CreateOptions::default()
        },
    )
    .expect("parent window");
    let (px, py, _, _) = window_rect(parent.hwnd);
    let owned = ModelViewerOptions::for_file(Lang::English, fixture.model_a.clone())
        .with_parent(parent.hwnd)
        .with_model_guid(GUID_A);
    let viewer = open_model_viewer(&resources, &owned).unwrap().unwrap();
    let (vx, vy, vw, vh) = window_rect(viewer.hwnd());
    assert_eq!(vx, px + (1600 - vw) / 2);
    assert_eq!(vy, py + (692 - vh) / 2);
    drop(viewer);
    drop(parent);
}

#[test]
fn model_chooser_lists_selects_accepts_and_cancels() {
    let fixture = Fixture::new();
    let resources = fixture.resources();

    let mut chooser = ModelChooser::open(
        std::ptr::null_mut(),
        Lang::English,
        &resources,
        Some(GUID_A),
    )
    .expect("chooser opens");
    assert!(!chooser.is_done());
    assert_eq!(chooser.lang, Lang::English);
    assert_eq!(
        chooser.quickload.folders,
        vec!["_lModelsFactory", "_lModelsFarm"]
    );
    assert_eq!(chooser.entries().len(), 3);
    assert!(
        chooser
            .entries()
            .iter()
            .all(|entry| entry.guid != GUID_FARM),
        "tag 1 selects the first _lModels folder"
    );
    assert_eq!(chooser.selected_model(), Some(GUID_A));
    assert_eq!(chooser.quickload.form.listview_count("$QPICKLIST1"), 3);
    assert!(chooser.accept());
    assert!(chooser.is_done() && chooser.accepted);
    assert_eq!(chooser.result(), Some(GUID_A));
    assert!(chooser.cancel(), "cancel after done is a no-op");
    assert!(chooser.accepted);
    drop(chooser);

    let mut chooser = ModelChooser::open(std::ptr::null_mut(), Lang::English, &resources, None)
        .expect("chooser opens");
    let first_guid = chooser.entries()[0].guid.clone();
    let second_guid = chooser.entries()[1].guid.clone();
    assert_eq!(chooser.selected_model(), Some(first_guid.as_str()));
    assert!(chooser.select(1));
    assert_eq!(second_guid, GUID_A);
    assert!(chooser.accept());
    assert_eq!(chooser.result(), Some(GUID_A));
    drop(chooser);

    let mut chooser = ModelChooser::open(std::ptr::null_mut(), Lang::English, &resources, None)
        .expect("chooser opens");
    assert!(chooser.cancel());
    assert!(chooser.is_done());
    assert!(!chooser.accepted);
    assert_eq!(chooser.result(), None);
    assert!(chooser.handle_event(UiEvent::Key {
        vk: 0x1B,
        ctrl: false,
        window: chooser.quickload.form.hwnd as isize,
    }));
    assert_eq!(chooser.result(), None);
    drop(chooser);

    // Blocking helper with a deterministic hook (accept and cancel) and a
    // real parent that must be re-enabled afterwards.
    let parent_window = WindowSpec {
        title: "Parent",
        width: 400,
        height: 300,
        style: WINDOW_STYLE,
        exstyle: 0,
        color_key: 0,
        background: 0x00DA_CFA7,
        function: "TEST_PARENT",
        source_line: 0,
    };
    let parent = NativeForm::create(
        &parent_window,
        &[],
        &[],
        &resources,
        Lang::English,
        CreateOptions {
            position: Some((40, 50)),
            hidden: false,
            ..CreateOptions::default()
        },
    )
    .expect("parent");
    let accepted = choose_model_with_hook(
        parent.hwnd,
        Lang::English,
        &resources,
        Some(GUID_A),
        |chooser| {
            assert_eq!(chooser.selected_model(), Some(GUID_A));
            chooser.accept();
        },
    );
    assert_eq!(accepted.as_deref(), Some(GUID_A));
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    let cancelled =
        choose_model_with_hook(parent.hwnd, Lang::English, &resources, None, |chooser| {
            chooser.cancel();
        });
    assert_eq!(cancelled, None);
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    drop(parent);
}

#[test]
fn viewer_function_constants_are_source_derived() {
    assert_eq!(MODELVIEWER_FUNCTION, "MODELVIEWER");
    assert_eq!(
        viewer_layout(DEFAULT_WIDTH, DEFAULT_HEIGHT).width,
        DEFAULT_WIDTH
    );
    assert_eq!(
        viewer_layout(DEFAULT_WIDTH, DEFAULT_HEIGHT).height,
        DEFAULT_HEIGHT
    );
}
