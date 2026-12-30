//! World map and session editor (`WORLDMAPPER` 76844-77468, form F60). The
//! files are edited by `modtool_features::worldmap`.

use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use image::RgbaImage;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_LBUTTON, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnableMenuItem, GetCursorPos, GetWindowRect, MF_ENABLED, MF_GRAYED,
};

use modtool_features::buildmenu::NameTable;
use modtool_features::worldmap::{
    ConnectionRow, MAP_PICTURE_FILE, MAP_PICTURE_OFFSET_X, MAP_PICTURE_OFFSET_Y, MapPixel,
    NewSessionSelection, RoutePoint, SESSIONS_MOD_FOLDER, SessionRegion, SessionRow,
    WorldMapEditor, WorldMapLayout, disable_alien_sessions, draw_worldmap_routes,
    find_alien_sessions, worldmap_route_points,
};
use modtool_mods::{ANNO_1800, GuidRangeRegistry, GuidRegistry};

use crate::app::{EditorKind, LaunchOptions};
use crate::form::{COL_BACKCOLOR, COL_GREEN, COL_YELLOW, ControlSpec, Lang, translate};
use crate::guid_allocator::guid_allocator_from_options;
use crate::messages::Messages;
use crate::native::{
    CreateOptions, ModalScope, NativeForm, UiEvent, drain_events, editor_origin, message_box,
    pump_messages,
};
use crate::packaging::{zip_pack, zip_unpack};
use crate::popups::{ask_new_session, choose_file};
use crate::resources::Resources;
use crate::tables;
use crate::{guids, paths};

mod input;
mod routes;
mod sessions;
mod sets;

const FORM_ID: &str = "F60";

/// Size of `$FLAGS`, `$FLAGLABELS` and `$WMEXPEDITIONS` in the original.
const MAX_SESSIONS: usize = 128;

/// "Hold CTRL and click to create selected route", drawn on the map.
const HINT_LABEL: &str = "F60-I0046";

const WHITE: u32 = 0xFF_FFFF;

const VK_ESCAPE: u32 = 0x1B;

const NM_CLICK: i32 = -2;

/// The controls of one session on the map: flag and name when the session has
/// a name, otherwise a small marker that "Show other" makes visible.
struct MarkerVars {
    flag: &'static str,
    label: &'static str,
    other: &'static str,
}

struct WindowControls {
    specs: Vec<ControlSpec>,
    markers: Vec<MarkerVars>,
}

/// F60 with the controls of [`MAX_SESSIONS`] sessions, all hidden. The original
/// creates them while it reads the map.
fn window_controls() -> &'static WindowControls {
    static CONTROLS: OnceLock<WindowControls> = OnceLock::new();
    CONTROLS.get_or_init(|| {
        let leak = |name: String| -> &'static str { Box::leak(name.into_boxed_str()) };
        let markers: Vec<MarkerVars> = (0..MAX_SESSIONS)
            .map(|n| MarkerVars {
                flag: leak(format!("$FLAGS[{n}]")),
                label: leak(format!("$FLAGLABELS[{n}]")),
                other: leak(format!("$WMEXPEDITIONS[{n}]")),
            })
            .collect();
        let form = tables::form(FORM_ID).expect("form F60");
        let mut specs = Vec::with_capacity(form.controls.len() + 3 * MAX_SESSIONS);
        for spec in form.controls {
            let mut add = |name: fn(&MarkerVars) -> &'static str| {
                specs.extend(markers.iter().map(|marker| ControlSpec {
                    var: name(marker),
                    visible: false,
                    ..*spec
                }));
            };
            match spec.var {
                "$FLAGS[0]" => add(|marker| marker.flag),
                "$FLAGLABELS[0]" => add(|marker| marker.label),
                "$WMEXPEDITIONS[0]" => add(|marker| marker.other),
                "$WMEXPEDITIONLABELS[0]" | "$FLAGS[$FLAGCOUNT]" | "$FLAGLABELS[$FLAGCOUNT]" => {}
                _ => specs.push(*spec),
            }
        }
        WindowControls { specs, markers }
    })
}

