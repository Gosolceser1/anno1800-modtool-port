//! Model Viewer (`SETNEXTMODEL` 76595–76606, `TOGGLEMODELVIEWER` 76607–76609,
//! `MODELVIEWER` 76610–76643). The original starts `bin\ModelView.exe`; here
//! the same window belongs to the program: one for all editors, it stays open
//! when the editor changes and always shows the model of the last object.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::Once;

use modtool_formats::model::{Mesh, Scene};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CLEARTYPE_QUALITY, COLOR_WINDOW, CreateFontW, CreateSolidBrush, DT_NOPREFIX,
    DT_SINGLELINE, DeleteObject, DrawTextW, EndPaint, FW_BOLD, FW_NORMAL, FillRect, GetDC, HDC,
    InvalidateRect, PAINTSTRUCT, SelectObject, SetBkMode, SetTextColor, TRANSPARENT, ValidateRect,
};
use windows_sys::Win32::Graphics::OpenGL::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemServices::{MK_LBUTTON, MK_MBUTTON, MK_RBUTTON};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::data::texts::GameTexts;
use crate::program::resources::Resources;
use crate::ui::form::{Kind, Lang, translate};
use crate::ui::native::{NativeForm, message_box, wide};
use crate::ui::pictures::{Picture, draw_on};

const TITLE: &str = "ModelViewer";
/// Height of the bar with the name of the object.
const BAR: i32 = 48;
const BAR_COLOR: u32 = 0x00A7_CFDB;
/// Half the edge of the ground and of the sky.
const EDGE: i32 = 20;
const SCENE_LOADED: u32 = WM_APP + 1;

const RESET: usize = 100;
const TOP_VIEW: usize = 101;
const ABOUT: usize = 102;
const EXIT: usize = 103;

/// What `MODGETMODEL` and `MODGETREGION` say about an object, and its name.
#[derive(Debug, Default, Clone, PartialEq)]
struct Subject {
    file: PathBuf,
    name: String,
    region: String,
    /// Ships stand on water.
    water: bool,
}

/// Camera, changed with the mouse.
struct View {
    angle: (f32, f32),
    shift: (f32, f32),
    zoom: f32,
}

const START_VIEW: View = View {
    angle: (35.0, 35.0),
    shift: (0.0, 0.0),
    zoom: -8.0,
};

/// A picture button that shows whether the viewer is open.
struct Button {
    control: HWND,
    files: [Option<PathBuf>; 2],
    shown: Option<Picture>,
}

struct Viewer {
    window: HWND,
    canvas: HWND,
    lang: Lang,
    subject: Subject,
    /// Ground picture of the last known region.
    ground: usize,
    scene: Scene,
    /// Number of the last model asked for; older ones that arrive are dropped.
    request: u32,
    loading: bool,
    view: View,
    mouse: (i32, i32),
    gl: Option<Gl>,
    res: Vec<Option<PathBuf>>,
    legend: Option<image::RgbaImage>,
}

thread_local! {
    static VIEWER: RefCell<Option<Viewer>> = const { RefCell::new(None) };
    static BUTTONS: RefCell<Vec<Button>> = const { RefCell::new(Vec::new()) };
}

fn window() -> Option<HWND> {
    VIEWER.with_borrow(|viewer| viewer.as_ref().map(|viewer| viewer.window))
}

/// `$TTHREAD.active`.
pub fn is_open() -> bool {
    window().is_some()
}

/// `TOGGLEMODELVIEWER` (76607): open the viewer for an object or close it.
/// `mode` is the number of the editor or QuickLoad category.
pub fn toggle(lang: Lang, resources: &Resources, texts: &GameTexts, guid: &str, mode: usize) {
    if is_open() {
        close();
    } else if open(lang, resources) {
        show_object(resources, texts, guid, mode);
        update_buttons();
    }
}

