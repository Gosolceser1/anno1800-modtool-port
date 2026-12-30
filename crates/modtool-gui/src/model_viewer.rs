//! Native in-process model viewer and model chooser (`MODELVIEWER`, `GETMODEL`).
//!
//! Source of truth: `_research/autoit/AssetEditor.decoded.au3`:
//!
//! | AutoIt | Lines | Rust |
//! |---|---|---|
//! | `MODELVIEWER($ID, $FORCE = 0)` | 76610–76643 | [`open_model_viewer`], [`ModelViewer`] |
//! | `TOGGLEMODELVIEWER` | 76607–76609 | [`ModelViewer::button_image`], [`MODELVIEW_BUTTON`] / [`MODELVIEW_BUTTON_DISABLED`] |
//! | `SETNEXTMODEL($ID, $MODE = $APPMODE)` | 76595–76606 | model data carried in-process instead of writing `model.txt` / `model.ok` |
//! | `MODGETMODEL($ID)` | 76572–76586 | [`resolve_model_file`] (`//Object/Variations/Item/Filename` → `<app_dir>/modgraphics/...`) |
//! | `FILENAMEFROMID($ID, $PREFERMOD = 0)` | 48385–48413 | wrapper lookup via [`crate::itempreview_ui::find_preview_wrapper`] |
//! | `GETMODEL()` | 72576–72581 | [`choose_model`], [`choose_model_with_hook`], [`ModelChooser`] |
//! | `$BTMODELVIEW` images | 76626–76629 | [`MODELVIEW_BUTTON`] (`bt_modelview.bmp`) / [`MODELVIEW_BUTTON_DISABLED`] (`bt_modelview_d.bmp`) |
//!
//! # Deliberate deviations / fixed defects
//!
//! 1. **No external `ModelView.exe` process.** The original checked
//!    `$APPBIN\ModelView.exe`, sent `SHOWINFOMSG("ERROR", "ModelViewer not
//!    installed")`, ran the helper hidden via `Run(...)`, then waited for its
//!    `"ModelViewer"` window with `WinWait`, made it topmost and re-activated the
//!    editor. The port never launches a helper process (`ProcessExists` /
//!    `ProcessClose` / `Run` / `WinWait` / `WinSetOnTop` are absent). Instead this
//!    module opens a real native Win32 window showing model metadata and a 2D
//!    preview, with an honest placeholder when no bitmap is available.
//! 2. **No 2D/3D model rendering.** The legacy viewer parsed Anno model formats;
//!    the native replacement is metadata + a real image preview (matching sibling
//!    `*_icon` / `*_preview` / same-stem images, an explicitly supplied preview
//!    file, or the generic shipped `back_factory.bmp` fallback) and states this
//!    in the window footer. It does not parse `.cfg`/`.fc`/`.rdm` geometry.
//! 3. **`SETNEXTMODEL` side files not written.** The original wrote
//!    `$APPBIN\model.txt` (model file, name, mode, region, terrain index) and
//!    `$APPBIN\model.ok` for the external helper. Because the viewer is
//!    in-process, the same metadata is passed through [`ModelViewerOptions`];
//!    the read-only shipped tree is never written.
//! 4. **`ModelViewer not installed` branch replaced.** If the model cannot be
//!    resolved or does not exist, the window still opens and shows an honest
//!    in-window notice (`Model file not found: ...` / `No model file resolved`)
//!    plus the placeholder label instead of a blocking error box. `enabled =
//!    false` returns `Ok(None)` (caller-managed toggle off).
//! 5. **`$FORCE = 1` toggle.** The source's `$G_MODEL_VIEWER` / `$BTMODELVIEW`
//!    toggle and `ProcessClose("ModelView.exe")` loop are caller-side in the
//!    non-blocking API: keep one [`ModelViewer`], close/drop it to toggle off,
//!    call [`open_model_viewer`] to toggle on; [`ModelViewer::button_image`]
//!    returns the matching `bt_modelview.bmp` / `bt_modelview_d.bmp` bitmap.
//! 6. **`GETMODEL` chooser.** `QUICKLOAD("", "#_lModels", 1, 0, ...)` is
//!    implemented by [`ModelChooser`] around the real [`crate::quickload::QuickLoad`]
//!    dialog with filter `#_lModels` and mode 0 (returns the selected GUID).
//!    The shipped `EditorFiles/_lModels*` caches are read read-only; offline
//!    helpers can inspect [`load_model_entries`] directly.
//! 7. **Localized window title.** There was no AutoIt window of our own (the
//!    external helper's title was `"ModelViewer"`); the native title is
//!    `"Model Viewer"` (EN) / `"Modellbetrachter"` (DE), overridable via
//!    [`ModelViewerOptions::title`].
//!
//! # Not ported / gaps
//!
//! * Real 3D geometry/material rendering of Anno `.cfg`/`.fc`/`.rdm` models and
//!   camera controls (the external viewer's core behaviour).
//! * Writing `model.txt` / `model.ok` and the registry/cache side effects of
//!   `SETNEXTMODEL`.
//! * Editing model GUIDs from inside the viewer (the editor's `$BTMODEL` /
//!   `GETMODEL` button owns that; use [`choose_model`]).
//! * QuickLoad's `$Q_TOGGLE_MODEL` button and F7 toggle are wired to this
//!   viewer in `quickload.rs` (for the selected pick-list GUID, with
//!   [`model_viewer_button_image`]); the editors' `$BTMODELVIEW` buttons use
//!   the same in-process viewer. `SETNEXTMODEL`'s `model.txt`/`model.ok` side
//!   files are not written.

use std::collections::HashSet;
use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};

use image::RgbaImage;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, GetDC,
    HBITMAP, ReleaseDC,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, IsWindow, PostMessageW, STM_SETIMAGE, SendMessageW, SetForegroundWindow,
    WM_CLOSE,
};

use modtool_core::asset_xml::Document;
use modtool_features::research::xml_select_values;

use crate::form::{Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WindowSpec, translate};
use crate::icon_ui::decode_image;
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, pump_messages};
use crate::product::parse_list_file_name;
use crate::quickload::{QuickLoad, QuickLoadEnv, QuickLoadItem};
use crate::resources::Resources;
use crate::texts::GameTexts;

