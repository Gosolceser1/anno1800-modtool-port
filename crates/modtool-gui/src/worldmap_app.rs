//! World map and session editor (`WORLDMAPPER` 76844-77468, form F60). The
//! files are edited by `modtool_features::worldmap`.

use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use image::RgbaImage;
use quick_xml::Reader;
use quick_xml::events::Event as XmlEvent;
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

use crate::app::{EditorKind, LaunchOptions, guid_allocator_from_options};
use crate::form::{COL_BACKCOLOR, COL_GREEN, COL_YELLOW, ControlSpec, Lang, translate};
use crate::form_data_extra;
use crate::messages::Messages;
use crate::native::{
    CreateOptions, ModalScope, NativeForm, UiEvent, drain_events, editor_origin, message_box,
    pump_messages,
};
use crate::packaging::{zip_pack, zip_unpack};
use crate::pickers::{FileDlgOptions, SessionNameOptions, file_dlg, get_session_name};
use crate::resources::Resources;
use crate::{guids, paths};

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
        let form = form_data_extra::form(FORM_ID).expect("form F60");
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

/// Parse `texts_<lang>.xml` into a `NameTable` (`TEXTFORID` dictionary).
fn load_name_table(path: &Path) -> NameTable {
    let Ok(file) = std::fs::File::open(path) else {
        return NameTable::new();
    };
    let mut reader = Reader::from_reader(std::io::BufReader::new(file));
    reader.config_mut().trim_text(false);
    let mut buffer = Vec::new();
    let mut stack: Vec<Vec<u8>> = Vec::new();
    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut guid = String::new();
    let mut text = String::new();
    let at = |stack: &[Vec<u8>], suffix: &[&[u8]]| -> bool {
        stack.len() >= suffix.len()
            && stack[stack.len() - suffix.len()..]
                .iter()
                .zip(suffix)
                .all(|(a, b)| a.as_slice() == *b)
    };
    loop {
        buffer.clear();
        match reader.read_event_into(&mut buffer) {
            Ok(XmlEvent::Start(element)) => {
                stack.push(element.name().as_ref().to_vec());
                if at(&stack, &[b"TextExport", b"Texts", b"Text"]) {
                    guid.clear();
                    text.clear();
                }
            }
            Ok(XmlEvent::End(element)) => {
                if element.name().as_ref() == b"Text"
                    && stack.len() == 3
                    && at(&stack, &[b"TextExport", b"Texts", b"Text"])
                {
                    let g = guid.trim().to_owned();
                    if !g.is_empty() {
                        pairs.push((g, text.clone()));
                    }
                }
                stack.pop();
            }
            Ok(XmlEvent::Text(value)) => {
                let unescaped = value
                    .unescape()
                    .map(|cow| cow.into_owned())
                    .unwrap_or_default();
                if stack.last().is_some_and(|name| name == b"GUID") {
                    guid.push_str(&unescaped);
                } else if at(&stack, &[b"TextExport", b"Texts", b"Text", b"Text"]) {
                    text.push_str(&unescaped);
                }
            }
            Ok(XmlEvent::CData(value)) => {
                if at(&stack, &[b"TextExport", b"Texts", b"Text", b"Text"]) {
                    text.push_str(&String::from_utf8_lossy(value.as_ref()));
                }
            }
            Ok(XmlEvent::Eof) | Err(_) => break,
            _ => {}
        }
    }
    NameTable::from_pairs(pairs)
}