/// `SETNEXTMODEL` (76595): the open viewer shows another object.
pub fn show_object(resources: &Resources, texts: &GameTexts, guid: &str, mode: usize) {
    let Some(window) = window() else {
        return;
    };
    let modgraphics = crate::windows::icon_ui::modgraphics_dir(resources);
    let (model, region) = model_and_region(resources, guid).unwrap_or_default();
    let subject = Subject {
        file: match model.as_str() {
            "" => PathBuf::new(),
            model => modgraphics.join(model.replace('/', "\\")),
        },
        name: texts.text_for_id(guid.trim()),
        region,
        water: mode == 5,
    };
    let request = VIEWER.with_borrow_mut(|viewer| {
        let viewer = viewer.as_mut()?;
        let regions = ["Moderate", "Colony01", "Arctic", "Africa"];
        if let Some(ground) = (regions.iter()).position(|name| subject.region.contains(name)) {
            viewer.ground = ground;
        }
        let changed = viewer.subject.file != subject.file;
        viewer.subject = subject;
        changed.then(|| {
            viewer.request += 1;
            viewer.loading = true;
            viewer.set_scene(Scene::default());
            (viewer.request, viewer.subject.file.clone())
        })
    });
    redraw();
    let Some((request, file)) = request else {
        return;
    };
    let window = window as isize;
    std::thread::spawn(move || {
        let scene = Box::into_raw(Box::new(Scene::load(
            &file,
            &modgraphics,
            &crate::program::game_models::fetch,
        )));
        let sent = unsafe {
            PostMessageW(
                window as HWND,
                SCENE_LOADED,
                request as usize,
                scene as isize,
            )
        };
        if sent == 0 {
            drop(unsafe { Box::from_raw(scene) });
        }
    });
}

/// `MODGETMODEL` (76572) and `MODGETREGION` (43978) of the object's file.
fn model_and_region(resources: &Resources, guid: &str) -> Option<(String, String)> {
    let folder = resources.editor_files.as_deref()?;
    let file = crate::data::load_helpers::object_file(folder, guid.trim(), false)?;
    let bytes = std::fs::read(file).ok()?;
    let document = modtool_core::Document::parse_bytes(&bytes).ok()?;
    let value = |path| {
        let values = modtool_features::research::xml_select_values(&document, path).ok()??;
        values.into_iter().next()
    };
    let region = value("//Values/Building/AssociatedRegions")
        .or_else(|| value("//Values/Product/AssociatedRegion"));
    Some((
        value("//Object/Variations/Item/Filename").unwrap_or_default(),
        region.unwrap_or_default(),
    ))
}

/// `_MAINLOOP` (43288–43303): hidden in the Item and Product editor.
pub fn set_visible(visible: bool) {
    if let Some(window) = window() {
        let show = if visible { SW_SHOWNA } else { SW_HIDE };
        unsafe { ShowWindow(window, show) };
    }
}

pub fn close() {
    let viewer = VIEWER.with_borrow_mut(Option::take);
    if let Some(viewer) = viewer {
        let window = viewer.window;
        drop(viewer);
        unsafe { DestroyWindow(window) };
        update_buttons();
    }
}

/// The picture of this button follows the viewer from now on.
pub fn bind_button(form: &NativeForm, var: &str, resources: &Resources) {
    if let Some(control) = form.hwnd_by_var(var) {
        let files = ["bt_modelview_d.bmp", "bt_modelview.bmp"].map(|file| resources.res_file(file));
        BUTTONS.with_borrow_mut(|buttons| {
            buttons.push(Button {
                control,
                files,
                shown: None,
            });
        });
        update_buttons();
    }
}

fn update_buttons() {
    let open = usize::from(is_open());
    BUTTONS.with_borrow_mut(|buttons| {
        buttons.retain(|button| unsafe { IsWindow(button.control) } != 0);
        for button in buttons {
            let file = button.files[open].as_deref();
            if let Some(image) =
                file.and_then(|file| crate::windows::icon_ui::decode_image(file).ok())
            {
                let picture = Picture::new(&image);
                button.shown = picture.map(|picture| picture.show(button.control, Kind::Button));
            }
        }
    });
}

// The window -----------------------------------------------------------------