/// AutoIt entry point recorded in [`ControlSpec::function`].
pub const MODELVIEWER_FUNCTION: &str = "MODELVIEWER";
/// `Func MODELVIEWER($ID, $FORCE = 0)` (76610).
pub const MODELVIEWER_SOURCE_LINE: u32 = 76610;
/// Default client width of the native viewer.
pub const DEFAULT_WIDTH: i32 = 760;
/// Default client height of the native viewer.
pub const DEFAULT_HEIGHT: i32 = 540;
/// Minimum client width accepted by [`viewer_layout`].
pub const MIN_WIDTH: i32 = 520;
/// Minimum client height accepted by [`viewer_layout`].
pub const MIN_HEIGHT: i32 = 380;
/// `$COL_BACKCOLOR` (used by the native window background, 38611).
pub const COL_BACKCOLOR: u32 = 14_340_007;
/// `$COL_YELLOW` (title text, 38609).
pub const COL_YELLOW: u32 = 15_843_084;
/// `$APPRES & "bt_modelview.bmp"` (76626).
pub const MODELVIEW_BUTTON: &str = "bt_modelview.bmp";
/// `$APPRES & "bt_modelview_d.bmp"` (76629).
pub const MODELVIEW_BUTTON_DISABLED: &str = "bt_modelview_d.bmp";
/// Generic shipped preview used when no model-specific bitmap exists.
pub const GENERIC_PREVIEW_FALLBACK: &str = "back_factory.bmp";
/// Honest placeholder shown when no preview bitmap can be loaded.
pub const PLACEHOLDER_EN: &str = "Preview not available in-process";
/// German placeholder text.
pub const PLACEHOLDER_DE: &str = "Vorschau prozessintern nicht verfügbar";
/// English window title (the external process was titled `"ModelViewer"`).
pub const WINDOW_TITLE_EN: &str = "Model Viewer";
/// German window title.
pub const WINDOW_TITLE_DE: &str = "Modellbetrachter";
/// Retained window style: resizable overlapped frame with system menu.
pub const WINDOW_STYLE: u32 = 0x00CF_0000; // WS_OVERLAPPEDWINDOW

const BOOKMAN: &str = "Bookman Old Style";
const VK_ESCAPE: u32 = 0x1B;
const BN_CLICKED: u16 = 0;
const IMAGE_EXTENSIONS: [&str; 5] = ["png", "bmp", "jpg", "jpeg", "dds"];

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn localized(lang: Lang, en: &'static str, de: &'static str) -> &'static str {
    match lang {
        Lang::English => en,
        Lang::German => de,
    }
}

/// Window title for a language (`Model Viewer` / `Modellbetrachter`).
pub fn viewer_title(lang: Lang) -> &'static str {
    localized(lang, WINDOW_TITLE_EN, WINDOW_TITLE_DE)
}

/// `$BTMODELVIEW` bitmap for the active/off toggle state (76624–76630).
pub fn model_viewer_button_image(active: bool) -> &'static str {
    if active {
        MODELVIEW_BUTTON
    } else {
        MODELVIEW_BUTTON_DISABLED
    }
}

// ---------------------------------------------------------------------------
// Options / selection
// ---------------------------------------------------------------------------

/// Options of one native model viewer window.
#[derive(Debug, Clone)]
pub struct ModelViewerOptions {
    /// Owner window (`$PARENT` / `$APPGUI`); when alive the viewer is centred
    /// on the canonical 1600×692 editor area relative to this owner.
    pub parent: Option<HWND>,
    /// UI language.
    pub lang: Lang,
    /// Explicit model file (`$MODELFILE`), e.g. `modgraphics/.../foo.cfg`.
    pub model_file: Option<PathBuf>,
    /// Model GUID (`GUICtrlRead($IMODELGUID)`).
    pub model_guid: String,
    /// Optional display name (defaults to `TEXTFORID(guid)`, wrapper `[Name]`
    /// or the model file stem).
    pub model_name: Option<String>,
    /// Optional region text (`MODGETREGION($ID)` is caller-side).
    pub region: Option<String>,
    /// Window title override; defaults to [`viewer_title`].
    pub title: Option<String>,
    /// Explicit screen position of the outer window (`$POSX`, `$POSY`).
    pub position: Option<(i32, i32)>,
    /// Desired client size; defaults to [`DEFAULT_WIDTH`] × [`DEFAULT_HEIGHT`].
    pub size: Option<(i32, i32)>,
    /// Explicit preview image override (BMP/PNG/JPG/DDS).
    pub preview_file: Option<PathBuf>,
    /// `@ScriptDir` equivalent (`ModelTool` folder containing `modgraphics/`
    /// and `res/`); defaults to [`Resources::modtool_dir`].
    pub app_dir: Option<PathBuf>,
    /// Writable work root used to resolve relative model/preview paths.
    pub work_root: Option<PathBuf>,
    /// `$G_PREFER_MODS` for wrapper lookup.
    pub prefer_mods: bool,
    /// `$G_MODEL_VIEWER`-style enable flag; `false` makes
    /// [`open_model_viewer`] return `Ok(None)` silently.
    pub enabled: bool,
}

impl Default for ModelViewerOptions {
    fn default() -> Self {
        Self {
            parent: None,
            lang: Lang::English,
            model_file: None,
            model_guid: String::new(),
            model_name: None,
            region: None,
            title: None,
            position: None,
            size: None,
            preview_file: None,
            app_dir: None,
            work_root: None,
            prefer_mods: false,
            enabled: true,
        }
    }
}

impl ModelViewerOptions {
    /// Enabled English options.
    pub fn new(lang: Lang) -> Self {
        Self {
            lang,
            ..Self::default()
        }
    }

    /// Enabled options for a model GUID (resolved via `_tAll` wrapper).
    pub fn for_model_guid(lang: Lang, guid: impl Into<String>) -> Self {
        Self {
            lang,
            model_guid: guid.into(),
            ..Self::default()
        }
    }

    /// Enabled options for an explicit model file.
    pub fn for_file(lang: Lang, path: impl Into<PathBuf>) -> Self {
        Self {
            lang,
            model_file: Some(path.into()),
            ..Self::default()
        }
    }

    pub fn with_parent(mut self, parent: HWND) -> Self {
        self.parent = Some(parent);
        self
    }