pub struct WorldMapApp {
    opts: LaunchOptions,
    resources: Resources,
    lang: Lang,
    form: NativeForm,
    layout: WorldMapLayout,
    editor: Option<WorldMapEditor>,
    messages: Messages,
    /// Rows of `$CONNECTS`.
    connections: Vec<ConnectionRow>,
    /// Where the context menu was opened (`$ADDX`, `$ADDY`).
    add_at: MapPixel,
    map: Option<RgbaImage>,
    quit: bool,
    started: Instant,
}

/// `TEXTFORID` base names for the current UI language; falls back to the five
/// stock session names when the game texts are unavailable.
fn base_names(resources: &Resources, lang: Lang) -> NameTable {
    if let Some(texts) = resources.load_texts(lang) {
        return NameTable::from_pairs(texts.pairs());
    }
    NameTable::from_pairs([
        ("180023", "Old World"),
        ("110934", "Cape Trelawney"),
        ("180045", "Arctic"),
        ("180025", "New World"),
        ("112132", "Enbesa"),
    ])
}

/// The map picture with the route on it (`WMDRAW` 76740). Rows without valid
/// coordinates are left out.
pub fn compose_worldmap_picture(
    base: &RgbaImage,
    route: &[RoutePoint],
    selected: Option<usize>,
) -> RgbaImage {
    let mut image = base.clone();
    let route: Vec<RoutePoint> = route
        .iter()
        .filter(|row| row.values().is_ok())
        .cloned()
        .collect();
    let points = worldmap_route_points(&route).unwrap_or_default();
    let (width, height) = image.dimensions();
    draw_worldmap_routes(image.as_mut(), width, height, &points, selected);
    image
}

fn key_down(key: u16) -> bool {
    unsafe { GetAsyncKeyState(i32::from(key)) < 0 }
}

/// Window position of a session on the map picture.
fn marker_position(row: &SessionRow) -> Option<(i32, i32)> {
    let (x, z) = row.map_point().ok()?;
    Some((
        (x + f64::from(MAP_PICTURE_OFFSET_X)) as i32,
        (z + f64::from(MAP_PICTURE_OFFSET_Y)) as i32,
    ))
}

/// `WORLDMAPPER`: the window over the editor `parent`, which waits for it.
pub fn open(parent: HWND, opts: &LaunchOptions) {
    let (x, y) = editor_origin();
    let opts = LaunchOptions {
        x: Some(x + 3),
        y: Some(y - 83),
        ..opts.clone()
    };
    match WorldMapApp::new_over(parent, opts) {
        Ok(mut map) => {
            let _open = ModalScope::enter(map.form.hwnd);
            map.run_loop();
        }
        Err(error) => {
            message_box(parent, &error, crate::app::APP_TITLE, 0x30);
        }
    }
}

impl WorldMapApp {
    pub fn new(opts: LaunchOptions) -> Result<Self, String> {
        Self::new_over(std::ptr::null_mut(), opts)
    }

    fn new_over(parent: HWND, opts: LaunchOptions) -> Result<Self, String> {
        let resources = Self::resources(&opts);
        let shipped = resources
            .modtool_dir
            .clone()
            .or_else(|| {
                let res = resources.res_dir.as_ref()?;
                res.parent().map(Path::to_path_buf)
            })
            .unwrap_or_default();
        let layout = WorldMapLayout::new(paths::game_dir(&resources), shipped);
        Self::create(parent, opts, layout)
    }

    fn resources(opts: &LaunchOptions) -> Resources {
        Resources::discover(
            opts.assets.as_deref(),
            opts.res.as_deref(),
            opts.editor_files.as_deref(),
            opts.texts.as_deref(),
            opts.modtool_dir.as_deref(),
        )
    }

    /// Open the editor for the game folder of `layout`.
    pub fn new_with_layout(opts: LaunchOptions, layout: WorldMapLayout) -> Result<Self, String> {
        Self::create(std::ptr::null_mut(), opts, layout)
    }