fn open(lang: Lang, resources: &Resources) -> bool {
    static CLASSES: Once = Once::new();
    let (frame_class, canvas_class) = (wide("ModToolModelViewer"), wide("ModToolModelCanvas"));
    let instance = unsafe { GetModuleHandleW(null()) };
    CLASSES.call_once(|| unsafe {
        let mut class: WNDCLASSW = std::mem::zeroed();
        class.hInstance = instance;
        class.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        class.style = CS_DBLCLKS;
        class.lpfnWndProc = Some(frame_proc);
        class.lpszClassName = frame_class.as_ptr();
        class.hbrBackground = (COLOR_WINDOW + 1) as _;
        RegisterClassW(&class);
        class.style = CS_OWNDC;
        class.lpfnWndProc = Some(canvas_proc);
        class.lpszClassName = canvas_class.as_ptr();
        class.hbrBackground = null_mut();
        RegisterClassW(&class);
    });
    let title = wide(TITLE);
    // The size and place of ModelView.exe; topmost like WinSetOnTop (76641).
    let (window, canvas) = unsafe {
        let window = CreateWindowExW(
            WS_EX_TOPMOST,
            frame_class.as_ptr(),
            title.as_ptr(),
            WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_CLIPCHILDREN,
            800,
            400,
            600,
            600,
            null_mut(),
            menu(),
            instance,
            null(),
        );
        let canvas = CreateWindowExW(
            0,
            canvas_class.as_ptr(),
            null(),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            100,
            100,
            window,
            null_mut(),
            instance,
            null(),
        );
        (window, canvas)
    };
    if window.is_null() || canvas.is_null() {
        return false;
    }
    let icon = resources
        .modtool_dir
        .as_ref()
        .map(|dir| dir.join("bin").join("ModelView.ico"));
    if let Some(icon) = icon {
        let icon = wide(&icon.to_string_lossy());
        unsafe {
            let icon = LoadImageW(null_mut(), icon.as_ptr(), IMAGE_ICON, 0, 0, LR_LOADFROMFILE);
            SendMessageW(window, WM_SETICON, ICON_SMALL as usize, icon as isize);
        }
    }
    let legend = resources.res_file("legende2.bmp");
    let viewer = Viewer {
        window,
        canvas,
        lang,
        subject: Subject::default(),
        ground: 0,
        scene: Scene::default(),
        request: 0,
        loading: false,
        view: START_VIEW,
        mouse: (0, 0),
        gl: None,
        res: PICTURES
            .iter()
            .map(|file| resources.res_file(file))
            .collect(),
        legend: legend.and_then(|file| crate::windows::icon_ui::decode_image(&file).ok()),
    };
    VIEWER.set(Some(viewer));
    // Usable while a dialog of an editor is open.
    crate::ui::native::handle_events(window, |_| {});
    unsafe {
        layout(window);
        SetTimer(window, 1, 50, None);
        ShowWindow(window, SW_SHOWNA);
    }
    true
}

unsafe fn menu() -> HMENU {
    unsafe {
        let (bar, menu) = (CreateMenu(), CreatePopupMenu());
        let items = [
            (RESET, "Reset"),
            (TOP_VIEW, "Top view"),
            (ABOUT, "About"),
            (0, ""),
            (EXIT, "Exit"),
        ];
        for (id, text) in items {
            let kind = if id == 0 { MF_SEPARATOR } else { MF_STRING };
            AppendMenuW(menu, kind, id, wide(text).as_ptr());
        }
        AppendMenuW(bar, MF_POPUP, menu as usize, wide("&Viewer").as_ptr());
        bar
    }
}

fn client_size(window: HWND) -> (i32, i32) {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetClientRect(window, &mut rect) };
    (rect.right, rect.bottom)
}

fn layout(window: HWND) {
    let canvas = VIEWER.with_borrow(|viewer| viewer.as_ref().map(|viewer| viewer.canvas));
    if let Some(canvas) = canvas {
        let (width, height) = client_size(window);
        unsafe {
            MoveWindow(canvas, 0, 0, width, (height - BAR).max(1), 1);
        }
        redraw();
    }
}

fn redraw() {
    if let Some(window) = window() {
        unsafe {
            InvalidateRect(window, null(), 0);
            VIEWER.with_borrow(|viewer| {
                if let Some(viewer) = viewer {
                    InvalidateRect(viewer.canvas, null(), 0);
                }
            });
        }
    }
}

fn change(change: impl FnOnce(&mut Viewer)) {
    VIEWER.with_borrow_mut(|viewer| viewer.as_mut().map(change));
    redraw();
}

fn point(l: LPARAM) -> (i32, i32) {
    (i32::from(l as i16), i32::from((l >> 16) as i16))
}