    pub fn with_model_guid(mut self, guid: impl Into<String>) -> Self {
        self.model_guid = guid.into();
        self
    }

    pub fn with_model_file(mut self, path: impl Into<PathBuf>) -> Self {
        self.model_file = Some(path.into());
        self
    }

    pub fn with_model_name(mut self, name: impl Into<String>) -> Self {
        self.model_name = Some(name.into());
        self
    }

    pub fn with_region(mut self, region: impl Into<String>) -> Self {
        self.region = Some(region.into());
        self
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn with_position(mut self, x: i32, y: i32) -> Self {
        self.position = Some((x, y));
        self
    }

    pub fn with_size(mut self, width: i32, height: i32) -> Self {
        self.size = Some((width, height));
        self
    }

    pub fn with_preview_file(mut self, path: impl Into<PathBuf>) -> Self {
        self.preview_file = Some(path.into());
        self
    }

    pub fn with_app_dir(mut self, path: impl Into<PathBuf>) -> Self {
        self.app_dir = Some(path.into());
        self
    }

    pub fn with_work_root(mut self, path: impl Into<PathBuf>) -> Self {
        self.work_root = Some(path.into());
        self
    }

    pub fn with_prefer_mods(mut self, prefer_mods: bool) -> Self {
        self.prefer_mods = prefer_mods;
        self
    }

    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

// ---------------------------------------------------------------------------
// Pure layout
// ---------------------------------------------------------------------------

/// Pure geometry of the native viewer (client coordinates).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelViewerLayout {
    pub width: i32,
    pub height: i32,
    pub icon: Rect,
    pub title: Rect,
    pub model_label: Rect,
    pub model_value: Rect,
    pub guid_label: Rect,
    pub guid_value: Rect,
    pub region_label: Rect,
    pub region_value: Rect,
    pub file_label: Rect,
    pub file_value: Rect,
    pub preview: Rect,
    pub placeholder: Rect,
    pub status: Rect,
    pub details: Rect,
    pub close: Rect,
}

/// Compute the control rectangles for a client area, clamped to [`MIN_WIDTH`]
/// × [`MIN_HEIGHT`].
pub fn viewer_layout(width: i32, height: i32) -> ModelViewerLayout {
    let w = width.max(MIN_WIDTH);
    let h = height.max(MIN_HEIGHT);
    let value_x = 124;
    let value_w = (w - value_x - 16).max(120);
    let preview_y = 154;
    let preview_h = (h - preview_y - 96).max(100);
    let preview = Rect::new(16, preview_y, (w - 32).max(120), preview_h);
    ModelViewerLayout {
        width: w,
        height: h,
        icon: Rect::new(16, 10, 24, 24),
        title: Rect::new(48, 6, (w - 64).max(120), 34),
        model_label: Rect::new(16, 50, 104, 18),
        model_value: Rect::new(value_x, 48, value_w, 22),
        guid_label: Rect::new(16, 76, 104, 18),
        guid_value: Rect::new(value_x, 74, value_w, 20),
        region_label: Rect::new(16, 100, 104, 18),
        region_value: Rect::new(value_x, 98, value_w, 20),
        file_label: Rect::new(16, 124, 104, 18),
        file_value: Rect::new(value_x, 122, value_w, 22),
        preview,
        placeholder: preview,
        status: Rect::new(16, h - 84, (w - 32).max(120), 18),
        details: Rect::new(16, h - 62, (w - 148).max(120), 18),
        close: Rect::new(w - 116, h - 44, 100, 28),
    }
}

// ---------------------------------------------------------------------------
// Model chooser list helpers (`GETMODEL`)
// ---------------------------------------------------------------------------

/// One model-cache entry from `EditorFiles/_lModels*/xml.list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelEntry {
    pub guid: String,
    pub name: String,
    pub folder: String,
}

/// Parse all `EditorFiles/_lModels*` folders (except `*All`, mirroring
/// QuickLoad's `#_lModels` expansion) and return deduplicated entries sorted
/// by name then GUID.
pub fn load_model_entries(editor_files: &Path) -> Vec<ModelEntry> {
    let mut dirs: Vec<String> = fs::read_dir(editor_files)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().is_dir())
                .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
                .filter(|name| name.starts_with("_lModels") && !name.ends_with("All"))
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();
    let mut seen = HashSet::new();
    let mut entries = Vec::new();
    for folder in dirs {
        let dir = editor_files.join(&folder);
        let mut lines: Vec<String> = fs::read(dir.join("xml.list"))
            .map(|bytes| {
                String::from_utf8_lossy(&bytes)
                    .lines()
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        if lines.is_empty() {
            if let Ok(read_dir) = fs::read_dir(&dir) {
                for entry in read_dir.flatten() {
                    if entry
                        .path()
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"))
                        && let Some(name) = entry.file_name().to_str()
                    {
                        lines.push(name.to_owned());
                    }
                }
            }
        }
        for line in lines {
            let line = line.trim().trim_start_matches('\u{feff}');
            if line.is_empty() {
                continue;
            }
            let Some((guid, fallback)) = parse_list_file_name(line) else {
                continue;
            };
            if !seen.insert(guid.clone()) {
                continue;
            }
            entries.push(ModelEntry {
                guid,
                name: fallback,
                folder: folder.clone(),
            });
        }
    }
    entries.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.guid.cmp(&b.guid))
    });
    entries
}

/// [`load_model_entries`] using `resources.editor_files`.
pub fn model_entries(resources: &Resources) -> Vec<ModelEntry> {
    resources
        .editor_files
        .as_deref()
        .map(load_model_entries)
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Model file / preview resolution
// ---------------------------------------------------------------------------

fn resolve_relative(path: &Path, options: &ModelViewerOptions, resources: &Resources) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }
    let candidates = [
        options.work_root.as_deref(),
        options.app_dir.as_deref(),
        resources.modtool_dir.as_deref(),
        resources.workspace_root.as_deref(),
    ];
    for base in candidates.into_iter().flatten() {
        let candidate = base.join(path);
        if candidate.exists() {
            return candidate;
        }
    }
    path.to_path_buf()
}