    fn create(parent: HWND, opts: LaunchOptions, layout: WorldMapLayout) -> Result<Self, String> {
        let resources = Self::resources(&opts);
        let lang = opts.lang;
        let spec = tables::form(FORM_ID).ok_or("form F60 is missing")?;
        let form = NativeForm::create(
            &spec.window,
            &window_controls().specs,
            spec.menus,
            &resources,
            lang,
            CreateOptions {
                position: opts.x.zip(opts.y),
                hidden: true,
                owner: (!parent.is_null()).then_some(parent),
                ..CreateOptions::default()
            },
        )?;
        // 76775-76781
        for (item, flag) in [
            ("$M_BM_ADDMODERATE", "flag_moderate.bmp"),
            ("$M_BM_ADDCOLONY", "flag_colony01.bmp"),
            ("$M_BM_ADDARCTIC", "flag_arctic.bmp"),
            ("$M_BM_ADDAFRICA", "flag_africa.bmp"),
        ] {
            form.set_menu_picture(item, resources.res_file(flag).as_deref());
        }
        let silent = opts.auto_close_ms.is_some() || opts.exit_after_bind;
        let map = resources
            .res_file(MAP_PICTURE_FILE)
            .and_then(|path| crate::icon_ui::decode_image(&path).ok());
        let mut app = Self {
            messages: Messages::new(&resources, lang, silent),
            opts,
            resources,
            lang,
            form,
            layout,
            editor: None,
            connections: Vec::new(),
            add_at: MapPixel::new(-1, -1),
            map,
            quit: false,
            started: Instant::now(),
        };
        if app.opts.no_load {
            app.fill();
        } else {
            app.open();
        }
        if !app.quit {
            app.form.show();
        }
        Ok(app)
    }

    /// Open the session mod. The window closes when that is not possible.
    fn open(&mut self) {
        self.editor = None;
        if !self.other_sessions_disabled() {
            self.quit = true;
            return;
        }
        self.messages
            .busy(self.form.hwnd, "Loading...", COL_BACKCOLOR);
        let result = std::fs::create_dir_all(self.layout.mods_dir())
            .map_err(|error| error.to_string())
            .and_then(|()| {
                WorldMapEditor::open(self.layout.clone(), base_names(&self.resources, self.lang))
                    .map_err(|error| error.to_string())
            });
        self.messages.hide();
        match result {
            Ok(editor) => self.editor = Some(editor),
            Err(error) => {
                self.messages.error(self.form.hwnd, &error);
                self.quit = true;
            }
        }
        self.fill();
    }

    /// `CHECKALIENSESSIONS` (76808): `false` when the user keeps them. Like the
    /// original, a single other session mod does not matter.
    fn other_sessions_disabled(&mut self) -> bool {
        let others = find_alien_sessions(&self.layout).unwrap_or_default();
        if others.len() < 2 {
            return true;
        }
        let question = format!(
            "{} {}\r\n{}",
            others.len(),
            translate(self.lang, "other sessions were found in your mod folder."),
            translate(self.lang, "Disable mods and import their layouts?")
        );
        if !self
            .messages
            .ask(self.form.hwnd, "Mandatory step", &question)
        {
            return false;
        }
        if let Err(error) = disable_alien_sessions(&self.layout, &others) {
            self.messages.error(self.form.hwnd, &error.to_string());
        }
        true
    }

    /// `--dump-report`.
    fn write_report(&self) {
        let Some(path) = &self.opts.dump_report else {
            return;
        };
        let mut report = String::from("editor: World Map\n");
        for list in ["$WMFLAGS1", "$WMFLAGS2", "$CONNECTS", "$WMLIST"] {
            report += &format!("{list}: {}\n", self.form.listview_count(list));
        }
        for message in self.messages.history() {
            report += &format!("message: {message:?}\n");
        }
        let _ = std::fs::write(path, report);
    }

    pub fn form(&self) -> &NativeForm {
        &self.form
    }

    pub fn editor(&self) -> Option<&WorldMapEditor> {
        self.editor.as_ref()
    }

    pub fn messages(&mut self) -> &mut Messages {
        &mut self.messages
    }

    pub fn is_closed(&self) -> bool {
        self.quit
    }

    pub fn dispatch_for_test(&mut self, event: UiEvent) {
        self.dispatch(event);
    }
}