unsafe extern "system" fn frame_proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_SIZE => layout(window),
        WM_PAINT => {
            let mut paint: PAINTSTRUCT = unsafe { std::mem::zeroed() };
            let hdc = unsafe { BeginPaint(window, &mut paint) };
            VIEWER.with_borrow(|viewer| {
                if let Some(viewer) = viewer {
                    viewer.paint_bar(hdc);
                }
            });
            unsafe { EndPaint(window, &paint) };
        }
        WM_ERASEBKGND => return 1,
        WM_COMMAND => match w & 0xFFFF {
            RESET => change(|viewer| viewer.view = START_VIEW),
            TOP_VIEW => change(|viewer| {
                viewer.view.angle = (90.0, 90.0);
                viewer.view.shift = (0.0, 0.0);
            }),
            ABOUT => {
                let text = "ModTool ModelViewer\n\n2022 Pogobuckel\n\nBased on code by VonZeeple ";
                message_box(window, text, "About", MB_OK | MB_ICONINFORMATION);
            }
            EXIT => close(),
            _ => {}
        },
        // A double click on the legend turns or moves the model back.
        WM_LBUTTONDBLCLK => {
            let ((x, y), (width, height)) = (point(l), client_size(window));
            if y > height - BAR && y < height - 16 {
                if x > width - 110 && x < width - 56 {
                    change(|viewer| {
                        viewer.view.angle = START_VIEW.angle;
                        viewer.view.shift = START_VIEW.shift;
                    });
                } else if x > width - 56 {
                    change(|viewer| viewer.view.zoom = START_VIEW.zoom);
                }
            }
        }
        WM_MOUSEWHEEL => change(|viewer| {
            viewer.view.zoom += f32::from((w >> 16) as i16) * 0.01;
        }),
        // ModelView.exe asks the keyboard, so Esc closes it from every window.
        WM_TIMER => unsafe {
            let mut process = 0;
            GetWindowThreadProcessId(GetForegroundWindow(), &mut process);
            if process == GetCurrentProcessId() && GetAsyncKeyState(i32::from(VK_ESCAPE)) < 0 {
                close();
            }
        },
        WM_CLOSE => close(),
        SCENE_LOADED => {
            let scene = *unsafe { Box::from_raw(l as *mut Scene) };
            change(|viewer| {
                if viewer.request as usize == w {
                    viewer.loading = false;
                    viewer.set_scene(scene);
                }
            });
        }
        _ => return unsafe { DefWindowProcW(window, message, w, l) },
    }
    0
}

unsafe extern "system" fn canvas_proc(canvas: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_PAINT => {
            VIEWER.with_borrow_mut(|viewer| {
                if let Some(viewer) = viewer {
                    if let Some(gl) = viewer.draw_model() {
                        unsafe { SwapBuffers(gl.hdc) };
                    }
                }
            });
            unsafe { ValidateRect(canvas, null()) };
        }
        WM_ERASEBKGND => return 1,
        WM_MOUSEMOVE => {
            let (x, y) = point(l);
            let buttons = w as u32 & (MK_LBUTTON | MK_RBUTTON | MK_MBUTTON);
            VIEWER.with_borrow_mut(|viewer| {
                if let Some(viewer) = viewer {
                    let (dx, dy) = ((x - viewer.mouse.0) as f32, (y - viewer.mouse.1) as f32);
                    viewer.mouse = (x, y);
                    let view = &mut viewer.view;
                    if buttons & MK_RBUTTON != 0 {
                        view.shift.0 -= dx * 0.01;
                        view.shift.1 -= dy * 0.01;
                    } else if buttons != 0 {
                        view.angle.0 += dx;
                        view.angle.1 += dy;
                    }
                }
            });
            if buttons != 0 {
                redraw();
            }
        }
        _ => return unsafe { DefWindowProcW(canvas, message, w, l) },
    }
    0
}

impl Viewer {
    fn set_scene(&mut self, scene: Scene) {
        self.scene = scene;
        if let Some(gl) = &mut self.gl {
            gl.forget_model();
        }
    }