fn wrapper_fallback_name(wrapper: &Path) -> Option<String> {
    let stem = wrapper.file_stem()?.to_string_lossy();
    let start = stem.find('[')?;
    let end = stem.rfind(']')?;
    (end > start + 1).then(|| stem[start + 1..end].to_owned())
}

struct ResolvedModel {
    file: Option<PathBuf>,
    fallback_name: Option<String>,
}

fn resolve_model_source(resources: &Resources, options: &ModelViewerOptions) -> ResolvedModel {
    if let Some(file) = &options.model_file {
        return ResolvedModel {
            file: Some(resolve_relative(file, options, resources)),
            fallback_name: None,
        };
    }
    let guid = options.model_guid.trim();
    if guid.is_empty() {
        return ResolvedModel {
            file: None,
            fallback_name: None,
        };
    }
    // `FILENAMEFROMID` first returns `$ID` itself when it is a file.
    let guid_path = Path::new(guid);
    if guid_path.is_file() {
        return ResolvedModel {
            file: Some(guid_path.to_path_buf()),
            fallback_name: None,
        };
    }
    let Some(editor_files) = resources.editor_files.as_deref() else {
        return ResolvedModel {
            file: None,
            fallback_name: None,
        };
    };
    let Some(wrapper) =
        crate::itempreview_ui::find_preview_wrapper(editor_files, guid, options.prefer_mods)
    else {
        return ResolvedModel {
            file: None,
            fallback_name: None,
        };
    };
    let fallback_name = wrapper_fallback_name(&wrapper);
    let Some(base) = options
        .app_dir
        .as_deref()
        .or(resources.modtool_dir.as_deref())
    else {
        return ResolvedModel {
            file: None,
            fallback_name,
        };
    };
    let Some(filename) = fs::read(&wrapper)
        .ok()
        .and_then(|bytes| Document::parse_bytes(&bytes).ok())
        .and_then(|document| {
            xml_select_values(&document, "//Object/Variations/Item/Filename")
                .ok()
                .flatten()
        })
        .and_then(|values| values.into_iter().next())
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    else {
        return ResolvedModel {
            file: None,
            fallback_name,
        };
    };
    ResolvedModel {
        file: Some(base.join("modgraphics").join(filename.replace('/', "\\"))),
        fallback_name,
    }
}

/// `MODGETMODEL($ID)` (76572–76586) plus explicit-file support: resolve an
/// `_tAll` wrapper's `//Object/Variations/Item/Filename` under
/// `<app_dir>/modgraphics/...`. Returns `None` when no path can be resolved.
pub fn resolve_model_file(resources: &Resources, options: &ModelViewerOptions) -> Option<PathBuf> {
    resolve_model_source(resources, options).file
}

fn is_image_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            IMAGE_EXTENSIONS
                .iter()
                .any(|known| ext.eq_ignore_ascii_case(known))
        })
}