/// `TEXTFORID` base names for the current UI language; falls back to the five
/// stock session names when the game texts are unavailable.
fn base_names(resources: &Resources, lang: Lang) -> NameTable {
    if let Some(path) = resources.texts_path(lang) {
        let table = load_name_table(&path);
        if !table.is_empty() {
            return table;
        }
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
        let spec = form_data_extra::form(FORM_ID).ok_or("form F60 is missing")?;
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

    /// Show the opened map with the default settings of the window.
    fn fill(&mut self) {
        let form = &self.form;
        for (list, widths) in [
            ("$WMLIST", [95, 95]),
            ("$WMFLAGS1", [195, 105]),
            ("$WMFLAGS2", [195, 105]),
        ] {
            for (column, width) in widths.into_iter().enumerate() {
                form.listview_set_column_width(list, column, width);
            }
        }
        for (column, width) in [150, 0, 150, 0].into_iter().enumerate() {
            form.listview_set_column_width("$CONNECTS", column, width);
        }
        let shrink = self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.replace_trelawney);
        for (check, checked) in [
            ("$WMAUTOBACK", true),
            ("$AUTOSAVE", true),
            ("$WMSHOWALL", false),
            ("$BTFLAGSTOGGLE", false),
            ("$WMREPLACETRELAWNEY", shrink),
        ] {
            form.set_checked(check, checked);
        }
        form.set_visible_var("$WMFLAGS1", true);
        form.set_visible_var("$WMFLAGS2", false);
        form.set_enabled_var("$BTCLEAR", false);
        form.listview_clear("$CONNECTS");
        form.listview_clear("$WMLIST");
        self.connections.clear();
        self.fill_sessions();
    }

    // Sessions ------------------------------------------------------------

    fn sessions(&self, known: bool) -> impl Iterator<Item = &SessionRow> {
        self.editor
            .iter()
            .flat_map(|editor| editor.sessions())
            .filter(move |row| row.known == known)
    }

    fn selected_session(&self) -> Option<SessionRow> {
        let editor = self.editor.as_ref()?;
        let guid = editor.selected_session.as_deref()?;
        editor
            .sessions()
            .iter()
            .find(|row| row.guid == guid)
            .cloned()
    }

    /// Both session lists and the flags on the map.
    fn fill_sessions(&mut self) {
        for (list, known) in [("$WMFLAGS1", true), ("$WMFLAGS2", false)] {
            self.form.listview_clear(list);
            for (index, row) in self.sessions(known).enumerate() {
                let cells = [&row.display_name, &row.guid, &row.x, &row.y, &row.z];
                self.form.listview_add_row(list, &cells.map(String::clone));
                if row.custom {
                    self.form.listview_set_row_color(list, index, COL_GREEN);
                }
            }
        }
        let form = &self.form;
        let place = |var: &str, position: Option<(i32, i32)>, (w, h): (i32, i32)| {
            if let (Some((x, y)), Some(hwnd)) = (position, form.hwnd_by_var(var)) {
                form.set_rect(hwnd, x, y, w, h);
            }
        };
        let mut known = self.sessions(true);
        let mut others = self.sessions(false);
        for marker in &window_controls().markers {
            let row = known.next();
            let position = row.and_then(marker_position);
            place(
                marker.flag,
                position.map(|(x, y)| (x - 18, y - 40)),
                (36, 40),
            );
            place(marker.label, position.map(|(x, y)| (x - 70, y)), (140, 20));
            if let (Some(row), Some(editor)) = (row, &self.editor) {
                form.set_image(marker.flag, &self.resources, editor.flag_icon(&row.guid));
                form.set_text(marker.label, &row.display_name);
            }
            form.set_visible_var(marker.flag, position.is_some());
            form.set_visible_var(marker.label, position.is_some());
            let position = others.next().and_then(marker_position);
            place(
                marker.other,
                position.map(|(x, y)| (x - 8, y - 8)),
                (16, 16),
            );
        }
        self.show_other_markers();
        self.show_selection();
        self.draw();
    }

    fn show_other_markers(&self) {
        let shown = if self.form.is_checked("$BTFLAGSTOGGLE") {
            self.sessions(false).count()
        } else {
            0
        };
        for (n, marker) in window_controls().markers.iter().enumerate() {
            self.form.set_visible_var(marker.other, n < shown);
        }
    }

    /// Selected list row, yellow name on the map, delete and rename pictures.
    fn show_selection(&self) {
        let selected = self.selected_session();
        let guid = selected.as_ref().map(|row| row.guid.as_str());
        for (list, known) in [("$WMFLAGS1", true), ("$WMFLAGS2", false)] {
            match self
                .sessions(known)
                .position(|row| Some(row.guid.as_str()) == guid)
            {
                Some(index) if self.form.listview_selected(list) == Some(index) => {}
                Some(index) => self.form.listview_select(list, index),
                // An index behind the last row only removes the selection.
                None => self.form.listview_select(list, usize::MAX >> 1),
            }
        }
        for (row, marker) in self.sessions(true).zip(&window_controls().markers) {
            let color = if Some(row.guid.as_str()) == guid {
                COL_YELLOW
            } else {
                WHITE
            };
            self.form.set_fg_color_var(marker.label, Some(color));
        }
        let (delete, rename) = if selected.is_some_and(|row| row.custom) {
            ("bt_delete.bmp", "bt_rename.bmp")
        } else {
            ("bt_delete_d.bmp", "bt_rename_d.bmp")
        };
        self.form
            .set_image("$BTDELSESSION", &self.resources, delete);
        self.form.set_image("$BTRENAME", &self.resources, rename);
    }

    /// Select a session and list its routes (77173).
    pub fn select_session(&mut self, guid: &str) {
        if let Some(editor) = self.editor.as_mut() {
            editor.selected_session = Some(guid.to_owned());
        }
        self.refresh_routes();
        self.show_selection();
        self.draw();
    }

    /// The session whose flag or marker is at a window position.
    fn session_at(&self, x: i32, y: i32) -> Option<String> {
        let hit = |row: &&SessionRow, left: i32, top: i32, w: i32, h: i32| {
            marker_position(row).is_some_and(|(mx, my)| {
                x > mx - left && x < mx - left + w && y > my - top && y < my - top + h
            })
        };
        let other = self
            .form
            .is_checked("$BTFLAGSTOGGLE")
            .then(|| self.sessions(false).find(|row| hit(row, 8, 8, 16, 16)))
            .flatten();
        other
            .or_else(|| self.sessions(true).find(|row| hit(row, 18, 40, 36, 40)))
            .map(|row| row.guid.clone())
    }

    /// "Show other": the sessions without a name instead of the known ones. The
    /// visible list says which session is selected.
    fn toggle_other(&mut self) {
        let other = self.form.is_checked("$BTFLAGSTOGGLE");
        self.form.set_visible_var("$WMFLAGS1", !other);
        self.form.set_visible_var("$WMFLAGS2", other);
        let list = if other { "$WMFLAGS2" } else { "$WMFLAGS1" };
        let selected = self.selected_guid(list);
        if let Some(editor) = self.editor.as_mut() {
            editor.selected_session = selected;
        }
        self.show_other_markers();
        self.draw();
    }

    fn selected_guid(&self, list: &str) -> Option<String> {
        let row = self.form.listview_selected(list)?;
        Some(self.form.listview_cell(list, row, 1))
    }

    fn add_session(&mut self, region: SessionRegion) {
        let names: Vec<String> = self
            .editor
            .iter()
            .flat_map(|editor| editor.sessions())
            .map(|row| row.display_name.clone())
            .collect();
        let options = SessionNameOptions {
            info: "New session name:",
            default_region: region,
            existing_names: &names,
            layout: Some(&self.layout),
            ..SessionNameOptions::default()
        };
        if let Some(selection) =
            get_session_name(self.form.hwnd, self.lang, &self.resources, &options)
        {
            self.create_session(self.add_at, &selection);
        }
    }

    pub fn create_session(&mut self, at: MapPixel, selection: &NewSessionSelection) {
        let mut own_range = self.creator_guids();
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        self.messages
            .busy(self.form.hwnd, "Saving...", COL_BACKCOLOR);
        let result = guids::with_registry(&self.resources, |used| {
            // A loaded set of sessions is not in the list yet.
            let _ = used.collect_mod_file(&editor.layout.asset_path());
            for row in editor.sessions() {
                let _ = used.insert_str(&row.guid, "session");
            }
            let registry = match own_range.as_mut() {
                Some(own) => {
                    for guid in used.guids() {
                        own.insert(guid, "used");
                    }
                    own
                }
                None => used,
            };
            editor.add_session(registry, at, selection)
        });
        self.finish_change(result.map(drop));
    }

    /// `--creator`: the GUID range registered for that mod author.
    fn creator_guids(&self) -> Option<GuidRegistry> {
        let creator = guid_allocator_from_options(&self.opts).ok()??;
        let ranges =
            GuidRangeRegistry::load_markdown(self.opts.guid_registry.as_ref()?, ANNO_1800).ok()?;
        let range = *ranges.ranges_for_owner(creator.owner()).first()?;
        Some(GuidRegistry::with_range(range.start, range.end))
    }

    /// Sessions of the game can only be deleted while Shift is held (77379).
    pub fn delete_session(&mut self, shift: bool) {
        let Some(row) = self.selected_session().filter(|row| row.custom || shift) else {
            return;
        };
        if !self.messages.ask(self.form.hwnd, "", "Are you sure?") {
            return;
        }
        self.messages
            .busy(self.form.hwnd, "deleting", COL_BACKCOLOR);
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let result = editor.delete_session(&row.guid, shift);
        self.finish_change(result.map(drop));
    }

    fn finish_change<E: std::fmt::Display>(&mut self, result: Result<(), E>) {
        match result {
            Ok(()) => self
                .messages
                .info(self.form.hwnd, "Success.", 1000, COL_BACKCOLOR),
            Err(error) => self.messages.error(self.form.hwnd, &error.to_string()),
        }
        self.refresh_routes();
        self.fill_sessions();
    }

    fn rename_session(&mut self) {
        let Some(row) = self.selected_session().filter(|row| row.custom) else {
            return;
        };
        let hwnd = self.form.hwnd;
        let Some(name) = self
            .messages
            .prompt(hwnd, "Session name:", &row.display_name, false)
        else {
            return;
        };
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        match editor.rename_session(&row.guid, &name) {
            Ok(_) => self.fill_sessions(),
            Err(error) => self.messages.error(hwnd, &error.to_string()),
        }
    }

    /// Delete all added sessions and open the map again (77308).
    fn reset_sessions(&mut self) {
        if !self.messages.ask(self.form.hwnd, "", "Are you sure?") {
            return;
        }
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        match editor.reset_all_custom_sessions() {
            Ok(_) => self.open(),
            Err(error) => self.messages.error(self.form.hwnd, &error.to_string()),
        }
    }

    /// "Shrink Crown Falls".
    fn replace_trelawney(&mut self) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        if let Err(error) =
            editor.set_replace_trelawney(self.form.is_checked("$WMREPLACETRELAWNEY"))
        {
            self.form
                .set_checked("$WMREPLACETRELAWNEY", editor.replace_trelawney);
            self.messages.error(self.form.hwnd, &error.to_string());
        }
    }

    // Routes --------------------------------------------------------------

    /// `REFRESHCONNECTS` (76690): list the routes and empty the waypoints.
    fn refresh_routes(&mut self) {
        let form = &self.form;
        form.listview_clear("$CONNECTS");
        form.listview_clear("$WMLIST");
        form.set_enabled_var("$BTCLEAR", false);
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        editor.auto_reverse = form.is_checked("$WMAUTOBACK");
        editor.show_all = form.is_checked("$WMSHOWALL");
        editor.show_other = form.is_checked("$BTFLAGSTOGGLE");
        let selected = editor.selected_session.clone();
        self.connections = editor.select_session(selected.as_deref());
        for row in &self.connections {
            let cells = [&row.from_name, &row.from_guid, &row.to_name, &row.to_guid];
            form.listview_add_row("$CONNECTS", &cells.map(String::clone));
        }
    }

    /// Click on a route: show its waypoints (77132).
    fn select_route(&mut self) {
        let row = self
            .form
            .listview_selected("$CONNECTS")
            .and_then(|row| self.connections.get(row));
        self.form.set_enabled_var("$BTCLEAR", row.is_some());
        let (Some(row), Some(editor)) = (row, self.editor.as_mut()) else {
            return;
        };
        if let Err(error) = editor.select_connection(&row.from_guid, &row.to_guid) {
            editor.selected_connection = None;
            editor.clear_route();
            self.messages.error(self.form.hwnd, &error.to_string());
        }
        self.fill_waypoints();
    }

    fn fill_waypoints(&mut self) {
        self.form.listview_clear("$WMLIST");
        for point in self.editor.iter().flat_map(|editor| &editor.route) {
            self.form
                .listview_add_row("$WMLIST", &[point.x.clone(), point.z.clone()]);
        }
        self.draw();
    }

    fn change_waypoints(&mut self, change: impl FnOnce(&mut WorldMapEditor)) {
        if let Some(editor) = self.editor.as_mut() {
            change(editor);
            self.fill_waypoints();
        }
    }

    fn delete_waypoints(&mut self) {
        let rows = self.form.listview_selected_rows("$WMLIST");
        self.change_waypoints(|editor| editor.delete_route_points(&rows));
        if let Some(last) = self.form.listview_count("$WMLIST").checked_sub(1) {
            self.form.listview_select("$WMLIST", last);
            self.draw();
        }
    }

    /// Draw the selected route while the left button is held (77092): one
    /// waypoint every 100 ms when the mouse moved.
    fn draw_route(&mut self) {
        let mut last = (0, 0);
        while key_down(VK_LBUTTON) {
            if let Some(position) = self.cursor() {
                self.draw_route_to(position, &mut last);
            }
            let next = Instant::now() + Duration::from_millis(100);
            while Instant::now() < next && key_down(VK_LBUTTON) {
                if !pump_messages(10) {
                    self.quit = true;
                    return;
                }
            }
        }
        if self.form.is_checked("$AUTOSAVE") {
            self.save_route(true);
        }
    }

    /// Add a waypoint when `position` is more than 5 pixels from `last`.
    pub fn draw_route_to(&mut self, position: (i32, i32), last: &mut (i32, i32)) {
        let pixel = MapPixel::new(
            position.0 - MAP_PICTURE_OFFSET_X,
            position.1 - MAP_PICTURE_OFFSET_Y,
        );
        let moved = (pixel.x - last.0).abs() > 5 || (pixel.z - last.1).abs() > 5;
        let Some(editor) = self
            .editor
            .as_mut()
            .filter(|_| moved && pixel.is_inside_picture())
        else {
            return;
        };
        *last = (pixel.x, pixel.z);
        if let Ok(point) = editor.add_route_point(pixel) {
            self.form.listview_add_row("$WMLIST", &[point.x, point.z]);
            self.draw();
        }
    }

    pub fn save_route(&mut self, quiet: bool) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let Some(route) = editor.selected_connection.clone() else {
            return;
        };
        editor.auto_reverse = self.form.is_checked("$WMAUTOBACK");
        match editor.save_route(&route.from_guid, &route.to_guid) {
            Ok(_) if quiet => {}
            Ok(_) => self
                .messages
                .info(self.form.hwnd, "Success.", 800, COL_GREEN),
            Err(error) => self.messages.error(self.form.hwnd, &error.to_string()),
        }
    }

    /// `WMDRAW` (76740): the map, the route on it, then the flags again.
    fn draw(&self) {
        let Some(map) = &self.map else {
            return;
        };
        let route = self.editor.as_ref().map_or(&[][..], |editor| &editor.route);
        let selected = self.form.listview_selected("$WMLIST");
        self.form
            .set_image_rgba("$WMPIC", &compose_worldmap_picture(map, route, selected));
        let paint = |hwnd: Option<HWND>| {
            if let Some(hwnd) = hwnd {
                unsafe {
                    let flags = RDW_INVALIDATE | RDW_UPDATENOW;
                    RedrawWindow(hwnd, std::ptr::null(), std::ptr::null_mut(), flags);
                }
            }
        };
        paint(self.form.hwnd_by_var("$WMPIC"));
        for marker in &window_controls().markers {
            for var in [marker.flag, marker.label, marker.other] {
                paint(self.form.hwnd_by_var(var));
            }
        }
        paint(self.form.hwnd_by_instance(HINT_LABEL));
    }

    // Session sets, close -------------------------------------------------

    /// Save the map, then pack the session mod to `Sessions` (77425).
    fn save_set(&mut self) {
        let hwnd = self.form.hwnd;
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        self.messages.busy(hwnd, "Saving...", COL_BACKCOLOR);
        let saved = editor.save_fc().map_err(|error| error.to_string());
        self.messages.hide();
        if let Err(error) = saved {
            self.messages.error(hwnd, &error);
            return;
        }
        let Some(name) = self.messages.prompt(hwnd, "Save session set as", "", false) else {
            return;
        };
        if name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
            let text = format!("{} {name}", translate(self.lang, "Illegal name:"));
            self.messages.error(hwnd, &text);
            return;
        }
        let file = if name.to_lowercase().ends_with(".7z") {
            name
        } else {
            format!("{name}.7z")
        };
        let package = paths::home(&self.resources).join("Sessions").join(file);
        match zip_pack(&self.resources, &package, &self.layout.session_mod_dir()) {
            Ok(()) => self.messages.info(hwnd, "Success.", 500, COL_BACKCOLOR),
            Err(error) => self.messages.error(hwnd, &error),
        }
    }

    /// Replace the session mod with a saved set and open it (77211).
    fn load_set(&mut self) {
        let folder = paths::home(&self.resources).join("Sessions");
        let _ = std::fs::create_dir_all(&folder);
        let package = file_dlg(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &FileDlgOptions {
                title: "Available session sets",
                folder: &folder.to_string_lossy(),
                filter: "*.7z",
                must_exist: true,
            },
        );
        if let Some(package) = package.filter(|package| Path::new(package).is_file()) {
            self.install_set(Path::new(&package));
        }
    }

    pub fn install_set(&mut self, package: &Path) {
        let temp = paths::home(&self.resources).join("Temp").join("SessionSet");
        let _ = std::fs::remove_dir_all(&temp);
        let source = temp.join(SESSIONS_MOD_FOLDER);
        let result = zip_unpack(&self.resources, package, &temp, "*").and_then(|()| {
            if !source.is_dir() {
                return Err(format!("{} is not a set of sessions.", package.display()));
            }
            paths::replace_mod(&source, &self.layout.mods_dir(), SESSIONS_MOD_FOLDER)
        });
        let _ = std::fs::remove_dir_all(&temp);
        match result {
            Ok(_) => {
                self.messages
                    .info(self.form.hwnd, "Success.", 500, COL_BACKCOLOR);
                self.open();
            }
            Err(error) => self.messages.error(self.form.hwnd, &error),
        }
    }

    fn close(&mut self, save: bool) {
        let hwnd = self.form.hwnd;
        let Some(editor) = self.editor.as_mut() else {
            self.quit = true;
            return;
        };
        let changed = editor.changed;
        if changed && save {
            self.messages.busy(hwnd, "Saving...", COL_BACKCOLOR);
        } else if changed
            && !self
                .messages
                .ask(hwnd, "Warning", "Unsaved changes. Close anyway?")
        {
            return;
        }
        match editor.close(save) {
            Ok(_) => {
                if changed && save {
                    self.messages.info(hwnd, "Success.", 500, COL_BACKCOLOR);
                }
                self.editor = None;
                self.quit = true;
            }
            Err(error) => self.messages.error(hwnd, &error.to_string()),
        }
    }

    // Events --------------------------------------------------------------

    /// Mouse position in the window; F60 has no frame.
    fn cursor(&self) -> Option<(i32, i32)> {
        unsafe {
            let mut point: POINT = std::mem::zeroed();
            let mut rect: RECT = std::mem::zeroed();
            (GetCursorPos(&mut point) != 0 && GetWindowRect(self.form.hwnd, &mut rect) != 0)
                .then(|| (point.x - rect.left, point.y - rect.top))
        }
    }

    /// Left click on the map; the picture covers the flags.
    fn click_map(&mut self) {
        let Some((x, y)) = self.cursor() else {
            return;
        };
        if key_down(VK_CONTROL) {
            if self
                .editor
                .as_ref()
                .is_some_and(|editor| editor.selected_connection.is_some())
            {
                self.draw_route();
            }
        } else if let Some(guid) = self.session_at(x, y) {
            self.select_session(&guid);
        }
    }

    /// Right click at a window position (77053): select the session there and
    /// grey the menu entries that do not fit it. `false` outside the map.
    pub fn prepare_menu(&mut self, x: i32, y: i32) -> bool {
        let pixel = MapPixel::new(x - MAP_PICTURE_OFFSET_X, y - MAP_PICTURE_OFFSET_Y);
        if !pixel.is_inside_picture() {
            return false;
        }
        self.add_at = pixel;
        let hit = self.session_at(x, y);
        if let Some(guid) = &hit {
            self.select_session(guid);
        }
        let custom = hit.is_some() && self.selected_session().is_some_and(|row| row.custom);
        if let Some(menu) = self.form.menu_for_var("$MSESSIONCONTEXT") {
            for var in ["$M_BM_DELETE", "$M_BM_RENAME"] {
                if let Some(id) = self.form.menu_items.get(var) {
                    unsafe {
                        EnableMenuItem(menu, *id, if custom { MF_ENABLED } else { MF_GRAYED })
                    };
                }
            }
        }
        true
    }

    fn show_menu(&mut self) {
        let Some((x, y)) = self.cursor() else {
            return;
        };
        if !self.prepare_menu(x, y) {
            return;
        }
        let command = self.form.show_menu_var("$MSESSIONCONTEXT", true);
        if let Some(var) = command.and_then(|id| self.form.menu_var_by_id(id)) {
            self.click(var);
        }
    }

    /// A button, checkbox or menu entry.
    pub fn click(&mut self, var: &str) {
        match var {
            "$WMPIC" => self.click_map(),
            "$WMAUTOBACK" | "$WMSHOWALL" => {
                self.refresh_routes();
                self.draw();
            }
            "$BTFLAGSTOGGLE" => self.toggle_other(),
            "$WMREPLACETRELAWNEY" => self.replace_trelawney(),
            "$BTHELPREPLACETRELAWNEY" => {
                crate::help::show("#trelawney", self.lang, &self.resources);
            }
            "$BTSAVE" => self.save_route(false),
            "$BTDELETE" => self.delete_waypoints(),
            "$BTREDUCE" => self.change_waypoints(WorldMapEditor::reduce_route),
            "$BTCLEAR" => self.change_waypoints(WorldMapEditor::clear_route),
            "$M_BM_ADDMODERATE" => self.add_session(SessionRegion::Moderate),
            "$M_BM_ADDCOLONY" => self.add_session(SessionRegion::Colony01),
            "$M_BM_ADDARCTIC" => self.add_session(SessionRegion::Arctic),
            "$BTRENAME" | "$M_BM_RENAME" => self.rename_session(),
            "$BTDELSESSION" | "$M_BM_DELETE" => self.delete_session(key_down(VK_SHIFT)),
            "$BTRESET" => self.reset_sessions(),
            "$BTSAVESET" => self.save_set(),
            "$BTLOADSET" => self.load_set(),
            "$BTCLOSE" => self.close(false),
            "$BTSAVECLOSE" => self.close(true),
            _ => {}
        }
    }

    /// A click into a list.
    pub fn click_list(&mut self, list: &str) {
        match list {
            "$WMFLAGS1" | "$WMFLAGS2" => {
                if let Some(guid) = self.selected_guid(list) {
                    self.select_session(&guid);
                }
            }
            "$CONNECTS" => self.select_route(),
            "$WMLIST" => self.draw(),
            _ => {}
        }
    }

    fn dispatch(&mut self, event: UiEvent) {
        let main = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == main => self.close(false),
            UiEvent::Key { vk: VK_ESCAPE, .. } => self.close(false),
            UiEvent::Destroyed { window } if window == main => self.quit = true,
            UiEvent::Command {
                window,
                id,
                code: 0,
            } if window == main => {
                if let Some(var) = self.form.var_by_control_id(id) {
                    self.click(var);
                }
            }
            UiEvent::Notify { window, id, code } if window == main && code as i32 == NM_CLICK => {
                if let Some(list) = self.form.var_by_control_id(id) {
                    self.click_list(list);
                }
            }
            UiEvent::ContextMenu { window, .. } if window == main => self.show_menu(),
            _ => {}
        }
    }

    /// Run the window. It never opens another editor itself.
    pub fn run_loop(&mut self) -> Option<EditorKind> {
        let end = self
            .opts
            .auto_close_ms
            .map(|ms| self.started + Duration::from_millis(ms));
        while !self.quit && !self.opts.exit_after_bind && end.is_none_or(|end| Instant::now() < end)
        {
            if !pump_messages(15) {
                break;
            }
            for event in drain_events() {
                self.dispatch(event);
                if self.quit {
                    break;
                }
            }
        }
        self.write_report();
        if let Some(mut editor) = self.editor.take() {
            let _ = editor.close(false);
        }
        None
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

    // For the tests.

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