    /// Name and file of the object, and the legend of the mouse.
    fn paint_bar(&self, hdc: HDC) {
        let (width, height) = client_size(self.window);
        let bar = RECT {
            left: 0,
            top: height - BAR,
            right: width,
            bottom: height,
        };
        let file = if self.loading {
            translate(self.lang, "Loading...")
        } else {
            last_part(&self.subject.file, (width / 8 - 3).max(0) as usize)
        };
        unsafe {
            let brush = CreateSolidBrush(BAR_COLOR);
            FillRect(hdc, &bar, brush);
            DeleteObject(brush);
            SetBkMode(hdc, TRANSPARENT as i32);
            SetTextColor(hdc, 0);
        }
        let name = RECT {
            top: height - 46,
            ..bar
        };
        draw_text(hdc, &self.subject.name, name, "Arial", 28, FW_BOLD);
        let line = RECT {
            top: height - 17,
            ..bar
        };
        draw_text(hdc, &file, line, "Courier New", 14, FW_NORMAL);
        if let Some(legend) = &self.legend {
            let (w, h) = (legend.width() as i32, legend.height() as i32);
            draw_on(hdc, (width - w, height - 16 - h), legend);
        }
    }

    /// Draws into the hidden buffer of the canvas.
    fn draw_model(&mut self) -> Option<&Gl> {
        if self.gl.is_none() {
            self.gl = Gl::new(self.canvas, &self.res);
        }
        let gl = self.gl.as_mut()?;
        let ground = if self.subject.water {
            WATER
        } else {
            self.ground
        };
        unsafe { gl.draw(client_size(self.canvas), &self.view, &self.scene, ground) };
        Some(gl)
    }
}

/// What the viewer shows above its bar, for tests.
pub fn test_picture() -> Option<image::RgbaImage> {
    VIEWER.with_borrow_mut(|viewer| {
        let viewer = viewer.as_mut()?;
        let (width, height) = client_size(viewer.canvas);
        let mut image = image::RgbaImage::new(width as u32, height as u32);
        viewer.draw_model()?;
        let (format, pixels) = (GL_RGBA, image.as_mut_ptr().cast());
        unsafe { glReadPixels(0, 0, width, height, format, GL_UNSIGNED_BYTE, pixels) };
        Some(image::imageops::flip_vertical(&image))
    })
}

/// The end of a path that is too long for the bar.
fn last_part(file: &Path, limit: usize) -> String {
    let text = file.to_string_lossy();
    let length = text.chars().count();
    match length.checked_sub(limit) {
        Some(cut @ 1..) => format!("...{}", text.chars().skip(cut).collect::<String>()),
        _ => text.into_owned(),
    }
}