fn existing_preview_candidates(resources: &Resources, model_file: &Path) -> Option<PathBuf> {
    if !model_file.is_file() {
        return None;
    }
    if is_image_file(model_file) {
        return Some(model_file.to_path_buf());
    }
    let parent = model_file.parent()?;
    let stem = model_file.file_stem()?.to_string_lossy().into_owned();
    for suffix in ["_icon", "_preview", "_thumb", ""] {
        for ext in IMAGE_EXTENSIONS {
            let candidate = parent.join(format!("{stem}{suffix}.{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    for name in ["icon.png", "icon.bmp", "preview.png", "preview.bmp"] {
        let candidate = parent.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    for ext in IMAGE_EXTENSIONS {
        for name in [
            format!("{stem}.{ext}"),
            format!("{stem}_icon.{ext}"),
            format!("{stem}_preview.{ext}"),
        ] {
            if let Some(path) = resources.res_file(&name) {
                return Some(path);
            }
        }
    }
    None
}

/// Choose a preview bitmap for a model:
/// 1. explicit [`ModelViewerOptions::preview_file`] (if supplied, missing means
///    no preview);
/// 2. the model file itself when it is an image, or a sibling
///    `*_icon` / `*_preview` / `*_thumb` / same-stem image (`png/bmp/jpg/jpeg/dds`);
/// 3. the same names in `res/`;
/// 4. the generic shipped [`GENERIC_PREVIEW_FALLBACK`] (`back_factory.bmp`).
pub fn find_preview_file(
    resources: &Resources,
    model_file: Option<&Path>,
    preview_file: Option<&Path>,
    app_dir: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(explicit) = preview_file {
        let resolved = if explicit.is_absolute() {
            explicit.to_path_buf()
        } else if let Some(base) = app_dir {
            base.join(explicit)
        } else {
            explicit.to_path_buf()
        };
        return resolved.is_file().then_some(resolved);
    }
    if let Some(model) = model_file
        && let Some(found) = existing_preview_candidates(resources, model)
    {
        return Some(found);
    }
    resources.res_file(GENERIC_PREVIEW_FALLBACK)
}

// ---------------------------------------------------------------------------
// Native viewer
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn spec(
    instance: &'static str,
    var: &'static str,
    kind: Kind,
    text_en: &'static str,
    text_de: &'static str,
    rect: Rect,
    style_value: i32,
    image: &'static str,
    font: FontSpec,
    fg: i32,
    bg: i32,
) -> ControlSpec {
    ControlSpec {
        instance,
        line: MODELVIEWER_SOURCE_LINE,
        function: MODELVIEWER_FUNCTION,
        kind,
        var,
        text_key: "",
        text_en,
        text_de,
        rect,
        style_value,
        style_expr: "",
        exstyle_value: -1,
        exstyle_expr: "",
        parent: "",
        image,
        images: &[],
        dynamic_image: false,
        tooltip_key: "",
        tooltip_en: "",
        tooltip_de: "",
        font,
        fg,
        bg,
        visible: true,
        enabled: true,
        checked: false,
        condition: Condition::None,
        init_kinds: &[],
        init_lines: &[],
    }
}

fn viewer_specs(layout: &ModelViewerLayout) -> Vec<ControlSpec> {
    let label_font = FontSpec::new(10.0, 400, BOOKMAN);
    let value_font = FontSpec::new(10.0, 400, BOOKMAN);
    let bold_font = FontSpec::new(10.0, 800, BOOKMAN);
    let small_font = FontSpec::new(8.5, 400, BOOKMAN);
    vec![
        spec(
            "MV-I0001",
            "$MV_ICON",
            Kind::Pic,
            "",
            "",
            layout.icon,
            -1,
            MODELVIEW_BUTTON,
            FontSpec::new(8.5, 400, "MS Shell Dlg"),
            -1,
            -3,
        ),
        spec(
            "MV-I0002",
            "$MV_TITLE",
            Kind::Label,
            WINDOW_TITLE_EN,
            WINDOW_TITLE_DE,
            layout.title,
            -1,
            "",
            FontSpec::new(16.0, 800, BOOKMAN),
            COL_YELLOW as i32,
            -2,
        ),
        spec(
            "MV-I0003",
            "$MV_MODEL_LABEL",
            Kind::Label,
            "Model:",
            "Modell:",
            layout.model_label,
            -1,
            "",
            label_font,
            -1,
            -2,
        ),
        spec(
            "MV-I0004",
            "$MV_NAME",
            Kind::Label,
            "",
            "",
            layout.model_value,
            -1,
            "",
            bold_font,
            -1,
            -2,
        ),
        spec(
            "MV-I0005",
            "$MV_GUID_LABEL",
            Kind::Label,
            "GUID:",
            "GUID:",
            layout.guid_label,
            -1,
            "",
            label_font,
            -1,
            -2,
        ),
        spec(
            "MV-I0006",
            "$MV_GUID",
            Kind::Label,
            "",
            "",
            layout.guid_value,
            -1,
            "",
            value_font,
            -1,
            -2,
        ),
        spec(
            "MV-I0007",
            "$MV_REGION_LABEL",
            Kind::Label,
            "Region:",
            "Region:",
            layout.region_label,
            -1,
            "",
            label_font,
            -1,
            -2,
        ),
        spec(
            "MV-I0008",
            "$MV_REGION",
            Kind::Label,
            "",
            "",
            layout.region_value,
            -1,
            "",
            value_font,
            -1,
            -2,
        ),
        spec(
            "MV-I0009",
            "$MV_FILE_LABEL",
            Kind::Label,
            "Model file:",
            "Modelldatei:",
            layout.file_label,
            -1,
            "",
            label_font,
            -1,
            -2,
        ),
        spec(
            "MV-I0010",
            "$MV_FILE",
            Kind::Input,
            "",
            "",
            layout.file_value,
            0x0000_0880, // ES_AUTOHSCROLL | ES_READONLY
            "",
            value_font,
            -1,
            -3,
        ),
        spec(
            "MV-I0011",
            "$MV_PREVIEW",
            Kind::Pic,
            "",
            "",
            layout.preview,
            -1,
            "",
            FontSpec::new(8.5, 400, "MS Shell Dlg"),
            -1,
            -3,
        ),
        spec(
            "MV-I0012",
            "$MV_PLACEHOLDER",
            Kind::Label,
            PLACEHOLDER_EN,
            PLACEHOLDER_DE,
            layout.placeholder,
            -1,
            "",
            label_font,
            -1,
            -2,
        ),
        spec(
            "MV-I0013",
            "$MV_STATUS",
            Kind::Label,
            "",
            "",
            layout.status,
            -1,
            "",
            small_font,
            -1,
            -2,
        ),
        spec(
            "MV-I0014",
            "$MV_DETAILS",
            Kind::Label,
            "In-process 2D preview (external ModelView.exe is not used)",
            "Prozessinterne 2D-Vorschau (externer ModelView.exe wird nicht verwendet)",
            layout.details,
            -1,
            "",
            small_font,
            -1,
            -2,
        ),
        spec(
            "MV-I0015",
            "$BTCLOSE",
            Kind::Button,
            "Close",
            "Schließen",
            layout.close,
            -1,
            "",
            label_font,
            -1,
            -3,
        ),
    ]
}

fn sanitized_size(size: Option<(i32, i32)>) -> (i32, i32) {
    let (width, height) = size.unwrap_or((DEFAULT_WIDTH, DEFAULT_HEIGHT));
    (width.max(MIN_WIDTH), height.max(MIN_HEIGHT))
}

fn outer_size(client_width: i32, client_height: i32) -> (i32, i32) {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: client_width,
        bottom: client_height,
    };
    unsafe {
        AdjustWindowRectEx(&mut rect, WINDOW_STYLE, 0, 0);
    }
    (
        (rect.right - rect.left).max(client_width),
        (rect.bottom - rect.top).max(client_height),
    )
}

fn create_viewer_form(
    resources: &Resources,
    options: &ModelViewerOptions,
    title: &str,
) -> Result<NativeForm, String> {
    let (width, height) = sanitized_size(options.size);
    let layout = viewer_layout(width, height);
    let specs: &'static [ControlSpec] = Box::leak(viewer_specs(&layout).into_boxed_slice());
    let (outer_w, outer_h) = outer_size(layout.width, layout.height);
    let window = WindowSpec {
        title: leak(title.to_owned()),
        width: outer_w,
        height: outer_h,
        style: WINDOW_STYLE,
        exstyle: 0,
        color_key: 0,
        background: COL_BACKCOLOR,
        function: MODELVIEWER_FUNCTION,
        source_line: MODELVIEWER_SOURCE_LINE,
    };
    let live_parent = options
        .parent
        .filter(|parent| !parent.is_null() && unsafe { IsWindow(*parent) } != 0);
    let owner_offset = live_parent.map(|_| ((1600 - outer_w) / 2, (692 - outer_h) / 2));
    NativeForm::create(
        &window,
        specs,
        &[],
        resources,
        options.lang,
        CreateOptions {
            position: options.position,
            owner: live_parent,
            manual_guid: false,
            hidden: true,
            initial_text: &[],
            owner_offset,
        },
    )
}

fn resize_rgba(image: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    if width == 0 || height == 0 {
        return RgbaImage::new(1, 1);
    }
    if image.width() == width && image.height() == height {
        return image.clone();
    }
    image::imageops::resize(
        image,
        width,
        height,
        image::imageops::FilterType::CatmullRom,
    )
}

fn fit_rgba(image: &RgbaImage, max_width: u32, max_height: u32) -> RgbaImage {
    if image.width() == 0 || image.height() == 0 {
        return RgbaImage::new(1, 1);
    }
    let max_width = max_width.max(1);
    let max_height = max_height.max(1);
    let scale =
        (max_width as f32 / image.width() as f32).min(max_height as f32 / image.height() as f32);
    let width = ((image.width() as f32 * scale).round() as u32).clamp(1, max_width);
    let height = ((image.height() as f32 * scale).round() as u32).clamp(1, max_height);
    resize_rgba(image, width, height)
}

fn create_hbitmap(image: &RgbaImage) -> Option<HBITMAP> {
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return None;
    }
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return None;
        }
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(
            screen,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        if bitmap.is_null() || bits.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen);
            return None;
        }
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (width * height * 4) as usize);
        for (index, pixel) in image.pixels().enumerate() {
            let [r, g, b, a] = pixel.0;
            dst[index * 4] = b;
            dst[index * 4 + 1] = g;
            dst[index * 4 + 2] = r;
            dst[index * 4 + 3] = a;
        }
        ReleaseDC(std::ptr::null_mut(), screen);
        Some(bitmap)
    }
}

fn set_static_bitmap(hwnd: HWND, bitmap: HBITMAP, previous: isize) -> isize {
    let old = unsafe { SendMessageW(hwnd, STM_SETIMAGE, 0, bitmap as isize) };
    if old != 0 && old != previous && old != bitmap as isize {
        unsafe {
            DeleteObject(old as *mut c_void);
        }
    }
    bitmap as isize
}

/// Native non-blocking in-process model viewer window.
pub struct ModelViewer {
    /// Live native window.
    pub form: NativeForm,
    /// UI language used for captions.
    pub lang: Lang,
    /// Current options (model metadata, size, position, owner).
    pub options: ModelViewerOptions,
    /// Window title (also shown in `$MV_TITLE`).
    pub title: String,
    /// Resolved display name.
    pub model_name: String,
    /// Current model GUID (`$IMODELGUID`).
    pub model_guid: String,
    /// Resolved model file path (`$MODELFILE`).
    pub model_file: Option<PathBuf>,
    /// Optional region text (caller-provided `MODGETREGION`).
    pub region: Option<String>,
    /// Preview bitmap chosen for the current model.
    pub preview_path: Option<PathBuf>,
    /// A preview bitmap is currently shown on `$MV_PREVIEW`.
    pub preview_loaded: bool,
    /// The preview is the generic `back_factory.bmp` fallback.
    pub preview_fallback: bool,
    /// The resolved model file exists on disk.
    pub model_found: bool,
    /// Honest in-window notice (missing model file / unreadable preview).
    pub notice: Option<String>,
    /// Esc / Close / `$BTCLOSE` closed the viewer.
    pub closed: bool,
    preview_bitmap: isize,
}

impl ModelViewer {
    /// Open the native viewer (see [`open_model_viewer`]).
    pub fn open(
        resources: &Resources,
        options: &ModelViewerOptions,
    ) -> Result<Option<Self>, String> {
        open_model_viewer(resources, options)
    }

    /// Window handle.
    pub fn hwnd(&self) -> HWND {
        self.form.hwnd
    }

    /// Whether the window is currently visible.
    pub fn is_visible(&self) -> bool {
        !self.closed && self.form.is_visible()
    }