fn draw_text(hdc: HDC, text: &str, mut rect: RECT, face: &str, height: i32, weight: u32) {
    let text = wide(text);
    unsafe {
        let quality = u32::from(CLEARTYPE_QUALITY);
        let face = wide(face);
        let font = CreateFontW(
            -height,
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            1,
            0,
            0,
            quality,
            0,
            face.as_ptr(),
        );
        let old = SelectObject(hdc, font);
        DrawTextW(
            hdc,
            text.as_ptr(),
            -1,
            &mut rect,
            DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(hdc, old);
        DeleteObject(font);
    }
}

// Drawing --------------------------------------------------------------------

/// Ground pictures of the four regions, water, and the sky: top and sides.
const PICTURES: [&str; 10] = [
    "block_moderate.png",
    "block_colony01.png",
    "block_arctic.png",
    "block_africa.png",
    "block_w.png",
    "sky0.png",
    "sky1.png",
    "sky2.png",
    "sky3.png",
    "sky4.png",
];
const WATER: usize = 4;
const SKY: usize = 5;

/// OpenGL context of the canvas with its pictures.
struct Gl {
    hdc: HDC,
    context: HGLRC,
    pictures: Vec<u32>,
    /// Pictures of the model, uploaded when it is drawn first.
    model: Option<Vec<u32>>,
}

impl Drop for Gl {
    fn drop(&mut self) {
        unsafe {
            wglMakeCurrent(null_mut(), null_mut());
            wglDeleteContext(self.context);
        }
    }
}

impl Gl {
    fn new(canvas: HWND, files: &[Option<PathBuf>]) -> Option<Self> {
        unsafe {
            let hdc = GetDC(canvas);
            let mut format: PIXELFORMATDESCRIPTOR = std::mem::zeroed();
            format.nSize = size_of::<PIXELFORMATDESCRIPTOR>() as u16;
            format.nVersion = 1;
            format.dwFlags = PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER;
            format.iPixelType = PFD_TYPE_RGBA;
            format.cColorBits = 24;
            format.cDepthBits = 24;
            let chosen = ChoosePixelFormat(hdc, &format);
            if chosen == 0 || SetPixelFormat(hdc, chosen, &format) == 0 {
                return None;
            }
            let context = wglCreateContext(hdc);
            if context.is_null() {
                return None;
            }
            let mut gl = Self {
                hdc,
                context,
                pictures: Vec::new(),
                model: None,
            };
            if wglMakeCurrent(hdc, context) == 0 {
                return None;
            }
            for file in files {
                let image = file.as_deref().map(crate::windows::icon_ui::decode_image);
                let picture =
                    image.map_or(0, |image| image.map_or(0, |image| upload(&image, GL_CLAMP)));
                gl.pictures.push(picture);
            }
            Some(gl)
        }
    }

    fn forget_model(&mut self) {
        if let Some(pictures) = self.model.take() {
            unsafe {
                wglMakeCurrent(self.hdc, self.context);
                glDeleteTextures(pictures.len() as i32, pictures.as_ptr());
            }
        }
    }

    unsafe fn draw(
        &mut self,
        (width, height): (i32, i32),
        view: &View,
        scene: &Scene,
        ground: usize,
    ) {
        unsafe {
            wglMakeCurrent(self.hdc, self.context);
            // The bar covers the lower edge of the picture.
            glViewport(0, -BAR, width, height + BAR);
            glClearColor(7.0 / 255.0, 18.0 / 255.0, 57.0 / 255.0, 0.0);
            glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
            glMatrixMode(GL_PROJECTION);
            glLoadIdentity();
            glScalef(-1.0, 1.0, 1.0);
            let y = 20f64.to_radians().tan();
            let x = y / f64::from(height + BAR) * f64::from(width);
            glFrustum(-x, x, -y, y, 1.0, 1000.0);
            glMatrixMode(GL_MODELVIEW);
            glLoadIdentity();
            glTranslatef(0.0, 0.0, view.zoom - 10.0);
            glTranslatef(view.shift.0, view.shift.1, 0.0);
            glRotatef(view.angle.1, 1.0, 0.0, 0.0);
            glRotatef(-view.angle.0, 0.0, 1.0, 0.0);

            glEnable(GL_DEPTH_TEST);
            glEnable(GL_CULL_FACE);
            glCullFace(GL_FRONT);
            glEnable(GL_TEXTURE_2D);
            glDisable(GL_BLEND);
            glColor4f(1.0, 1.0, 1.0, 1.0);
            let textures = self.model.get_or_insert_with(|| {
                let images = scene.textures.iter();
                images.map(|image| upload(image, GL_REPEAT)).collect()
            });
            for part in &scene.parts {
                glPushMatrix();
                glMultMatrixf(part.matrix.as_ptr());
                draw_mesh(&scene.meshes[part.mesh], |material| {
                    let texture = part.textures.get(material).copied().flatten();
                    texture.map_or(0, |texture| textures[texture])
                });
                glPopMatrix();
            }
            glDisableClientState(GL_VERTEX_ARRAY);
            glDisableClientState(GL_TEXTURE_COORD_ARRAY);

            glEnable(GL_BLEND);
            glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
            self.draw_ground(scene.size, ground);
            self.draw_sky();
            draw_size(scene.size, width, height);
        }
    }

    /// One picture per tile; an odd number of tiles moves it by a half.
    unsafe fn draw_ground(&self, size: (u32, u32), ground: usize) {
        let shift = |tiles: u32| if tiles % 2 == 0 { 0.0 } else { 0.5 };
        unsafe {
            glBindTexture(GL_TEXTURE_2D, self.pictures[ground]);
            glColor4f(1.0, 1.0, 1.0, 0.85);
            glBegin(GL_QUADS);
            for column in -EDGE - 1..=EDGE {
                for row in -EDGE - 1..=EDGE {
                    let (x, z) = (column as f32 - shift(size.0), row as f32 - shift(size.1));
                    for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                        glTexCoord2f(u, v);
                        glVertex3f(x + v, -0.1, z + u);
                    }
                }
            }
            glEnd();
        }
    }

    unsafe fn draw_sky(&self) {
        let e = EDGE as f32;
        let sides = [
            [(-e, e, -e), (e, e, -e), (e, e, e), (-e, e, e)],
            [(-e, 0.0, -e), (e, 0.0, -e), (e, e, -e), (-e, e, -e)],
            [(e, 0.0, -e), (e, 0.0, e), (e, e, e), (e, e, -e)],
            [(e, 0.0, e), (-e, 0.0, e), (-e, e, e), (e, e, e)],
            [(-e, 0.0, e), (-e, 0.0, -e), (-e, e, -e), (-e, e, e)],
        ];
        unsafe {
            for (side, picture) in sides.iter().zip(&self.pictures[SKY..]) {
                glBindTexture(GL_TEXTURE_2D, *picture);
                glBegin(GL_QUADS);
                let edges = [(0.0, 0.75), (1.0, 0.75), (1.0, 0.0), (0.0, 0.0)];
                for (&(x, y, z), (u, v)) in side.iter().zip(edges) {
                    glTexCoord2f(u, v);
                    glVertex3f(x, y, z);
                }
                glEnd();
            }
        }
    }
}