    /// Whether the viewer was closed by Esc / Close / [`Self::close`].
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// `$BTMODELVIEW` image for this viewer's active state.
    pub fn button_image(&self) -> &'static str {
        model_viewer_button_image(!self.closed)
    }

    /// Hide the viewer and mark it closed (source `$FORCE = 1` toggle off).
    pub fn close(&mut self) {
        if self.closed {
            return;
        }
        self.form.hide();
        self.closed = true;
    }

    /// Replace the shown model (updates labels and preview in place).
    pub fn set_model(&mut self, resources: &Resources, options: &ModelViewerOptions) {
        self.options.model_file = options.model_file.clone();
        self.options.model_guid = options.model_guid.clone();
        self.options.model_name = options.model_name.clone();
        self.options.region = options.region.clone();
        self.options.preview_file = options.preview_file.clone();
        self.options.app_dir = options.app_dir.clone();
        self.options.work_root = options.work_root.clone();
        self.options.prefer_mods = options.prefer_mods;
        self.refresh(resources);
    }

    /// Rebuild the native form in another language preserving model data and
    /// the current client size/position.
    pub fn set_language(&mut self, resources: &Resources, lang: Lang) -> Result<(), String> {
        if lang == self.lang {
            return Ok(());
        }
        let title = self
            .options
            .title
            .clone()
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| viewer_title(lang).to_owned());
        self.options.lang = lang;
        let new_form = create_viewer_form(resources, &self.options, &title)?;
        let old_form = std::mem::replace(&mut self.form, new_form);
        let old_bitmap = self.preview_bitmap;
        self.lang = lang;
        self.title = title;
        self.preview_bitmap = 0;
        drop(old_form);
        if old_bitmap != 0 {
            unsafe {
                DeleteObject(old_bitmap as *mut c_void);
            }
        }
        self.refresh(resources);
        self.form.show();
        Ok(())
    }

    /// Process a UI event; Esc, `WM_CLOSE` and `$BTCLOSE` close the viewer.
    /// Returns `true` when closed.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.closed {
            return true;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } | UiEvent::Destroyed { window } if window == hwnd => {
                self.close();
                true
            }
            UiEvent::Key { vk, .. } if vk == VK_ESCAPE => {
                self.close();
                true
            }
            UiEvent::Command { window, id, code }
                if window == hwnd
                    && code == BN_CLICKED
                    && self.form.var_by_control_id(id) == Some("$BTCLOSE") =>
            {
                self.close();
                true
            }
            _ => false,
        }
    }

    fn refresh(&mut self, resources: &Resources) {
        let texts = resources.load_texts(self.lang).unwrap_or_default();
        let resolved = resolve_model_source(resources, &self.options);
        self.model_file = resolved.file;
        self.model_guid = self.options.model_guid.trim().to_owned();
        self.model_found = self.model_file.as_ref().is_some_and(|path| path.is_file());
        self.model_name = self.resolve_name(&texts, resolved.fallback_name.as_deref());
        self.region = self
            .options
            .region
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let preview = find_preview_file(
            resources,
            self.model_file.as_deref(),
            self.options.preview_file.as_deref(),
            self.options.app_dir.as_deref(),
        );
        self.preview_fallback = preview.as_deref().is_some_and(|path| {
            resources.res_file(GENERIC_PREVIEW_FALLBACK).as_deref() == Some(path)
        });
        self.preview_path = preview.clone();
        self.preview_loaded = false;
        self.notice = None;
        if let Some(path) = &preview {
            match decode_image(path) {
                Ok(image) => {
                    let (width, height) = sanitized_size(self.options.size);
                    let layout = viewer_layout(width, height);
                    let fitted = fit_rgba(&image, layout.preview.w as u32, layout.preview.h as u32);
                    if let Some(bitmap) = create_hbitmap(&fitted)
                        && let Some(hwnd) = self.form.hwnd_by_var("$MV_PREVIEW")
                    {
                        self.preview_bitmap = set_static_bitmap(hwnd, bitmap, self.preview_bitmap);
                        self.preview_loaded = true;
                    } else {
                        self.notice = Some(
                            localized(
                                self.lang,
                                "Preview bitmap could not be created",
                                "Vorschaubitmap konnte nicht erstellt werden",
                            )
                            .to_owned(),
                        );
                    }
                }
                Err(error) => {
                    self.notice = Some(format!(
                        "{}: {error}",
                        localized(
                            self.lang,
                            "Preview could not be loaded",
                            "Vorschau konnte nicht geladen werden"
                        )
                    ));
                }
            }
        }
        if !self.model_found {
            let message = if let Some(path) = &self.model_file {
                format!(
                    "{}: {}",
                    localized(
                        self.lang,
                        "Model file not found",
                        "Modelldatei nicht gefunden"
                    ),
                    path.display()
                )
            } else {
                localized(
                    self.lang,
                    "No model file resolved",
                    "Keine Modelldatei gefunden",
                )
                .to_owned()
            };
            self.notice = Some(match self.notice.take() {
                Some(previous) => format!("{message}; {previous}"),
                None => message,
            });
        }

        let file_text = self
            .model_file
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| {
                localized(
                    self.lang,
                    "No model file resolved",
                    "Keine Modelldatei gefunden",
                )
                .to_owned()
            });
        let status = if let Some(notice) = &self.notice {
            notice.clone()
        } else if self.preview_loaded {
            if self.preview_fallback {
                localized(
                    self.lang,
                    "2D preview: generic fallback (back_factory.bmp)",
                    "2D-Vorschau: generischer Ersatz (back_factory.bmp)",
                )
                .to_owned()
            } else {
                let name = self
                    .preview_path
                    .as_ref()
                    .and_then(|path| path.file_name())
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                match self.lang {
                    Lang::English => format!("2D preview: {name}"),
                    Lang::German => format!("2D-Vorschau: {name}"),
                }
            }
        } else {
            localized(self.lang, PLACEHOLDER_EN, PLACEHOLDER_DE).to_owned()
        };
        let placeholder = localized(self.lang, PLACEHOLDER_EN, PLACEHOLDER_DE);
        self.form.set_text("$MV_TITLE", &self.title);
        self.form.set_text("$MV_NAME", &self.model_name);
        self.form.set_text(
            "$MV_GUID",
            if self.model_guid.is_empty() {
                "-"
            } else {
                &self.model_guid
            },
        );
        self.form
            .set_text("$MV_REGION", self.region.as_deref().unwrap_or("-"));
        self.form.set_text("$MV_FILE", &file_text);
        self.form.set_text("$MV_PLACEHOLDER", placeholder);
        self.form
            .set_visible_var("$MV_PLACEHOLDER", !self.preview_loaded);
        self.form.set_text("$MV_STATUS", &status);
        let tooltip = format!(
            "{}\r\nGUID: {}\r\n{}\r\n{}",
            self.model_name,
            if self.model_guid.is_empty() {
                "-"
            } else {
                &self.model_guid
            },
            file_text,
            status
        );
        self.form.ensure_tip("$MV_PREVIEW", &tooltip);
    }

    fn resolve_name(&self, texts: &GameTexts, wrapper_name: Option<&str>) -> String {
        if let Some(name) = self
            .options
            .model_name
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            return name.to_owned();
        }
        if !self.model_guid.is_empty() && texts.contains(&self.model_guid) {
            return texts.text_for_id(&self.model_guid);
        }
        if let Some(name) = wrapper_name
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            return name.to_owned();
        }
        if let Some(file) = &self.model_file
            && let Some(stem) = file.file_stem()
        {
            return stem.to_string_lossy().into_owned();
        }
        if !self.model_guid.is_empty() {
            return self.model_guid.clone();
        }
        localized(self.lang, "No model selected", "Kein Modell ausgewählt").to_owned()
    }
}

/// Open the native in-process model viewer. Returns `Ok(None)` when
/// `options.enabled` is false. Missing model files / unavailable previews do
/// not fail the call: the window opens with an honest notice/placeholder (see
/// module deviations 1–4).
pub fn open_model_viewer(
    resources: &Resources,
    options: &ModelViewerOptions,
) -> Result<Option<ModelViewer>, String> {
    if !options.enabled {
        return Ok(None);
    }
    let title = options
        .title
        .clone()
        .filter(|title| !title.trim().is_empty())
        .unwrap_or_else(|| viewer_title(options.lang).to_owned());
    let form = create_viewer_form(resources, options, &title)?;
    let mut viewer = ModelViewer {
        form,
        lang: options.lang,
        options: options.clone(),
        title,
        model_name: String::new(),
        model_guid: String::new(),
        model_file: None,
        region: None,
        preview_path: None,
        preview_loaded: false,
        preview_fallback: false,
        model_found: false,
        notice: None,
        closed: false,
        preview_bitmap: 0,
    };
    viewer.refresh(resources);
    viewer.form.show();
    Ok(Some(viewer))
}

// ---------------------------------------------------------------------------
// `GETMODEL` chooser (`QUICKLOAD("", "#_lModels", 1, 0, ...)`)
// ---------------------------------------------------------------------------

/// Non-blocking native model chooser backing [`choose_model`].
pub struct ModelChooser {
    /// Real QUICKLOAD dialog filtered to `#_lModels` in GUID-return mode.
    pub quickload: QuickLoad,
    /// UI language.
    pub lang: Lang,
    resources: Resources,
    texts: GameTexts,
    /// Chooser finished (accepted or cancelled).
    pub done: bool,
    /// Chooser accepted (model result available).
    pub accepted: bool,
    /// Selected model GUID (`QUICKLOAD` mode 0 result).
    pub result: Option<String>,
}

impl ModelChooser {
    /// Open the native chooser with `#_lModels`, tag 1, mode 0 (`GETMODEL`,
    /// 72576–72581). `initial` optionally preselects a GUID/name row.
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        initial: Option<&str>,
    ) -> Result<Self, String> {
        let texts = resources.load_texts(lang).unwrap_or_default();
        let quickload = QuickLoad::open(
            parent,
            lang,
            "#_lModels",
            1,
            0,
            &translate(lang, "Choose a model"),
            resources,
            resources.editor_files.as_deref(),
            None,
            &texts,
        )?;
        let mut chooser = Self {
            done: quickload.done,
            accepted: quickload.accepted,
            result: quickload.result.as_ref().map(|result| result.text.clone()),
            quickload,
            lang,
            resources: resources.clone(),
            texts,
        };
        if let Some(initial) = initial.map(str::trim).filter(|value| !value.is_empty())
            && let Some(index) =
                chooser.quickload.items.iter().position(|item| {
                    item.guid == initial || item.name.eq_ignore_ascii_case(initial)
                })
        {
            chooser.select(index);
        }
        Ok(chooser)
    }

    /// Rows currently shown by the QuickLoad dialog.
    pub fn entries(&self) -> &[QuickLoadItem] {
        &self.quickload.items
    }

    /// Current selected GUID.
    pub fn selected_model(&self) -> Option<&str> {
        self.quickload.selected_guid.as_deref()
    }

    /// Accepted result GUID (`None` until accepted).
    pub fn result(&self) -> Option<&str> {
        self.result.as_deref()
    }

    /// Whether the chooser has finished.
    pub fn is_done(&self) -> bool {
        self.done
    }

    /// Select a row by index (updates `selected_guid`).
    pub fn select(&mut self, row: usize) -> bool {
        let Some(item) = self.quickload.items.get(row) else {
            return false;
        };
        let guid = item.guid.clone();
        self.quickload.form.listview_select("$QPICKLIST1", row);
        self.quickload.selected_guid = Some(guid);
        true
    }

    /// Accept the current row (Enter / OK).
    pub fn accept(&mut self) -> bool {
        if self.done {
            return true;
        }
        let window = self.quickload.form.hwnd as isize;
        self.handle_event(UiEvent::Key {
            vk: 0x0D,
            ctrl: false,
            window,
        })
    }

    /// Cancel the chooser (`CANCEL` / Esc with empty search).
    pub fn cancel(&mut self) -> bool {
        if self.done {
            return true;
        }
        let window = self.quickload.form.hwnd as isize;
        if let Some(id) = self.quickload.form.control_id_for_var("$CANCEL") {
            self.handle_event(UiEvent::Command {
                window,
                id,
                code: BN_CLICKED,
            })
        } else {
            self.done = true;
            self.accepted = false;
            true
        }
    }

    /// Feed one UI event into the QUICKLOAD dialog. Returns `true` when the
    /// chooser has finished (including events after it finished).
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.done {
            return true;
        }
        let env = QuickLoadEnv {
            resources: &self.resources,
            loaded: None,
            texts: &self.texts,
        };
        let finished = self.quickload.handle_event(event, &env);
        self.done = self.quickload.done;
        self.accepted = self.quickload.accepted;
        self.result = self
            .quickload
            .result
            .as_ref()
            .map(|result| result.text.clone());
        finished
    }
}

/// Blocking [`choose_model`] with a test/embedding hook invoked after the
/// chooser opens (before pumping events).
pub fn choose_model_with_hook<F>(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    initial: Option<&str>,
    hook: F,
) -> Option<String>
where
    F: FnOnce(&mut ModelChooser),
{
    let mut chooser = ModelChooser::open(parent, lang, resources, initial).ok()?;
    hook(&mut chooser);
    let parent_live = !parent.is_null() && unsafe { IsWindow(parent) } != 0;
    if parent_live {
        unsafe {
            EnableWindow(parent, 0);
        }
    }
    let mut parent_close = false;
    while !chooser.is_done() && chooser.quickload.form.is_alive() {
        if !pump_messages(15) {
            break;
        }
        for event in drain_events() {
            if parent_live
                && matches!(event, UiEvent::Close { window } if window == parent as isize)
            {
                parent_close = true;
                chooser.cancel();
                break;
            }
            if chooser.handle_event(event) {
                break;
            }
        }
    }
    let result = if chooser.accepted {
        chooser.result().map(str::to_owned)
    } else {
        None
    };
    drop(chooser);
    if parent_live {
        unsafe {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
            if parent_close {
                PostMessageW(parent, WM_CLOSE, 0, 0);
            }
        }
    }
    result
}

/// `GETMODEL()` (72576–72581): blocking native model chooser over the shipped
/// `EditorFiles/_lModels*` caches. Returns the chosen model GUID or `None` on
/// cancel/close.
pub fn choose_model(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    initial: Option<&str>,
) -> Option<String> {
    choose_model_with_hook(parent, lang, resources, initial, |_| {})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_respects_minimum_size_and_keeps_preview_inside() {
        let layout = viewer_layout(100, 100);
        assert_eq!(layout.width, MIN_WIDTH);
        assert_eq!(layout.height, MIN_HEIGHT);
        assert!(layout.preview.w > 0 && layout.preview.h > 0);
        assert_eq!(layout.placeholder, layout.preview);
        assert!(layout.preview.x + layout.preview.w <= layout.width);
        assert!(layout.preview.y + layout.preview.h < layout.status.y);
        assert!(layout.details.x + layout.details.w < layout.close.x);
    }

    #[test]
    fn toggle_images_match_source_bitmaps() {
        assert_eq!(model_viewer_button_image(true), "bt_modelview.bmp");
        assert_eq!(model_viewer_button_image(false), "bt_modelview_d.bmp");
    }
}