unsafe fn draw_mesh(mesh: &Mesh, texture: impl Fn(usize) -> u32) {
    unsafe {
        glInterleavedArrays(GL_T2F_V3F, 0, mesh.vertices.as_ptr().cast());
        for group in &mesh.groups {
            glBindTexture(GL_TEXTURE_2D, texture(group.material));
            glDrawArrays(GL_TRIANGLES, group.first as i32, group.count as i32);
        }
    }
}

/// The tiles of the building as little squares in the corner.
unsafe fn draw_size((columns, rows): (u32, u32), width: i32, height: i32) {
    unsafe {
        glDisable(GL_DEPTH_TEST);
        glDisable(GL_CULL_FACE);
        glDisable(GL_TEXTURE_2D);
        glViewport(0, 0, width, height);
        glMatrixMode(GL_PROJECTION);
        glLoadIdentity();
        glOrtho(0.0, f64::from(width), f64::from(height), 0.0, -1.0, 1.0);
        glMatrixMode(GL_MODELVIEW);
        glLoadIdentity();
        for column in 0..columns as i32 {
            for row in 0..rows as i32 {
                let (x, y) = (10 + column * 12, 10 + row * 12);
                glColor3ub(40, 40, 10);
                glRecti(x, y, x + 12, y + 12);
                glColor3ub(140, 140, 80);
                glRecti(x + 2, y + 2, x + 12, y + 12);
            }
        }
    }
}

fn upload(image: &image::RgbaImage, wrap: u32) -> u32 {
    let mut texture = 0;
    unsafe {
        glGenTextures(1, &mut texture);
        glBindTexture(GL_TEXTURE_2D, texture);
        for (name, value) in [
            (GL_TEXTURE_WRAP_S, wrap),
            (GL_TEXTURE_WRAP_T, wrap),
            (GL_TEXTURE_MAG_FILTER, GL_LINEAR),
            (GL_TEXTURE_MIN_FILTER, GL_LINEAR),
        ] {
            glTexParameteri(GL_TEXTURE_2D, name, value as i32);
        }
        glTexImage2D(
            GL_TEXTURE_2D,
            0,
            GL_RGBA as i32,
            image.width() as i32,
            image.height() as i32,
            0,
            GL_RGBA,
            GL_UNSIGNED_BYTE,
            image.as_ptr().cast(),
        );
        // Smaller copies against flicker; not in the oldest drivers.
        if let Some(function) = wglGetProcAddress(c"glGenerateMipmap".as_ptr().cast()) {
            type GenerateMipmap = unsafe extern "system" fn(u32);
            std::mem::transmute::<unsafe extern "system" fn() -> isize, GenerateMipmap>(function)(
                GL_TEXTURE_2D,
            );
            let filter = GL_LINEAR_MIPMAP_LINEAR as i32;
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, filter);
        }
    }
    texture
}
